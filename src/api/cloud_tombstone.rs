//! Deletion propagation for cloud sync: tombstones apply before records
//! so an older snapshot from another device cannot resurrect deletions.
use crate::state::AppState;
use serde_json::Value;

pub(super) fn apply_tombstones(state: &AppState, payload: &Value, sync_kinds: &[&str]) {
    let Some(list) = payload["tombstones"].as_array() else { return };
    for stone in list {
        let (Some(kind), Some(id), Some(deleted_at)) = (
            stone["kind"].as_str(), stone["recordId"].as_str(), stone["deletedAt"].as_str(),
        ) else { continue };
        if !sync_kinds.contains(&kind) { continue }
        let local_newer = state.store.get(kind, id)
            .and_then(|row| row["updatedAt"].as_str().map(str::to_string))
            .is_some_and(|updated| updated.as_str() > deleted_at);
        if !local_newer {
            state.store.remove_without_tombstone(kind, id);
            state.store.put("sync_tombstone", stone);
        }
    }
}
