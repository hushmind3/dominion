//! Durable approval lineage: reuse of orphaned decisions exactly once.
//!
//! A decision that outlived its process may be consumed only by a retry that
//! is provably the same Task revision and the same logical operation.
use crate::state::AppState;
use serde_json::{json, Value};

/// How long an orphaned approval may be reused after its engine process died.
const REUSE_WINDOW_SECS: i64 = 600;


/// Durable lineage that makes an orphaned approval resumable. A retry may only
/// consume the decision when it is provably the same Task revision and the same
/// logical operation from the run that died. Same session/tool/args is not
/// enough: another task in the same session could intentionally repeat them.
pub(crate) struct ApprovalLineage<'a> {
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
pub(crate) fn reusable_decision<'a>(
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

pub(crate) fn consume_decision(state: &AppState, id: &str, execution_id: &str, operation_id: &str) -> bool {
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
