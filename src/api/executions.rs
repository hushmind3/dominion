use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use dominion_core::run_event::{RunEventPage,RunEventRef};
use serde_json::{json, Value};

#[derive(Deserialize, Default)]
pub struct Page {
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

/// Executions are engine-owned audit records. Clients may read and cancel
/// them, never create or overwrite status/evidence. The list is bounded by
/// default because individual execution records include large evidence blobs.
pub async fn list(State(state): State<AppState>, Query(page): Query<Page>) -> Response {
    let limit = page.limit.unwrap_or(200).clamp(1, 1000);
    let offset = page.offset.unwrap_or(0);
    match state.store.execution_overview(limit,offset) {
        Ok(items) => Json(json!(items)).into_response(),
        Err(error) => {
            state.store.audit("execution.overview_query_failed",json!({"error":error}));
            (StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error":"실행 목록을 읽지 못했습니다."}))).into_response()
        }
    }
}

pub async fn one(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.store.get(crate::kinds::execution::EXECUTION, &id) {
        Some(mut execution) => {
            if let Some(tree)=execution["budgetBinding"]["treeId"].as_str().and_then(|id|state.store.get(crate::kinds::budget::BUDGET_TREE,id)){
                execution["hierarchicalBudget"]=tree;
            }
            Json(execution).into_response()
        },
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "실행 기록을 찾을 수 없습니다." })),
        )
            .into_response(),
    }
}


/// Inspect only the requested run's persisted decisions and algorithm usage.
pub async fn decisions(State(state):State<AppState>,Path(id):Path<String>)->Response {
    if state.store.get(crate::kinds::execution::EXECUTION,&id).is_none(){
        return (StatusCode::NOT_FOUND,Json(json!({"error":"실행 기록을 찾을 수 없습니다."}))).into_response();
    }
    match state.store.algorithm_usages_for_execution(&id){
        Ok(usages)=>Json(json!({"executionId":id,"strategyDecision":state.store.get(crate::kinds::improvement::STRATEGY_DECISION,&id),"algorithmUsages":usages})).into_response(),
        Err(_)=>(StatusCode::INTERNAL_SERVER_ERROR,Json(json!({"error":"알고리즘 사용 기록 조회 실패"}))).into_response()
    }
}

#[derive(Deserialize,Default)]
pub struct EventCursor {
    pub after:Option<u64>,
    pub limit:Option<usize>,
}

fn event_timestamp_utc(value:&str)->Option<chrono::DateTime<chrono::Utc>>{
    chrono::DateTime::parse_from_rfc3339(value)
        .ok().map(|date|date.with_timezone(&chrono::Utc))
        .or_else(||chrono::NaiveDateTime::parse_from_str(value,"%Y-%m-%d %H:%M:%S")
            .ok().map(|date|date.and_utc()))
}

fn run_history_truncated(
    after:u64,earliest:Option<u64>,oldest_created_at:Option<&str>,run_started_at:Option<&str>
)->bool{
    if !earliest.is_some_and(|first|after<first.saturating_sub(1)){return false;}
    // The global event journal is shared by every run. An unrelated pruned
    // event does not mean a *newly created* run has missing evidence.
    match (oldest_created_at.and_then(event_timestamp_utc),
           run_started_at.and_then(event_timestamp_utc)) {
        (Some(oldest),Some(started)) if started>=oldest =>false,
        _=>true,
    }
}

/// Reconnect-safe native run timeline. Never substitute a room ID, task ID or
/// SDK facade ID for the independently recorded execution ID.
pub async fn run_events(
    State(state):State<AppState>,Path(id):Path<String>,Query(cursor):Query<EventCursor>,
)->Response{
    let Some(execution)=state.store.get(crate::kinds::execution::EXECUTION,&id) else {
        return (StatusCode::NOT_FOUND,Json(json!({"error":"실행 기록을 찾을 수 없습니다."}))).into_response();
    };
    let after=cursor.after.unwrap_or(0);
    let current_tail=state.store.last_event_seq();
    let cursor_reset=after>current_tail;
    // A database restore can roll the global sequence backward. Continue
    // from its new beginning instead of returning an empty page forever.
    let effective_after=if cursor_reset{0}else{after};
    let max=cursor.limit.unwrap_or(100).clamp(1,500);
    let mut events=state.bus.replay_run(&id,effective_after,max+1);
    let has_more=events.len()>max;
    events.truncate(max);
    let next_after=events.last().map(|e|e.seq).unwrap_or(effective_after);
    let earliest_available_seq=state.bus.earliest_event_seq();
    let earliest_created_at=state.store.earliest_event_created_at();
    let started=execution["startedAt"].as_str()
        .or_else(||execution["createdAt"].as_str());
    let page=RunEventPage{
        schema_version:RunEventRef::SCHEMA_VERSION,
        execution_id:id,after,next_after,has_more,
        history_truncated:cursor_reset || run_history_truncated(
            effective_after,earliest_available_seq,earliest_created_at.as_deref(),started),
        earliest_available_seq,events
    };
    Json(page).into_response()
}

