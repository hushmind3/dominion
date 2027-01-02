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
        // PC instructions are always authoritative, including when cleared to
        // empty: clearing the owner persona must propagate to phones instead
        // of leaving the last non-empty instruction on the device.
        (
            "soul".into(),
            Some(settings["instructions"].as_str().unwrap_or("").trim().to_string()),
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
            "relay": crate::api::relay::client_config(&state),
            "agents": agents_payload(&state),
        }),
    )
}

/// Active local assistants (persona agents) for the paired phone. The phone
/// uses these instead of bundled placeholder presets; persona text is the
/// agent's own system prompt (already owner-configured on this PC).
pub(crate) fn agents_payload(state: &AppState) -> Vec<Value> {
    let mut agents: Vec<Value> = state
        .store
        .all(crate::kinds::agent::AGENT)
        .into_iter()
        .filter(|agent| agent["enabled"] != false)
        .filter_map(|agent| {
            let id = agent["id"].as_str()?;
            Some(json!({
                "id": id,
                "name": agent["name"].as_str().unwrap_or(id),
                "description": agent["description"].as_str().unwrap_or(""),
                "color": agent["color"].as_str().unwrap_or(""),
                "avatarUrl": agent["avatarUrl"].as_str().unwrap_or(""),
                "aliases": agent["aliases"].clone(),
                "role": agent["role"].as_str().unwrap_or(""),
                "persona": agent["systemPrompt"].as_str().unwrap_or(""),
                "model": agent["model"].as_str().unwrap_or(""),
            }))
        })
        .collect();
    agents.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    agents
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
    fn clearing_pc_soul_propagates_empty_head_over_phone_value() {
        let (state, dir) = state();
        state.store.put(crate::kinds::infrastructure::ASSISTANT_SETTINGS, &json!({"id":"global","enabled":true,"instructions":"PC persona"})).unwrap();
        assert_eq!(reconcile(&state)["soul"], "PC persona");
        assert_eq!(effective_documents(&state)["soul"], "PC persona");
        state.store.put(crate::kinds::infrastructure::ASSISTANT_SETTINGS, &json!({"id":"global","enabled":true,"instructions":""})).unwrap();
        assert_eq!(reconcile(&state)["soul"], "");
        let head = state.store.get(crate::kinds::sync::SYNC_DOC, "soul").unwrap();
        assert_eq!(head["value"], "");
        assert_eq!(head["deviceId"], "pc");
        // A phone edit made before the clear still loses to the newer PC op.
        let lamport = head["lamport"].as_u64().unwrap();
        assert!(!merge_incoming(&state, "phone-a", &op("soul", "stale phone soul", lamport - 1, "op-stale")));
        assert_eq!(reconcile(&state)["soul"], "");
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn agents_payload_exposes_active_persona_agents() {
        let (state, dir) = state();
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"dominion-ainz","name":"아인즈","description":"지배자","systemPrompt":"너는 아인즈다","enabled":true})).unwrap();
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"off","name":"꺼짐","enabled":false})).unwrap();
        let agents = agents_payload(&state);
        assert_eq!(agents.len(), 1);
        assert_eq!(agents[0]["id"], "dominion-ainz");
        assert_eq!(agents[0]["persona"], "너는 아인즈다");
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

    #[test]
    fn memory_phone_upsert_mirrors_to_pc_and_pc_memory_reaches_phone() {
        let (state, dir) = state();
        reconcile_memories(&state);
        let op = json!({"id":"phone-mem-1","text":"비행기 모드에서는 로컬 모델","characterId":"c1","lamport":1,"opId":"op-m1","updatedAt":"2027-01-02T00:00:00Z","deleted":false});
        assert!(merge_memory_op(&state, "phone-a", &op));
        let pc = state.store.get(crate::kinds::memory::MEMORY, "phone:phone-mem-1").unwrap();
        assert_eq!(pc["text"], "비행기 모드에서는 로컬 모델");
        assert!(crate::engine::memory::retrieval_eligible(&pc));
        // stale replay and delete tombstone
        assert!(!merge_memory_op(&state, "phone-a", &op));
        let delete = json!({"id":"phone-mem-1","text":"","characterId":"c1","lamport":2,"opId":"op-m2","updatedAt":"2027-01-02T00:00:01Z","deleted":true});
        assert!(merge_memory_op(&state, "phone-a", &delete));
        let pc = state.store.get(crate::kinds::memory::MEMORY, "phone:phone-mem-1").unwrap();
        assert!(!crate::engine::memory::retrieval_eligible(&pc));
        // PC memory record becomes a live ledger item for the phone.
        state.store.put(crate::kinds::memory::MEMORY, &json!({"id":"pc-mem-1","text":"PC에서 저장한 기억","importance":0.8,"partitionKey":"local","scope":"global"})).unwrap();
        reconcile_memories(&state);
        let head = memory_head(&state, "pc-mem-1").unwrap();
        assert_eq!(head["text"], "PC에서 저장한 기억");
        assert_eq!(head["source"], "pc");
        // PC removes it -> PC tombstone wins.
        state.store.put(crate::kinds::memory::MEMORY, &json!({"id":"pc-mem-1","text":"PC에서 저장한 기억","status":"deleted"})).unwrap();
        reconcile_memories(&state);
        assert_eq!(memory_head(&state, "pc-mem-1").unwrap()["deleted"], true);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

}

