//! Message submission, per-room event cursor and knowledge reads.
use super::{bad, conflict, failed, lock, response, room, ApiResult};
use crate::engine::{memory, rooms};
use crate::state::AppState;
use axum::{Json, extract::{Path, Query, State}, response::Response};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(serde::Deserialize,Default)]
pub struct RoomEventCursor {
    pub after:Option<u64>,
    pub limit:Option<usize>,
}
/// Event cursor is per-room. Existing transcript/messages and global SSE
/// APIs retain their own identity/cursor contracts.
pub async fn events(
    State(state):State<AppState>,Path(id):Path<String>,
    Query(cursor):Query<RoomEventCursor>,
)->Response{
    response((|| {
        room(&state,&id)?;
        let after=cursor.after.unwrap_or(0);
        let limit=cursor.limit.unwrap_or(100).clamp(1,500);
        let mut events=state.store.room_events(&id,after,limit+1).map_err(failed)?;
        let has_more=events.len()>limit;
        events.truncate(limit);
        let next_after=events.last().map(|row|row.seq).unwrap_or(after);
        Ok(json!({"schemaVersion":1,"roomId":id,"after":after,
            "nextAfter":next_after,"hasMore":has_more,"events":events}))
    })())
}

pub async fn messages(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    response((|| {
        room(&state, &id)?;
        let session = rooms::ensure_room_session(&state, &id).map_err(bad)?;
        let session_id = session["id"]
            .as_str()
            .ok_or_else(|| failed("회의실 세션 ID가 없습니다."))?;
        Ok(json!(state.store.messages(session_id)))
    })())
}

pub async fn system_prompt(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    response((|| {
        room(&state, &id)?;
        crate::engine::chat::system_prompt_preview(&state, &id, query.get(crate::fields::identity::AGENT_ID).map(String::as_str))
            .map_err(bad)
    })())
}

pub async fn knowledge(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    response((|| {
        room(&state, &id)?;
        Ok(json!(crate::engine::room_knowledge::list(&state, &id)))
    })())
}

pub async fn learn(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    response((|| {
        room(&state, &id)?;
        let session = rooms::ensure_room_session(&state, &id).map_err(bad)?;
        let session_id = session["id"]
            .as_str()
            .ok_or_else(|| failed("회의실 세션 ID가 없습니다."))?;
        let through = state
            .store
            .messages(session_id)
            .last()
            .and_then(|message| message["id"].as_str().map(str::to_string))
            .ok_or_else(|| bad("학습할 대화가 없습니다."))?;
        crate::engine::room_knowledge::enqueue(&state, &id, session_id, &through)
            .ok_or_else(|| failed("방 학습 작업을 등록할 수 없습니다."))
    })())
}

