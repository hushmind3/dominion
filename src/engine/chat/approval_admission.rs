//! Admission commit and reconciliation probes for approved tool calls.
//!
//! After permission allows a call, the exact canonical argument bytes are
//! admitted and committed once; the executor runs the committed bytes, never
//! a re-supplied copy, so what was approved is what runs. Unknown outcomes
//! are probed by reading back the intended effect, never auto-retried.
use crate::state::AppState;
use serde_json::{json, Value};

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

pub(crate) fn args_digest(tool: &str, args: &Value) -> String {
    crate::engine::memory::stable_id(&[tool, &canonical_json(args)])
}

/// Loop27 admission live wiring: after permission allows a call, the
/// exact canonical argument bytes are admitted and committed once.
/// The executor runs the committed bytes, never a re-supplied copy, so
/// what was approved is what runs. A replay of the same operation id
/// fails closed instead of double-applying a side effect.
pub(crate) fn admission_commit(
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

pub(crate) fn admission_finish(state: &AppState, id: u64, ok: bool, unknown: bool) {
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
pub(crate) fn claim_due_probes(state: &AppState) -> usize {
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
