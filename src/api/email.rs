use super::response::error;
use crate::state::AppState;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};

pub async fn list(State(state): State<AppState>) -> Json<Value> {
    Json(json!(crate::engine::email::list_accounts(&state)))
}

pub async fn save(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    match crate::engine::email::save_account(&state, &body) {
        Ok(account) => Json(json!({"ok": true, "account": account})).into_response(),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

pub async fn remove(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match crate::engine::email::remove_account(&state, &id) {
        Ok(true) => Json(json!({"ok": true})).into_response(),
        Ok(false) => error(StatusCode::NOT_FOUND, "이메일 계정을 찾을 수 없습니다."),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

pub async fn test(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    match crate::engine::email::test_connection(&state, &body).await {
        Ok(result) => Json(result).into_response(),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

pub async fn connect_status() -> Json<Value> {
    Json(crate::engine::email::pending_email_connect().unwrap_or(Value::Null))
}

pub async fn connect_complete(Path(id): Path<String>) -> Response {
    match crate::engine::email::resolve_email_connect(&id, true) {
        Ok(result) => Json(result).into_response(),
        Err(message) => (StatusCode::CONFLICT, Json(json!({"error": message}))).into_response(),
    }
}

pub async fn connect_cancel(Path(id): Path<String>) -> Response {
    match crate::engine::email::resolve_email_connect(&id, false) {
        Ok(result) => Json(result).into_response(),
        Err(message) => (StatusCode::CONFLICT, Json(json!({"error": message}))).into_response(),
    }
}
