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

/// An explicit owner edit creates a new active memory while preserving
/// the original and a durable transition. Source quotes from the old memory
/// are not treated as evidence for the corrected text.
pub async fn revise_memory(
    State(state):State<AppState>,Path(id):Path<String>,Json(body):Json<Value>
)->impl IntoResponse{
    let Some(text)=body["text"].as_str().map(str::trim).filter(|text|!text.is_empty())
        else{return (StatusCode::BAD_REQUEST,Json(json!({"error":"수정한 기억 내용이 필요합니다."}))).into_response();};
    if text.chars().count()>2000{
        return (StatusCode::BAD_REQUEST,Json(json!({"error":"기억 내용은 2000자 이하여야 합니다."}))).into_response();
    }
    let Some(original)=state.store.get("memory",&id)else{
        return (StatusCode::NOT_FOUND,Json(json!({"error":"기억을 찾을 수 없습니다."}))).into_response();
    };
    if !crate::engine::memory::retrieval_eligible(&original){
        return (StatusCode::CONFLICT,Json(json!({"error":"이전·보관된 기억을 다시 활성화하지 않습니다."}))).into_response();
    }
    if original["text"].as_str().is_some_and(|previous|previous.trim()==text){
        return Json(original).into_response();
    }
    let now=chrono::Utc::now().to_rfc3339();
    let key=original["key"].as_str().or(original["transitionKey"].as_str())
        .unwrap_or(&id).to_owned();
    let mut superseded=original.clone();
    let mut current=original.clone();
    let new_id=format!("memory-{}",uuid::Uuid::new_v4());
    superseded["status"]=json!("superseded");
    superseded["supersededBy"]=json!(&new_id);
    superseded["supersededAt"]=json!(&now);
    superseded["validUntil"]=json!(&now);
    superseded["transitionKey"]=json!(&key);
    current["id"]=json!(&new_id);
    current["text"]=json!(text);
    current["status"]=json!("active");
    current["source"]=json!("user");
    current["verification"]=json!("owner_corrected");
    current["sourceMessageIds"]=json!([]);
    current["evidenceQuote"]=Value::Null;
    current["sourceAttachmentIds"]=json!([]);
    current["sourceSha256"]=Value::Null;
    current["changeSourceMessageIds"]=json!([]);
    current["changeEvidenceQuote"]=Value::Null;
    current["changeKind"]=json!("owner_edit");
    current["transitionKey"]=json!(&key);
    current["supersededBy"]=Value::Null;
    current["supersededAt"]=Value::Null;
    current["validUntil"]=Value::Null;
    current["archiveReason"]=Value::Null;
    current["lastUsedAt"]=Value::Null;
    current["uses"]=json!(0);
    current["createdAt"]=json!(&now);
    current["validFrom"]=json!(&now);
    let event=json!({
        "id":format!("memory-transition-{}",uuid::Uuid::new_v4()),
        "partitionKey":original["partitionKey"].as_str().unwrap_or("local"),
        "agentId":original["agentId"].as_str().unwrap_or("default"),
        "key":key,"fromMemoryId":id,"toMemoryId":new_id,
        "occurredAt":now,"kind":"owner_edit",
        "sourceMessageIds":[],"evidenceQuote":"",
        "before":original,"after":current,
    });
    match state.store.revise_memory_if_active(&original,&superseded,&current,&event){
        Ok(true)=>{
            state.bus.record("memory",&superseded);
            state.bus.record("memory",&current);
            state.store.audit("memory.owner_revised",
                json!({"fromMemoryId":id,"toMemoryId":new_id}));
            Json(current).into_response()
        },
        Ok(false)=>(StatusCode::CONFLICT,
            Json(json!({"error":"기억이 다른 작업에서 변경되었습니다. 다시 불러오세요."}))).into_response(),
        Err(_)=>(StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error":"기억 수정과 변경 이력 저장에 실패했습니다."}))).into_response(),
    }
}

pub async fn source_message(State(state):State<AppState>,Path(id):Path<String>)->impl IntoResponse{
    match state.store.source_message(&id){
        Some(source)=>(StatusCode::OK,Json(json!({"source":source,"immutable":true,"verified":true}))).into_response(),
        None=>(StatusCode::NOT_FOUND,Json(json!({"error":"원본 메시지를 찾을 수 없거나 무결성 검증에 실패했습니다."}))).into_response(),
    }
}

#[cfg(test)]
mod owner_revision_tests{
    use super::*;
    use axum::response::IntoResponse;
    #[tokio::test]
    async fn correct_memory_retains_an_immutable_transition_and_source_provenance(){
        let dir=std::env::temp_dir().join(format!("owner-revision-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config=crate::config::Config{port:0,data_dir:dir.clone(),
            web_dir:dir.join("web"),workspace:dir.clone()};
        let store=crate::db::Store::open(&config.db_path()).unwrap();
        store.put("memory",&json!({"id":"old","scope":"agent","agentId":"a",
            "partitionKey":"local","status":"active","key":"language",
            "source":"learn","text":"Python",
            "sourceMessageIds":["old-source"],"evidenceQuote":"old claim"})).unwrap();
        let state=AppState::new(config,store,crate::vault::Vault::open(&dir.join("key")));
        let edited=revise_memory(State(state.clone()),Path("old".into()),
            Json(json!({"text":"Rust"}))).await.into_response();
        assert_eq!(edited.status(),StatusCode::OK);
        let originals=state.store.get("memory","old").unwrap();
        assert_eq!(originals["status"],"superseded");
        let active=state.store.all("memory").into_iter()
            .find(|row|row["text"]=="Rust").expect("active corrected memory");
        assert_eq!(active["verification"],"owner_corrected");
        assert!(active["sourceMessageIds"].as_array().unwrap().is_empty());
        assert!(active["evidenceQuote"].is_null());
        let history=state.store.memory_transitions("local","a","language");
        assert_eq!(history.len(),1);
        assert_eq!(history[0]["before"]["text"],"Python");
        assert_eq!(history[0]["after"]["text"],"Rust");
        let duplicate=revise_memory(State(state.clone()),Path("old".into()),
            Json(json!({"text":"Go"}))).await.into_response();
        assert_eq!(duplicate.status(),StatusCode::CONFLICT);
        let _=std::fs::remove_dir_all(dir);
    }
}

pub async fn memory_transitions(State(state):State<AppState>,Path(id):Path<String>)->impl IntoResponse{
    let Some(memory)=state.store.get("memory",&id)else{return (StatusCode::NOT_FOUND,Json(json!({"error":"기억 항목을 찾을 수 없습니다."}))).into_response()};
    let (Some(partition),Some(key))=(memory["partitionKey"].as_str(),memory["key"].as_str().or(memory["transitionKey"].as_str()))else{return Json(json!({"memoryId":id,"events":[]})).into_response()};
    let agent=memory["agentId"].as_str().unwrap_or("default");
    Json(json!({"memoryId":id,"events":state.store.memory_transitions(partition,agent,key)})).into_response()
}
