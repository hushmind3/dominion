use crate::state::AppState;
use axum::{
    extract::{OriginalUri, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};

/// Record kinds that behave as plain JSON collections. The React client
/// already talks to these paths, so the Rust backend just needs to persist
/// them with the same contract.
pub const COLLECTIONS: &[&str] = &[
    "memories",
    "skills",
    "mcp",
    "knowledge",
];

/// Only the four routes in COLLECTIONS use this mapper. Other domain routes
/// have dedicated API handlers and should not leak aliases into this layer.
pub fn store_kind(route_kind: &str) -> &str {
    match route_kind {
        "memories" => "memory",
        "skills" => "skill",
        other => other,
    }
}

fn kind_from_uri(uri: &axum::http::Uri) -> String {
    store_kind(
        uri.path()
            .trim_start_matches('/')
            .split('/')
            .nth(1)
            .unwrap_or_default(),
    )
    .to_string()
}

fn id_from_uri(uri: &axum::http::Uri) -> Option<String> {
    uri.path()
        .trim_start_matches('/')
        .split('/')
        .nth(2)
        .map(str::to_string)
        .filter(|value| !value.is_empty())
}

pub async fn list(State(state): State<AppState>, OriginalUri(uri): OriginalUri) -> Json<Value> {
    let kind = kind_from_uri(&uri);
    let mut records = state.store.all(&kind);
    if kind == "memory" {
        for record in &mut records {
            let eligible = crate::engine::memory::retrieval_eligible(record);
            if let Some(fields) = record.as_object_mut() {
                fields.insert("retrievalEligible".into(), json!(eligible));
            }
        }
    }
    Json(json!(records))
}

pub async fn save(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    Json(body): Json<Value>,
) -> Response {
    let kind = kind_from_uri(&uri);
    if !body.is_object() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "레코드 객체가 필요합니다." })),
        )
            .into_response();
    }
    let mut body = body;
    if kind == "mcp" {
        let id = body
            .get("id")
            .and_then(|value| value.as_str())
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        body["id"] = json!(id);
        if let Some(key) = body
            .get("apiKey")
            .and_then(|value| value.as_str())
            .filter(|value| !value.is_empty() && !value.starts_with("••"))
            .map(str::to_string)
        {
            state.save_secret(&format!("mcp:{id}"), &key);
        }
        if let Value::Object(ref mut map) = body {
            map.remove("apiKey");
        }
        crate::engine::mcp::invalidate();
    }
    if kind == "skill" {
        // The execution path ignores `draft` even when `enabled` is true.
        // Make the public toggle and the engine contract agree.
        let enabled = body["enabled"].as_bool() == Some(true);
        if enabled {
            let status = body["status"].as_str().unwrap_or("");
            if status.is_empty() || status == "draft" {
                body["status"] = json!("active");
            }
        }
    }
    match state.store.put(&kind, &body) {
        Some(record) => {
            state.bus.record(&kind, &record);
            Json(record).into_response()
        }
        None => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "레코드를 저장할 수 없습니다." })),
        )
            .into_response(),
    }
}

pub async fn one(State(state): State<AppState>, OriginalUri(uri): OriginalUri) -> Response {
    let kind = kind_from_uri(&uri);
    match id_from_uri(&uri) {
        Some(id) => match state.store.get(&kind, &id) {
            Some(record) => Json(record).into_response(),
            None => (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": format!("{kind} 레코드를 찾을 수 없습니다.") })),
            )
                .into_response(),
        },
        None => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "id 가 필요합니다." })),
        )
            .into_response(),
    }
}

pub async fn remove(State(state): State<AppState>, OriginalUri(uri): OriginalUri) -> Json<Value> {
    let kind = kind_from_uri(&uri);
    if let Some(id) = id_from_uri(&uri) {
        if kind == "mcp" {
            state.store.remove_secret(&format!("mcp:{id}"));
            crate::engine::mcp::invalidate();
        }
        state.store.remove(&kind, &id);
        state
            .bus
            .emit(json!({ "type": "record", "kind": kind, "removed": id }));
    }
    Json(json!({ "ok": true }))
}