pub async fn cancel(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let Some(execution) = state.store.get(crate::kinds::execution::EXECUTION, &id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "실행 기록을 찾을 수 없습니다." })),
        )
            .into_response();
    };
    if execution["status"].as_str() != Some("running") {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "error": "실행 중인 기록만 중단할 수 있습니다." })),
        )
            .into_response();
    }
    if let Some(session) = execution[crate::fields::identity::SESSION_ID].as_str() {
        state.cancel_session(session);
    }
    let now = chrono::Utc::now().to_rfc3339();
    match state.store.patch_if(crate::kinds::execution::EXECUTION,
        &id,
        "status",
        &json!("running"),
        &json!({
            "status":"cancelled",
            "phase": crate::engine::run_state::CANCELLED,
            "phaseUpdatedAt": now,
            "reason":"사용자 요청으로 중단",
            "finishedAt": now,
        }),
    ) {
        Some(saved) => {
            state.bus.record(crate::kinds::execution::EXECUTION, &saved);
            Json(saved).into_response()
        }
        None => (
            StatusCode::CONFLICT,
            Json(json!({ "error": "실행 상태가 이미 변경되었습니다." })),
        )
            .into_response(),
    }
}

pub async fn active_executions(State(state): State<AppState>) -> Json<Value> {
    let items = state
        .store
        .all(crate::kinds::execution::EXECUTION)
        .into_iter()
        .filter(|execution| {
            execution.get("status").and_then(|value| value.as_str()) == Some("running")
        })
        .collect::<Vec<_>>();
    Json(json!(items))
}

/// Indexed, execution-scoped receipt query. Never scan the entire operation
/// journal for each live UI invalidation or silently render SQL errors as empty.
pub async fn execution_operations(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Response {
    if state.store.get(crate::kinds::execution::EXECUTION, &id).is_none() {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "실행 기록을 찾을 수 없습니다."})),
        ).into_response();
    }
    match state.store.execution_operations(&id) {
        Ok(items) => Json(json!(items)).into_response(),
        Err(error) => {
            state.store.audit("execution.operations_query_failed", json!({"executionId":id,"error":error}));
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": "도구 실행 기록 조회에 실패했습니다."})),
            ).into_response()
        }
    }
}

