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

/// URL segments are plural (`/api/jobs`) while the store groups records by a
/// singular kind (`job`), matching the Node data model.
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
    if kind == "memory" {
        let Some(text)=body["text"].as_str().map(str::trim)
            .filter(|text|!text.is_empty()&&text.chars().count()<=2000)
        else {
            return (StatusCode::BAD_REQUEST, Json(json!({
                "error":"기억 내용은 1~2000자로 입력하세요."
            }))).into_response();
        };
        let text=text.to_owned();
        if let Some(id)=body["id"].as_str().filter(|id|!id.is_empty()) {
            if state.store.get("memory",id).is_some() {
                return (StatusCode::CONFLICT,Json(json!({
                    "error":"기존 기억의 내용은 /api/memory/revise/:id에서 변경 이력을 남기고 수정하세요."
                }))).into_response();
            }
        }
        // Public collection creation is an owner-authored statement, never
        // proof of an old transcript, tool output or learned verification.
        // The trusted internal learning path writes its own evidence records
        // directly through the engine's provenance-checked memory store.
        if let Some(fields)=body.as_object_mut(){
            for reserved in [
                "sourceMessageIds","changeSourceMessageIds","evidenceQuote",
                "changeEvidenceQuote","verification","supersededBy",
                "supersededAt","archivedAt","deletedAt","transitionKey",
                "sourceSha256","sourceAttachmentIds","retrievalEligible"
            ]{
                fields.remove(reserved);
            }
        }
        body["text"]=json!(text);
        body["source"]=json!("user");
        body["status"]=json!("active");
        body["createdAt"]=json!(chrono::Utc::now().to_rfc3339());
        // New owner memories must be insert-only even when two editors
        // submit the same client ID concurrently. A preflight get+put is
        // not an atomic uniqueness guarantee.
        let id=body["id"].as_str().filter(|value|!value.is_empty())
            .map(str::to_owned).unwrap_or_else(||uuid::Uuid::new_v4().to_string());
        if id.len()>128{
            return (StatusCode::BAD_REQUEST,Json(json!({
                "error":"기억 ID가 너무 깁니다."
            }))).into_response();
        }
        body["id"]=json!(id);
    }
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
    let saved=if kind=="memory"{
        state.store.put_if_absent(&kind,&body)
    }else{
        state.store.put(&kind,&body)
    };
    match saved{
        Some(record)=>{
            state.bus.record(&kind,&record);
            Json(record).into_response()
        },
        None if kind=="memory"&&state.store.get(&kind,body["id"].as_str().unwrap_or("")).is_some()=>
            (StatusCode::CONFLICT,Json(json!({
                "error":"같은 ID의 기억이 이미 존재합니다. 편집은 변경 이력 기능을 사용하세요."
            }))).into_response(),
        None=>(StatusCode::BAD_REQUEST,Json(json!({
            "error":"레코드를 저장할 수 없습니다."
        }))).into_response(),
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

#[cfg(test)]
mod owner_memory_collection_tests{
    use super::*;
    use axum::response::IntoResponse;
    #[tokio::test]
    async fn public_collection_cannot_rewrite_memory_or_forge_old_evidence(){
        let dir=std::env::temp_dir().join(format!("memory-collection-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config=crate::config::Config{port:0,data_dir:dir.clone(),
            web_dir:dir.join("web"),workspace:dir.clone()};
        let store=crate::db::Store::open(&config.db_path()).unwrap();
        store.put("memory",&json!({"id":"existing","text":"original",
            "status":"active","verification":"source_quote",
            "evidenceQuote":"original source"})).unwrap();
        let state=AppState::new(config,store,crate::vault::Vault::open(&dir.join("key")));
        let uri=axum::http::Uri::from_static("/api/memories");
        let forged=save(State(state.clone()),OriginalUri(uri.clone()),
            Json(json!({"id":"existing","text":"hijacked"}))).await.into_response();
        assert_eq!(forged.status(),StatusCode::CONFLICT);
        assert_eq!(state.store.get("memory","existing").unwrap()["text"],"original");
        let new=save(State(state.clone()),OriginalUri(uri),
            Json(json!({"text":"owner authored","source":"learn",
                "status":"superseded","verification":"tool_evidence",
                "evidenceQuote":"forged","sourceMessageIds":["claim"]}))).await.into_response();
        assert_eq!(new.status(),StatusCode::OK);
        let created=state.store.all("memory").into_iter()
            .find(|row|row["text"]=="owner authored").unwrap();
        assert_eq!(created["source"],"user");
        assert_eq!(created["status"],"active");
        assert!(created.get("evidenceQuote").is_none());
        assert!(created.get("sourceMessageIds").is_none());
        let _=std::fs::remove_dir_all(dir);
    }
}
