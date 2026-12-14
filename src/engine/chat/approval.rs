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
/// How long an orphaned approval may be reused after its engine process died.
const REUSE_WINDOW_SECS: i64 = 600;

/// Canonical JSON so the same arguments always produce the same digest.
fn canonical_json(value: &Value) -> String {
    fn write(value: &Value, out: &mut String) {
        match value {
            Value::Object(map) => {
                out.push('{');
                let mut keys = map.keys().collect::<Vec<_>>();
                keys.sort();
                for (index, key) in keys.into_iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    out.push_str(&serde_json::to_string(key).unwrap_or_default());
                    out.push(':');
                    write(&map[key], out);
                }
                out.push('}');
            }
            Value::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    write(item, out);
                }
                out.push(']');
            }
            other => out.push_str(&serde_json::to_string(other).unwrap_or_default()),
        }
    }
    let mut out = String::new();
    write(value, &mut out);
    out
}

pub(super) fn args_digest(tool: &str, args: &Value) -> String {
    crate::engine::memory::stable_id(&[tool, &canonical_json(args)])
}

/// Durable lineage that makes an orphaned approval resumable. A retry may only
/// consume the decision when it is provably the same Task revision and the same
/// logical operation from the run that died. Same session/tool/args is not
/// enough: another task in the same session could intentionally repeat them.
pub(super) struct ApprovalLineage<'a> {
    pub session_id: &'a str,
    pub task_id: &'a str,
    pub task_revision: &'a str,
    pub operation_key: &'a str,
    pub tool: &'a str,
    pub args_digest: &'a str,
}

/// Finds an approved decision that lost its live waiter (engine restart) and
/// was never consumed. Denials are deliberately not reused: a retry must ask
/// the owner again rather than inherit a stale "no".
pub(super) fn reusable_decision<'a>(
    approvals: &'a [Value],
    executions: &[Value],
    lineage: &ApprovalLineage<'_>,
    now: chrono::DateTime<chrono::Utc>,
) -> Option<&'a Value> {
    if lineage.task_id.is_empty()
        || lineage.task_revision.is_empty()
        || lineage.operation_key.is_empty()
    {
        return None;
    }
    approvals.iter().find(|record| {
        let original_run = record[crate::fields::identity::RUN_ID].as_str().unwrap_or("");
        let original_is_dead = executions.iter().any(|execution| {
            execution["id"].as_str() == Some(original_run)
                && execution["taskId"].as_str() == Some(lineage.task_id)
                && execution["status"].as_str() == Some("interrupted")
        });
        record[crate::fields::identity::SESSION_ID].as_str() == Some(lineage.session_id)
            && record["taskId"].as_str() == Some(lineage.task_id)
            && record["taskRevision"].as_str() == Some(lineage.task_revision)
            && record["operationKey"].as_str() == Some(lineage.operation_key)
            && record["tool"].as_str() == Some(lineage.tool)
            && record["argsDigest"].as_str() == Some(lineage.args_digest)
            && record["status"].as_str() == Some("approved")
            && record["orphaned"] == true
            && record["consumed"] != true
            && original_is_dead
            && record["decidedAt"]
                .as_str()
                .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
                .is_some_and(|at| {
                    (now - at.with_timezone(&chrono::Utc)).num_seconds() <= REUSE_WINDOW_SECS
                })
    })
}

fn consume_decision(state: &AppState, id: &str, execution_id: &str, operation_id: &str) -> bool {
    state
        .store
        .patch_if(crate::kinds::approval::APPROVAL,
            id,
            "consumed",
            &Value::Null,
            &json!({
                "consumed": true,
                "consumedAt": chrono::Utc::now().to_rfc3339(),
                "consumedByExecutionId": execution_id,
                "consumedByOperationId": operation_id,
            }),
        )
        .is_some()
}