pub(crate) fn submit(state: &AppState, id: &str, body: &Value) -> ApiResult {
    submit_internal(state, id, body, None, true)
}
pub(crate) fn submit_internal(
    state: &AppState,
    id: &str,
    body: &Value,
    origin_metadata: Option<Value>,
    tools_allowed: bool,
) -> ApiResult {
    if !body.is_object() {
        return Err(bad("메시지 객체가 필요합니다."));
    }
    let _guard = lock(state, id)?;
    let mut config = room(state, id)?;
    if !tools_allowed {
        config["toolsEnabled"] = json!(false);
    }
    if origin_metadata
        .as_ref()
        .is_some_and(|origin| origin["authorIsBot"] == true)
    {
        return Err(bad("봇 발언은 방 주인의 메시지로 제출할 수 없습니다."));
    }
    let text = body
        .get("input")
        .or_else(|| body.get("goal"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let attachment_ids = crate::engine::attachments::ids(&body["attachmentIds"]).map_err(bad)?;
    if text.is_empty() && attachment_ids.is_empty() || text.chars().count() > 32000 {
        return Err(bad("메시지는 1~32000자여야 합니다."));
    }
    if body.get(crate::fields::identity::SESSION_ID).is_some()
        || body.get("metadata").is_some()
        || body.get("role").is_some()
        || body.get(crate::fields::identity::AGENT_ID).is_some()
    {
        return Err(bad("화자와 세션 정보는 서버가 정합니다."));
    }
    let session = rooms::ensure_room_session(state, id).map_err(bad)?;
    let session_id = session["id"]
        .as_str()
        .ok_or_else(|| failed("회의실 세션 ID가 없습니다."))?;
    let attachments = crate::engine::attachments::validate_ids(state, session_id, &attachment_ids)
        .map_err(bad)?;
    let settings=crate::engine::chat::TurnRequest::from_value(&json!({"input":if text.is_empty(){"첨부 파일"}else{text},"thinking":body["thinking"],"reasoningEffort":body["reasoningEffort"],"providerId":body[crate::fields::identity::PROVIDER_ID],"model":body["model"]})).map_err(bad)?;
    if let Some(provider) = settings.provider_id.as_deref() {
        if !state
            .store
            .get(crate::kinds::provider::PROVIDER, provider)
            .is_some_and(|provider| provider["enabled"].as_bool() != Some(false))
        {
            return Err(bad("활성 제공자를 찾을 수 없습니다."));
        }
    }
    if settings
        .model
        .as_ref()
        .is_some_and(|model| model.len() > 256)
    {
        return Err(bad("모델 이름이 너무 깁니다."));
    }
    if !body["reasoningLanguage"].is_null()
        && !matches!(body["reasoningLanguage"].as_str(), Some("ko" | "default" | "original"))
    {
        return Err(bad("추론 언어는 ko 또는 default여야 합니다."));
    }
    let nonce = if let Some(value) = body.get("clientMessageId") {
        let nonce = value
            .as_str()
            .filter(|value| !value.is_empty() && value.len() <= 160)
            .ok_or_else(|| bad("clientMessageId는 1~160자의 문자열이어야 합니다."))?;
        format!("room-message-{}", memory::stable_id(&[id, nonce]))
    } else {
        uuid::Uuid::new_v4().to_string()
    };
    let job_id = format!("room-job-{}", memory::stable_id(&[id, &nonce]));
    if let Some(existing) = state.store.get(crate::kinds::job::JOB, &job_id) {
        if existing["input"]["input"] != text
            || existing["input"]["requestedAgentIds"] != body["agentIds"]
            || existing["input"]["attachmentIds"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                != json!(attachment_ids)
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            || ["thinking", "reasoningEffort", "reasoningLanguage", "providerId", "model"]
                .iter()
                .any(|key| existing["input"][*key] != body[*key])
        {
            return Err(conflict(
                "같은 clientMessageId로 다른 메시지를 보낼 수 없습니다.",
            ));
        }
        let message = state
            .store
            .message(&nonce)
            .ok_or_else(|| failed("저장된 메시지를 찾을 수 없습니다."))?;
        return Ok(
            json!({"id":job_id,"jobId":job_id,"status":existing["status"],"room":config,"sessionId":session_id,"message":message,"job":existing}),
        );
    }
    let speakers = rooms::plan_speakers(state, &config, text, body.get("agentIds")).map_err(bad)?;
    let generation = state.cancellation_generation(session_id);
    let acceptance=crate::engine::chat::prepare_owner_action(state,text).map(|(request,checks)|json!({"request":request,"checks":checks}));
    let message = json!({"id":nonce,"session_id":session_id,"role":"user","agent_id":null,"content":text,
        "metadata":{"acceptance":acceptance,"authorKind":"owner","roomId":id,"ownerName":config["ownerName"],"clientMessageId":body["clientMessageId"],"attachments":attachments,"origin":origin_metadata}});
    let job = json!({"id":job_id,"kind":"room","status":"queued","attempts":0,"stepIndex":0,"stepTotal":0,"events":[],
        "queuedAt":chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros,true),
        "sessionId":session_id,"input":{"roomId":id,"sessionId":session_id,"messageId":nonce,"sourceMessageId":nonce,"input":text,
            "agentIds":speakers,"requestedAgentIds":body["agentIds"],"explicitAgentIds":body.get("agentIds").is_some(),"routingMode":config["routingMode"],"generation":generation,"roomSnapshot":config,
            "attachmentIds":attachment_ids,"reasoningLanguage":body["reasoningLanguage"],"thinking":body["thinking"],"reasoningEffort":body["reasoningEffort"],"providerId":body[crate::fields::identity::PROVIDER_ID],"model":body["model"]}});
    let (saved_message, saved_job) = state
        .store
        .write_message_with_record(&message, crate::kinds::job::JOB, &job)
        .ok_or_else(|| failed("메시지와 응답 작업을 저장할 수 없습니다."))?;
    state.bus.message(&saved_message);
    state.bus.record(crate::kinds::job::JOB, &saved_job);
    crate::engine::room_state::observe_owner_message(
        &state,
        id,
        session_id,
        &saved_message,
    );
    state.store.audit("room.owner_message",json!({"roomId":id,"sessionId":session_id,"messageId":saved_message["id"],"jobId":saved_job["id"]}));
    if let Some(saved)=state.store.patch_if(crate::kinds::room::ROOM,id,"id",&json!(id),&json!({"lastOwnerMessageId":saved_message["id"],"lastSubmittedAt":chrono::Utc::now().to_rfc3339(),"stoppedAt":null})){
        state.bus.record(crate::kinds::room::ROOM,&saved);
    }
    Ok(
        json!({"id":job_id,"jobId":job_id,"status":"queued","room":room(state,id)?,"sessionId":session_id,"message":saved_message,"job":saved_job}),
    )
}
pub async fn send_message(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    response(submit(&state, &id, &body))
}

/// Explicit off survives as "original"; None would be re-promoted to
/// Korean for Korean input downstream (toggle audit P0).
pub(crate) fn reasoning_language_of(value: Option<&str>) -> String {
    match value {
        Some("default" | "original") => "original".into(),
        _ => "ko".into(),
    }
}
