//! Bidirectional identity/document sync for paired phones.
//!
//! A small LWW op-log: every document keeps a winning register keyed by
//! `(lamport, deviceId, opId)`. PC-side source changes are reconciled into new
//! ops automatically; phone pushes are merged deterministically and returned
//! with a cursor so offline devices converge after reconnecting.

use crate::api::engine_pair::{authorize_engine, error_json, json_response, touch_device};
use crate::state::AppState;
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
    Json,
};
use serde_json::{json, Value};

const DOCS: [&str; 5] = ["soul", "user", "memory", "skills", "docs"];
const META_ID: &str = "meta";
const MAX_OPS_PER_PULL: usize = 200;

fn limit(doc: &str) -> usize {
    match doc {
        "soul" => 4_000,
        "user" => 1_375,
        "memory" => 2_200,
        "skills" => 2_600,
        "docs" => 3_600,
        _ => 0,
    }
}

fn timestamp() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn base_sources(state: &AppState) -> [(String, Option<String>); 5] {
    let settings = state
        .store
        .get(crate::kinds::infrastructure::ASSISTANT_SETTINGS, "global")
        .filter(|settings| settings["enabled"] != false)
        .unwrap_or(Value::Null);
    let nonempty = |text: String| {
        let text = text.trim().to_string();
        (!text.is_empty()).then_some(text)
    };
    [
        (
            "soul".into(),
            nonempty(settings["instructions"].as_str().unwrap_or("").to_string()),
        ),
        ("user".into(), nonempty(crate::api::engine_chat::paired_user_doc(state))),
        ("memory".into(), nonempty(crate::api::engine_chat::paired_memory_doc(state))),
        ("skills".into(), nonempty(crate::api::engine_chat::paired_skills_doc(state))),
        ("docs".into(), nonempty(crate::api::engine_chat::paired_docs_doc(state))),
    ]
}

fn meta(state: &AppState) -> (u64, u64) {
    let record = state
        .store
        .get(crate::kinds::sync::SYNC_META, META_ID)
        .unwrap_or(Value::Null);
    (
        record["seq"].as_u64().unwrap_or(0),
        record["lamport"].as_u64().unwrap_or(0),
    )
}

fn save_meta(state: &AppState, seq: u64, lamport: u64) {
    let _ = state.store.put(
        crate::kinds::sync::SYNC_META,
        &json!({"id": META_ID, "seq": seq, "lamport": lamport}),
    );
}

fn tuple(record: &Value) -> (u64, &str, &str) {
    (
        record["lamport"].as_u64().unwrap_or(0),
        record["deviceId"].as_str().unwrap_or(""),
        record["opId"].as_str().unwrap_or(""),
    )
}

fn apply_soul_to_settings(state: &AppState, value: &str) {
    let mut settings = state
        .store
        .get(crate::kinds::infrastructure::ASSISTANT_SETTINGS, "global")
        .unwrap_or_else(|| json!({"id": "global", "enabled": true}));
    settings["instructions"] = json!(value);
    settings["updatedAt"] = json!(timestamp());
    let _ = state.store.put(crate::kinds::infrastructure::ASSISTANT_SETTINGS, &settings);
}

fn record_op(
    state: &AppState,
    doc: &str,
    value: &str,
    lamport: u64,
    device: &str,
    op_id: &str,
    updated_at: &str,
    pc_source: Option<&str>,
) -> Value {
    let (seq, max_lamport) = meta(state);
    let seq = seq + 1;
    let max_lamport = max_lamport.max(lamport);
    save_meta(state, seq, max_lamport);
    let op = json!({
        "id": seq.to_string(),
        "seq": seq,
        "doc": doc,
        "value": value,
        "lamport": lamport,
        "deviceId": device,
        "opId": op_id,
        "updatedAt": updated_at,
    });
    let _ = state.store.put(crate::kinds::sync::SYNC_OP, &op);
    let mut head = json!({
        "id": doc,
        "doc": doc,
        "value": value,
        "lamport": lamport,
        "deviceId": device,
        "opId": op_id,
        "updatedAt": updated_at,
    });
    if let Some(source) = pc_source {
        head["pcSource"] = json!(source);
    } else if let Some(previous) = state.store.get(crate::kinds::sync::SYNC_DOC, doc) {
        if let Some(previous_source) = previous.get("pcSource") {
            head["pcSource"] = previous_source.clone();
        }
    }
    let _ = state.store.put(crate::kinds::sync::SYNC_DOC, &head);
    op
}

