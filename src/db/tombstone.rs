//! Deletion tombstones: without them cloud sync resurrects deleted
//! records from the other device on the next snapshot.
use super::Store;
use serde_json::{json, Value};

impl Store {
    pub fn record_tombstone(&self, kind: &str, id: &str) {
        if kind != "sync_tombstone" {
            self.put("sync_tombstone", &json!({"id": format!("{kind}:{id}"),
                "kind": kind, "recordId": id, "deletedAt": chrono::Utc::now().to_rfc3339()}));
        }
    }
    pub fn tombstone_deleted_at(&self, kind: &str, id: &str) -> Option<String> {
        self.get("sync_tombstone", &format!("{kind}:{id}"))
            .and_then(|row: Value| row["deletedAt"].as_str().map(str::to_string))
    }
}