// ---------------------------------------------------------------------------
// Structured phone memories: bidirectional LWW-element-set mirror.
// PC MEMORY records stay the PC-side source for PC-originated items; phone
// items are mirrored as `phone:<id>` records so the PC model can recall them.
// ---------------------------------------------------------------------------

fn memory_limit() -> usize { 1200 }
fn memory_items_cap() -> usize { 300 }

fn memory_meta(state: &AppState) -> u64 {
    state.store.get(crate::kinds::sync::SYNC_MEMORY_META, "meta")
        .and_then(|record| record["lamport"].as_u64()).unwrap_or(0)
}

fn save_memory_meta(state: &AppState, lamport: u64) {
    let _ = state.store.put(crate::kinds::sync::SYNC_MEMORY_META, &json!({"id":"meta","lamport":lamport}));
}

fn memory_head(state: &AppState, id: &str) -> Option<Value> {
    state.store.get(crate::kinds::sync::SYNC_MEMORY, id)
}

/// Mirrors a phone memory change into the PC MEMORY store. A PC-originated
/// item is updated in place (so PC retrieval reflects the phone edit);
/// otherwise a `phone:<id>` mirror record is written. Returns true when an
/// existing PC record was updated in place.
fn mirror_phone_memory(state: &AppState, id: &str, text: &str, deleted: bool) -> bool {
    let now = timestamp();
    if let Some(mut record) = state.store.get(crate::kinds::memory::MEMORY, id) {
        record["text"] = json!(text);
        record["updatedAt"] = json!(now);
        record["source"] = json!("phone");
        if let Some(object) = record.as_object_mut() {
            if deleted { object.insert("status".into(), json!("deleted")); }
            else { object.remove("status"); }
        }
        let _ = state.store.put(crate::kinds::memory::MEMORY, &record);
        return true;
    }
    let pc_id = format!("phone:{id}");
    let record = if deleted {
        json!({"id": pc_id, "text": text, "status": "deleted", "source": "phone", "updatedAt": now})
    } else {
        json!({
            "id": pc_id, "text": text, "importance": 0.72, "partitionKey": "local",
            "scope": "global", "source": "phone", "type": "fact", "sourcePhoneId": id,
            "createdAt": now, "updatedAt": now
        })
    };
    let _ = state.store.put(crate::kinds::memory::MEMORY, &record);
    false
}

#[allow(clippy::too_many_arguments)]
fn record_memory_op(
    state: &AppState, id: &str, text: &str, character_id: &str, deleted: bool,
    lamport: u64, device: &str, op_id: &str, updated_at: &str, source: &str,
    pc_source: Option<&str>,
) -> Value {
    let max = memory_meta(state).max(lamport);
    save_memory_meta(state, max);
    let mut head = json!({
        "id": id, "text": text, "characterId": character_id, "deleted": deleted,
        "lamport": lamport, "deviceId": device, "opId": op_id,
        "updatedAt": updated_at, "source": source
    });
    if let Some(pc) = pc_source {
        head["pcSource"] = json!(pc);
    }
    let _ = state.store.put(crate::kinds::sync::SYNC_MEMORY, &head);
    head
}

