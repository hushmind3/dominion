use super::response::error;
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};
use std::collections::HashMap;

pub async fn today(State(state): State<AppState>) -> Json<Value> {
    Json(crate::engine::assistant::today(&state))
}

pub async fn list_events(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Json<Value> {
    let events = crate::engine::assistant::list_events(
        &state,
        query.get("from").map(String::as_str),
        query.get("to").map(String::as_str),
        query.get("query").map(String::as_str),
    );
    Json(json!(events))
}

pub async fn save_event(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    match crate::engine::assistant::save_event(&state, &body) {
        Ok(event) => Json(json!({"ok": true, "event": event})).into_response(),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

pub async fn delete_event(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match crate::engine::assistant::delete_event(&state, &id) {
        Ok(true) => Json(json!({"ok": true})).into_response(),
        Ok(false) => error(StatusCode::NOT_FOUND, "일정을 찾을 수 없습니다."),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

pub async fn list_feeds(State(state): State<AppState>) -> Json<Value> {
    Json(json!(crate::engine::assistant::list_feeds(&state)))
}

pub async fn save_feed(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    match crate::engine::assistant::save_feed(&state, &body) {
        Ok(feed) => Json(json!({"ok": true, "feed": feed})).into_response(),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

pub async fn delete_feed(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match crate::engine::assistant::delete_feed(&state, &id) {
        Ok(true) => Json(json!({"ok": true})).into_response(),
        Ok(false) => error(StatusCode::NOT_FOUND, "캘린더 구독을 찾을 수 없습니다."),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

pub async fn sync_feed(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match crate::engine::assistant::sync_feed(&state, &id).await {
        Ok(result) => Json(result).into_response(),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

pub async fn list_automations(State(state): State<AppState>) -> Json<Value> {
    Json(json!(crate::engine::assistant::list_automations(&state)))
}

pub async fn save_automation(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    match crate::engine::assistant::save_automation(&state, &body) {
        Ok(automation) => Json(json!({"ok": true, "automation": automation})).into_response(),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

pub async fn delete_automation(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match crate::engine::assistant::delete_automation(&state, &id) {
        Ok(true) => Json(json!({"ok": true})).into_response(),
        Ok(false) => error(StatusCode::NOT_FOUND, "예약 작업을 찾을 수 없습니다."),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

pub async fn run_automation(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match crate::engine::assistant::run_automation_now(&state, &id) {
        Ok(result) => Json(result).into_response(),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}