pub async fn reconcile_budget(State(state):State<AppState>,Path(id):Path<String>,Json(body):Json<Value>)->Response{
    let Some(execution)=state.store.get(crate::kinds::execution::EXECUTION,&id)else{return (StatusCode::NOT_FOUND,Json(json!({"error":"실행이 없습니다."}))).into_response()};
    let (Some(call),Some(charged),Some(details))=(body["callId"].as_str(),body["charged"].as_u64(),body["details"].as_str())else{
        return (StatusCode::BAD_REQUEST,Json(json!({"error":"callId, charged(계정 단위), details가 필요합니다."}))).into_response();
    };
    match crate::engine::execution_budget::reconcile(&state,&execution,call,charged,details){
        Ok(tree)=>Json(tree).into_response(),Err(error)=>(StatusCode::CONFLICT,Json(json!({"error":error}))).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Config, db::Store, vault::Vault};


    #[test]
    fn global_retention_does_not_report_false_history_gaps_for_new_executions(){
        // Global journal starts at #300 after old unrelated work expired.
        // A new run created after that event still has its full history.
        assert!(!run_history_truncated(0,Some(300),
            Some("2026-11-29 00:00:00"),
            Some("2026-11-30T01:00:00.123Z")));
        assert!(run_history_truncated(0,Some(300),
            Some("2026-11-29 00:00:00"),
            Some("2026-11-28T12:00:00Z")));
        assert!(run_history_truncated(50,Some(300),
            Some("2026-11-29 00:00:00"),
            Some("2026-11-28T12:00:00Z")));
        assert!(!run_history_truncated(299,Some(300),None,None));
        assert!(!run_history_truncated(0,Some(1),None,None));
        assert!(run_history_truncated(0,Some(300),None,None),
            "ambiguous legacy runs must not pretend they have complete evidence");
    }

    #[tokio::test]
    async fn restored_journal_rewinds_stale_run_history_cursors() {
        let dir=std::env::temp_dir().join(format!("dominion-run-cursor-reset-{}",uuid::Uuid::new_v4()));
        let cfg=Config{port:0,data_dir:dir.clone(),web_dir:dir.join("web"),workspace:dir.clone()};
        let state=AppState::new(cfg.clone(),Store::open(&cfg.db_path()).unwrap(),Vault::open(&cfg.key_path()));
        state.store.put(crate::kinds::execution::EXECUTION,&json!({"id":"run","status":"running"})).unwrap();
        state.bus.record(crate::kinds::execution::EXECUTION,&json!({"id":"run","status":"running"}));
        let response=run_events(State(state.clone()),Path("run".into()),
            Query(EventCursor{after:Some(9999),limit:Some(10)})).await;
        assert_eq!(response.status(),StatusCode::OK);
        let bytes=axum::body::to_bytes(response.into_body(),65536).await.unwrap();
        let page:Value=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(page["after"],9999);
        assert_eq!(page["nextAfter"],1);
        assert_eq!(page["historyTruncated"],true);
        assert_eq!(page["events"][0]["runRef"][crate::fields::identity::EXECUTION_ID],"run");
        let _=std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn operation_history_is_scoped_to_one_execution_and_reports_missing_runs() {
        let dir=std::env::temp_dir().join(format!("dominion-operation-view-{}",uuid::Uuid::new_v4()));
        let cfg=Config{port:0,data_dir:dir.clone(),web_dir:dir.join("web"),workspace:dir.clone()};
        let state=AppState::new(cfg.clone(),Store::open(&cfg.db_path()).unwrap(),Vault::open(&cfg.key_path()));
        for run in ["run-a","run-b"] {
            state.store.put(crate::kinds::execution::EXECUTION,&json!({"id":run,"status":"completed"})).unwrap();
            state.store.put(crate::kinds::execution::EXECUTION_OPERATION,&json!({"id":format!("op-{run}"),"runId":run,"opSeq":1,"status":"completed"})).unwrap();
        }
        let response=execution_operations(State(state.clone()),Path("run-a".into())).await;
        assert_eq!(response.status(),StatusCode::OK);
        let body=axum::body::to_bytes(response.into_body(),65536).await.unwrap();
        let records:Vec<Value>=serde_json::from_slice(&body).unwrap();
        assert_eq!(records.len(),1);
        assert_eq!(records[0][crate::fields::identity::RUN_ID],"run-a");
        assert_eq!(execution_operations(State(state.clone()),Path("missing".into())).await.status(),StatusCode::NOT_FOUND);
        let _=std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn decision_view_is_scoped_to_exact_native_execution(){
        let dir=std::env::temp_dir().join(format!("dominion-decision-view-{}",uuid::Uuid::new_v4()));
        let cfg=Config{port:0,data_dir:dir.clone(),web_dir:dir.join("web"),workspace:dir.clone()};
        let state=AppState::new(cfg.clone(),Store::open(&cfg.db_path()).unwrap(),Vault::open(&cfg.key_path()));
        for id in ["a","b"]{
            state.store.put(crate::kinds::execution::EXECUTION,&json!({"id":id})).unwrap();
            state.store.put(crate::kinds::improvement::STRATEGY_DECISION,&json!({"id":id,"selected":format!("bundle:{id}")})).unwrap();
            state.store.put(crate::kinds::improvement::ALGORITHM_USAGE,&json!({"id":format!("usage:{id}"),"executionId":id,"kind":"memory.retrieval"})).unwrap();
        }
        let response=decisions(State(state.clone()),Path("a".into())).await;
        assert_eq!(response.status(),StatusCode::OK);
        let bytes=axum::body::to_bytes(response.into_body(),65536).await.unwrap();
        let view:Value=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(view[crate::fields::identity::EXECUTION_ID],"a");
        assert_eq!(view["strategyDecision"]["selected"],"bundle:a");
        assert_eq!(view["algorithmUsages"].as_array().unwrap().len(),1);
        assert_eq!(view["algorithmUsages"][0][crate::fields::identity::EXECUTION_ID],"a");
        assert_eq!(decisions(State(state.clone()),Path("missing".into())).await.status(),StatusCode::NOT_FOUND);
        drop(state);
        let _=std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn execution_timeline_pages_do_not_leak_other_runs_or_replay_duplicates(){
        let dir=std::env::temp_dir().join(format!("dominion-run-events-{}",uuid::Uuid::new_v4()));
        let cfg=Config{port:0,data_dir:dir.clone(),web_dir:dir.join("web"),workspace:dir.clone()};
        let state=AppState::new(cfg.clone(),Store::open(&cfg.db_path()).unwrap(),
            Vault::open(&cfg.key_path()));
        state.store.put(crate::kinds::execution::EXECUTION,&json!({"id":"exec-a","status":"running"})).unwrap();
        state.store.put(crate::kinds::execution::EXECUTION,&json!({"id":"exec-b","status":"running"})).unwrap();
        state.bus.record(crate::kinds::execution::EXECUTION,&json!({"id":"exec-a","status":"running"}));
        state.bus.record(crate::kinds::execution::EXECUTION,&json!({"id":"exec-b","status":"running"}));
        state.bus.record(crate::kinds::execution::EXECUTION,&json!({"id":"exec-a","status":"completed"}));
        let first=run_events(State(state.clone()),Path("exec-a".into()),
            Query(EventCursor{after:Some(0),limit:Some(1)})).await;
        assert_eq!(first.status(),StatusCode::OK);
        let bytes=axum::body::to_bytes(first.into_body(),1024*1024).await.unwrap();
        let first:Value=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(first["schemaVersion"],1);
        assert_eq!(first["events"].as_array().unwrap().len(),1);
        assert_eq!(first["hasMore"],true);
        assert_eq!(first["events"][0]["runRef"][crate::fields::identity::EXECUTION_ID],"exec-a");
        let cursor=first["nextAfter"].as_u64().unwrap();
        let second=run_events(State(state.clone()),Path("exec-a".into()),
            Query(EventCursor{after:Some(cursor),limit:Some(10)})).await;
        let bytes=axum::body::to_bytes(second.into_body(),1024*1024).await.unwrap();
        let second:Value=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(second["events"].as_array().unwrap().len(),1);
        assert_eq!(second["hasMore"],false);
        assert_eq!(second["events"][0]["seq"],3);
        assert_eq!(second["events"][0]["runRef"]["lifecycle"],"completed");
        assert_eq!(run_events(State(state.clone()),Path("nonexistent".into()),
            Query(EventCursor::default())).await.status(),StatusCode::NOT_FOUND);
        drop(state);
        let _=std::fs::remove_dir_all(dir);
    }
    #[tokio::test]
    async fn execution_cancel_commits_status_and_phase_in_the_same_patch() {
        let dir = std::env::temp_dir().join(format!("dominion-execution-cancel-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let store = Store::open(&config.db_path()).unwrap();
        let vault = Vault::open(&config.key_path());
        let state = AppState::new(config, store, vault);
        state.store.put(crate::kinds::session::SESSION, &json!({"id":"s"}));
        state.store.put(crate::kinds::execution::EXECUTION, &json!({
            "id":"e","sessionId":"s","status":"running","phase":"running",
            "kernelState":{"native":{"id":"unchanged"}}
        }));
        let response = cancel(State(state.clone()), Path("e".into())).await;
        assert_eq!(response.status(), StatusCode::OK);
        let record = state.store.get(crate::kinds::execution::EXECUTION, "e").unwrap();
        assert_eq!(record["status"], "cancelled");
        assert_eq!(record["phase"], "cancelled");
        assert_eq!(record["phaseUpdatedAt"], record["finishedAt"]);
        assert!(record["finishedAt"].is_string());
        assert_eq!(record["kernelState"]["native"]["id"], "unchanged");
        // An in-flight stale phase event must never reopen a cancelled run.
        crate::engine::run_state::apply(&state, "e", "verify");
        let after = state.store.get(crate::kinds::execution::EXECUTION, "e").unwrap();
        assert_eq!(after["status"], "cancelled");
        assert_eq!(after["phase"], "cancelled");
        drop(state);
        let _ = std::fs::remove_dir_all(dir);
    }
}