/// Merge PC source changes into the ledger before serving reads or sync.
/// A source change produces a fresh PC op; an unchanged source keeps the
/// current winner (which may be a phone edit).
pub(crate) fn reconcile(state: &AppState) -> Value {
    for (doc, source) in base_sources(state) {
        let head = state.store.get(crate::kinds::sync::SYNC_DOC, &doc);
        let last_pc = head
            .as_ref()
            .and_then(|head| head["pcSource"].as_str())
            .map(str::to_string);
        let Some(source) = source else { continue };
        if last_pc.as_deref() == Some(source.as_str()) {
            continue;
        }
        let (_, max_lamport) = meta(state);
        let head_lamport = head.as_ref().and_then(|head| head["lamport"].as_u64()).unwrap_or(0);
        let lamport = max_lamport.max(head_lamport) + 1;
        let op_id = uuid::Uuid::new_v4().to_string();
        record_op(
            state,
            &doc,
            &source,
            lamport,
            "pc",
            &op_id,
            &timestamp(),
            Some(&source),
        );
    }
    documents(state)
}

fn documents(state: &AppState) -> Value {
    let mut map = serde_json::Map::new();
    for doc in DOCS {
        let value = state
            .store
            .get(crate::kinds::sync::SYNC_DOC, doc)
            .and_then(|head| head["value"].as_str().map(str::to_string))
            .unwrap_or_default();
        map.insert(doc.to_string(), json!(value));
    }
    Value::Object(map)
}

/// Effective five identity documents (used by `/v1/identity` and `/v1/pc/sync`).
pub(crate) fn effective_documents(state: &AppState) -> Value {
    reconcile(state)
}

/// Validate and merge one incoming phone op. Returns true when it became the
/// new winner for its document.
pub(crate) fn merge_incoming(
    state: &AppState,
    device: &str,
    candidate: &Value,
) -> bool {
    let Some(doc) = candidate["doc"].as_str().filter(|doc| DOCS.contains(doc)) else {
        return false;
    };
    let Some(value) = candidate["value"].as_str() else {
        return false;
    };
    if value.chars().count() > limit(doc) || value.contains('\0') {
        return false;
    }
    let Some(lamport) = candidate["lamport"].as_u64().filter(|value| *value >= 1) else {
        return false;
    };
    let Some(op_id) = candidate["opId"]
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= 80 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    else {
        return false;
    };
    if device.is_empty() || device == "pc" {
        return false;
    }
    let updated_at = candidate["updatedAt"]
        .as_str()
        .filter(|value| value.len() <= 64)
        .unwrap_or("");
    let probe = json!({"lamport": lamport, "deviceId": device, "opId": op_id});
    let head = state.store.get(crate::kinds::sync::SYNC_DOC, doc);
    if let Some(head) = head.as_ref() {
        if tuple(&probe) <= tuple(head) {
            return false;
        }
    }
    if doc == "soul" {
        apply_soul_to_settings(state, value);
        record_op(state, doc, value, lamport, device, op_id, updated_at, Some(value));
    } else {
        record_op(state, doc, value, lamport, device, op_id, updated_at, None);
    }
    true
}

