//! Durable, operation-bound tool approval lifecycle.
//!
//! An approval is a persisted record first and an in-memory waiter second. The
//! record carries the execution/operation that asked for it plus a digest of
//! the exact tool arguments, so a decision can be audited and an approval that
//! outlived its process can be reused exactly once instead of silently dying
//! with the in-memory waiter.
use crate::state::AppState;
use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::{mpsc::UnboundedSender, oneshot};

fn approval_timeout() -> Duration {
    Duration::from_secs(
        std::env::var("DOMINION_APPROVAL_TIMEOUT_SECS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(60)
            .max(5),
    )
}

#[path = "approval_admission.rs"]
mod admission;
#[path = "approval_lineage.rs"]
mod lineage;
#[cfg(test)]
#[path = "approval_tests.rs"]
mod tests;

pub(super) use admission::{admission_commit, admission_finish, args_digest, claim_due_probes};
use lineage::{consume_decision, reusable_decision, ApprovalLineage};

pub(super) fn close_pending_approvals(state: &AppState, session_id: &str) {
    let pending = match state.store.pending_approvals() {
        Ok(rows) => rows,
        Err(error) => {
            state.store.audit("approval.close_read_failed", json!({
                "sessionId":session_id, "error":error,
            }));
            return;
        }
    };
    for record in pending {
        if record[crate::fields::identity::SESSION_ID].as_str() != Some(session_id) || record["status"] != "pending" {
            continue;
        }
        let Some(id) = record["id"].as_str() else {
            continue;
        };
        state.approvals.lock().unwrap().remove(id);
        if let Some(saved) = state.store.patch_if(crate::kinds::approval::APPROVAL,
            id,
            "status",
            &json!("pending"),
            &json!({
                "status": "cancelled",
                "decision": "deny",
                "resolvedAt": chrono::Utc::now().to_rfc3339(),
            }),
        ) {
            state.bus.approval(&saved);
        }
    }
}

/// Expire orphaned approval records after the same 120-second window as the
/// live waiter. This runs on startup and periodically; compare-and-swap keeps
/// a concurrent owner decision from being overwritten.
pub(super) fn expire_stale_approvals(state: &AppState) -> usize {
    let now = chrono::Utc::now();
    let mut expired = 0;
    let pending = match state.store.pending_approvals() {
        Ok(records) => records,
        Err(error) => {
            state.store.audit("approval.expiry_read_failed", json!({"error":error}));
            return 0;
        }
    };
    for record in pending {
        let stale = match record["requestedAt"].as_str()
            .and_then(|raw| chrono::DateTime::parse_from_rfc3339(raw).ok())
        {
            Some(at) => (now - at.with_timezone(&chrono::Utc))
                .to_std()
                .is_ok_and(|elapsed| elapsed >= approval_timeout()),
            // Legacy records without a timestamp cannot retain an orphaned
            // pending request when its original execution no longer runs.
            None => record[crate::fields::identity::RUN_ID].as_str().is_none_or(|run_id| {
                state.store.get(crate::kinds::execution::EXECUTION, run_id)
                    .is_none_or(|execution| execution["status"] != "running")
            }),
        };
        if !stale {
            continue;
        }
        let Some(id) = record["id"].as_str() else { continue };
        if let Some(saved) = state.store.patch_if(crate::kinds::approval::APPROVAL, id, "status", &json!("pending"), &json!({
                "status":"expired",
                "decision":"deny",
                "resolvedAt":now.to_rfc3339(),
                "reason":"approval timeout",
            }),
        ) {
            state.approvals.lock().unwrap().remove(id);
            state.bus.approval(&saved);
            state.store.audit("approval.expired", json!({"approvalId":id,"runId":record[crate::fields::identity::RUN_ID]}));
            expired += 1;
        }
    }
    expired
}

/// Best-effort snapshot before a full-autonomy destructive action:
/// copy any existing file named by the tool args (path field or shell
/// command tokens) into data/backups/autonomy/. Returns saved paths.
fn backup_before_destructive(state: &AppState, args: &Value) -> Vec<String> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Some(path) = args["path"].as_str() {
        candidates.push(state.config.workspace.join(path));
        candidates.push(std::path::PathBuf::from(path));
    }
    if let Some(command) = args["command"].as_str() {
        for token in command.split_whitespace() {
            let token = token.trim_matches(|c| c == '"' || c == '\'' || c == ';');
            if token.starts_with('-') || token.len() < 2 { continue; }
            candidates.push(state.config.workspace.join(token));
            candidates.push(std::path::PathBuf::from(token));
        }
    }
    let dir = state.config.data_dir.join("backups").join("autonomy");
    let mut saved = Vec::new();
    for candidate in candidates {
        if saved.len() >= 16 { break; }
        let Ok(meta) = std::fs::metadata(&candidate) else { continue };
        if !meta.is_file() || meta.len() > 64 * 1024 * 1024 { continue; }
        if std::fs::create_dir_all(&dir).is_err() { break; }
        let name = candidate.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
        let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%3f");
        let dest = dir.join(format!("{stamp}-{name}"));
        if std::fs::copy(&candidate, &dest).is_ok() {
            saved.push(dest.to_string_lossy().into_owned());
        }
    }
    saved
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) async fn request_approval(
    state: &AppState,
    tx: &UnboundedSender<Value>,
    session_id: &str,
    tool: &str,
    args: &Value,
    execution_id: &str,
    operation_id: &str,
    procedure_node: Option<&str>,
) -> bool {
    request_approval_directed(state, tx, session_id, tool, args,
        execution_id, operation_id, procedure_node, false).await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn request_approval_directed(
    state: &AppState,
    tx: &UnboundedSender<Value>,
    session_id: &str,
    tool: &str,
    args: &Value,
    execution_id: &str,
    operation_id: &str,
    procedure_node: Option<&str>,
    owner_directed: bool,
) -> bool {
    let policy = state
        .store
        .get(crate::kinds::policy::POLICY, "default")
        .unwrap_or_else(|| json!({}));
    let session = state
        .store
        .get(crate::kinds::session::SESSION, session_id)
        .unwrap_or_else(|| json!({}));
    // One verdict from the single decision point (engine::permission):
    // sensitive-path denial, quiet stop, budget, mode+rules, hooks.
    use crate::engine::permission::{decide, Context, RiskClass, Verdict};
    let mut context = Context::from_records(&policy, &session);
    context.owner_directed = owner_directed;
    context.now_unix = chrono::Utc::now().timestamp();
    // Skill permissions are a ceiling on the stage grant (§2.9): every
    // visible declared skill narrows network/shell/filesystem and its
    // forbidden tools leave the grant before the verdict.
    if let Some(grant) = context.stage.as_mut() {
        let agent_id = session[crate::fields::identity::AGENT_ID].as_str();
        for skill in crate::engine::extensions::knowledge::visible_skills(
            state, session_id, agent_id,
        ) {
            grant.intersect_skill_ceiling(&skill["manifest"]);
        }
    }
    context.workspace = Some(state.config.workspace.clone());
    if context.token_budget > 0 {
        context.spent_tokens =
            state.store.session_usage(session_id)["totalTokens"].as_u64().unwrap_or(0);
    }
    if tool.starts_with("mcp__") {
        context.mcp_requires_approval =
            Some(crate::engine::extensions::tools::mcp_requires_approval(state, tool));
    }
    // Session-cumulative payload inspection (blueprint §2.3 rounds
    // 10/11): known-secret fingerprint coverage across requests. Runs
    // before the verdict so a split exfiltration is denied in every
    // mode, like the single-request payload denial inside decide().
    // Coverage is persisted after each egress inspection (intervals
    // only, never payload bytes).
    if crate::engine::payload::egress_tool(tool) {
        use dominion_foundation::payload_session::Verdict as PayloadVerdict;
        let destination = ["url", "endpoint", "host", "destination", "target"]
            .iter()
            .find_map(|key| args.get(key).and_then(Value::as_str))
            .unwrap_or(tool)
            .to_string();
        let verdict = {
            let mut guard = state.payload_guard.lock().unwrap();
            guard.inspect(session_id, &destination, &args.to_string())
        };
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        if let Ok(guard) = state.payload_guard.lock() {
            let _ = state.coverage_store.append_snapshot(&guard, now_secs);
        }
        match verdict {
            PayloadVerdict::Block { .. } | PayloadVerdict::BlockOversize { .. } => {
                state.store.audit("approval.denied_by_policy", json!({
                    "sessionId": session_id, "tool": tool,
                    "reason": "payload_cumulative_secret",
                    "payloadSha256": crate::engine::payload::payload_sha256(args),
                }));
                let _ = tx.send(json!({"type":"approval","id":Value::Null,"tool":tool,
                    "error":"보내려는 내용에 등록된 비밀의 일부가 누적되어 전송을 차단했습니다."}));
                return false;
            }
            PayloadVerdict::Warn { coverage_pct, .. } => {
                state.store.audit("payload.cumulative_warn", json!({
                    "sessionId": session_id, "tool": tool,
                    "coveragePct": coverage_pct,
                    "registeredSecrets": state.secret_registry.lock()
                        .map(|registry| registry.active_count()).unwrap_or(0),
                }));
            }
            PayloadVerdict::Allow => {}
        }
    }
    let outcome = decide(tool, args, &context);
    match outcome.verdict {
        Verdict::Allow => {
            // Admission consumes one operation from the stage cap
            // (round 12: TTL alone does not bound a fast caller).
            if context.stage.is_some() && tool != crate::engine::capability::SEARCH {
                if let Some(mut session) =
                    state.store.get(crate::kinds::session::SESSION, session_id)
                {
                    let used = session["stageOperationsUsed"].as_u64().unwrap_or(0) + 1;
                    session["stageOperationsUsed"] = json!(used);
                    state.store.put(crate::kinds::session::SESSION, &session);
                }
            }
            // Full autonomy: destructive/external/payment work runs without
            // waking the owner. Back up first, leave a report in the audit
            // log the owner reads later, and keep going.
            if outcome.report_after {
                let backups = backup_before_destructive(state, args);
                state.store.audit("autonomy.full_auto_action", json!({
                    "sessionId": session_id, "tool": tool,
                    "payment": outcome.risk == RiskClass::Payment, "backups": backups,
                    "payloadSha256": outcome.payload_sha256,
                }));
            }
            return true;
        }
        Verdict::Deny => {
            state.store.audit("approval.denied_by_policy", json!({
                "sessionId": session_id, "tool": tool, "reason": outcome.reason,
                "payloadSha256": outcome.payload_sha256,
            }));
            let error = if outcome.reason.starts_with("stage_") {
                "이 단계에 허용된 도구 범위를 벗어나 실행을 차단했습니다. 새 단계 권한이 필요합니다."
            } else { match outcome.reason {
                "sensitive_path" => "자격증명 파일은 에이전트가 읽거나 쓸 수 없습니다.",
                "payload_secret" => "보내려는 내용에 비밀 키로 보이는 값이 있어 전송을 차단했습니다.",
                "token_budget" => "토큰 예산을 초과해 도구 실행을 차단했습니다.",
                "stopped" => "실행이 중단된 상태라 도구 실행을 차단했습니다. 설정에서 해제하세요.",
                _ => "권한 정책이 이 도구 실행을 차단했습니다.",
            } };
            let _ = tx.send(json!({"type":"approval","id":Value::Null,"tool":tool,
                "error":error}));
            return false;
        }
        Verdict::Ask => {}
    }

    // Classifier escalation (blueprint §2.3): the dedicated small head
    // (rules + logistic layer, always on, local) fused with the optional
    // lightweight-model adapter may escalate Ask -> Deny on a stacked
    // destructive/external/irreversible signal. It can never allow, and
    // below the deny zone the human approval path is untouched. A
    // configured-but-silent model is fail-closed. The classifier is not
    // a security boundary: deterministic decide() above already ran and
    // no score loosens it.
    {
        let risk = match outcome.risk {
            RiskClass::Routine => "routine",
            RiskClass::Sensitive => "sensitive",
            RiskClass::Payment => "payment",
        };
        let head_input =
            crate::engine::classifier_head::extract(tool, args, outcome.risk);
        let config = crate::engine::classifier_model::ClassifierConfig::from_env();
        let model_signal = match &config {
            Some(config) => {
                crate::engine::classifier_model::fetch_signal(
                    config,
                    tool,
                    risk,
                    head_input.fingerprint,
                )
                .await
            }
            None => None,
        };
        let assessment = crate::engine::classifier_head::fuse(
            &head_input,
            config.is_some(),
            model_signal,
            &crate::engine::classifier_head::default_policy(),
        );
        if assessment.escalates_to_deny() {
            state.store.audit("approval.denied_by_classifier", json!({
                "sessionId": session_id, "tool": tool, "risk": risk,
                "source": assessment.source,
                "mode": assessment.mode_label(),
                "rawScore": assessment.decision.raw_score,
                "features": assessment.features,
            }));
            let _ = tx.send(json!({"type":"approval","id":Value::Null,"tool":tool,
                "error": dominion_foundation::classifier::denial_message()}));
            return false;
        }
    }

    let digest = args_digest(tool, args);
    let execution = state.store.get(crate::kinds::execution::EXECUTION, execution_id).unwrap_or(Value::Null);
    let task_id = execution["taskId"].as_str().unwrap_or("").to_string();
    let task_revision = execution["taskRevision"].as_str().unwrap_or("").to_string();
    let operation_key = match procedure_node {
        Some(node) if !node.is_empty() => format!("procedure:{node}"),
        _ => format!("tool:{digest}"),
    };
    let lineage = ApprovalLineage {
        session_id,
        task_id: &task_id,
        task_revision: &task_revision,
        operation_key: &operation_key,
        tool,
        args_digest: &digest,
    };
    let existing = match state.store.reusable_approvals_for_lineage(
        session_id, &task_id, &task_revision, &operation_key, tool, &digest,
    ) {
        Ok(rows) => rows,
        Err(error) => {
            state.store.audit("approval.resume_lookup_failed", json!({
                "executionId":execution_id,"error":error,
            }));
            return false;
        }
    };
    let executions = existing.iter().filter_map(|candidate| {
        candidate[crate::fields::identity::RUN_ID].as_str()
            .and_then(|run_id| state.store.get(crate::kinds::execution::EXECUTION,run_id))
    }).collect::<Vec<_>>();
    if let Some(decision) = reusable_decision(
        &existing, &executions, &lineage, chrono::Utc::now(),
    ) {
        if let Some(id) = decision["id"].as_str() {
            if consume_decision(state, id, execution_id, operation_id) {
                let _ = tx.send(json!({
                    "type": "approval_resumed",
                    "id": id,
                    "tool": tool,
                    "decision": "allow",
                    "taskId": task_id,
                }));
                return true;
            }
        }
    }

    let id = uuid::Uuid::new_v4().to_string();
    let (sender, receiver) = oneshot::channel();
    let record = state.store.put(crate::kinds::approval::APPROVAL,
        &json!({
            "id": id,
            "sessionId": session_id,
            "runId": execution_id,
            "operationId": operation_id,
            "operationKey": operation_key,
            "taskId": task_id,
            "taskRevision": task_revision,
            "tool": tool,
            "args": args,
            "argsDigest": digest,
            // Effect card: no bare yes/no approvals leave the backend.
            "card": crate::engine::permission::approval_card(tool, args),
            "status": "pending",
            "requestedAt": chrono::Utc::now().to_rfc3339(),
        }),
    );
    // Fail closed: if the durable record cannot be written, the owner could
    // never see or resolve the request, so the tool must not run.
    let Some(record) = record else {
        let _ = tx.send(json!({
            "type": "approval",
            "id": Value::Null,
            "tool": tool,
            "args": args,
            "error": "승인 요청을 저장할 수 없어 도구 실행을 거부했습니다.",
        }));
        return false;
    };

    state.approvals.lock().unwrap().insert(id.clone(), sender);
    state.bus.approval(&record);
    let _ = tx.send(json!({
        "type": "approval",
        "id": id,
        "tool": tool,
        "args": args,
        "operationId": operation_id,
    }));

    // Remote approval wait. An interactive turn gets the short default, but a
    // delegated session may hold the request open far longer — the owner is
    // away from the desk and resolves it from their phone (2FA, payment,
    // destructive-action confirmation). Clamped so a typo cannot pin a turn
    // open forever.
    let wait = session["approvalWaitSeconds"]
        .as_u64()
        .map(|seconds| Duration::from_secs(seconds.clamp(60, 3600)))
        .unwrap_or_else(approval_timeout);
    let outcome = tokio::time::timeout(wait, receiver).await;
    state.approvals.lock().unwrap().remove(&id);

    let (allowed, status) = match outcome {
        Ok(Ok(true)) => (true, "approved"),
        Ok(Ok(false)) => (false, "denied"),
        Ok(Err(_)) => (false, "cancelled"),
        Err(_) => (false, "expired"),
    };
    let resolved = state.store.patch_if(crate::kinds::approval::APPROVAL,
        &id,
        "status",
        &json!("pending"),
        &json!({
            "status": status,
            "decision": if allowed { "allow" } else { "deny" },
            "resolvedAt": chrono::Utc::now().to_rfc3339(),
        }),
    );
    if let Some(saved) = resolved {
        state.bus.approval(&saved);
    }
    allowed
}

/// The decision core, shared by the HTTP API and the owner relay. Persists the
/// decision with compare-and-swap, wakes the live waiter when one exists, and
/// publishes the committed outcome. Returns `(record, delivered)` where
/// `delivered` says whether a live waiter actually received the decision.
/// Error codes: `bad_request`, `not_found`, `conflict`, `already_resolved`.
pub(crate) fn resolve(
    state: &AppState,
    id: &str,
    allow: bool
) -> Result<(Value, bool), (&'static str, String)> {
    if id.is_empty() {
        return Err(("bad_request", "승인 id 가 필요합니다.".into()));
    }
    let Some(record) = state.store.get(crate::kinds::approval::APPROVAL, id) else {
        return Err(("not_found", "승인 요청을 찾을 수 없습니다.".into()));
    };
    let current_status = record["status"].as_str().unwrap_or("");
    if !matches!(current_status, "pending" | "interrupted") {
        return Err(("already_resolved", "이미 처리된 승인입니다.".into()));
    }
    // The live waiter may already be gone (engine restart or timeout). The
    // decision is still stored, so a matching retry can consume it once.
    let has_waiter = state.approvals.lock().unwrap().contains_key(id);
    let decided_at = chrono::Utc::now().to_rfc3339();
    let Some(saved) = state.store.patch_if(crate::kinds::approval::APPROVAL,
        id,
        "status",
        &json!(current_status),
        &json!({
            "status": if allow { "approved" } else { "denied" },
            "decision": if allow { "allow" } else { "deny" },
            "decidedAt": decided_at,
            "orphaned": !has_waiter,
        }),
    ) else {
        return Err(("conflict", "다른 요청이 먼저 이 승인을 처리했습니다.".into()));
    };
    let delivered = state.approvals.lock().unwrap().remove(id)
        .is_some_and(|sender| sender.send(allow).is_ok());
    // A waiter may disappear after we observed it but before it received the
    // decision. Only update orphaned=true for such a failed delivery; the
    // journal must publish the actual persisted outcome, not a stale estimate.
    let committed = if has_waiter && !delivered {
        state.store.patch_if(crate::kinds::approval::APPROVAL,
            id,
            "status",
            &json!(if allow { "approved" } else { "denied" }),
            &json!({"orphaned": true}),
        ).unwrap_or(saved)
    } else {
        saved
    };
    state.bus.approval(&committed);
    Ok((committed, delivered))
}