/// Reconcile PC MEMORY records into the memory ledger. A ledger item is
/// PC-linked when it carries `pcSource` (the PC record text it was synced
/// from); PC text changes or removals then produce fresh PC ops.
pub(crate) fn reconcile_memories(state: &AppState) {
    let mut pc_items: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    for record in state.store.all(crate::kinds::memory::MEMORY) {
        let Some(id) = record["id"].as_str() else { continue };
        if id.starts_with("phone:") { continue; }
        if record["format"].as_str() == Some("markdown") { continue; }
        if !crate::engine::memory::retrieval_eligible(&record) { continue; }
        let text = record["text"].as_str().unwrap_or("").trim();
        if text.is_empty() || text.chars().count() > memory_limit()
            || crate::engine::memory::contains_secret(text) { continue; }
        pc_items.insert(id.to_string(), text.to_string());
    }
    let mut lamport = memory_meta(state);
    let now = timestamp();
    for head in state.store.all(crate::kinds::sync::SYNC_MEMORY) {
        let Some(id) = head["id"].as_str() else { continue };
        let Some(pc_source) = head["pcSource"].as_str().map(str::to_string) else { continue };
        let was_deleted = head["deleted"].as_bool().unwrap_or(false);
        let Some(text) = pc_items.remove(id) else {
            if !was_deleted {
                lamport += 1;
                let op_id = uuid::Uuid::new_v4().to_string();
                let previous = head["text"].as_str().unwrap_or("");
                record_memory_op(state, id, previous, "", true, lamport, "pc", &op_id, &now, "pc", None);
            }
            continue;
        };
        if was_deleted || pc_source != text {
            lamport += 1;
            let op_id = uuid::Uuid::new_v4().to_string();
            record_memory_op(state, id, &text, "", false, lamport, "pc", &op_id, &now, "pc", Some(&text));
        }
    }
    for (id, text) in pc_items {
        lamport += 1;
        let op_id = uuid::Uuid::new_v4().to_string();
        record_memory_op(state, &id, &text, "", false, lamport, "pc", &op_id, &now, "pc", Some(&text));
    }
}

pub(crate) fn merge_memory_op(state: &AppState, device: &str, candidate: &Value) -> bool {
    let Some(id) = candidate["id"].as_str().filter(|id| !id.is_empty() && id.len() <= 96 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b':' || b == b'.')) else { return false; };
    if id.starts_with("phone:") || device.is_empty() || device == "pc" { return false; }
    let text = candidate["text"].as_str().unwrap_or("");
    if text.chars().count() > memory_limit() || text.contains('\0') { return false; }
    let deleted = candidate["deleted"].as_bool().unwrap_or(false);
    if !deleted && text.trim().is_empty() { return false; }
    let character_id: String = candidate["characterId"].as_str().unwrap_or("").chars().take(80).collect();
    let Some(lamport) = candidate["lamport"].as_u64().filter(|v| *v >= 1) else { return false; };
    let Some(op_id) = candidate["opId"].as_str().filter(|id| !id.is_empty() && id.len() <= 80 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')) else { return false; };
    let updated_at = candidate["updatedAt"].as_str().filter(|v| v.len() <= 64).unwrap_or("");
    let probe = json!({"lamport": lamport, "deviceId": device, "opId": op_id});
    if let Some(head) = memory_head(state, id) {
        if tuple(&probe) <= tuple(&head) { return false; }
    }
    let updated_pc_record = mirror_phone_memory(state, id, text, deleted);
    // A phone edit that wins over a PC-originated record is written back into
    // that PC record; record the PC source as the new text so reconcile does
    // not immediately bounce a PC op back over the phone edit.
    let pc_source = (updated_pc_record && !deleted).then_some(text);
    record_memory_op(state, id, text, &character_id, deleted, lamport, device, op_id, updated_at, "phone", pc_source);
    true
}

/// `POST /v1/pc/memories/sync` — push phone memory edits/deletions, receive
/// live merged items and tombstoned ids. Bearer-authenticated paired endpoint.
pub async fn memory_sync(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let mut device = match authorize_engine(&state, &headers) {
        Ok(device) => device,
        Err(response) => return response,
    };
    let device_id = device["device_id"].as_str().unwrap_or("").to_string();
    reconcile_memories(&state);
    if let Some(items) = body["items"].as_array() {
        if items.len() > 300 { return error_json(StatusCode::PAYLOAD_TOO_LARGE, "too_many_ops"); }
        for item in items { merge_memory_op(&state, &device_id, item); }
    }
    reconcile_memories(&state);
    let mut live: Vec<Value> = Vec::new();
    let mut deleted_ids: Vec<Value> = Vec::new();
    for head in state.store.all(crate::kinds::sync::SYNC_MEMORY) {
        if head["deleted"].as_bool() == Some(true) {
            if let Some(id) = head["id"].as_str() { deleted_ids.push(json!(id)); }
            continue;
        }
        live.push(json!({
            "id": head["id"], "text": head["text"], "characterId": head["characterId"],
            "lamport": head["lamport"], "deviceId": head["deviceId"], "opId": head["opId"],
            "updatedAt": head["updatedAt"], "source": head["source"],
        }));
    }
    live.sort_by_key(|item| item["lamport"].as_u64().unwrap_or(0));
    if live.len() > memory_items_cap() { live = live.split_off(live.len() - memory_items_cap()); }
    touch_device(&state, &mut device);
    json_response(StatusCode::OK, json!({
        "lamport": memory_meta(&state),
        "items": live,
        "deletedIds": deleted_ids,
    }))
}