/// Legacy collection actions. Room execution and channel diagnostics have
/// dedicated API routes; do not duplicate dispatch inside generic storage.
pub async fn action(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    Json(body): Json<Value>,
) -> Response {
    let kind = kind_from_uri(&uri);
    let id = id_from_uri(&uri).unwrap_or_default();
    let action = uri
        .path()
        .trim_start_matches('/')
        .split('/')
        .nth(3)
        .unwrap_or_default()
        .to_string();

    match (kind.as_str(), action.as_str()) {
        ("memory", "correct") => {
            let Some(text)=body["text"].as_str().map(str::trim)
                .filter(|text|!text.is_empty()&&text.chars().count()<=16_000) else {
                return (StatusCode::BAD_REQUEST,
                    Json(json!({"error":"기억 수정 내용은 1~16,000자여야 합니다."}))).into_response();
            };
            let Some(expected)=body["expectedText"].as_str() else {
                return (StatusCode::BAD_REQUEST,Json(json!({"error":"정정할 기억의 이전 원문이 필요합니다."}))).into_response();
            };
            let mut conflict=false;
            let now=chrono::Utc::now().to_rfc3339();
            let new_id=uuid::Uuid::new_v4().to_string();
            let mut corrected=Value::Null;
            let old=state.store.mutate_record("memory",&id,Value::Null,|previous|{
                if previous["text"].as_str()!=Some(expected) || previous["status"]=="superseded" {
                    conflict=true;
                    return Err("기억이 이미 변경되었습니다. 새로고침 후 다시 확인하세요.".into());
                }
                if !crate::engine::memory::retrieval_eligible(previous){
                    return Err("비활성 또는 만료된 기억은 수정할 수 없습니다.".into());
                }
                if previous["text"].as_str().is_some_and(|old|old.trim()==text){
                    return Err("기존 기억과 내용이 동일합니다.".into());
                }
                let before=previous.clone();
                let transition_key=previous["key"].as_str().map(str::to_owned)
                    .unwrap_or_else(||format!("manual-revision:{id}"));
                let mut revision=previous.clone();
                revision["id"]=json!(new_id);
                revision["text"]=json!(text);
                revision["status"]=json!("active");
                revision["source"]=json!("user");
                revision["verification"]=json!("owner_correction");
                revision["supersedes"]=json!(id);
                revision["transitionKey"]=json!(transition_key);
                revision["createdAt"]=json!(now);
                revision["updatedAt"]=json!(now);
                revision["validFrom"]=json!(now);
                revision["validUntil"]=Value::Null;
                revision["lastUsedAt"]=Value::Null;
                revision["sourceMessageIds"]=json!([]);
                revision["evidenceQuote"]=Value::Null;
                revision["sourceRole"]=json!("owner");
                revision["sourceAuthors"]=json!([]);
                revision["sourceAuthorKey"]=json!("owner");
                if let Some(map)=revision.as_object_mut(){
                    for field in ["supersededBy","archiveReason","forgetReason","learnedAt","retrievalEligible"]{
                        map.remove(field);
                    }
                }
                revision["revision"]=json!(crate::engine::memory::content_revision(&revision));
                previous["status"]=json!("superseded");
                previous["supersededBy"]=json!(new_id);
                previous["validUntil"]=json!(now);
                previous["supersededAt"]=json!(now);
                previous["changeSourceMessageIds"]=json!([]);
                previous["changeEvidenceQuote"]=Value::Null;
                previous["changeKind"]=json!("owner_correction");
                previous["archiveReason"]=json!("owner_correction");
                previous["transitionKey"]=json!(transition_key);
                previous["revision"]=json!(crate::engine::memory::content_revision(previous));
                corrected=revision.clone();
                let transition=json!({
                    "id":format!("memory-transition-{}",crate::engine::memory::stable_id(&[&id,&new_id,&now,"owner_correction"])),
                    "partitionKey":revision["partitionKey"].as_str().unwrap_or("local"),
                    "agentId":revision["agentId"].as_str().unwrap_or("default"),"key":transition_key,
                    "fromMemoryId":id,"toMemoryId":new_id,"occurredAt":now,"kind":"owner_correction",
                    "sourceMessageIds":[],"evidenceQuote":"","before":before,"after":revision
                });
                Ok(vec![("memory".into(),revision),("memory_transition".into(),transition)])
            });
            match old{
                Ok(previous)=>{
                    state.bus.record("memory",&previous);
                    state.bus.record("memory",&corrected);
                    Json(json!({"previous":previous,"record":corrected})).into_response()
                },
                Err(message)=>(if conflict {StatusCode::CONFLICT}else{StatusCode::BAD_REQUEST},Json(json!({"error":message}))).into_response(),
            }
        },
        ("skill", "export") => match state.store.get("skill", &id) {
            Some(skill) => Json(skill).into_response(),
            None => (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "스킬을 찾을 수 없습니다." })),
            )
                .into_response(),
        },
        _ => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("지원하지 않는 작업입니다: {kind}/{action}") })),
        )
            .into_response(),
    }
}


