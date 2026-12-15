use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::engine::session_profiles as profiles;
use crate::state::AppState;

fn err(message: String) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": message }))).into_response()
}

pub async fn list(State(state): State<AppState>) -> Json<Value> {
    Json(json!({ "profiles": profiles::list(&state.config.data_dir) }))
}

pub async fn create(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let id = body["id"].as_str().unwrap_or("");
    let label = body["label"].as_str().unwrap_or("");
    let origin = body["origin"].as_str().unwrap_or("");
    match profiles::create(&state.config.data_dir, id, label, origin) {
        Ok(profile) => Json(json!({ "profile": profile })).into_response(),
        Err(message) => err(message),
    }
}

pub async fn mark_active(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match profiles::mark_active(&state.config.data_dir, &id) {
        Ok(profile) => Json(json!({ "profile": profile })).into_response(),
        Err(message) => err(message),
    }
}

pub async fn request_handoff(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let reason = body["reason"].as_str().unwrap_or("인증이 필요합니다.");
    match profiles::request_handoff(&state.config.data_dir, &id, reason) {
        Ok(profile) => Json(json!({ "profile": profile })).into_response(),
        Err(message) => err(message),
    }
}

pub async fn complete_handoff(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match profiles::complete_handoff(&state.config.data_dir, &id) {
        Ok(profile) => Json(json!({ "profile": profile })).into_response(),
        Err(message) => err(message),
    }
}

pub async fn revoke(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match profiles::revoke(&state.config.data_dir, &id) {
        Ok(profile) => Json(json!({ "profile": profile })).into_response(),
        Err(message) => err(message),
    }
}