/// `POST /v1/pc/sync` — push local phone ops, receive newer ops and the
/// effective document heads. Bearer-authenticated like other paired APIs.
pub async fn sync(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let mut device = match authorize_engine(&state, &headers) {
        Ok(device) => device,
        Err(response) => return response,
    };
    let device_id = device["device_id"].as_str().unwrap_or("").to_string();
    let cursor = body["cursor"].as_u64().unwrap_or(0);
    reconcile(&state);
    if let Some(ops) = body["ops"].as_array() {
        if ops.len() > 50 {
            return error_json(StatusCode::PAYLOAD_TOO_LARGE, "too_many_ops");
        }
        for op in ops {
            merge_incoming(&state, &device_id, op);
        }
    }
    reconcile(&state);
    let (latest, lamport) = meta(&state);
    let mut ops: Vec<Value> = state
        .store
        .all(crate::kinds::sync::SYNC_OP)
        .into_iter()
        .filter(|op| op["seq"].as_u64().unwrap_or(0) > cursor)
        .collect();
    ops.sort_by_key(|op| op["seq"].as_u64().unwrap_or(0));
    let has_more = ops.len() > MAX_OPS_PER_PULL;
    ops.truncate(MAX_OPS_PER_PULL);
    let next_cursor = ops
        .last()
        .and_then(|op| op["seq"].as_u64())
        .unwrap_or(latest.max(cursor));
    touch_device(&state, &mut device);
    json_response(
        StatusCode::OK,
        json!({
            "cursor": next_cursor,
            "latest": latest,
            "hasMore": has_more,
            "lamport": lamport,
            "ops": ops,
            "docs": documents(&state),
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-paired-sync-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let config = Config { port, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone() };
        let state = AppState::new(
            config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()),
        );
        (state, dir)
    }

    fn op(doc: &str, value: &str, lamport: u64, op_id: &str) -> Value {
        json!({"doc": doc, "value": value, "lamport": lamport, "opId": op_id, "updatedAt": "2027-01-02T00:00:00Z"})
    }

    #[test]
    fn pc_soul_reconciles_and_phone_edit_wins_by_lww() {
        let (state, dir) = state();
        state.store.put(crate::kinds::infrastructure::ASSISTANT_SETTINGS, &json!({"id":"global","enabled":true,"instructions":"PC SOUL v1"})).unwrap();
        let docs = reconcile(&state);
        assert_eq!(docs["soul"], "PC SOUL v1");
        let (seq, lamport) = meta(&state);
        assert_eq!(seq, 1);
        // Phone edit with a newer Lamport value wins and updates PC settings.
        assert!(merge_incoming(&state, "phone-a", &op("soul", "PHONE SOUL", lamport + 1, "op-1")));
        assert_eq!(reconcile(&state)["soul"], "PHONE SOUL");
        let settings = state.store.get(crate::kinds::infrastructure::ASSISTANT_SETTINGS, "global").unwrap();
        assert_eq!(settings["instructions"], "PHONE SOUL");
        assert_eq!(meta(&state).0, 2);
        // Replaying an old op is ignored.
        assert!(!merge_incoming(&state, "phone-b", &op("soul", "STALE", lamport, "op-2")));
        assert_eq!(reconcile(&state)["soul"], "PHONE SOUL");
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn concurrent_lamport_tie_is_deterministic_and_pc_source_change_wins() {
        let (state, dir) = state();
        state.store.put(crate::kinds::infrastructure::ASSISTANT_SETTINGS, &json!({"id":"global","enabled":true,"instructions":"PC v1"})).unwrap();
        reconcile(&state);
        let lamport = meta(&state).1 + 1;
        assert!(merge_incoming(&state, "phone-a", &op("soul", "A wins low id", lamport, "op-a")));
        assert!(merge_incoming(&state, "phone-b", &op("soul", "B wins high id", lamport, "op-b")));
        assert_eq!(reconcile(&state)["soul"], "B wins high id");
        assert!(!merge_incoming(&state, "phone-b", &op("soul", "duplicate replay", lamport, "op-b")));
        // PC source changes -> new PC op wins over the phone edit.
        state.store.put(crate::kinds::infrastructure::ASSISTANT_SETTINGS, &json!({"id":"global","enabled":true,"instructions":"PC v2"})).unwrap();
        assert_eq!(reconcile(&state)["soul"], "PC v2");
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn memory_phone_override_persists_until_pc_source_changes() {
        let (state, dir) = state();
        // No PC user/memory source initially.
        reconcile(&state);
        assert!(merge_incoming(&state, "phone-a", &op("user", "# USER\n\n- 이름: 민수", 1, "op-user")));
        assert_eq!(reconcile(&state)["user"], "# USER\n\n- 이름: 민수");
        state.store.put(crate::kinds::infrastructure::OWNER_PROFILE, &json!({"id":"global","name":"PC이름"})).unwrap();
        assert_eq!(reconcile(&state)["user"], "# USER\n\n- 이름: PC이름");
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