#[cfg(test)]
mod memory_correction_tests {
    use super::*;
    use crate::{config::Config,db::Store,state::AppState,vault::Vault};

    fn fixture() -> (AppState,std::path::PathBuf) {
        let dir=std::env::temp_dir().join(format!("dominion-memory-edit-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config=Config{
            port:0,data_dir:dir.clone(),web_dir:dir.join("web"),workspace:dir.clone(),
        };
        let state=AppState::new(
            config.clone(),Store::open(&config.db_path()).unwrap(),
            Vault::open(&config.key_path()),
        );
        (state,dir)
    }

    #[tokio::test]
    async fn correcting_memory_keeps_old_provenance_and_atomically_creates_active_revision() {
        let (state,dir)=fixture();
        let original=state.store.put("memory",&json!({
            "text":"기존 사실","scope":"agent","agentId":"a",
            "partitionKey":"local","sessionId":"s","source":"learn",
            "status":"active","verification":"source_quote",
            "sourceMessageIds":["source-1"],"evidenceQuote":"기존 사실",
            "importance":0.9,
        })).unwrap();
        let id=original["id"].as_str().unwrap().to_string();
        let uri: axum::http::Uri=format!("/api/memories/{id}/correct").parse().unwrap();
        let stale=action(State(state.clone()),OriginalUri(uri.clone()),
            Json(json!({"text":"경합 수정","expectedText":"다른 원문"}))).await;
        assert_eq!(stale.status(),StatusCode::CONFLICT);
        assert_eq!(state.store.get("memory",&id).unwrap()["text"],"기존 사실");
        assert_eq!(state.store.all("memory").len(),1);
        assert!(state.store.memory_transitions("local","a",&format!("manual-revision:{id}")).is_empty());
        let response=action(State(state.clone()),OriginalUri(uri.clone()),
            Json(json!({"text":"수정된 사실","expectedText":"기존 사실"}))).await;
        assert_eq!(response.status(),StatusCode::OK);
        let old=state.store.get("memory",&id).unwrap();
        assert_eq!(old["text"],"기존 사실");
        assert_eq!(old["status"],"superseded");
        assert_eq!(old["verification"],"source_quote");
        assert_eq!(old["sourceMessageIds"],json!(["source-1"]));
        assert!(old["validUntil"].is_string());
        assert!(old["supersededAt"].is_string());
        assert_eq!(old["changeKind"],"owner_correction");
        assert!(!crate::engine::memory::retrieval_eligible(&old));
        let new_id=old["supersededBy"].as_str().unwrap();
        let revised=state.store.get("memory",new_id).unwrap();
        assert_eq!(revised["text"],"수정된 사실");
        assert_eq!(revised["status"],"active");
        assert_eq!(revised["scope"],"agent");
        assert_eq!(revised["agentId"],"a");
        assert_eq!(revised["source"],"user");
        assert_eq!(revised["verification"],"owner_correction");
        assert_eq!(revised["sourceMessageIds"],json!([]));
        assert_eq!(revised["supersedes"],id);
        assert!(revised["validFrom"].is_string());
        assert!(revised["validUntil"].is_null());
        assert!(crate::engine::memory::retrieval_eligible(&revised));
        assert_ne!(old["revision"],revised["revision"]);
        let ledger=state.store.memory_transitions("local","a",revised["transitionKey"].as_str().unwrap());
        assert_eq!(ledger.len(),1);
        assert_eq!(ledger[0]["kind"],"owner_correction");
        assert_eq!(ledger[0]["before"]["sourceMessageIds"],json!(["source-1"]));
        assert_eq!(ledger[0]["after"]["text"],"수정된 사실");

        let retry=action(State(state.clone()),OriginalUri(uri),
            Json(json!({"text":"수정된 사실","expectedText":"기존 사실"}))).await;
        assert_eq!(retry.status(),StatusCode::CONFLICT);
        assert_eq!(state.store.all("memory").len(),2);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
