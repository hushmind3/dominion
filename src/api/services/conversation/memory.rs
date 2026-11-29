use crate::state::AppState;
use axum::{extract::{Path,State},http::StatusCode,response::IntoResponse,Json};
use serde_json::{json,Value};

pub async fn memory_overview(State(state): State<AppState>) -> Json<Value> {
    let memories = state.store.all("memory");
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
    let jobs=state.store.all("job").into_iter().filter(|job|job["kind"]=="learn").take(50).map(|job|json!({"id":job["id"],"status":job["status"],"sessionId":job["input"]["sessionId"],"agentId":job["input"]["agentId"],"result":job["result"],"error":job["error"],"throughMessageId":job["input"]["throughMessageId"],"queuedAt":job["queuedAt"],"finishedAt":job["finishedAt"]})).collect::<Vec<_>>();
    let drafts = state
        .store
        .all("skill")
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
        json!({"total":memories.len(),"archivedSourceMessages":state.store.archived_message_count(),"path":path,"table":"records (kind=memory)","byType":by_type,"bySource":by_source,"byStatus":by_status,"scopes":by_scope,"byScope":by_scope,
        "learningJobs":jobs,"checkpoints":state.store.all("learning_checkpoint").into_iter().take(50).collect::<Vec<_>>(),
        "feedback":state.store.all("learning_feedback").into_iter().take(30).collect::<Vec<_>>(),"toolReliability":state.store.all("tool_stat"),"draftSkills":drafts,
        "capabilities":{"storage":"SQLite WAL","retrieval":"local lexical words and Korean bigrams","evidence":"exact source quotes, successful tool provenance","corrections":"scoped stable keys with superseded history","modelWeightTraining":false,"automaticSkillActivation":false},
        "updatedAt":chrono::Utc::now().to_rfc3339()}),
    )
}

pub async fn source_message(State(state):State<AppState>,Path(id):Path<String>)->impl IntoResponse{
    match state.store.source_message(&id){
        Some(source)=>(StatusCode::OK,Json(json!({"source":source,"immutable":true,"verified":true}))).into_response(),
        None=>(StatusCode::NOT_FOUND,Json(json!({"error":"원본 메시지를 찾을 수 없거나 무결성 검증에 실패했습니다."}))).into_response(),
    }
}

pub async fn memory_transitions(State(state):State<AppState>,Path(id):Path<String>)->impl IntoResponse{
    let Some(memory)=state.store.get("memory",&id)else{return (StatusCode::NOT_FOUND,Json(json!({"error":"기억 항목을 찾을 수 없습니다."}))).into_response()};
    let (Some(partition),Some(key))=(memory["partitionKey"].as_str(),memory["key"].as_str().or(memory["transitionKey"].as_str()))else{return Json(json!({"memoryId":id,"events":[]})).into_response()};
    let agent=memory["agentId"].as_str().unwrap_or("default");
    Json(json!({"memoryId":id,"events":state.store.memory_transitions(partition,agent,key)})).into_response()
}
