use crate::engine;
use crate::state::AppState;
use axum::{extract::{Path,State},http::StatusCode,response::{IntoResponse,Response},Json};
use serde_json::{json,Value};
use super::response::error;

pub async fn list_sessions(State(state): State<AppState>) -> Json<Value> {
    Json(json!(state.store.all(crate::kinds::session::SESSION)))
}

pub async fn create_session(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    // Extension policy is an optional capability attenuation, never an
    // unvalidated arbitrary record copied into session state.
    let extensions=if let Some(policy)=body.get("extensions"){
        match engine::extensions::validate_policy(policy){
            Ok(policy)=>Some(policy),
            Err(message)=>return error(StatusCode::BAD_REQUEST,&message),
        }
    }else{None};
    // New private chats cannot overwrite a bound room/external transcript.
    let mut record = json!({"id":uuid::Uuid::new_v4().to_string(),"title":body["title"].as_str().filter(|title|!title.trim().is_empty()).unwrap_or("새 대화").chars().take(200).collect::<String>(),
        "agentId":body[crate::fields::identity::AGENT_ID].as_str(),"providerId":body[crate::fields::identity::PROVIDER_ID].as_str(),"model":body["model"].as_str(),"archived":false});
    // Autonomous sessions may raise the per-turn wall-clock allowance above
    // the 10-minute ordinary-chat default. Explicit numeric opt-in only;
    // clamped so a typo cannot create an instantly-killed or unbounded turn.
    if let Some(seconds) = body["autoElapsedSeconds"].as_u64() {
        let clamped = seconds.clamp(60, 28_800);
        record["autoElapsedSeconds"] = json!(clamped);
    } else if body.get("autoElapsedSeconds").is_some() {
        return error(StatusCode::BAD_REQUEST, "autoElapsedSeconds는 60~28800 정수 초여야 합니다.");
    }
    // Delegation scope for autonomous sessions: the owner states, once and
    // explicitly, which tools this session may run unattended and how long an
    // approval it raises may wait for a remote decision. Agents never write
    // session records, so they cannot widen these bounds mid-turn.
    if let Some(list) = body["autoApprove"].as_array() {
        if !list.is_empty() && list.len() <= 64 && list.iter()
            .all(|entry| entry.as_str().is_some_and(|s| !s.is_empty() && s.len() <= 128)) {
            record["autoApprove"] = json!(list);
        } else {
            return error(StatusCode::BAD_REQUEST, "autoApprove는 1~64개의 도구 이름 문자열 배열이어야 합니다.");
        }
    } else if body.get("autoApprove").is_some() {
        return error(StatusCode::BAD_REQUEST, "autoApprove는 도구 이름 문자열 배열이어야 합니다.");
    }
    if let Some(value) = body["autoApproveAll"].as_bool() {
        record["autoApproveAll"] = json!(value);
    } else if body.get("autoApproveAll").is_some() {
        return error(StatusCode::BAD_REQUEST, "autoApproveAll은 참/거짓 불리언이어야 합니다.");
    }
    if let Some(seconds) = body["approvalWaitSeconds"].as_u64() {
        record["approvalWaitSeconds"] = json!(seconds.clamp(60, 3600));
    } else if body.get("approvalWaitSeconds").is_some() {
        return error(StatusCode::BAD_REQUEST, "approvalWaitSeconds는 60~3600 정수 초여야 합니다.");
    }
    // Autonomy level: minimum = confirm every gated action, middle = honor the
    // explicit grant lists, maximum = the owner's "다해라", everything except
    // money/authentication runs unattended. Validated here so an agent can
    // never escalate its own trust mid-turn by writing a session record.
    if let Some(level) = body["autonomyLevel"].as_str() {
        if matches!(level, "minimum" | "middle" | "maximum") {
            record["autonomyLevel"] = json!(level);
        } else {
            return error(StatusCode::BAD_REQUEST, "autonomyLevel은 minimum/middle/maximum 중 하나입니다.");
        }
    } else if body.get("autonomyLevel").is_some() {
        return error(StatusCode::BAD_REQUEST, "autonomyLevel은 minimum/middle/maximum 문자열이어야 합니다.");
    }
    if let Some(policy)=extensions{record["extensions"]=policy;}
    let Some(saved) = state.store.put_if_absent(crate::kinds::session::SESSION, &record) else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "세션을 저장할 수 없습니다.");
    };
    state.bus.record(crate::kinds::session::SESSION, &saved);
    Json(saved).into_response()
}