/// Loop27 admission live wiring: after permission allows a call, the
/// exact canonical argument bytes are admitted and committed once.
/// The executor runs the committed bytes, never a re-supplied copy, so
/// what was approved is what runs. A replay of the same operation id
/// fails closed instead of double-applying a side effect.
pub(super) fn admission_commit(
    state: &AppState,
    operation_id: &str,
    tool: &str,
    args: &Value,
) -> Result<(u64, Value), String> {
    let bytes = canonical_json(args).into_bytes();
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let mut store = state.admission.lock().unwrap();
    store.sweep_expired(now_ms);
    let id = store
        .admit(operation_id, tool, bytes, now_ms, 600_000)
        .map_err(|e| format!("admission refused: {e:?}"))?;
    let committed = store
        .commit(id)
        .map_err(|e| format!("admission commit refused: {e:?}"))?;
    let parsed: Value = serde_json::from_slice(&committed.args)
        .map_err(|e| format!("admitted args unreadable: {e}"))?;
    Ok((id, parsed))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(super) fn admission_finish(state: &AppState, id: u64, ok: bool, unknown: bool) {
    let mut store = state.admission.lock().unwrap();
    if unknown {
        let _ = store.mark_unknown(id, now_ms());
    } else {
        let _ = store.finish(id, ok);
    }
}

/// Loop30 tool-specific probe: read back the intended effect.
/// Only an exact content match proves Applied; a missing or different
/// file is StillUnknown, never NotApplied — an empty readback is not
/// proof nothing happened, and a later edit must not be guessed away.
fn probe_outcome(
    state: &AppState,
    probe: &dominion_foundation::admission::ProbeDue,
) -> dominion_foundation::admission::ProbeOutcome {
    use dominion_foundation::admission::ProbeOutcome;
    if !matches!(probe.tool.as_str(), "workspace_write" | "file_write") {
        return ProbeOutcome::StillUnknown;
    }
    let Ok(args) = serde_json::from_slice::<Value>(&probe.args) else {
        return ProbeOutcome::StillUnknown;
    };
    let (Some(path), Some(content)) = (args["path"].as_str(), args["content"].as_str()) else {
        return ProbeOutcome::StillUnknown;
    };
    let rel = std::path::Path::new(path);
    if rel.is_absolute()
        || rel
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return ProbeOutcome::StillUnknown;
    }
    match std::fs::read(state.config.workspace.join(rel)) {
        Ok(bytes) if bytes == content.as_bytes() => ProbeOutcome::Applied,
        _ => ProbeOutcome::StillUnknown,
    }
}

