//! Room roster/policy validation and room CRUD routes.
use super::{bad, failed, lock, response, room, ApiResult};
use crate::engine::rooms;
use crate::state::AppState;
use axum::{Json, extract::{Path, State}, http::StatusCode, response::Response};
use serde_json::{json, Value};
use std::collections::HashSet;

fn text_field(
    body: &Value,
    previous: &Value,
    key: &str,
    default: &str,
    limit: usize,
) -> Result<String, (StatusCode, String)> {
    let value = body.get(key).or_else(|| previous.get(key));
    let text = match value {
        Some(value) => value
            .as_str()
            .ok_or_else(|| bad(format!("{key}는 문자열이어야 합니다.")))?,
        None => default,
    }
    .trim();
    if text.chars().count() > limit {
        return Err(bad(format!("{key}는 {limit}자 이하여야 합니다.")));
    }
    Ok(text.into())
}
fn bool_field(
    body: &Value,
    previous: &Value,
    key: &str,
    default: bool,
) -> Result<bool, (StatusCode, String)> {
    body.get(key)
        .or_else(|| previous.get(key))
        .map(|value| {
            value
                .as_bool()
                .ok_or_else(|| bad(format!("{key}는 true/false여야 합니다.")))
        })
        .unwrap_or(Ok(default))
}
fn number_field(
    body: &Value,
    previous: &Value,
    key: &str,
    default: u64,
    max: u64,
) -> Result<u64, (StatusCode, String)> {
    let number = body
        .get(key)
        .or_else(|| previous.get(key))
        .map(|value| {
            value
                .as_u64()
                .ok_or_else(|| bad(format!("{key}는 양의 정수여야 합니다.")))
        })
        .unwrap_or(Ok(default))?;
    if number == 0 || number > max {
        return Err(bad(format!("{key} 범위는 1~{max}입니다.")));
    }
    Ok(number)
}
fn number_field_allow_zero(
    body: &Value,
    previous: &Value,
    key: &str,
    max: u64,
) -> Result<u64, (StatusCode, String)> {
    let number = body
        .get(key)
        .or_else(|| previous.get(key))
        .map(|value| {
            value
                .as_u64()
                .ok_or_else(|| bad(format!("{key}는 0 이상의 정수여야 합니다.")))
        })
        .unwrap_or(Ok(0))?;
    if number > max {
        return Err(bad(format!("{key} 범위는 0~{max}입니다.")));
    }
    Ok(number)
}
fn validated_config(state: &AppState, id: &str, previous: &Value, body: &Value) -> ApiResult {
    if !body.is_object() {
        return Err(bad("회의실 객체가 필요합니다."));
    }
    if let Some(binding) = body.get(crate::fields::identity::SESSION_ID) {
        if binding != &previous[crate::fields::identity::SESSION_ID] {
            return Err(bad("회의실의 대화 세션은 변경할 수 없습니다."));
        }
    }
    for reserved in [
        "roomState",
        "activeAgentId",
        "status",
        "generation",
        "cancelRequested",
        "ownerId",
        "partitionKey",
    ] {
        if body.get(reserved).is_some() {
            return Err(bad(format!("{reserved}는 서버가 관리하는 상태입니다.")));
        }
    }
    let name = text_field(body, previous, "name", "새 회의실", 160)?;
    if name.is_empty() {
        return Err(bad("회의실 이름이 필요합니다."));
    }
    let source = body
        .get("agentIds")
        .or_else(|| previous.get("agentIds"))
        .and_then(Value::as_array)
        .ok_or_else(|| bad("참가 에이전트 목록이 필요합니다."))?;
    if source.is_empty() || source.len() > 32 {
        return Err(bad("참가자는 1~32명이어야 합니다."));
    }
    let mut known = HashSet::new();
    let mut agent_ids = Vec::new();
    for value in source {
        let id = value
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or_else(|| bad("유효한 에이전트 ID가 필요합니다."))?;
        if state.store.get(crate::kinds::agent::AGENT, id).is_none() {
            return Err(bad(format!("참가 에이전트를 찾을 수 없습니다: {id}")));
        }
        if known.insert(id.to_string()) {
            agent_ids.push(id.to_string());
        }
    }
    let routing = text_field(body, previous, "routingMode", "discussion", 32)?;
    if !matches!(routing.as_str(), "discussion" | "round_robin" | "mentioned") {
        return Err(bad("지원하지 않는 발언 방식입니다."));
    }
    // Owner-picked model pool. FreeLLMAPI exposes dozens of models; the owner
    // checks the ones they trust once and every turn rotates inside that list.
    let models_source = body
        .get("models")
        .or_else(|| previous.get("models"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if models_source.len() > 64 {
        return Err(bad("방 모델은 최대 64개까지 선택할 수 있습니다."));
    }
    let mut models = Vec::new();
    let mut seen_models = HashSet::new();
    for entry in &models_source {
        let provider_id = entry
            .get(crate::fields::identity::PROVIDER_ID)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| bad("방 모델에 providerId가 필요합니다."))?;
        let model = entry
            .get("model")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty() && value.len() <= 200)
            .ok_or_else(|| bad("방 모델에 model 이름이 필요합니다."))?;
        state
            .store
            .get(crate::kinds::provider::PROVIDER, provider_id)
            .ok_or_else(|| bad(format!("제공자를 찾을 수 없습니다: {provider_id}")))?;
        let effort = entry
            .get("reasoningEffort")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if !valid_effort(effort) {
            return Err(bad("추론 강도 값이 올바르지 않습니다."));
        }
        if seen_models.insert(format!("{provider_id}|{model}")) {
            let mut picked = json!({"providerId":provider_id,"model":model});
            if !effort.is_empty() {
                picked["reasoningEffort"] = json!(effort);
            }
            models.push(picked);
        }
    }
    let max_turns = body
        .get("maxTurns")
        .and_then(Value::as_i64)
        .or_else(|| previous.get("maxTurns").and_then(Value::as_i64))
        .unwrap_or(0);
    if !(0..=100_000).contains(&max_turns) {
        return Err(bad("총 AI 발언 상한은 0~100000 사이여야 합니다."));
    }
    let reasoning_effort=text_field(body,previous,"reasoningEffort","",16)?;
    if !valid_effort(&reasoning_effort) {
        return Err(bad("추론 강도 값이 올바르지 않습니다."));
    }
    Ok(json!({
        "id":id,"name":name,"agentIds":agent_ids,"routingMode":routing,
        "description":text_field(body,previous,"description","",4000)?,
        "topic":text_field(body,previous,"topic","",16000)?,
        "ownerName":text_field(body,previous,"ownerName","나",100)?,
        "rounds":number_field(body,previous,"rounds",3,100_000)?,
        "maxTurns":max_turns,
        "tokenBudget":number_field_allow_zero(body,previous,"tokenBudget",10_000_000)?,
        "contextBudgetTokens":number_field(body,previous,"contextBudgetTokens",2_000,1_000_000)?,
        "toolsEnabled":bool_field(body,previous,"toolsEnabled",false)?,
        "autoLearning":bool_field(body,previous,"autoLearning",false)?,
        "autoModels":bool_field(body,previous,"autoModels",true)?,
        "reasoningEffort":reasoning_effort,
        "models":models,
    }))
}
fn valid_effort(value: &str) -> bool {
    crate::engine::reasoning::valid_effort(value)
}
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || "-_.".contains(ch))
}
pub(crate) fn save_room(state: &AppState, id_override: Option<&str>, body: &Value) -> ApiResult {
    let chosen = id_override.or_else(|| body["id"].as_str());
    let id = chosen
        .map(str::to_string)
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    if !valid_id(&id) {
        return Err(bad("유효하지 않은 회의실 ID입니다."));
    }
    if let Some(body_id) = body["id"].as_str() {
        if body_id != id {
            return Err(bad("경로와 본문의 회의실 ID가 다릅니다."));
        }
    }
    let _guard = lock(state, &id)?;
    let previous = state.store.get(crate::kinds::room::ROOM, &id).unwrap_or(Value::Null);
    if id_override.is_some() && previous.is_null() {
        return Err((StatusCode::NOT_FOUND, "회의실을 찾을 수 없습니다.".into()));
    }
    // Merge under the room lock so two invite dialogs cannot drop each other's members.
    let invitation;
    let body = if let Some(additions) = body.get("inviteAgentIds") {
        if previous.is_null() || body.as_object().is_none_or(|o|o.keys().any(|k| !matches!(k.as_str(),"id"|"inviteAgentIds"|"agentIds"))) {
            return Err(bad("기존 그룹에 비서만 초대할 수 있습니다."));
        }
        let additions=additions.as_array().filter(|a| !a.is_empty() && a.len()<=32)
            .ok_or_else(||bad("초대할 비서를 선택하세요."))?;
        let mut members=previous["agentIds"].as_array().cloned().ok_or_else(||bad("그룹 구성원을 읽을 수 없습니다."))?;
        for member in additions {
            if !members.contains(member) {
                members.push(member.clone());
            }
        }
        invitation=json!({"agentIds":members});
        &invitation
    } else { body };
    let config = validated_config(state, &id, &previous, body)?;
    let saved = if previous.is_null() {
        state.store.put(crate::kinds::room::ROOM, &config)
    } else {
        state.store.patch_if(crate::kinds::room::ROOM, &id, "id", &json!(id), &config)
    }
    .ok_or_else(|| failed("회의실을 저장할 수 없습니다."))?;
    state.bus.record(crate::kinds::room::ROOM, &saved);
    rooms::ensure_room_session(state, &id).map_err(bad)?;
    room(state, &id)
}

pub async fn list(State(state): State<AppState>) -> Json<Value> {
    Json(json!(state.store.all(crate::kinds::room::ROOM)))
}
pub async fn save(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    response(save_room(&state, None, &body))
}
pub async fn update(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    response(save_room(&state, Some(&id), &body))
}
pub async fn one(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    response(room(&state, &id))
}