#[cfg(test)]
mod memory_tests {
    use super::*;
    use crate::config::Config;

    fn test_state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-memory-sync-{}", uuid::Uuid::new_v4()));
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

    #[test]
    fn phone_edit_of_pc_memory_updates_pc_record_without_ping_pong() {
        let (state, dir) = test_state();
        state.store.put(crate::kinds::memory::MEMORY, &json!({
            "id":"pc-mem-2","text":"PC 원본 기억","importance":0.8,"partitionKey":"local","scope":"global"
        })).unwrap();
        reconcile_memories(&state);
        let first = memory_head(&state, "pc-mem-2").unwrap();
        assert_eq!(first["source"], "pc");
        assert_eq!(first["pcSource"], "PC 원본 기억");
        let lamport = first["lamport"].as_u64().unwrap();
        let edit = json!({"id":"pc-mem-2","text":"폰에서 고친 기억","characterId":"preset_my_id","lamport":lamport+1,"opId":"op-edit","updatedAt":"2027-01-02T00:00:00Z","deleted":false});
        assert!(merge_memory_op(&state, "phone-a", &edit));
        let head = memory_head(&state, "pc-mem-2").unwrap();
        assert_eq!(head["source"], "phone");
        assert_eq!(head["text"], "폰에서 고친 기억");
        assert_eq!(head["pcSource"], "폰에서 고친 기억");
        let pc_record = state.store.get(crate::kinds::memory::MEMORY, "pc-mem-2").unwrap();
        assert_eq!(pc_record["text"], "폰에서 고친 기억");
        assert!(crate::engine::memory::retrieval_eligible(&pc_record));
        // Reconcile must not bounce a PC op back over the winning phone edit.
        let before = state.store.all(crate::kinds::sync::SYNC_MEMORY).len();
        reconcile_memories(&state);
        let head = memory_head(&state, "pc-mem-2").unwrap();
        assert_eq!(head["text"], "폰에서 고친 기억");
        assert_eq!(head["source"], "phone");
        assert_eq!(head["lamport"], json!(lamport + 1));
        assert_eq!(state.store.all(crate::kinds::sync::SYNC_MEMORY).len(), before);
        // A later PC-side text change becomes a fresh PC op that wins.
        let mut pc_record = state.store.get(crate::kinds::memory::MEMORY, "pc-mem-2").unwrap();
        pc_record["text"] = json!("PC에서 다시 고침");
        state.store.put(crate::kinds::memory::MEMORY, &pc_record).unwrap();
        reconcile_memories(&state);
        let head = memory_head(&state, "pc-mem-2").unwrap();
        assert_eq!(head["text"], "PC에서 다시 고침");
        assert_eq!(head["source"], "pc");
        assert_eq!(head["lamport"], json!(lamport + 2));
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn phone_delete_of_pc_memory_marks_pc_record_deleted() {
        let (state, dir) = test_state();
        state.store.put(crate::kinds::memory::MEMORY, &json!({
            "id":"pc-mem-3","text":"지울 기억","importance":0.8,"partitionKey":"local","scope":"global"
        })).unwrap();
        reconcile_memories(&state);
        let lamport = memory_head(&state, "pc-mem-3").unwrap()["lamport"].as_u64().unwrap();
        let delete = json!({"id":"pc-mem-3","text":"","characterId":"","lamport":lamport+1,"opId":"op-del","updatedAt":"2027-01-02T00:00:00Z","deleted":true});
        assert!(merge_memory_op(&state, "phone-a", &delete));
        let pc_record = state.store.get(crate::kinds::memory::MEMORY, "pc-mem-3").unwrap();
        assert!(!crate::engine::memory::retrieval_eligible(&pc_record));
        assert!(state.store.get(crate::kinds::memory::MEMORY, "phone:pc-mem-3").is_none());
        reconcile_memories(&state);
        let head = memory_head(&state, "pc-mem-3").unwrap();
        assert_eq!(head["deleted"], true);
        assert_eq!(head["source"], "phone");
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