/// Backend-only extension boundary: no frontend navigation or menu change.
/// Replacing the policy is atomic for the current private/room session and
/// preserves its transcript, providers, owner identity and running tasks.
pub async fn set_session_extensions(
    State(state):State<AppState>,Path(id):Path<String>,Json(body):Json<Value>,
)->Response{
    let policy=match engine::extensions::validate_policy(&body) {
        Ok(value)=>value,Err(message)=>return error(StatusCode::BAD_REQUEST,&message),
    };
    let Some(mut session)=state.store.get(crate::kinds::session::SESSION,&id) else {
        return error(StatusCode::NOT_FOUND,"세션을 찾을 수 없습니다.");
    };
    if state.active.lock().unwrap().contains(&id) ||
       state.store.has_running_execution_for_session(&id).unwrap_or(false) {
        return error(StatusCode::CONFLICT,"실행 중에는 부가기능 설정을 변경할 수 없습니다.");
    }
    session["extensions"]=policy;
    let Some(saved)=state.store.put(crate::kinds::session::SESSION,&session) else {
        return error(StatusCode::INTERNAL_SERVER_ERROR,"세션 부가기능 설정을 저장하지 못했습니다.");
    };
    state.bus.record(crate::kinds::session::SESSION,&saved);
    Json(saved).into_response()
}

pub async fn get_session(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.store.get(crate::kinds::session::SESSION, &id) {
        Some(record) => Json(record).into_response(),
        None => error(StatusCode::NOT_FOUND, "세션을 찾을 수 없습니다."),
    }
}

pub async fn delete_session(State(state): State<AppState>, Path(id): Path<String>) -> Json<Value> {
    state.store.remove(crate::kinds::session::SESSION, &id);
    state.store.clear_messages(&id);
    state
        .bus
        .emit(json!({ "type": "record", "kind": "session", "removed": id }));
    Json(json!({ "ok": true }))
}

pub async fn session_messages(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Json<Value> {
    Json(json!(state.store.messages(&id)))
}

pub async fn session_usage(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Json<Value> {
    Json(state.store.session_usage(&id))
}

pub async fn rename_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Some(mut session) = state.store.get(crate::kinds::session::SESSION, &id) else {
        return error(StatusCode::NOT_FOUND, "세션을 찾을 수 없습니다.");
    };
    let title = body
        .get("title")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if title.is_empty() {
        return error(StatusCode::BAD_REQUEST, "제목이 비어 있습니다.");
    }
    session["title"] = json!(title);
    let saved = state.store.put(crate::kinds::session::SESSION, &session).unwrap_or(session);
    state.bus.record(crate::kinds::session::SESSION, &saved);
    Json(saved).into_response()
}

pub async fn clear_session(State(state): State<AppState>, Path(id): Path<String>) -> Json<Value> {
    state.store.clear_messages(&id);
    state
        .bus
        .emit(json!({ "type": "record", "kind": "session", "id": id }));
    Json(json!({ "ok": true }))
}

pub async fn fork_session(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let Some(source) = state.store.get(crate::kinds::session::SESSION, &id) else {
        return error(StatusCode::NOT_FOUND, "세션을 찾을 수 없습니다.");
    };
    let mut fork = source.clone();
    if let Value::Object(ref mut map) = fork {
        map.remove("id");
        map.remove("createdAt");
        map.remove("updatedAt");
    }
    let title = source
        .get("title")
        .and_then(|value| value.as_str())
        .unwrap_or("새 대화");
    fork["title"] = json!(format!("{title} (fork)"));
    let Some(fork) = state.store.put(crate::kinds::session::SESSION, &fork) else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "fork 실패");
    };
    let fork_id = fork
        .get("id")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string();
    for mut message in state.store.messages(&id) {
        if let Value::Object(ref mut map) = message {
            map.remove("id");
            map.insert("session_id".into(), json!(fork_id));
        }
        state.store.write_message(&message);
    }
    state.bus.record(crate::kinds::session::SESSION, &fork);
    Json(fork).into_response()
}

