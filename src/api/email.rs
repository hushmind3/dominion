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
