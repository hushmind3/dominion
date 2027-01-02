//! H4 automatic wake policy for interrupted runs.
//!
//! A crashed run is never blindly replayed. The wake record explains the
//! decision: resume only when no external side effect can have happened and no
//! owner decision is outstanding; otherwise request review.
use crate::state::AppState;
use serde_json::{json, Value};

/// A completed or failed external call may already have changed the world.
/// Use the shared effect classifier and persisted receipts, rather than a
/// hard-coded subset of tools. An unrecognized tool is *not* proof of a read.
/// This guard applies to whole-turn replay; checkpointed programs have their
/// own operation-by-operation reconciliation below.
fn has_side_effect(operations: &[Value]) -> bool {
    operations.iter().any(|operation| {
        if !matches!(
            operation["status"].as_str(),
            Some("completed" | "failed")
        ) {
            return false;
        }
        let tool = operation["tool"].as_str().unwrap_or("");
        let arguments = &operation["arguments"];
        operation["effectId"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
            || matches!(
                operation["effectState"].as_str(),
                Some("applied" | "verified" | "effect_unknown" | "needs_review" | "inspected")
            )
            || !crate::engine::effect::is_observation_only(tool, arguments)
    })
}

/// A program checkpoint is resumable when its revision still matches an active
/// execution policy and no tool call is left pending/uncertain.
fn resumable_program(state: &AppState, execution: &Value, operations: &[Value]) -> Option<Value> {
    let checkpoint = &execution["programCheckpoint"];
    for key in ["pendingOperationIds", "completedOperationIds"] {
        if !checkpoint[key].as_array()?.iter().all(Value::is_string) {
            return None;
        }
    }
    if checkpoint.is_null() || !matches!(checkpoint["status"].as_str(), Some("running" | "paused"))
    {
        return None;
    }
    // `pendingOperationIds` also contains nodes that were planned but never
    // started. A pending node is safe to resume when it has no operation
    // record. A completed operation is recorded as completed instead of being
    // replayed. A running, interrupted or unknown operation requires review.
    let mut checkpoint = checkpoint.clone();
    let mut completed = checkpoint["completedOperationIds"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    for node in checkpoint["pendingOperationIds"]
        .as_array()
        .cloned()
        .unwrap_or_default()
    {
        let Some(node_id) = node.as_str() else {
            continue;
        };
        let prefix = format!("program-{node_id}-");
        let matched = operations.iter().filter(|operation| {
            operation["callId"]
                .as_str()
                .is_some_and(|call_id| call_id.starts_with(&prefix))
                || operation["procedureNodeId"].as_str() == Some(node_id)
        });
        let mut has_completed = false;
        for operation in matched {
            if operation["outcomeUnknown"] == true
                || matches!(
                    operation["status"].as_str(),
                    Some("running" | "interrupted")
                )
            {
                return None;
            }
            if operation["status"].as_str() == Some("completed") {
                has_completed = true;
            }
        }
        if has_completed {
            if !completed
                .iter()
                .any(|value| value.as_str() == Some(node_id))
            {
                completed.push(node);
            }
        }
    }
    // Only program-origin calls can be replayed by restoring this program
    // cursor. Model and adaptation operations already have durable evidence,
    // but are outside this interpreter and must not block its independent
    // checkpoint (nor be dispatched again by the program).
    // An untracked or failed program mutation, however, requires review.
    for operation in operations {
        let program_origin = operation["origin"].as_str() == Some("program")
            || operation["callId"]
                .as_str()
                .is_some_and(|call_id| call_id.starts_with("program-"));
        if !program_origin || !has_side_effect(std::slice::from_ref(operation)) {
            continue;
        }
        if operation["status"] == "failed" {
            return None;
        }
        let accounted_for = completed.iter().filter_map(Value::as_str).any(|node_id| {
            let prefix = format!("program-{node_id}-");
            operation["callId"]
                .as_str()
                .is_some_and(|call_id| call_id.starts_with(&prefix))
                || operation["procedureNodeId"].as_str() == Some(node_id)
        });
        if !accounted_for {
            return None;
        }
    }
    checkpoint["completedOperationIds"] = json!(completed);
    // Any actual in-flight operation returned None above. Nodes without an
    // operation were only planned: leave them uncompleted so the program will
    // run them, but clear the in-flight marker that restore refuses to replay.
    checkpoint["pendingOperationIds"] = json!([]);
    let revision = checkpoint["programRevision"].as_str()?;
    let active = state
        .store
        .all(crate::kinds::policy::ADAPTATION_POLICY)
        .iter()
        .any(|policy| {
            policy["slot"].as_str() == Some("execution")
                && policy["status"].as_str() == Some("active")
                && policy["parameters"]["program"]["revision"].as_str() == Some(revision)
        })
        || execution["revisedProgram"]["revision"].as_str() == Some(revision);
    active.then_some(checkpoint)
}

/// Creates one durable wake decision per interrupted execution. Returns the
/// decisions created by this call.
pub fn recover(state: &AppState) -> Vec<Value> {
    let mut created = Vec::new();
    let (Ok(approvals), Ok(executions)) = (
        state.store.outstanding_approvals(),
        state.store.unhandled_interruptions(),
    ) else {
        state.store.audit("wake.read_failed", json!({}));
        return created;
    };
    for execution in executions {
        let Some(execution_id) = execution["id"].as_str() else {
            continue;
        };
        let wake_id = format!("wake:{execution_id}");
        let Ok(run_operations) = state.store.execution_operations(execution_id) else {
            state.store.audit(
                "wake.operations_read_failed",
                json!({"executionId":execution_id}),
            );
            continue;
        };
        let pending_approval = approvals.iter().any(|approval| {
            approval[crate::fields::identity::RUN_ID].as_str() == Some(execution_id)
                && matches!(approval["status"].as_str(), Some("pending" | "interrupted"))
        });
        let unknown = run_operations.iter().any(|operation| {
            operation["outcomeUnknown"] == true
                || matches!(
                    operation["status"].as_str(),
                    Some("interrupted" | "running")
                )
        });
        let request = execution["request"].as_str().unwrap_or("");
        let session_id = execution[crate::fields::identity::SESSION_ID]
            .as_str()
            .unwrap_or("");
        let task_outcome = execution["taskOutcome"].as_str().unwrap_or("");
        let epoch = execution["cancellationGeneration"].as_u64();
        let session = state.store.get(crate::kinds::session::SESSION, session_id);
        let mut checkpoint = None;
        let (decision, reason) =
            if task_outcome == "succeeded" || execution["resumedByExecutionId"].is_string() {
                ("skipped", "이미 처리한 실행입니다.")
            } else if request.trim().is_empty() || session_id.is_empty() || session.is_none() {
                ("needs_review", "원래 요청 또는 세션을 복구할 수 없습니다.")
            } else if session.as_ref().is_some_and(|s| s["delegated"] == true) {
                // The worker job owns its checkpoint, budget and permissions.
                // Running another owner turn would bypass that recovery path.
                ("needs_review", "위임 작업은 원래 작업 기록에서 복구합니다.")
            } else if state.is_cancelled(session_id)
                || epoch.unwrap_or(0) != state.cancellation_generation(session_id)
            {
                ("skipped", "사용자가 중단한 실행입니다.")
            } else if unknown {
                ("needs_review", "중단된 도구의 외부 결과를 확인해야 합니다.")
            } else if pending_approval {
                ("needs_review", "해결되지 않은 승인 요청이 있습니다.")
            } else if let Some(reconciled) = resumable_program(state, &execution, &run_operations) {
                if execution["toolsEnabled"] != true
                    || execution["toolsExecutionEnabled"] != true
                    || execution["directChat"] == true
                {
                    ("needs_review", "원래 실행의 도구 권한을 확인해야 합니다.")
                } else {
                    checkpoint = Some(reconciled);
                    ("queued", "확인된 단계부터 작업을 재개합니다.")
                }
            } else if !execution["programCheckpoint"].is_null() {
                ("needs_review", "프로그램 진행 상태를 확인해야 합니다.")
            } else if has_side_effect(&run_operations) {
                (
                    "needs_review",
                    "외부 변경 호출의 실제 결과를 확인해야 하므로 자동 재실행하지 않습니다.",
                )
            } else {
                ("queued", "부작용 없는 중단 실행을 자동 재개합니다.")
            };
        let mut missing = None;
        let job = if decision == "queued" {
            let Ok(messages) = state.store.try_messages(session_id) else {
                state.store.audit(
                    "wake.transcript_read_failed",
                    json!({"executionId":execution_id}),
                );
                continue;
            };
            let has_owner = messages.iter().any(|m| {
                m["role"] == "user"
                    && (m["content"] == request || m["metadata"]["executionId"] == execution_id)
            });
            if !has_owner {
                missing = Some(json!({
                    "session_id":session_id,"role":"user","content":request,"agent_id":execution["agentId"],
                    "metadata":{"authorKind":"owner","recovered":true,"executionId":execution_id}
                }));
            }
            let input = json!({
                "prompt":request,"sessionId":session_id,"agentId":execution["agentId"],
                "providerId":execution["providerId"],"model":execution["model"],
                "taskId":execution["taskId"],"taskRevision":execution["taskRevision"],
                "toolsEnabled":execution["toolsEnabled"]==true,
                "toolsExecutionEnabled":execution["toolsExecutionEnabled"]==true,
                "directChat":execution["directChat"]==true,"autoMode":execution["autoMode"]==true,
                "cancellationGeneration":epoch,"resumedExecutionId":execution_id,
            });
            Some(super::jobs::queued_job(
                &format!("resume:{execution_id}"),
                "resume",
                input,
            ))
        } else {
            None
        };
        let job_id = job.as_ref().map(|j| &j["id"]);
        let decision = json!({
            "id": wake_id,
            "executionId": execution_id,
            "sessionId": session_id,
            "taskId": execution["taskId"],
            "decision": decision,
            "reason": reason,
            "jobId": job_id,
            "createdAt": chrono::Utc::now().to_rfc3339(),
        });
        match state.store.commit_wake(
            &execution,
            &decision,
            job.as_ref(),
            missing.as_ref(),
            checkpoint.as_ref(),
        ) {
            Ok(false) => continue,
            Err(_) => {
                state
                    .store
                    .audit("wake.commit_failed", json!({"executionId":execution_id}));
                continue;
            }
            Ok(true) => {}
        }
        if missing.is_some() {
            state.store.audit(
                "wake.owner_message_recovered",
                json!({"executionId":execution_id}),
            );
        }
        if let Some(job) = job {
            state.bus.record(crate::kinds::job::JOB, &job);
            state
                .store
                .audit("job.queued", json!({"kind":"resume","jobId":job["id"]}));
        }
        {
            let saved = decision;
            state.bus.record(crate::kinds::task::RUN_WAKE, &saved);
            state.store.audit(
                "run.wake",
                json!({
                    "executionId": execution_id,
                    "decision": saved["decision"],
                    "jobId": saved[crate::fields::identity::JOB_ID],
                }),
            );
            created.push(saved);
        }
    }
    created
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;

    fn state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-wake-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let store = Store::open(&config.db_path()).unwrap();
        let vault = Vault::open(&config.key_path());
        let state = AppState::new(config, store, vault);
        state.store.put(crate::kinds::session::SESSION,
            &json!({"id":"session-1","agentId":null,"providerId":"p","model":"m"}),
        );
        state
            .store
            .write_message(&json!({
                "session_id":"session-1","role":"user","content":"파일을 확인해"
            }))
            .expect("owner message");
        (state, dir)
    }

    fn interrupted(state: &AppState, id: &str) {
        state.store.put(crate::kinds::execution::EXECUTION,
            &json!({
                "id":id,"status":"interrupted","phase":"interrupted",
                "taskOutcome":"cancelled","sessionId":"session-1",
                "request":"파일을 확인해","providerId":"p","model":"m",
                "taskId":id,"taskRevision":"r1","agentId":null
            }),
        );
    }

    #[test]
    fn an_interrupted_worker_does_not_spawn_an_independent_owner_turn() {
        let (state, dir) = state();
        interrupted(&state, "worker");
        state.store.put("session", &json!({"id":"session-1","delegated":true}));
        assert_eq!(recover(&state)[0]["decision"], "needs_review");
        assert_eq!(state.store.count("job"), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn wake_preserves_restrictions_and_skips_a_superseded_generation() {
        let (state, dir) = state();
        interrupted(&state, "chat");
        interrupted(&state, "stale");
        let mut chat = state.store.get("execution", "chat").unwrap();
        chat["directChat"] = json!(true);
        chat["toolsExecutionEnabled"] = json!(false);
        state.store.put("execution", &chat);
        let mut stale = state.store.get("execution", "stale").unwrap();
        stale["cancellationGeneration"] = json!(state.cancellation_generation("session-1") + 1);
        state.store.put("execution", &stale);
        recover(&state);
        let job = state.store.get("job", "resume:chat").unwrap();
        assert_eq!(job["input"]["toolsExecutionEnabled"], false);
        assert_eq!(job["input"]["toolsEnabled"], false);
        assert_eq!(job["input"]["directChat"], true);
        assert_eq!(state.store.get("run_wake", "wake:stale").unwrap()["decision"], "skipped");
        assert_eq!(state.store.count("job"), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_queue_conflict_rolls_back_the_entire_wake() {
        let (state, dir) = state();
        interrupted_program(&state, "conflict", json!([]), json!([]));
        state.store.put("job", &json!({"id":"resume:conflict","status":"completed"}));
        assert!(recover(&state).is_empty());
        assert!(state.store.get("run_wake", "wake:conflict").is_none());
        assert_ne!(state.store.get("execution", "conflict").unwrap()["programResumeApproved"], true);
        assert_eq!(state.store.get("job", "resume:conflict").unwrap()["status"], "completed");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_checkpoint_can_only_be_claimed_once_in_the_original_session() {
        let (state, dir) = state();
        interrupted_program(&state, "source", json!([]), json!([]));
        assert_eq!(recover(&state)[0]["decision"], "queued");
        let source = state.store.get("execution", "source").unwrap();
        for (id, session) in [("wrong", "other"), ("first", "session-1"), ("second", "session-1")] {
            state.store.put("execution", &json!({"id":id,"status":"running","sessionId":session,"taskId":"source"}));
            assert_eq!(state.store.claim_program_resume(&source, id).is_ok(), id == "first");
        }
        assert_eq!(state.store.get("execution", "first").unwrap()["programCheckpoint"], source["programCheckpoint"]);
        assert_eq!(state.store.get("execution", "source").unwrap()["resumedByExecutionId"], "first");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_clean_interrupted_run_is_queued_once() {
        let (state, dir) = state();
        interrupted(&state, "run-a");
        let created = recover(&state);
        assert_eq!(created.len(), 1);
        assert_eq!(created[0]["decision"], "queued");
        let job_id = created[0][crate::fields::identity::JOB_ID].as_str().unwrap().to_string();
        assert_eq!(
            state.store.get(crate::kinds::job::JOB, &job_id).unwrap()["kind"],
            "resume"
        );
        // A second startup must not enqueue another resume.
        assert!(recover(&state).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_lost_owner_message_is_recovered_from_the_execution_request() {
        let (state, dir) = state();
        state.store.clear_messages("session-1");
        interrupted(&state, "run-missing-message");
        let created = recover(&state);
        assert_eq!(created[0]["decision"], "queued", "{:?}", created);
        let messages = state.store.messages("session-1");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["role"], "user");
        assert_eq!(messages[0]["content"], "파일을 확인해");
        assert_eq!(messages[0]["metadata"]["recovered"], true);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_lost_latest_request_is_recovered_even_when_older_messages_exist() {
        let (state, dir) = state();
        // The helper already stored an older user message.
        interrupted(&state, "run-new-request");
        let mut execution = state.store.get(crate::kinds::execution::EXECUTION, "run-new-request").unwrap();
        execution["request"] = json!("새로운 요청");
        state.store.put(crate::kinds::execution::EXECUTION, &execution);
        let created = recover(&state);
        assert_eq!(created[0]["decision"], "queued", "{:?}", created);
        let messages = state.store.messages("session-1");
        assert!(messages.iter().any(|message| message["content"] == "새로운 요청"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn external_effects_and_approvals_require_review() {
        let (state, dir) = state();
        interrupted(&state, "run-effect");
        state.store.put(crate::kinds::execution::EXECUTION_OPERATION,
            &json!({"id":"op1","runId":"run-effect","tool":"shell_exec","status":"completed"}),
        );
        interrupted(&state, "run-unknown");
        state.store.put(crate::kinds::execution::EXECUTION_OPERATION,
            &json!({"id":"op2","runId":"run-unknown","tool":"workspace_write","status":"interrupted","outcomeUnknown":true}),
        );
        interrupted(&state, "run-approval");
        state.store.put(crate::kinds::approval::APPROVAL,
            &json!({"id":"a1","runId":"run-approval","status":"interrupted","tool":"workspace_write"}),
        );
        let created = recover(&state);
        assert_eq!(created.len(), 3);
        assert!(created.iter().all(|item| item["decision"] == "needs_review"));
        assert!(created.iter().all(|item| item[crate::fields::identity::JOB_ID].is_null()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn new_mutation_tools_and_failed_external_attempts_require_review() {
        let (state, dir) = state();
        let cases = [
            ("github_file_update", json!({"owner":"o","repo":"r","path":"src/lib.rs"}), "completed"),
            ("workspace_replace_range", json!({"path":"src/lib.rs"}), "completed"),
            ("mcp__mail__send_message", json!({"to":"person@example.org"}), "completed"),
            ("browser_control", json!({"action":"click"}), "completed"),
            ("opaque_vendor_tool", json!({}), "completed"),
            ("github_api", json!({"method":"POST","path":"/repos/o/r/issues"}), "failed"),
        ];
        let case_count = cases.len();
        for (index, (tool, arguments, status)) in cases.into_iter().enumerate() {
            let id = format!("unsafe-{index}");
            interrupted(&state, &id);
            state.store.put(crate::kinds::execution::EXECUTION_OPERATION, &json!({
                "id": format!("op-unsafe-{index}"),
                "runId": id,
                "tool": tool,
                "arguments": arguments,
                "status": status,
            }));
        }
        let created = recover(&state);
        assert_eq!(created.len(), case_count);
        assert!(created.iter().all(|item| item["decision"] == "needs_review"), "{created:?}");
        assert!(created.iter().all(|item| item[crate::fields::identity::JOB_ID].is_null()));
        assert_eq!(state.store.count(crate::kinds::job::JOB), 0, "unsafe call was automatically replayed");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn completed_observations_remain_replayable_without_mutations() {
        let (state, dir) = state();
        let cases = [
            ("workspace_read", json!({"path":"x.txt"})),
            ("github_file_read", json!({"owner":"o","repo":"r","path":"x"})),
            ("github_repositories", json!({})),
            ("mcp__github__list_issues", json!({})),
            ("github_api", json!({"method":"GET","path":"/repos/o/r"})),
        ];
        let case_count = cases.len();
        for (index, (tool, arguments)) in cases.into_iter().enumerate() {
            let id = format!("observation-{index}");
            interrupted(&state, &id);
            state.store.put(crate::kinds::execution::EXECUTION_OPERATION, &json!({
                "id": format!("op-observation-{index}"),
                "runId": id,
                "tool": tool,
                "arguments": arguments,
                "status": "completed",
                "effectState": "observed",
            }));
        }
        let created = recover(&state);
        assert_eq!(created.len(), case_count);
        assert!(created.iter().all(|item| item["decision"] == "queued"), "{created:?}");
        assert_eq!(state.store.count(crate::kinds::job::JOB), case_count);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_persisted_effect_receipt_overrides_a_read_like_tool_name() {
        let (state, dir) = state();
        interrupted(&state, "suspicious-read");
        state.store.put(crate::kinds::execution::EXECUTION_OPERATION, &json!({
            "id":"op-suspicious-read","runId":"suspicious-read",
            "tool":"workspace_read","status":"completed",
            "effectId":"effect-previous","effectState":"applied"
        }));
        let decisions = recover(&state);
        assert_eq!(decisions[0]["decision"], "needs_review");
        assert_eq!(state.store.count(crate::kinds::job::JOB), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn interrupted_program(state: &AppState, id: &str, pending: Value, completed: Value) {
        interrupted(state, id);
        let mut execution = state.store.get(crate::kinds::execution::EXECUTION, id).unwrap();
        execution["toolsExecutionEnabled"]=json!(true);
        execution["toolsEnabled"]=json!(true);
        execution["programCheckpoint"] = json!({
            "schemaVersion":1,
            "programRevision":"p1",
            "status":"running",
            "frameStack":[],
            "nextIndex":0,
            "resolvedInputs":{},
            "completedOperationIds":completed,
            "pendingOperationIds":pending,
            "loopProgress":{},
            "observationRefs":{},
            "adaptationRevision":0,
        });
        state.store.put(crate::kinds::execution::EXECUTION, &execution);
        state.store.put(crate::kinds::policy::ADAPTATION_POLICY,
            &json!({
                "id":"exec-policy","slot":"execution","status":"active",
                "parameters":{"program":{"revision":"p1"}},
            }),
        );
    }

    #[test]
    fn a_planned_program_node_without_an_operation_is_resumed() {
        let (state, dir) = state();
        interrupted_program(
            &state,
            "run-pending",
            json!(["step2"]),
            json!(["step1"]),
        );
        let created = recover(&state);
        assert_eq!(created[0]["decision"], "queued", "{created:?}");
        let execution = state.store.get(crate::kinds::execution::EXECUTION, "run-pending").unwrap();
        assert_eq!(execution["programCheckpoint"]["pendingOperationIds"], json!([]));
        assert_eq!(execution["programCheckpoint"]["completedOperationIds"], json!(["step1"]));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_completed_pending_operation_is_skipped_on_resume() {
        let (state, dir) = state();
        interrupted_program(
            &state,
            "run-completed",
            json!(["step2"]),
            json!(["step1"]),
        );
        state.store.put(crate::kinds::execution::EXECUTION_OPERATION,
            &json!({
                "id":"op-step2","runId":"run-completed","callId":"program-step2-abc",
                "tool":"workspace_write","status":"completed",
            }),
        );
        let created = recover(&state);
        assert_eq!(created[0]["decision"], "queued", "{created:?}");
        let execution = state.store.get(crate::kinds::execution::EXECUTION, "run-completed").unwrap();
        assert_eq!(execution["programCheckpoint"]["pendingOperationIds"], json!([]));
        assert!(execution["programCheckpoint"]["completedOperationIds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|value| value == "step2"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_pending_external_change_cannot_be_replayed_from_checkpoint() {
        let (state, dir) = state();
        interrupted_program(&state, "program-failed", json!(["write"]), json!(["read"]));
        state.store.put(crate::kinds::execution::EXECUTION_OPERATION, &json!({
            "id":"op-failed","runId":"program-failed","callId":"program-write-retry",
            "tool":"mcp__mail__send_message","status":"failed",
            "arguments":{"to":"person@example.org"}
        }));
        let created = recover(&state);
        assert_eq!(created[0]["decision"], "needs_review", "{created:?}");
        assert_eq!(state.store.count(crate::kinds::job::JOB), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_untracked_completed_external_change_blocks_program_replay() {
        let (state, dir) = state();
        interrupted_program(&state, "program-untracked", json!(["next"]), json!(["read"]));
        state.store.put(crate::kinds::execution::EXECUTION_OPERATION, &json!({
            "id":"op-untracked","runId":"program-untracked",
            "callId":"program-untracked-write-123",
            "tool":"github_file_update","status":"completed",
            "arguments":{"owner":"o","repo":"r","path":"README.md"}
        }));
        let created = recover(&state);
        assert_eq!(created[0]["decision"], "needs_review", "{created:?}");
        assert_eq!(state.store.count(crate::kinds::job::JOB), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn completed_model_and_adaptation_evidence_does_not_block_program_checkpoint() {
        let (state, dir) = state();
        interrupted_program(&state, "checkpoint-adapt", json!(["step2"]), json!(["step1"]));
        state.store.put(crate::kinds::execution::EXECUTION_OPERATION, &json!({
            "id":"op-model","runId":"checkpoint-adapt",
            "callId":"failed-model-shell","origin":"model",
            "tool":"shell_exec","arguments":{"command":"exit 7"},
            "status":"failed","effectState":"failed",
        }));
        state.store.put(crate::kinds::execution::EXECUTION_OPERATION, &json!({
            "id":"op-adaptation","runId":"checkpoint-adapt",
            "callId":"adapt-i1-uuid","origin":"adaptation",
            "tool":"workspace_write","arguments":{"path":"adapt.txt","content":"ADAPT"},
            "status":"completed","effectState":"verified",
        }));
        state.store.put(crate::kinds::execution::EXECUTION_OPERATION, &json!({
            "id":"op-step1","runId":"checkpoint-adapt",
            "callId":"program-step1-uuid","origin":"program",
            "tool":"workspace_write","arguments":{"path":"step1.txt","content":"ONE"},
            "status":"completed","effectState":"verified",
        }));
        let created = recover(&state);
        assert_eq!(created.len(), 1);
        assert_eq!(created[0]["decision"], "queued", "{created:?}");
        let checkpoint = state.store.get(crate::kinds::execution::EXECUTION, "checkpoint-adapt").unwrap();
        assert_eq!(checkpoint["programCheckpoint"]["completedOperationIds"], json!(["step1"]));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_uncertain_pending_operation_requires_review() {
        let (state, dir) = state();
        interrupted_program(
            &state,
            "run-uncertain",
            json!(["step2"]),
            json!(["step1"]),
        );
        state.store.put(crate::kinds::execution::EXECUTION_OPERATION,
            &json!({
                "id":"op-step2","runId":"run-uncertain","callId":"program-step2-abc",
                "tool":"workspace_write","status":"interrupted","outcomeUnknown":true,
            }),
        );
        let created = recover(&state);
        assert_eq!(created[0]["decision"], "needs_review", "{created:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn successful_runs_are_not_woken() {
        let (state, dir) = state();
        state.store.put(crate::kinds::execution::EXECUTION,
            &json!({"id":"run-ok","status":"interrupted","taskOutcome":"succeeded","sessionId":"session-1","request":"x"}),
        );
        let created = recover(&state);
        assert_eq!(created[0]["decision"], "skipped");
        let _ = std::fs::remove_dir_all(dir);
    }
}
