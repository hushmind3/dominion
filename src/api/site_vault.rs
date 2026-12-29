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
    Json(json!(crate::engine::site_vault::list(&state)))
}

pub async fn save(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    match crate::engine::site_vault::save(&state, &body) {
        Ok(login) => Json(json!({"ok": true, "login": login})).into_response(),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

pub async fn remove(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match crate::engine::site_vault::remove(&state, &id) {
        Ok(true) => Json(json!({"ok": true})).into_response(),
        Ok(false) => error(StatusCode::NOT_FOUND, "사이트 로그인 항목을 찾을 수 없습니다."),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}
