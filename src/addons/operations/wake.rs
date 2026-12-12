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
fn resumable_program(state: &AppState, execution: &Value) -> Option<Value> {
    let checkpoint = &execution["programCheckpoint"];
    if checkpoint.is_null()
        || !matches!(checkpoint["status"].as_str(), Some("running" | "paused"))
    {
        return None;
    }
    // `pendingOperationIds` also contains nodes that were planned but never
    // started. A pending node is safe to resume when it has no operation
    // record. A completed operation is recorded as completed instead of being
    // replayed. A running, interrupted or unknown operation requires review.
    let execution_id = execution["id"].as_str().unwrap_or("");
    // A database read failure is not evidence that no operation ran; keep the
    // conservative needs_review path in that case.
    let Ok(operations) = state.store.execution_operations(execution_id) else {
        return None;
    };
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
            if !completed.iter().any(|value| value.as_str() == Some(node_id)) {
                completed.push(node);
            }
        }
    }
    // Only program-origin calls can be replayed by restoring this program
    // cursor. Model and adaptation operations already have durable evidence,
    // but are outside this interpreter and must not block its independent
    // checkpoint (nor be dispatched again by the program).
    // An untracked or failed program mutation, however, requires review.
    for operation in &operations {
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
    let active = state.store.all(crate::kinds::policy::ADAPTATION_POLICY).iter().any(|policy| {
        policy["slot"].as_str() == Some("execution")
            && policy["status"].as_str() == Some("active")
            && policy["parameters"]["program"]["revision"].as_str() == Some(revision)
    }) || execution["revisedProgram"]["revision"].as_str() == Some(revision);
    active.then_some(checkpoint)
}

/// Creates one durable wake decision per interrupted execution. Returns the
/// decisions created by this call.
pub fn recover(state: &AppState) -> Vec<Value> {
    let operations = state.store.all(crate::kinds::execution::EXECUTION_OPERATION);
    let approvals = state.store.all(crate::kinds::approval::APPROVAL);
    let mut created = Vec::new();
    for execution in state.store.all(crate::kinds::execution::EXECUTION) {
        if execution["status"].as_str() != Some("interrupted") {
            continue;
        }
        let Some(execution_id) = execution["id"].as_str() else {
            continue;
        };
        let wake_id = format!("wake:{execution_id}");
        if state.store.get(crate::kinds::task::RUN_WAKE, &wake_id).is_some() {
            continue;
        }
        let run_operations = operations
            .iter()
            .filter(|operation| operation[crate::fields::identity::RUN_ID].as_str() == Some(execution_id))
            .cloned()
            .collect::<Vec<_>>();
        let pending_approval = approvals.iter().any(|approval| {
            approval[crate::fields::identity::RUN_ID].as_str() == Some(execution_id)
                && matches!(approval["status"].as_str(), Some("pending" | "interrupted"))
        });
        let unknown = run_operations.iter().any(|operation| {
            operation["outcomeUnknown"] == true
                || matches!(operation["status"].as_str(), Some("interrupted" | "running"))
        });
        let request = execution["request"].as_str().unwrap_or("");
        let session_id = execution[crate::fields::identity::SESSION_ID].as_str().unwrap_or("");
        let task_outcome = execution["taskOutcome"].as_str().unwrap_or("");
        // If the process died after creating the execution but before the
        // owner message was persisted, the execution still carries the exact
        // request. Recover that message once instead of refusing to resume.
        let has_owner_message = state.store.messages(session_id).iter().any(|message| {
            message["role"].as_str() == Some("user")
                && (message["content"].as_str() == Some(request)
                    || message["metadata"][crate::fields::identity::EXECUTION_ID].as_str() == Some(execution_id))
        });
        if !request.trim().is_empty()
            && state.store.get(crate::kinds::session::SESSION, session_id).is_some()
            && !has_owner_message
        {
            let saved = state.store.write_message(&json!({
                "session_id": session_id,
                "role": "user",
                "content": request,
                "agent_id": execution[crate::fields::identity::AGENT_ID],
                "metadata": {
                    "authorKind": "owner",
                    "recovered": true,
                    "executionId": execution_id,
                },
            }));
            if saved.is_some() {
                state.store.audit(
                    "wake.owner_message_recovered",
                    json!({"executionId": execution_id}),
                );
            }
        }
        let (decision, reason, job_id) = if task_outcome == "succeeded" {
            ("skipped", "이미 성공한 실행입니다.", Value::Null)
        } else if unknown {
            ("needs_review", "중단된 도구의 외부 결과를 확인해야 합니다.", Value::Null)
        } else if pending_approval {
            ("needs_review", "해결되지 않은 승인 요청이 있습니다.", Value::Null)
        } else if let Some(checkpoint) = resumable_program(state, &execution) {
            if let Some(mut old) = state.store.get(crate::kinds::execution::EXECUTION, execution_id) {
                // Persist the reconciled pending/completed sets before the
                // resume job reads them.
                old["programCheckpoint"] = checkpoint;
                old["programResumeApproved"] = json!(true);
                state.store.put(crate::kinds::execution::EXECUTION, &old);
            }
            let input = json!({
                "prompt": request,
                "sessionId": session_id,
                "agentId": execution[crate::fields::identity::AGENT_ID],
                "providerId": execution[crate::fields::identity::PROVIDER_ID],
                "model": execution["model"],
                "taskId": execution["taskId"],
                "taskRevision": execution["taskRevision"],
                "toolsEnabled": true,
                "toolsExecutionEnabled": true,
                "resumedExecutionId": execution_id,
            });
            match crate::engine::jobs::enqueue(state, "resume", input) {
                Some(job) => (
                    "queued",
                    "durable program checkpoint를 이어서 재개합니다.",
                    job["id"].clone(),
                ),
                None => ("needs_review", "재개 작업을 만들 수 없습니다.", Value::Null),
            }
        } else if has_side_effect(&run_operations) {
            (
                "needs_review",
                "외부 변경 호출의 실제 결과를 확인해야 하므로 자동 재실행하지 않습니다.",
                Value::Null,
            )
        } else if request.trim().is_empty() || session_id.is_empty() {
            ("needs_review", "원래 요청 또는 세션을 복구할 수 없습니다.", Value::Null)
        } else if state.store.get(crate::kinds::session::SESSION, session_id).is_none() {
            ("needs_review", "원래 세션을 찾을 수 없습니다.", Value::Null)
        } else if !state
            .store
            .messages(session_id)
            .iter()
            .any(|message| message["role"].as_str() == Some("user"))
        {
            // A crash before the owner message was persisted cannot be replayed
            // without inventing a prompt.
            ("needs_review", "원래 사용자 메시지가 저장되지 않았습니다.", Value::Null)
        } else {
            let input = json!({
                "prompt": request,
                "sessionId": session_id,
                "agentId": execution[crate::fields::identity::AGENT_ID],
                "providerId": execution[crate::fields::identity::PROVIDER_ID],
                "model": execution["model"],
                "taskId": execution["taskId"],
                "taskRevision": execution["taskRevision"],
                "toolsEnabled": true,
                "toolsExecutionEnabled": true,
                "resumedExecutionId": execution_id,
            });
            match crate::engine::jobs::enqueue(state, "resume", input) {
                Some(job) => (
                    "queued",
                    "부작용 없는 중단 실행을 자동 재개합니다.",
                    job["id"].clone(),
                ),
                None => ("needs_review", "재개 작업을 만들 수 없습니다.", Value::Null),
            }
        };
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
        if let Some(saved) = state.store.put(crate::kinds::task::RUN_WAKE, &decision) {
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
