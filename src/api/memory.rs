use crate::state::AppState;
use axum::{extract::{Path, State},http::StatusCode,response::{IntoResponse,Response},Json};
use serde_json::{json,Value};

/// Resolve a memory citation to its original, checksum-verified transcript.
pub async fn source_message(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.store.source_message(&id) {
        Some(message) => Json(json!({"message":message,"sourceId":id,"immutable":true})).into_response(),
        None => (StatusCode::NOT_FOUND, Json(json!({"error":"원본 대화 근거를 찾을 수 없거나 무결성 검증에 실패했습니다."}))).into_response(),
    }
}

pub async fn memory_transitions(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let Some(memory)=state.store.get(crate::kinds::memory::MEMORY,&id) else{return (StatusCode::NOT_FOUND,Json(json!({"error":"기억 항목을 찾을 수 없습니다."}))).into_response()};
    let (Some(partition),Some(key))=(memory["partitionKey"].as_str(),memory["key"].as_str().or(memory["transitionKey"].as_str())) else{return Json(json!({"memoryId":id,"events":[]})).into_response()};
    let agent=memory[crate::fields::identity::AGENT_ID].as_str().unwrap_or("default");
    Json(json!({"memoryId":id,"events":state.store.memory_transitions(partition,agent,key)})).into_response()
}

pub async fn memory_overview(State(state): State<AppState>) -> Json<Value> {
    let memories = state.store.all(crate::kinds::memory::MEMORY);
    let mut by_type = std::collections::BTreeMap::<String, usize>::new();
    let mut by_source = std::collections::BTreeMap::<String, usize>::new();
    let mut by_status = std::collections::BTreeMap::<String, usize>::new();
    let mut by_scope = std::collections::BTreeMap::<String, usize>::new();
    for memory in &memories {
        for (map, key) in [
            (&mut by_type, memory["type"].as_str().unwrap_or("fact")),
            (&mut by_source, memory["source"].as_str().unwrap_or("owner")),
            (
                &mut by_status,
                memory["status"].as_str().unwrap_or("active"),
            ),
            (&mut by_scope, memory["scope"].as_str().unwrap_or("shared")),
        ] {
            *map.entry(key.to_string()).or_default() += 1;
        }
    }
    let jobs=state.store.all(crate::kinds::job::JOB).into_iter().filter(|job|job["kind"]=="learn").take(50).map(|job|json!({"id":job["id"],"status":job["status"],"sessionId":job["input"][crate::fields::identity::SESSION_ID],"agentId":job["input"][crate::fields::identity::AGENT_ID],"result":job["result"],"error":job["error"],"throughMessageId":job["input"]["throughMessageId"],"queuedAt":job["queuedAt"],"finishedAt":job["finishedAt"]})).collect::<Vec<_>>();
    let drafts = state
        .store
        .all(crate::kinds::agent::SKILL)
        .into_iter()
        .filter(|skill| {
            skill["source"] == "learn" && skill["enabled"] == false && skill["status"] == "draft"
        })
        .take(20)
        .collect::<Vec<_>>();
    let path = state.config.db_path();
    let path = if path.is_absolute() {
        path
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    Json(
        json!({"total":memories.len(),"path":path,"table":"records (kind=memory)","byType":by_type,"bySource":by_source,"byStatus":by_status,"scopes":by_scope,"byScope":by_scope,
        "learningJobs":jobs,"checkpoints":state.store.all(crate::kinds::learning::LEARNING_CHECKPOINT).into_iter().take(50).collect::<Vec<_>>(),
        "feedback":state.store.all(crate::kinds::learning::LEARNING_FEEDBACK).into_iter().take(30).collect::<Vec<_>>(),"toolReliability":state.store.all(crate::kinds::infrastructure::TOOL_STAT),"draftSkills":drafts,
        "executionLadder":crate::addons::ladder::stats_overview(&state.store),
        "learning":crate::addons::promotion::learning_overview(&state.store),
        "capabilities":{"storage":"SQLite WAL with SHA-256 verified message source archive","archivedMessageCount":state.store.archived_message_count(),"retrieval":"local embedding and Korean-aware lexical fusion with lexical fallback; optional adaptive local cross-encoder","evidence":"exact source quotes, successful tool provenance, source archive at /api/memory/sources/:id","corrections":"scoped stable keys with superseded links, source-time bounds, and exact change evidence quotes","modelWeightTraining":false,"automaticSkillActivation":true},
        "updatedAt":chrono::Utc::now().to_rfc3339()}),
    )
}

/// Batch review of promotion candidates from the memory screen.
pub async fn learning_review(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let ids: Vec<String> = body["ids"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if ids.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({"error":"검토할 항목 ID가 필요합니다."}))).into_response();
    }
    // Missing/unknown decision is never an approval.
    let approve = match body["decision"].as_str() {
        Some("approve") => true,
        Some("reject") => false,
        _ => return (StatusCode::BAD_REQUEST, Json(json!({"error":"decision은 approve 또는 reject여야 합니다."}))).into_response(),
    };
    Json(crate::addons::promotion::batch_review(
        &state.store,
        &ids,
        approve,
        &body["evidence"],
    ))
    .into_response()
}

/// Roll back a promoted skill to inactive provisional.
pub async fn learning_rollback(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let Some(id) = body["skillId"].as_str() else {
        return (StatusCode::BAD_REQUEST, Json(json!({"error":"skillId가 필요합니다."}))).into_response();
    };
    match crate::addons::promotion::rollback_skill(&state.store, id) {
        Ok(result) => Json(result).into_response(),
        Err(error) => (StatusCode::NOT_FOUND, Json(json!({"error":error}))).into_response(),
    }
}

/// Record a counterexample against a pattern (demotes after repetition).
pub async fn pattern_counterexample(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let link = body["evidenceLink"].as_str().unwrap_or("user-correction");
    match crate::addons::promotion::pattern_counterexample(&state.store, &id, link) {
        Ok(result) => Json(result).into_response(),
        Err(error) => (StatusCode::NOT_FOUND, Json(json!({"error":error}))).into_response(),
    }
}

/// Reconfirm a pattern with fresh evidence.
pub async fn pattern_confirm(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let link = body["evidenceLink"].as_str().unwrap_or("user-confirmation");
    match crate::addons::promotion::pattern_confirm(&state.store, &id, link) {
        Ok(result) => Json(result).into_response(),
        Err(error) => (StatusCode::NOT_FOUND, Json(json!({"error":error}))).into_response(),
    }
}