// ---------------------------------------------------------------- approvals

/// Wait for the native session guard to release after cancellation. A closed
/// browser SSE connection alone is not proof that the model/tool turn stopped.
/// When there is no active turn (including cancellation during initial POST
/// scheduling), the request epoch still prevents that stale turn from starting.
pub async fn cancel_session(State(state): State<AppState>, Path(id): Path<String>) -> Json<Value> {
    let running = state.active.lock().unwrap().contains(&id)
        || state.store.has_running_execution_for_session(&id).unwrap_or(false);
    state.cancel_session(&id);
    let deadline=tokio::time::Instant::now()+std::time::Duration::from_secs(5);
    let stopped=loop {
        let active=state.active.lock().unwrap().contains(&id);
        let persisted=state.store.has_running_execution_for_session(&id);
        if !active && persisted == Ok(false) { break true; }
        if tokio::time::Instant::now()>=deadline { break false; }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    };
    let generation=state.cancellation_generation(&id);
    state.store.audit("session.cancel",json!({
        "sessionId":id,"running":running,"stopped":stopped,
        "cancellationGeneration":generation
    }));
    Json(json!({"cancelled":running,"stopped":stopped,"cancellationGeneration":generation}))
}

pub async fn compact_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let provider_id = body
        .get(crate::fields::identity::PROVIDER_ID)
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let model = body
        .get("model")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    if !state.begin_session(&id) {
        return error(StatusCode::CONFLICT, "대화가 진행 중입니다. 응답을 마친 뒤 압축할 수 있습니다.");
    }
    let _guard = state.session_guard(&id);
    match engine::compact::run(&state, &id, provider_id, model).await {
        Ok(result) => Json(result).into_response(),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

pub async fn checkpoint(State(state):State<AppState>,Path(id):Path<String>)->StatusCode {
    if crate::addons::continuity::flush(&state,Some(&id)) {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

pub async fn archive_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Some(archived) = body["archived"].as_bool() else {
        return error(StatusCode::BAD_REQUEST, "archived:true/false가 필요합니다.");
    };
    let Some(session) = state.store.get(crate::kinds::session::SESSION, &id) else {
        return error(StatusCode::NOT_FOUND, "세션을 찾을 수 없습니다.");
    };
    if session[crate::fields::identity::ROOM_ID].is_string() || session["channelContext"].is_object() {
        return error(
            StatusCode::BAD_REQUEST,
            "그룹과 외부 채널은 각 대화 화면에서 관리하세요.",
        );
    }
    if archived { crate::addons::continuity::flush(&state,Some(&id)); }
    let saved=state.store.patch_if(crate::kinds::session::SESSION,&id,"id",&json!(id),&json!({"archived":archived,"archivedAt":if archived{json!(chrono::Utc::now().to_rfc3339())}else{Value::Null}}));
    match saved {
        Some(saved) => {
            state.bus.record(crate::kinds::session::SESSION, &saved);
            Json(saved).into_response()
        }
        None => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "세션 보관 상태를 저장할 수 없습니다.",
        ),
    }
}

/// Queue a real, immutable evidence extraction job; no request thread claims
/// learning has completed before the worker persists its result.
pub async fn learn(State(state):State<AppState>,Path(id):Path<String>,Json(body):Json<Value>)->Response{
    let Some(session)=state.store.get(crate::kinds::session::SESSION,&id)else{return error(StatusCode::NOT_FOUND,"학습할 세션을 찾을 수 없습니다.")};
    if !engine::extensions::enabled(&state,&id,session[crate::fields::identity::AGENT_ID].as_str(),engine::extensions::Extension::Memory){
        return error(StatusCode::CONFLICT,"이 세션에서 장기기억 부가기능이 비활성화되어 있습니다.");
    }
    if session["channelContext"]["authorIsBot"]==true{return error(StatusCode::FORBIDDEN,"봇 발언은 주인의 기억 근거로 학습하지 않습니다.")}
    let messages=state.store.messages(&id);
    if messages.is_empty(){return Json(json!({"status":"completed","result":{"memories":0,"skill":false,"reason":"no messages"},"message":"기억을 추출할 대화가 없습니다."})).into_response();}
    // A manual user action may use the model for semantic extraction. Chat
    // auto-learning stays deterministic unless a caller explicitly opts in.
    let semantic=body["semantic"].as_bool().unwrap_or(true);
    // A room shares one session but each participant has its own memory scope.
    // Never reuse the last speaker's session provider for the whole room.
    if let Some(room_id)=session[crate::fields::identity::ROOM_ID].as_str(){
        let Some(room)=state.store.get(crate::kinds::room::ROOM,room_id)else{return error(StatusCode::NOT_FOUND,"회의실을 찾을 수 없습니다.")};
        let agents=room["agentIds"].as_array().cloned().unwrap_or_default();
        if agents.is_empty(){return error(StatusCode::BAD_REQUEST,"학습할 참가자가 없습니다.")}
        let explicit_provider=body[crate::fields::identity::PROVIDER_ID].as_str().filter(|value|!value.is_empty());
        if let Some(provider)=explicit_provider{if state.store.get(crate::kinds::provider::PROVIDER,provider).is_none_or(|p|p["enabled"]==false){return error(StatusCode::BAD_REQUEST,"사용 가능한 학습 제공자를 선택하세요.")}}
        let explicit_model=body["model"].as_str().filter(|value|!value.is_empty());
        let mut jobs=Vec::new();
        for agent_id in agents.iter().filter_map(Value::as_str){
            if state.store.get(crate::kinds::agent::AGENT,agent_id).is_none(){continue}
            let through=messages.iter().rev().find(|message|message["agent_id"].as_str()==Some(agent_id)).and_then(|message|message["id"].as_str());
            let Some(through)=through else{continue};
            let queued=if semantic {
                engine::learning::enqueue_semantic_for_agent_through(&state,&id,Some(agent_id),explicit_provider.unwrap_or(""),explicit_model.unwrap_or(""),Some(through))
            } else {
                engine::learning::enqueue_for_agent_through(&state,&id,Some(agent_id),explicit_provider.unwrap_or(""),explicit_model.unwrap_or(""),Some(through))
            };
            if let Some(job)=queued{
                jobs.push(json!({"agentId":agent_id,"jobId":job["id"],"status":job["status"]}));
            }
        }
        if jobs.is_empty(){return Json(json!({"status":"completed","result":{"memories":0,"skill":false,"reason":"already learned or no agent messages"},"message":"참가자별로 새로 학습할 발언이 없습니다."})).into_response()}
        let first=jobs[0][crate::fields::identity::JOB_ID].clone();
        let first_job=first.as_str().and_then(|job_id|state.store.get(crate::kinds::job::JOB,job_id));
        return (StatusCode::ACCEPTED,Json(json!({"status":"queued","jobs":jobs,"count":jobs.len(),"jobId":first,"job":first_job}))).into_response();
    }
    let provider=body[crate::fields::identity::PROVIDER_ID].as_str().or(session[crate::fields::identity::PROVIDER_ID].as_str()).unwrap_or("");
    if !provider.is_empty()&&state.store.get(crate::kinds::provider::PROVIDER,provider).is_none_or(|p|p["enabled"]==false){return error(StatusCode::BAD_REQUEST,"사용 가능한 학습 제공자를 선택하세요.")}
    let model=body["model"].as_str().or(session["model"].as_str()).unwrap_or("");
    let queued=if semantic {
        engine::learning::enqueue_semantic(&state,&id,provider,model)
    } else {
        engine::learning::enqueue(&state,&id,provider,model)
    };
    match queued{
        Some(job)=>(StatusCode::ACCEPTED,Json(json!({"jobId":job["id"],"status":job["status"],"job":job}))).into_response(),
        None=>{
            let through=messages.last().and_then(|m|m["id"].as_str());
            if state.store.all(crate::kinds::learning::LEARNING_CHECKPOINT).iter().any(|c|c[crate::fields::identity::SESSION_ID]==id&&c["throughMessageId"].as_str()==through){
                Json(json!({"status":"completed","result":{"memories":0,"skill":false,"reason":"already learned"},"message":"저장된 대화까지 이미 기억을 추출했습니다."})).into_response()
            }else{error(StatusCode::INTERNAL_SERVER_ERROR,"기억 추출 작업을 저장할 수 없습니다.")}
        }
    }
}
