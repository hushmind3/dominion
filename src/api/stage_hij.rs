//! Stages H/I/J HTTP boundary. Thin handlers over
//! `crate::engine::stage_hij`; all decisions live in the algorithms core.
use crate::engine::stage_hij;
use crate::state::AppState;
use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};

fn bad_request(message: String) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": message }))).into_response()
}

pub async fn hardware(State(state): State<AppState>) -> Json<Value> {
    Json(stage_hij::hardware_json(&stage_hij::detect_hardware(&state)))
}

pub async fn recommend(State(state): State<AppState>, Json(body): Json<Value>) -> Json<Value> {
    Json(stage_hij::recommend_json(&state, &body))
}

pub async fn register_license(State(state): State<AppState>, Json(body): Json<Value>) -> Json<Value> {
    Json(stage_hij::register_license(&state, &body))
}

pub async fn licenses(State(state): State<AppState>) -> Json<Value> {
    Json(stage_hij::list_licenses(&state))
}

pub async fn promotion(State(state): State<AppState>, Json(body): Json<Value>) -> Json<Value> {
    Json(stage_hij::promotion_json(&state, &body))
}

pub async fn inbox_list(State(state): State<AppState>) -> Json<Value> {
    Json(stage_hij::list_inbox(&state))
}

pub async fn inbox_ingest(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    match stage_hij::ingest_inbox(&state, &body) {
        Ok(value) => Json(value).into_response(),
        Err(message) => bad_request(message),
    }
}

pub async fn timer_save(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    match stage_hij::save_timer(&state, &body) {
        Ok(value) => Json(value).into_response(),
        Err(message) => bad_request(message),
    }
}

pub async fn resident_tick(State(state): State<AppState>, Json(body): Json<Value>) -> Json<Value> {
    Json(stage_hij::resident_tick(&state, &body))
}

pub async fn resident_report(State(state): State<AppState>) -> Json<Value> {
    Json(stage_hij::resident_report(&state))
}

pub async fn relay_validate(Json(body): Json<Value>) -> Json<Value> {
    Json(stage_hij::relay_validate(&body))
}

pub async fn doctor(State(state): State<AppState>) -> Json<Value> {
    Json(stage_hij::doctor_json(&state))
}

pub async fn install_plan(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    match stage_hij::install_plan_json(&state, &body) {
        Ok(value) => Json(value).into_response(),
        Err(errors) => bad_request(errors.join(" ")),
    }
}

pub async fn install_transition(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    match stage_hij::install_transition_json(&state, &body) {
        Ok(value) => Json(value).into_response(),
        Err(message) => bad_request(message),
    }
}

pub async fn golden_registry() -> Json<Value> {
    Json(stage_hij::golden_registry_json())
}

pub async fn golden_evaluate(State(state): State<AppState>, Json(body): Json<Value>) -> Json<Value> {
    Json(stage_hij::golden_evaluate_json(&state, &body))
}

pub async fn golden_run(State(state): State<AppState>, Json(body): Json<Value>) -> Json<Value> {
    Json(stage_hij::golden_run_json(&state, &body))
}

pub async fn golden_canary(State(state): State<AppState>) -> Json<Value> {
    Json(stage_hij::golden_canary_json(&state))
}