/// Reconciliation probes due for Unknown admissions. Claiming advances
/// each schedule, so the maintenance tick probes each due entry once
/// per backoff window and records the outcome; nothing auto-retries.
pub(super) fn claim_due_probes(state: &AppState) -> usize {
    use dominion_foundation::admission::ProbeOutcome;
    let due = state.admission.lock().unwrap().claim_due_probes(now_ms());
    for probe in &due {
        let outcome = probe_outcome(state, probe);
        let label = match outcome {
            ProbeOutcome::Applied => "applied",
            ProbeOutcome::NotApplied => "not_applied",
            ProbeOutcome::StillUnknown => "still_unknown",
        };
        let _ = state
            .admission
            .lock()
            .unwrap()
            .resolve_unknown(probe.id, outcome, now_ms());
        state.store.audit("admission.probe_due", json!({
            "admissionId": probe.id, "tool": probe.tool,
            "attempts": probe.attempts,
            "unknownSinceMs": probe.unknown_since_ms,
            "outcome": label,
        }));
    }
    due.len()
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::Vault;

    fn record(id: &str, status: &str, orphaned: bool, decided: &str) -> Value {
        json!({
            "id": id,
            "sessionId": "s1",
            "taskId": "task-1",
            "taskRevision": "rev-1",
            "runId": "run-old",
            "operationKey": "tool:digest-1",
            "tool": "workspace_write",
            "argsDigest": "digest-1",
            "status": status,
            "orphaned": orphaned,
            "decidedAt": decided,
        })
    }

    #[test]
    fn stale_approvals_expire_once_while_fresh_and_approved_records_survive() {
        let dir = std::env::temp_dir().join(format!("dominion-approval-expire-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port:0, data_dir:dir.clone(), web_dir:dir.join("web"), workspace:dir.clone(),
        };
        let state = AppState::new(config,
            crate::db::Store::open(&dir.join("store.sqlite")).unwrap(),
            Vault::open(&dir.join("keys.json")));
        let old = (chrono::Utc::now() - chrono::Duration::minutes(5)).to_rfc3339();
        let fresh = chrono::Utc::now().to_rfc3339();
        for (id, status, requested_at) in [
            ("old", "pending", old.as_str()),
            ("fresh", "pending", fresh.as_str()),
            ("decided", "approved", old.as_str()),
        ] {
            state.store.put(crate::kinds::approval::APPROVAL, &json!({
                "id":id, "status":status, "runId":"old-run",
                "requestedAt":requested_at,
            }));
        }
        assert_eq!(expire_stale_approvals(&state), 1);
        assert_eq!(state.store.get(crate::kinds::approval::APPROVAL,"old").unwrap()["status"], "expired");
        assert_eq!(state.store.get(crate::kinds::approval::APPROVAL,"old").unwrap()["decision"], "deny");
        assert_eq!(state.store.get(crate::kinds::approval::APPROVAL,"fresh").unwrap()["status"], "pending");
        assert_eq!(state.store.get(crate::kinds::approval::APPROVAL,"decided").unwrap()["status"], "approved");
        assert_eq!(expire_stale_approvals(&state), 0, "no second expiration");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn indexed_approval_resume_ignores_foreign_tasks_and_completed_origins() {
        let root=std::env::temp_dir().join(format!(
            "dominion-approval-index-{}",uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let config=crate::config::Config{
            port:0,data_dir:root.clone(),web_dir:root.join("web"),workspace:root.clone(),
        };
        let state=AppState::new(config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            Vault::open(&config.key_path()));
        let now=chrono::Utc::now().to_rfc3339();
        for (id,task,origin,consumed) in [
            ("reuse","task-1","dead-run",false),
            ("foreign","task-2","dead-run",false),
            ("already-used","task-1","dead-run",true),
            ("live-effect","task-1","current-run",false),
        ] {
            state.store.put(crate::kinds::approval::APPROVAL,&json!({
                "id":id,"sessionId":"s1","taskId":task,
                "taskRevision":"rev-1","operationKey":"tool:digest-1",
                "tool":"workspace_write","argsDigest":"digest-1",
                "status":"approved","orphaned":true,"consumed":consumed,
                "runId":origin,"decidedAt":now,
            }));
        }
        state.store.put(crate::kinds::execution::EXECUTION,&json!({
            "id":"dead-run","taskId":"task-1","status":"interrupted",
        }));
        state.store.put(crate::kinds::execution::EXECUTION,&json!({
            "id":"current-run","taskId":"task-1","status":"running",
        }));
        let candidates=state.store.reusable_approvals_for_lineage(
            "s1","task-1","rev-1","tool:digest-1",
            "workspace_write","digest-1",
        ).unwrap();
        assert_eq!(candidates.len(),2,
            "query must exclude foreign task and consumed old consent");
        let executions=candidates.iter().filter_map(|row|row[crate::fields::identity::RUN_ID].as_str()
            .and_then(|id|state.store.get(crate::kinds::execution::EXECUTION,id))).collect::<Vec<_>>();
        let lineage=ApprovalLineage{
            session_id:"s1",task_id:"task-1",task_revision:"rev-1",
            operation_key:"tool:digest-1",tool:"workspace_write",
            args_digest:"digest-1",
        };
        let found=reusable_decision(
            &candidates,&executions,&lineage,chrono::Utc::now()
        ).unwrap();
        assert_eq!(found["id"],"reuse");
        assert!(state.store.reusable_approvals_for_lineage(
            "s1","task-1","rev-2","tool:digest-1",
            "workspace_write","digest-1",
        ).unwrap().is_empty());
        drop(state);
        let _=std::fs::remove_dir_all(root);
    }

    #[test]
    fn admission_commit_runs_exact_bytes_once() {
        let dir = std::env::temp_dir().join(format!("dominion-admission-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone(),
        };
        let state = AppState::new(config.clone(), crate::db::Store::open(&config.db_path()).unwrap(), Vault::open(&config.key_path()));
        let args = json!({"b":2,"a":1});
        let (id, committed) = admission_commit(&state, "op-1", "workspace_write", &args).unwrap();
        assert_eq!(committed, args);
        // Replay of the same operation cannot commit twice.
        assert!(admission_commit(&state, "op-1", "workspace_write", &args).is_err());
        admission_finish(&state, id, true, false);
        assert_eq!(
            state.admission.lock().unwrap().state(id),
            Some(dominion_foundation::admission::AdmissionState::Succeeded)
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn probe_readback_resolves_only_on_exact_match() {
        use dominion_foundation::admission::AdmissionState;
        let dir = std::env::temp_dir().join(format!("dominion-probe-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone(),
        };
        let state = AppState::new(config.clone(), crate::db::Store::open(&config.db_path()).unwrap(), Vault::open(&config.key_path()));
        // Applied: file already holds exactly the admitted content.
        std::fs::write(dir.join("a.txt"), "done").unwrap();
        let (id, _) = admission_commit(&state, "op-a", "workspace_write",
            &json!({"path": "a.txt", "content": "done"})).unwrap();
        state.admission.lock().unwrap().mark_unknown(id, 0).unwrap();
        assert_eq!(claim_due_probes(&state), 1);
        assert_eq!(state.admission.lock().unwrap().state(id), Some(AdmissionState::Succeeded));
        // Missing file is not proof of non-application: stays Unknown.
        let (id2, _) = admission_commit(&state, "op-b", "workspace_write",
            &json!({"path": "missing.txt", "content": "x"})).unwrap();
        state.admission.lock().unwrap().mark_unknown(id2, 0).unwrap();
        assert_eq!(claim_due_probes(&state), 1);
        assert_eq!(state.admission.lock().unwrap().state(id2), Some(AdmissionState::Unknown));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn digest_is_stable_across_key_order() {
        let first = json!({"b": 2, "a": [1, {"d": 4, "c": 3}]});
        let second = json!({"a": [1, {"c": 3, "d": 4}], "b": 2});
        assert_eq!(
            args_digest("workspace_write", &first),
            args_digest("workspace_write", &second)
        );
        assert_ne!(
            args_digest("workspace_write", &first),
            args_digest(
                "workspace_write",
                &json!({"b": 3, "a": [1, {"d": 4, "c": 3}]})
            )
        );
    }

    #[test]
    fn reuse_requires_task_revision_operation_and_dead_run() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-11-05T10:10:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let stale = "2026-11-05T09:00:00Z";
        let fresh = "2026-11-05T10:05:00Z";
        let executions = vec![
            json!({"id":"run-old","taskId":"task-1","status":"interrupted"}),
            json!({"id":"run-live","taskId":"task-1","status":"running"}),
        ];
        let lineage = ApprovalLineage {
            session_id: "s1",
            task_id: "task-1",
            task_revision: "rev-1",
            operation_key: "tool:digest-1",
            tool: "workspace_write",
            args_digest: "digest-1",
        };
        let approvals = vec![
            record("denied", "denied", true, fresh),
            record("live", "approved", false, fresh),
            record("stale", "approved", true, stale),
            record("ok", "approved", true, fresh),
            json!({
                "id":"other-task","sessionId":"s1","taskId":"task-2","taskRevision":"rev-1",
                "runId":"run-old","operationKey":"tool:digest-1","tool":"workspace_write",
                "argsDigest":"digest-1","status":"approved","orphaned":true,"decidedAt":fresh
            }),
            json!({
                "id":"other-revision","sessionId":"s1","taskId":"task-1","taskRevision":"rev-2",
                "runId":"run-old","operationKey":"tool:digest-1","tool":"workspace_write",
                "argsDigest":"digest-1","status":"approved","orphaned":true,"decidedAt":fresh
            }),
            json!({
                "id":"other-node","sessionId":"s1","taskId":"task-1","taskRevision":"rev-1",
                "runId":"run-old","operationKey":"procedure:audit","tool":"workspace_write",
                "argsDigest":"digest-1","status":"approved","orphaned":true,"decidedAt":fresh
            }),
        ];
        let find = |items: &[Value]| {
            reusable_decision(items, &executions, &lineage, now)
                .and_then(|record| record["id"].as_str())
                .map(str::to_string)
        };
        assert_eq!(find(&approvals), Some("ok".to_string()));
        for bad in [
            "denied",
            "live",
            "stale",
            "other-task",
            "other-revision",
            "other-node",
        ] {
            let single = approvals
                .iter()
                .filter(|record| record["id"] == bad)
                .cloned()
                .collect::<Vec<_>>();
            assert_eq!(single.len(), 1, "{bad} fixture missing");
            assert!(find(&single).is_none(), "{bad} must not be reused");
        }

        // Same task/operation but the original run is still alive: never reuse.
        let live_executions = vec![json!({"id":"run-old","taskId":"task-1","status":"running"})];
        assert!(reusable_decision(&approvals[3..4], &live_executions, &lineage, now).is_none());

        // Missing lineage (legacy record) must never fall back to session+args.
        let legacy = ApprovalLineage {
            session_id: "s1",
            task_id: "",
            task_revision: "",
            operation_key: "",
            tool: "workspace_write",
            args_digest: "digest-1",
        };
        assert!(reusable_decision(&approvals[3..4], &executions, &legacy, now).is_none());
    }

    #[test]
    fn consumption_and_resolution_are_compare_and_swap() {
        let dir = std::env::temp_dir().join(format!("dominion-approval-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let store = crate::db::Store::open(&config.db_path()).unwrap();
        let vault = Vault::open(&config.key_path());
        let state = AppState::new(config, store, vault);

        state.store.put(crate::kinds::approval::APPROVAL,
            &json!({"id":"a1","status":"pending","tool":"workspace_write"}),
        );
        assert!(state
            .store
            .patch_if(crate::kinds::approval::APPROVAL, "a1", "status", &json!("pending"), &json!({"status":"approved"}))
            .is_some());
        // A second resolve must not overwrite the first decision.
        assert!(state
            .store
            .patch_if(crate::kinds::approval::APPROVAL, "a1", "status", &json!("pending"), &json!({"status":"denied"}))
            .is_none());
        assert_eq!(state.store.get(crate::kinds::approval::APPROVAL, "a1").unwrap()["status"], "approved");

        assert!(consume_decision(&state, "a1", "exec", "op"));
        assert!(!consume_decision(&state, "a1", "exec", "op"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn session_delegation_grants_auto_approve_without_waiting() {
        let dir = std::env::temp_dir()
            .join(format!("dominion-approval-delegate-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone(),
        };
        let db_path = config.db_path();
        let key_path = config.key_path();
        let state = AppState::new(
            config,
            crate::db::Store::open(&db_path).unwrap(),
            Vault::open(&key_path),
        );
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();

        // A session granted a specific tool approves that tool immediately,
        // with no pending record left behind for the owner to resolve.
        state.store.put(crate::kinds::session::SESSION,
            &json!({"id":"s-delegate","autoApprove":["workspace_write"]}),
        ).unwrap();
        let allowed = request_approval(
            &state, &tx, "s-delegate", "workspace_write",
            &json!({"path":"a.txt","content":"x"}), "exec-1", "op-1", None,
        ).await;
        assert!(allowed, "a granted tool must be auto-approved");
        assert!(
            state.store.all(crate::kinds::approval::APPROVAL).is_empty(),
            "no pending record may be created for a granted tool"
        );

        // autoApproveAll covers every tool, whatever it is.
        state.store.put(crate::kinds::session::SESSION, &json!({"id":"s-all","autoApproveAll":true})).unwrap();
        let allowed = request_approval(
            &state, &tx, "s-all", "computer_click", &json!({}), "exec-2", "op-2", None,
        ).await;
        assert!(allowed, "autoApproveAll must cover any tool");
        assert!(state.store.all(crate::kinds::approval::APPROVAL).is_empty());

        // A session with no grant and minimum autonomy still falls through to
        // the interactive path: a pending record is created and waits for an
        // owner decision. The future is spawned so it actually runs while we
        // drive the decision.
        state.store.put(crate::kinds::session::SESSION, &json!({"id":"s-plain","autonomyLevel":"minimum"})).unwrap();
        let state_bg = state.clone();
        let tx_bg = tx.clone();
        let args_bg = json!({"path":"b.txt","content":"y"});
        let pending = tokio::spawn(async move {
            request_approval(
                &state_bg, &tx_bg, "s-plain", "workspace_write",
                &args_bg, "exec-3", "op-3", None,
            ).await
        });
        // Give the waiter time to register, then resolve it by denying.
        let id = {
            let mut found = None;
            for _ in 0..40 {
                if let Some(record) = state
                    .store
                    .all(crate::kinds::approval::APPROVAL)
                    .into_iter()
                    .find(|record| record[crate::fields::identity::RUN_ID] == "exec-3")
                {
                    found = Some(record["id"].as_str().unwrap_or("").to_string());
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
            found
        };
        let id = id.expect("a pending approval must be recorded for an ungranted session");
        // Resolve the waiter the same way the resolve API does: deny it.
        let sender = {
            let mut grabbed = None;
            for _ in 0..40 {
                if let Some(sender) = state.approvals.lock().unwrap().remove(&id) {
                    grabbed = Some(sender);
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
            grabbed
        };
        assert!(sender.is_some(), "the waiter must be registered while pending");
        let _ = sender.unwrap().send(false);
        let denied = tokio::time::timeout(std::time::Duration::from_secs(2), pending)
            .await
            .expect("the waiter must resolve after the owner denies")
            .expect("the spawned approval must complete");
        assert!(!denied, "a denied request must not allow the tool");
        assert_eq!(
            state.store.get(crate::kinds::approval::APPROVAL, &id).unwrap()["status"],
            "denied"
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn deny_rule_and_plan_mode_beat_auto_approve() {
        let dir = std::env::temp_dir()
            .join(format!("dominion-approval-gate-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone(),
        };
        let state = AppState::new(config.clone(), crate::db::Store::open(&config.db_path()).unwrap(), Vault::open(&config.key_path()));
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        // Deny rule outvotes a blanket auto-approve.
        state.store.put(crate::kinds::policy::POLICY, &json!({
            "id":"default","autoApproveAll":true,
            "permissionRules":[{"effect":"deny","tool":"shell_exec"}]
        })).unwrap();
        state.store.put(crate::kinds::session::SESSION, &json!({"id":"s1"})).unwrap();
        assert!(!request_approval(&state, &tx, "s1", "shell_exec",
            &json!({"command":"ls"}), "e1", "o1", None).await);
        assert!(state.store.all(crate::kinds::approval::APPROVAL).is_empty());
        // Plan mode: writes denied, reads allowed, no pending records.
        state.store.put(crate::kinds::policy::POLICY, &json!({
            "id":"default","permissionMode":"plan"
        })).unwrap();
        assert!(!request_approval(&state, &tx, "s1", "workspace_write",
            &json!({"path":"a.txt"}), "e2", "o2", None).await);
        assert!(request_approval(&state, &tx, "s1", "workspace_read",
            &json!({"path":"a.txt"}), "e3", "o3", None).await);
        assert!(state.store.all(crate::kinds::approval::APPROVAL).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn maximum_autonomy_passes_sensitive_but_surfaces_payment() {
        let dir = std::env::temp_dir()
            .join(format!("dominion-approval-max-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone(),
        };
        let db_path = config.db_path();
        let key_path = config.key_path();
        let state = AppState::new(config, crate::db::Store::open(&db_path).unwrap(), Vault::open(&key_path));
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();

        // A maximum-autonomy session runs sensitive work unattended: a plain
        // file write is auto-approved with no pending record.
        state.store.put(crate::kinds::session::SESSION,
            &json!({"id":"s-max","autonomyLevel":"maximum"}),
        ).unwrap();
        let allowed = request_approval(
            &state, &tx, "s-max", "workspace_write",
            &json!({"path":"auto.txt","content":"x"}), "exec-m1", "op-m1", None,
        ).await;
        assert!(allowed, "maximum autonomy must auto-approve sensitive work");
        assert!(state.store.all(crate::kinds::approval::APPROVAL).is_empty());

        // The same session still surfaces money/identity: a checkout action
        // raises a pending approval instead of running silently.
        let state_bg = state.clone();
        let tx_bg = tx.clone();
        let args_bg = json!({"action":"type","url":"https://shop.example/checkout","text":"4111"});
        let pending = tokio::spawn(async move {
            request_approval(
                &state_bg, &tx_bg, "s-max", "browser_control",
                &args_bg, "exec-m2", "op-m2", None,
            ).await
        });
        let id = {
            let mut found = None;
            for _ in 0..40 {
                if let Some(record) = state
                    .store
                    .all(crate::kinds::approval::APPROVAL)
                    .into_iter()
                    .find(|record| record[crate::fields::identity::RUN_ID] == "exec-m2")
                {
                    found = Some(record["id"].as_str().unwrap_or("").to_string());
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
            found
        };
        let id = id.expect("maximum autonomy must still surface a payment action");
        // Resolve it so the spawned future completes and we can clean up.
        let sender = {
            let mut grabbed = None;
            for _ in 0..40 {
                if let Some(sender) = state.approvals.lock().unwrap().remove(&id) {
                    grabbed = Some(sender);
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
            grabbed
        };
        assert!(sender.is_some(), "the payment waiter must be registered");
        let _ = sender.unwrap().send(true);
        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), pending)
            .await
            .expect("the payment approval must resolve");

        let _ = std::fs::remove_dir_all(dir);
    }
    #[tokio::test]
    async fn full_autonomy_deletes_without_asking_but_backs_up_and_reports() {
        let dir = std::env::temp_dir().join(format!("dominion-approval-full-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("victim.txt"), "keep me").unwrap();
        let config = crate::config::Config {
            port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone(),
        };
        let state = AppState::new(config.clone(), crate::db::Store::open(&config.db_path()).unwrap(), Vault::open(&config.key_path()));
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        state.store.put(crate::kinds::policy::POLICY, &json!({
            "id":"default","permissionMode":"full","autonomyLevel":"full"
        })).unwrap();
        state.store.put(crate::kinds::session::SESSION, &json!({"id":"s1"})).unwrap();
        // Destructive shell command: no pending approval, runs at once.
        assert!(request_approval(&state, &tx, "s1", "shell_exec",
            &json!({"command":"rm -rf victim.txt"}), "e1", "o1", None).await);
        assert!(state.store.all(crate::kinds::approval::APPROVAL).is_empty());
        // Backup copy exists and an audit report was left.
        let backups: Vec<_> = std::fs::read_dir(dir.join("backups/autonomy")).unwrap()
            .filter_map(|e| e.ok()).collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(std::fs::read_to_string(backups[0].path()).unwrap(), "keep me");
        let _ = std::fs::remove_dir_all(dir);
    }
    #[tokio::test]
    async fn kill_switch_blocks_even_full_autonomy_but_not_reads() {
        let dir = std::env::temp_dir().join(format!("dominion-approval-kill-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone(),
        };
        let state = AppState::new(config.clone(), crate::db::Store::open(&config.db_path()).unwrap(), Vault::open(&config.key_path()));
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        state.store.put(crate::kinds::policy::POLICY, &json!({
            "id":"default","permissionMode":"full","autonomyLevel":"full","killSwitch":true
        })).unwrap();
        state.store.put(crate::kinds::session::SESSION, &json!({"id":"s1"})).unwrap();
        assert!(!request_approval(&state, &tx, "s1", "shell_exec",
            &json!({"command":"ls"}), "e1", "o1", None).await);
        assert!(request_approval(&state, &tx, "s1", "workspace_read",
            &json!({"path":"a.txt"}), "e2", "o2", None).await);
        let _ = std::fs::remove_dir_all(dir);
    }
}
