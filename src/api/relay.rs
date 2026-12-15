//! Phone relay HTTP boundary (loopback gateway only). The relay server
//! itself is the separate `dominion-relay` binary; these handlers drive
//! the desktop's outbound client, pairing QR and inbox/outbox sync.
use crate::engine::relay_bridge;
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

fn respond(result: Result<Value, String>) -> Response {
    match result {
        Ok(value) => Json(value).into_response(),
        Err(message) => bad_request(message),
    }
}

/// POST /api/resident/relay/pairing { relayUrl } -> QR payload to display.
pub async fn start_pairing(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let relay_url = body["relayUrl"].as_str().unwrap_or("");
    respond(relay_bridge::start_pairing(&state, relay_url).await)
}

pub async fn pairing_status(State(state): State<AppState>) -> Response {
    respond(relay_bridge::pairing_status(&state).await)
}

/// POST /api/resident/relay/sync { waitSeconds } -> flush outbox, ingest inbox.
pub async fn sync(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let wait = body["waitSeconds"].as_u64().unwrap_or(0);
    respond(relay_bridge::sync_once(&state, wait).await)
}

/// POST /api/resident/relay/report { text, grade, businessHours }
pub async fn enqueue_report(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    respond(relay_bridge::enqueue_report(&state, &body))
}

pub async fn outbox_list(State(state): State<AppState>) -> Json<Value> {
    Json(relay_bridge::list_outbox(&state))
}
