use crate::state::AppState;
use axum::{extract::{Path,State},http::StatusCode,response::{IntoResponse,Response},Json};
use serde_json::{json,Value};
use super::response::error;

pub async fn list_agents(State(state): State<AppState>) -> Json<Value> {
    Json(json!(state.store.all(crate::kinds::agent::AGENT)))
}

pub async fn save_agent(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    if let Err(message) = crate::engine::reasoning::validate(&body) {
        return error(StatusCode::BAD_REQUEST, &message);
    }
    if body
        .get("name")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .is_empty()
    {
        return error(StatusCode::BAD_REQUEST, "에이전트 이름이 필요합니다.");
    }
    if let Some(value) = body.get("maxUtterances") {
        if !value.as_u64().is_some_and(|count| (1..=1000).contains(&count)) {
            return error(
                StatusCode::BAD_REQUEST,
                "에이전트별 발언 상한(maxUtterances)은 1~1000 사이 정수여야 합니다.",
            );
        }
    }
    let saved = match state.store.put(crate::kinds::agent::AGENT, &body) {
        Some(record) => record,
        None => return error(StatusCode::BAD_REQUEST, "에이전트를 저장할 수 없습니다."),
    };
    state.bus.record(crate::kinds::agent::AGENT, &saved);
    Json(saved).into_response()
}

pub async fn bulk_agent_model(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    if let Err(message) = crate::engine::reasoning::validate(&body) {
        return error(StatusCode::BAD_REQUEST, &message);
    }
    let Some(items) = body["agentIds"]
        .as_array()
        .filter(|items| !items.is_empty() && items.len() <= 100)
    else {
        return error(
            StatusCode::BAD_REQUEST,
            "변경할 에이전트를 1~100명 선택하세요.",
        );
    };
    let Some(provider_id) = body[crate::fields::identity::PROVIDER_ID].as_str().filter(|id| !id.is_empty()) else {
        return error(StatusCode::BAD_REQUEST, "모델 제공자가 필요합니다.");
    };
    if !state
        .store
        .get(crate::kinds::provider::PROVIDER, provider_id)
        .is_some_and(|provider| provider["enabled"].as_bool() != Some(false))
    {
        return error(
            StatusCode::BAD_REQUEST,
            "활성화된 모델 제공자를 선택하세요.",
        );
    }
    let Some(model) = body["model"]
        .as_str()
        .map(str::trim)
        .filter(|model| !model.is_empty() && model.len() <= 256)
    else {
        return error(StatusCode::BAD_REQUEST, "유효한 모델 ID가 필요합니다.");
    };
    let mut ids = Vec::new();
    let mut skipped = 0usize;
    let mut seen = std::collections::HashSet::new();
    for item in items {
        let Some(id) = item.as_str() else {
            return error(StatusCode::BAD_REQUEST, "에이전트 ID가 올바르지 않습니다.");
        };
        if !seen.insert(id.to_string()) {
            continue;
        }
        // A stale selection from another tab must not discard the whole batch.
        if state.store.get(crate::kinds::agent::AGENT, id).is_none() {
            skipped += 1;
            continue;
        }
        ids.push(id.to_string());
    }
    if ids.is_empty() {
        return error(StatusCode::BAD_REQUEST, "선택한 에이전트를 찾을 수 없습니다.");
    }
    let mut patch = json!({"providerId":provider_id,"model":model});
    if let Some(effort) = body.get("reasoningEffort") {
        patch["reasoningEffort"] = effort.clone();
        patch["thinking"] = Value::Null;
    }
    let Some(records) = state.store.patch_records(crate::kinds::agent::AGENT,
        &ids,
        &patch,
    ) else {
        return error(
            StatusCode::BAD_REQUEST,
            "선택한 에이전트를 모두 찾고 저장할 수 없습니다.",
        );
    };
    for record in &records {
        state.bus.record(crate::kinds::agent::AGENT, record);
    }
    Json(json!({"count":records.len(),"skipped":skipped,"agents":records})).into_response()
}

pub async fn delete_agent(State(state): State<AppState>, Path(id): Path<String>) -> Json<Value> {
    state.store.remove(crate::kinds::agent::AGENT, &id);
    state
        .bus
        .emit(json!({ "type": "record", "kind": "agent", "removed": id }));
    Json(json!({ "ok": true }))
}


pub async fn growth(State(state): State<AppState>, Path(id): Path<String>) -> Json<Value> {
    Json(crate::engine::agent_growth::growth(&state, &id))
}

pub async fn synergy(State(state): State<AppState>) -> Json<Value> {
    let agents = state.store.all(crate::kinds::agent::AGENT);
    let shared_methods = state
        .store
        .all(crate::kinds::memory::EXPERIENCE_RULE)
        .into_iter()
        .filter(|rule| {
            rule["scope"].as_str() == Some("shared")
                && rule["supportingAgents"]
                    .as_array()
                    .map(|items| items.len() >= 2)
                    .unwrap_or(false)
        })
        .collect::<Vec<_>>();
    let mut algorithm_stats = state.store.all(crate::kinds::improvement::ALGORITHM_STAT);
    algorithm_stats.sort_by(|a, b| {
        b["uses"]
            .as_u64()
            .unwrap_or(0)
            .cmp(&a["uses"].as_u64().unwrap_or(0))
    });
    Json(json!({
        "agents": agents.iter().map(|agent| json!({
            "id": agent["id"],
            "name": agent["name"],
            "growth": crate::engine::agent_growth::growth(
                &state,
                agent["id"].as_str().unwrap_or(""),
            ),
        })).collect::<Vec<_>>(),
        "sharedMethods": shared_methods,
        "algorithmStats": algorithm_stats.into_iter().take(40).collect::<Vec<_>>(),
    }))
}
