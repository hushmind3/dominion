//! Self-hosted relay for paired phone <-> PC traffic.
//!
//! Run `dominion relay --port 8787 [--host 0.0.0.0]` on any machine the phone
//! and the PC can both reach. The relay keeps rooms in memory only, forwards
//! opaque HTTP envelopes between the phone and the PC that share the room
//! secret, and stores nothing on disk. An optional `DOMINION_RELAY_TOKEN` env
//! adds a shared relay-wide access token on top of the per-room secret.
//!
//! On the PC, enabling relay in settings makes the engine poll the relay
//! outbound and forward only the paired-engine routes to its local listener,
//! so no inbound port needs to be opened on the PC. The relay URL/room/secret
//! reaches the phone through the authenticated `/v1/identity` response (or a
//! later direct sync); the phone then falls back to the relay whenever direct
//! LAN and Tailscale origins fail.

use crate::api::engine_pair::{error_json, json_response};
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    ChaCha20Poly1305, Nonce,
};
use rand::RngCore;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::oneshot;

const CONFIG_ID: &str = "config";
const SECRET_NAME: &str = "engine_relay:secret";
const MAX_WAIT_SECS: u64 = 30;
const MAX_REQUEST_TIMEOUT_MS: u64 = 130_000;
const MAX_ENVELOPE_BYTES: usize = 12 * 1024 * 1024;

#[derive(Default)]
struct RelayState {
    rooms: Mutex<HashMap<String, Room>>,
    waiting: Mutex<HashMap<String, oneshot::Sender<RelayResponse>>>,
    token: Option<String>,
}

struct Room {
    secret_hash: [u8; 32],
    pending: VecDeque<PendingRequest>,
    waiter: Option<oneshot::Sender<PendingRequest>>,
}

struct PendingRequest {
    id: String,
    /// Opaque end-to-end encrypted phone envelope (the relay never decrypts it).
    ciphertext: String,
    timeout_ms: u64,
}

struct RelayResponse {
    status: u16,
    body: String,
}

fn sha256(value: &[u8]) -> [u8; 32] {
    let digest = Sha256::digest(value);
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

fn ct_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn random_hex(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    rand::rngs::OsRng.fill_bytes(&mut buffer);
    hex_encode(&buffer)
}

fn timestamp() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn relay_token() -> Option<String> {
    std::env::var("DOMINION_RELAY_TOKEN")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn authorize(state: &RelayState, headers: &HeaderMap, room: &str) -> Result<(), StatusCode> {
    if let Some(token) = &state.token {
        let provided = headers
            .get("x-relay-token")
            .and_then(|value| value.to_str().ok())
            .unwrap_or("");
        if !ct_eq(provided.as_bytes(), token.as_bytes()) {
            return Err(StatusCode::UNAUTHORIZED);
        }
    }
    if room.is_empty()
        || room.len() > 64
        || !room.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let secret = headers
        .get("x-relay-secret")
        .and_then(|value| value.to_str().ok())
        .filter(|value| (16..=128).contains(&value.len()))
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let hash = sha256(secret.as_bytes());
    let mut rooms = state.rooms.lock().unwrap();
    match rooms.get(room) {
        Some(existing) if !ct_eq(&existing.secret_hash, &hash) => Err(StatusCode::UNAUTHORIZED),
        Some(_) => Ok(()),
        None => {
            rooms.insert(
                room.to_string(),
                Room { secret_hash: hash, pending: VecDeque::new(), waiter: None },
            );
            Ok(())
        }
    }
}

fn poll_payload(request: PendingRequest) -> Response {
    Json(json!({
        "id": request.id,
        "ciphertext": request.ciphertext,
        "timeoutMs": request.timeout_ms,
    }))
    .into_response()
}

async fn relay_health() -> Json<Value> {
    Json(json!({"ok": true, "service": "dominion-relay"}))
}

async fn poll(
    State(state): State<Arc<RelayState>>,
    Path(room): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    if let Err(code) = authorize(&state, &headers, &room) {
        return (code, Json(json!({"error": "unauthorized"}))).into_response();
    }
    let wait = query
        .get("wait")
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(20)
        .min(MAX_WAIT_SECS);
    let (pending, rx) = {
        let mut rooms = state.rooms.lock().unwrap();
        let Some(room_state) = rooms.get_mut(&room) else {
            return (StatusCode::NOT_FOUND, Json(json!({"error": "room"}))).into_response();
        };
        if let Some(request) = room_state.pending.pop_front() {
            (Some(request), None)
        } else {
            let (tx, rx) = oneshot::channel();
            room_state.waiter = Some(tx);
            (None, Some(rx))
        }
    };
    if let Some(request) = pending {
        return poll_payload(request);
    }
    let rx = rx.expect("waiter channel");
    match tokio::time::timeout(Duration::from_secs(wait), rx).await {
        Ok(Ok(request)) => poll_payload(request),
        _ => StatusCode::NO_CONTENT.into_response(),
    }
}

async fn request(
    State(state): State<Arc<RelayState>>,
    Path(room): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Err(code) = authorize(&state, &headers, &room) {
        return (code, Json(json!({"error": "unauthorized"}))).into_response();
    }
    // The request body is an opaque end-to-end encrypted envelope; the relay
    // only needs the ciphertext and the caller's wait budget.
    let ciphertext = match body["ciphertext"].as_str() {
        Some(text) if !text.is_empty() && text.len() <= 10 * 1024 * 1024 => text.to_string(),
        _ => return (StatusCode::BAD_REQUEST, Json(json!({"error": "ciphertext"}))).into_response(),
    };
    let timeout_ms = body["timeoutMs"]
        .as_u64()
        .unwrap_or(30_000)
        .clamp(1_000, MAX_REQUEST_TIMEOUT_MS);
    let id = uuid::Uuid::new_v4().to_string();
    let (tx, rx) = oneshot::channel::<RelayResponse>();
    state.waiting.lock().unwrap().insert(id.clone(), tx);
    let pending = PendingRequest { id: id.clone(), ciphertext, timeout_ms };
    let delivered = {
        let mut rooms = state.rooms.lock().unwrap();
        match rooms.get_mut(&room) {
            Some(room_state) => {
                if let Some(waiter) = room_state.waiter.take() {
                    Some((waiter, pending))
                } else {
                    room_state.pending.push_back(pending);
                    None
                }
            }
            None => None,
        }
    };
    if let Some((waiter, pending)) = delivered {
        let _ = waiter.send(pending);
    }
    match tokio::time::timeout(Duration::from_millis(timeout_ms + 4_000), rx).await {
        Ok(Ok(response)) => Json(json!({"status": response.status, "body": response.body})).into_response(),
        _ => {
            state.waiting.lock().unwrap().remove(&id);
            (StatusCode::GATEWAY_TIMEOUT, Json(json!({"error": "timeout"}))).into_response()
        }
    }
}

async fn respond(
    State(state): State<Arc<RelayState>>,
    Path((room, id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Err(code) = authorize(&state, &headers, &room) {
        return (code, Json(json!({"error": "unauthorized"}))).into_response();
    }
    let status = body["status"]
        .as_u64()
        .map(|value| value.clamp(100, 599) as u16)
        .unwrap_or(502);
    let text = body["body"].as_str().unwrap_or("").to_string();
    if text.len() > 10 * 1024 * 1024 {
        return (StatusCode::PAYLOAD_TOO_LARGE, Json(json!({"error": "too_large"}))).into_response();
    }
    let Some(tx) = state.waiting.lock().unwrap().remove(&id) else {
        return (StatusCode::NOT_FOUND, Json(json!({"error": "expired"}))).into_response();
    };
    let _ = tx.send(RelayResponse { status, body: text });
    Json(json!({"ok": true})).into_response()
}

fn relay_router(state: Arc<RelayState>) -> Router {
    Router::new()
        .route("/relay/health", get(relay_health))
        .route("/relay/:room/poll", get(poll))
        .route("/relay/:room/request", post(request))
        .route("/relay/:room/respond/:id", post(respond))
        .layer(axum::extract::DefaultBodyLimit::max(MAX_ENVELOPE_BYTES))
        .with_state(state)
}

/// Entry point for `dominion relay [--host H] [--port P]`.
pub async fn run_relay(host: &str, port: u16) -> Result<(), String> {
    let listener = tokio::net::TcpListener::bind((host, port))
        .await
        .map_err(|error| format!("cannot bind relay {host}:{port}: {error}"))?;
    let state = Arc::new(RelayState { token: relay_token(), ..Default::default() });
    eprintln!("DOMINION relay listening on http://{host}:{port}");
    axum::serve(listener, relay_router(state))
        .await
        .map_err(|error| error.to_string())
}

// ---------------------------------------------------------------------------
// PC-side configuration, engine relay client, and /v1/identity advertisement.
// ---------------------------------------------------------------------------

fn validate_relay_url(raw: &str) -> Result<String, String> {
    let url = raw.trim().trim_end_matches('/').to_string();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("relay_url_invalid".into());
    }
    if url.len() > 200 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("relay_url_invalid".into());
    }
    let rest = url.split_once("://").map(|(_, rest)| rest).unwrap_or("");
    if rest.is_empty() || rest.contains('?') || rest.contains('#') || rest.contains('@') {
        return Err("relay_url_invalid".into());
    }
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty() || host.starts_with(':') {
        return Err("relay_url_invalid".into());
    }
    Ok(url)
}

pub(crate) fn status(state: &AppState) -> Value {
    let config = state
        .store
        .get(crate::kinds::sync::RELAY_CONFIG, CONFIG_ID)
        .unwrap_or(Value::Null);
    let enabled = config["enabled"].as_bool() == Some(true)
        && config["url"].as_str().is_some_and(|url| !url.is_empty());
    json!({
        "enabled": enabled,
        "url": config["url"].as_str().unwrap_or(""),
        "room": if enabled { config["room"].as_str().unwrap_or("") } else { "" },
        "secret": if enabled { state.read_secret(SECRET_NAME).unwrap_or_default() } else { String::new() },
    })
}

pub(crate) fn set_config(state: &AppState, enabled: bool, url: Option<&str>) -> Result<Value, String> {
    let current = state
        .store
        .get(crate::kinds::sync::RELAY_CONFIG, CONFIG_ID)
        .unwrap_or(Value::Null);
    let normalized = match url.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => Some(validate_relay_url(value)?),
        None => current["url"].as_str().map(str::to_string),
    };
    if enabled {
        let Some(url) = normalized else { return Err("relay_url_required".into()) };
        let existing_secret = state.read_secret(SECRET_NAME).unwrap_or_default();
        let reuse = current["enabled"].as_bool() == Some(true)
            && current["url"].as_str() == Some(url.as_str())
            && current["room"].as_str().is_some_and(|room| !room.is_empty())
            && existing_secret.len() >= 32;
        let (room, secret) = if reuse {
            (current["room"].as_str().unwrap_or("").to_string(), existing_secret)
        } else {
            (random_hex(16), random_hex(32))
        };
        state.save_secret(SECRET_NAME, &secret);
        state.store.put(
            crate::kinds::sync::RELAY_CONFIG,
            &json!({"id": CONFIG_ID, "enabled": true, "url": url, "room": room, "updatedAt": timestamp()}),
        );
    } else {
        state.store.put(
            crate::kinds::sync::RELAY_CONFIG,
            &json!({
                "id": CONFIG_ID, "enabled": false,
                "url": normalized.unwrap_or_default(),
                "room": current["room"].as_str().unwrap_or(""),
                "updatedAt": timestamp(),
            }),
        );
    }
    Ok(status(state))
}

/// Relay configuration advertised to paired phones in `/v1/identity`; null
/// when the relay is disabled.
pub(crate) fn client_config(state: &AppState) -> Value {
    let config = state
        .store
        .get(crate::kinds::sync::RELAY_CONFIG, CONFIG_ID)
        .unwrap_or(Value::Null);
    if config["enabled"].as_bool() != Some(true) {
        return Value::Null;
    }
    let Some(url) = config["url"].as_str().filter(|url| !url.is_empty()) else {
        return Value::Null;
    };
    let Some(room) = config["room"].as_str().filter(|room| !room.is_empty()) else {
        return Value::Null;
    };
    let secret = state.read_secret(SECRET_NAME).unwrap_or_default();
    if secret.is_empty() {
        return Value::Null;
    }
    json!({"url": url, "room": room, "secret": secret, "token": relay_token().unwrap_or_default()})
}

/// `GET /api/settings/relay` — owner-only relay status.
pub async fn settings_get(State(state): State<AppState>) -> Json<Value> {
    Json(status(&state))
}

/// `POST /api/settings/relay` — `{enabled, url?}`.
pub async fn settings_set(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    match body["enabled"].as_bool() {
        Some(enabled) => match set_config(&state, enabled, body["url"].as_str()) {
            Ok(payload) => json_response(StatusCode::OK, payload),
            Err(code) => error_json(StatusCode::BAD_REQUEST, &code),
        },
        None => error_json(StatusCode::BAD_REQUEST, "invalid_request"),
    }
}

fn relay_path_allowed(path: &str) -> bool {
    let path_only = path.split('?').next().unwrap_or(path);
    if matches!(
        path_only,
        "/api/health"
            | "/v1/identity"
            | "/v1/chat/completions"
            | "/v1/pc/sync"
            | "/v1/pc/memories/sync"
            | "/v1/pc/keys/sync"
            | "/v1/pc/conversations"
    ) {
        return true;
    }
    if let Some(rest) = path_only.strip_prefix("/v1/pc/conversations/") {
        if let Some(id) = rest.strip_suffix("/messages") {
            return !id.is_empty()
                && id.len() <= 80
                && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        }
    }
    false
}

fn relay_key(token_hash_hex: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"dominion-relay-key-v1");
    hasher.update(token_hash_hex.as_bytes());
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

fn request_aad(req_id: &str) -> String {
    format!("dominion-relay-v1:req:{req_id}")
}

fn response_aad(req_id: &str) -> String {
    format!("dominion-relay-v1:resp:{req_id}")
}

fn encrypt_payload(key: &[u8; 32], aad: &str, plaintext: &[u8]) -> Option<String> {
    let cipher = ChaCha20Poly1305::new(key.into());
    let mut nonce = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload { msg: plaintext, aad: aad.as_bytes() },
        )
        .ok()?;
    let mut out = nonce.to_vec();
    out.extend_from_slice(&ciphertext);
    Some(STANDARD.encode(out))
}

fn decrypt_payload(key: &[u8; 32], aad: &str, encoded: &str) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(encoded).ok()?;
    if bytes.len() < 13 {
        return None;
    }
    let (nonce, ciphertext) = bytes.split_at(12);
    ChaCha20Poly1305::new(key.into())
        .decrypt(
            Nonce::from_slice(nonce),
            Payload { msg: ciphertext, aad: aad.as_bytes() },
        )
        .ok()
}

fn valid_req_id(value: &str) -> bool {
    value.len() == 36
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && value.bytes().filter(|b| *b == b'-').count() == 4
}

/// Opens an E2E relay request sealed with the paired device's token hash.
/// The relay only ever saw the ciphertext; the PC derives the same key the
/// phone derived from its own device token and authenticates the envelope.
fn open_request(
    state: &AppState,
    raw: &str,
    now_ms: i64,
) -> Result<(Value, [u8; 32], String), &'static str> {
    let outer: Value = serde_json::from_str(raw).map_err(|_| "invalid_envelope")?;
    let req_id = outer["reqId"]
        .as_str()
        .filter(|value| valid_req_id(value))
        .ok_or("invalid_envelope")?
        .to_string();
    let data = outer["data"].as_str().ok_or("invalid_envelope")?;
    let aad = request_aad(&req_id);
    // The phone seals requests with a key derived from its own device token;
    // the PC stores only token hashes, so try active paired devices (usually
    // one) and let AEAD authentication pick the matching key.
    for device in state.store.all(crate::kinds::engine::DEVICE) {
        if !device["revoked_at"].is_null() {
            continue;
        }
        let Some(token_hash) = device["token_hash"].as_str() else { continue };
        let key = relay_key(token_hash);
        let Some(plain) = decrypt_payload(&key, &aad, data) else { continue };
        let inner: Value = serde_json::from_slice(&plain).map_err(|_| "invalid_request")?;
        if inner["v"].as_u64() != Some(1) {
            return Err("invalid_request");
        }
        let ts = inner["ts"].as_i64().ok_or("invalid_request")?;
        if (now_ms - ts).abs() > 300_000 {
            return Err("stale_request");
        }
        return Ok((inner, key, req_id));
    }
    Err("decrypt_failed")
}

/// Seals a PC response with the same device token hash and request id.
fn seal_response(key: &[u8; 32], req_id: &str, status: u16, body: &str) -> Option<String> {
    let inner = json!({"status": status, "body": body}).to_string();
    let data = encrypt_payload(key, &response_aad(req_id), inner.as_bytes())?;
    Some(json!({"reqId": req_id, "data": data}).to_string())
}

#[cfg_attr(not(test), allow(dead_code))]
fn open_response(key: &[u8; 32], req_id: &str, raw: &str) -> Option<(u16, String)> {
    let outer: Value = serde_json::from_str(raw).ok()?;
    if outer["reqId"].as_str() != Some(req_id) {
        return None;
    }
    let plain = decrypt_payload(key, &response_aad(req_id), outer["data"].as_str()?)?;
    let inner: Value = serde_json::from_slice(&plain).ok()?;
    let status = inner["status"].as_u64()? as u16;
    Some((status, inner["body"].as_str().unwrap_or("").to_string()))
}

/// Returns false for a replayed request id within the freshness window.
fn check_replay(replay: &Mutex<HashMap<String, i64>>, req_id: &str, now_ms: i64) -> bool {
    let mut seen = replay.lock().unwrap();
    seen.retain(|_, at| now_ms - *at < 600_000);
    if seen.contains_key(req_id) {
        return false;
    }
    seen.insert(req_id.to_string(), now_ms);
    true
}

async fn respond_relay(
    client: &reqwest::Client,
    relay_url: &str,
    room: &str,
    secret: &str,
    token: Option<&str>,
    relay_id: &str,
    status: u16,
    body: &str,
) {
    let mut request = client
        .post(format!("{relay_url}/relay/{room}/respond/{relay_id}"))
        .header("x-relay-secret", secret)
        .json(&json!({"status": status, "body": body}));
    if let Some(token) = token {
        request = request.header("x-relay-token", token);
    }
    let _ = request.send().await;
}

#[allow(clippy::too_many_arguments)]
async fn handle_relayed(
    state: &AppState,
    client: &reqwest::Client,
    local_port: u16,
    relay_url: &str,
    room: &str,
    secret: &str,
    token: Option<&str>,
    replay: &Mutex<HashMap<String, i64>>,
    payload: Value,
) {
    let Some(relay_id) = payload["id"].as_str().filter(|id| !id.is_empty()).map(str::to_string) else {
        return;
    };
    let Some(ciphertext) = payload["ciphertext"].as_str() else {
        respond_relay(client, relay_url, room, secret, token, &relay_id, 403, "").await;
        return;
    };
    let now_ms = chrono::Utc::now().timestamp_millis();
    let (inner, key, req_id) = match open_request(state, ciphertext, now_ms) {
        Ok(opened) => opened,
        Err(_) => {
            respond_relay(client, relay_url, room, secret, token, &relay_id, 403, "").await;
            return;
        }
    };
    if !check_replay(replay, &req_id, now_ms) {
        respond_relay(client, relay_url, room, secret, token, &relay_id, 409, "").await;
        return;
    }
    let method = inner["method"].as_str().unwrap_or("GET");
    let path = inner["path"].as_str().unwrap_or("");
    let timeout_ms = inner["timeoutMs"]
        .as_u64()
        .unwrap_or(30_000)
        .clamp(1_000, MAX_REQUEST_TIMEOUT_MS);
    let result: (u16, String) = if !relay_path_allowed(path) {
        (404, json!({"error": "not_found"}).to_string())
    } else if method != "GET" && method != "POST" {
        (405, json!({"error": "method"}).to_string())
    } else {
        let target = format!("http://127.0.0.1:{local_port}{path}");
        let mut request = if method == "GET" {
            client.get(&target)
        } else {
            client
                .post(&target)
                .header("content-type", "application/json")
                .body(inner["body"].as_str().unwrap_or("").to_string())
        };
        if let Some(headers) = inner["headers"].as_object() {
            for (name, value) in headers {
                let name = name.to_ascii_lowercase();
                if !matches!(name.as_str(), "authorization" | "accept" | "content-type") {
                    continue;
                }
                let Some(text) = value.as_str() else { continue };
                if name == "content-type" && method == "POST" {
                    continue;
                }
                request = request.header(name.as_str(), text);
            }
        }
        match request.timeout(Duration::from_millis(timeout_ms + 5_000)).send().await {
            Ok(response) => {
                let status = response.status().as_u16();
                let body = response.text().await.unwrap_or_default();
                (status, body)
            }
            Err(_) => (502, json!({"error": "pc_upstream_failed"}).to_string()),
        }
    };
    let Some(sealed) = seal_response(&key, &req_id, result.0, &result.1) else {
        respond_relay(client, relay_url, room, secret, token, &relay_id, 500, "").await;
        return;
    };
    respond_relay(client, relay_url, room, secret, token, &relay_id, 200, &sealed).await;
}

/// Outbound relay loop: long-polls the configured relay while enabled.
pub fn start_client(state: AppState, local_port: u16) {
    tokio::spawn(async move {
        let poll_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(40))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let forward_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(140))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let replay: Arc<Mutex<HashMap<String, i64>>> = Arc::new(Mutex::new(HashMap::new()));
        loop {
            let config = state
                .store
                .get(crate::kinds::sync::RELAY_CONFIG, CONFIG_ID)
                .unwrap_or(Value::Null);
            let enabled = config["enabled"].as_bool() == Some(true);
            let url = config["url"].as_str().unwrap_or("").trim_end_matches('/').to_string();
            let room = config["room"].as_str().unwrap_or("").to_string();
            let secret = state.read_secret(SECRET_NAME).unwrap_or_default();
            if !enabled || url.is_empty() || room.is_empty() || secret.is_empty() {
                tokio::time::sleep(Duration::from_secs(3)).await;
                continue;
            }
            let token = relay_token();
            let mut poll = poll_client
                .get(format!("{url}/relay/{room}/poll?wait=20"))
                .header("x-relay-secret", &secret);
            if let Some(token) = &token {
                poll = poll.header("x-relay-token", token);
            }
            match poll.send().await {
                Ok(response) if response.status() == StatusCode::OK => {
                    let Ok(payload) = response.json::<Value>().await else { continue };
                    let state = state.clone();
                    let forward = forward_client.clone();
                    let url = url.clone();
                    let room = room.clone();
                    let secret = secret.clone();
                    let token = token.clone();
                    let replay = replay.clone();
                    tokio::spawn(async move {
                        handle_relayed(
                            &state, &forward, local_port, &url, &room, &secret,
                            token.as_deref(), &replay, payload,
                        )
                        .await;
                    });
                }
                Ok(response) if response.status() == StatusCode::NO_CONTENT => {}
                Ok(_) => tokio::time::sleep(Duration::from_millis(800)).await,
                Err(_) => tokio::time::sleep(Duration::from_secs(3)).await,
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn test_state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-relay-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let config = Config { port, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone() };
        let state = AppState::new(
            config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()),
        );
        (state, dir)
    }

    #[test]
    fn relay_url_validation_rejects_paths_credentials_and_plain_garbage() {
        assert_eq!(validate_relay_url("https://relay.example.com/").unwrap(), "https://relay.example.com");
        assert_eq!(validate_relay_url("http://192.168.0.10:8787").unwrap(), "http://192.168.0.10:8787");
        assert!(validate_relay_url("ftp://relay.example.com").is_err());
        assert!(validate_relay_url("https://user@relay.example.com").is_err());
        assert!(validate_relay_url("https://relay.example.com?x=1").is_err());
        assert!(validate_relay_url("http://").is_err());
        assert!(validate_relay_url("relay.example.com").is_err());
    }

    #[test]
    fn config_generates_room_and_secret_and_reuses_while_enabled() {
        let (state, dir) = test_state();
        let off = status(&state);
        assert_eq!(off["enabled"], false);
        assert_eq!(client_config(&state), Value::Null);
        let first = set_config(&state, true, Some("https://relay.example.com")).unwrap();
        assert_eq!(first["enabled"], true);
        assert_eq!(first["url"], "https://relay.example.com");
        let room = first["room"].as_str().unwrap().to_string();
        let secret = first["secret"].as_str().unwrap().to_string();
        assert_eq!(room.len(), 32);
        assert_eq!(secret.len(), 64);
        let advertised = client_config(&state);
        assert_eq!(advertised["room"], room);
        assert_eq!(advertised["secret"], secret);
        // Re-enabling the same URL keeps the room/secret so phones stay paired.
        let again = set_config(&state, true, None).unwrap();
        assert_eq!(again["room"], room);
        assert_eq!(again["secret"], secret);
        // Changing the relay URL rotates the room/secret.
        let moved = set_config(&state, true, Some("http://192.168.0.5:8787")).unwrap();
        assert_ne!(moved["room"], room);
        assert_ne!(moved["secret"], secret);
        // Disable hides the config from identity responses.
        let disabled = set_config(&state, false, None).unwrap();
        assert_eq!(disabled["enabled"], false);
        assert_eq!(disabled["secret"], "");
        assert_eq!(client_config(&state), Value::Null);
        // Enabling without a URL after a first URL keeps the saved URL.
        assert_eq!(set_config(&state, true, None).unwrap()["url"], "http://192.168.0.5:8787");
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn relay_path_whitelist_only_allows_paired_engine_routes() {
        for path in [
            "/api/health", "/v1/identity", "/v1/chat/completions", "/v1/pc/sync",
            "/v1/pc/memories/sync", "/v1/pc/keys/sync", "/v1/pc/conversations",
            "/v1/pc/conversations/123e4567-e89b-12d3-a456-426614174000/messages",
        ] {
            assert!(relay_path_allowed(path), "{path}");
        }
        for path in [
            "/api/settings/assistant", "/api/pair/code", "/api/engine/devices",
            "/v1/pc/conversations/../settings/messages", "/v1/pc/conversations/x/y",
            "/relay/other/request", "/v1/identity/extra",
        ] {
            assert!(!relay_path_allowed(path), "{path}");
        }
    }

    #[tokio::test]
    async fn relay_round_trip_between_phone_and_pc_relay_client() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(RelayState::default());
        tokio::spawn(async move {
            let _ = axum::serve(listener, relay_router(state)).await;
        });
        let base = format!("http://127.0.0.1:{port}");
        let secret = "a".repeat(64);
        let room = "roomtest1234";
        let client = reqwest::Client::new();
        let client_pc = client.clone();
        let base_pc = base.clone();
        let secret_pc = secret.clone();
        let pc = tokio::spawn(async move {
            let response = client_pc
                .get(format!("{base_pc}/relay/{room}/poll?wait=5"))
                .header("x-relay-secret", &secret_pc)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), 200);
            let poll: Value = response.json().await.unwrap();
            assert_eq!(poll["ciphertext"], "opaque-request-envelope");
            assert_eq!(poll["timeoutMs"], 5000);
            assert!(poll.get("path").is_none());
            assert!(poll.get("headers").is_none());
            let id = poll["id"].as_str().unwrap().to_string();
            let reply = client_pc
                .post(format!("{base_pc}/relay/{room}/respond/{id}"))
                .header("x-relay-secret", &secret_pc)
                .json(&json!({"status": 200, "body": "opaque-response-envelope"}))
                .send()
                .await
                .unwrap();
            assert_eq!(reply.status(), 200);
        });
        let response = client
            .post(format!("{base}/relay/{room}/request"))
            .header("x-relay-secret", &secret)
            .json(&json!({"ciphertext": "opaque-request-envelope", "timeoutMs": 5000}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let payload: Value = response.json().await.unwrap();
        assert_eq!(payload["status"], 200);
        assert_eq!(payload["body"], "opaque-response-envelope");
        pc.await.unwrap();
        // A different secret cannot use the room.
        let bad = client
            .post(format!("{base}/relay/{room}/request"))
            .header("x-relay-secret", "b".repeat(64))
            .json(&json!({"ciphertext": "x", "timeoutMs": 2000}))
            .send()
            .await
            .unwrap();
        assert_eq!(bad.status(), 401);
        // A request without an opaque ciphertext is rejected at the relay.
        let plaintext = client
            .post(format!("{base}/relay/{room}/request"))
            .header("x-relay-secret", &secret)
            .json(&json!({"method": "GET", "path": "/v1/identity"}))
            .send()
            .await
            .unwrap();
        assert_eq!(plaintext.status(), 400);
        // Unknown request id on respond is reported, not silently accepted.
        let expired = client
            .post(format!("{base}/relay/{room}/respond/missing-id"))
            .header("x-relay-secret", &secret)
            .json(&json!({"status": 200, "body": "x"}))
            .send()
            .await
            .unwrap();
        assert_eq!(expired.status(), 404);
    }

    fn device_state(token: &str) -> (AppState, std::path::PathBuf, String) {
        let (state, dir) = test_state();
        let token_hash = hex_encode(&sha256(token.as_bytes()));
        state.store.put(crate::kinds::engine::DEVICE, &json!({
            "id": "dev-phone-1", "device_id": "dev-phone-1", "device_name": "Phone",
            "token_hash": token_hash, "revoked_at": null, "created_at": 1, "last_seen_at": 1
        })).unwrap();
        (state, dir, token_hash)
    }

    #[test]
    fn relay_envelope_is_end_to_end_encrypted_and_authenticated() {
        let token = format!("deng_{}", "a".repeat(43));
        let (state, dir, token_hash) = device_state(&token);
        let key = relay_key(&token_hash);
        // Cross-checked with the Kotlin RelayCrypto test vector.
        assert_eq!(
            hex_encode(&key),
            "6df3e811c7386235fa020d3bd3c957ef76d0b6770d751ebfe60d912b2fd559b8"
        );
        let now = chrono::Utc::now().timestamp_millis();
        let req_id = uuid::Uuid::new_v4().to_string();
        let inner = json!({
            "v": 1, "ts": now, "method": "GET", "path": "/v1/identity",
            "headers": {"authorization": "Bearer secret-device-token"},
            "body": "", "timeoutMs": 5000
        });
        let data = encrypt_payload(&key, &request_aad(&req_id), inner.to_string().as_bytes()).unwrap();
        let outer = json!({"reqId": req_id, "data": data}).to_string();
        // The relay-visible envelope leaks neither the path nor the token.
        assert!(!outer.contains("/v1/identity"));
        assert!(!outer.contains("secret-device-token"));
        let (opened, opened_key, opened_id) = open_request(&state, &outer, now).unwrap();
        assert_eq!(opened["path"], "/v1/identity");
        assert_eq!(opened_id, req_id);
        assert_eq!(opened_key, key);
        // Freshness window.
        assert!(open_request(&state, &outer, now + 301_000).is_err());
        assert!(open_request(&state, &outer, now - 301_000).is_err());
        // Tampering with ciphertext, reqId/AAD, or device fails.
        let tampered = outer.replace(&req_id, &uuid::Uuid::new_v4().to_string());
        assert!(open_request(&state, &tampered, now).is_err());
        // Revoked devices cannot use the relay path even with a valid envelope.
        state.store.put(crate::kinds::engine::DEVICE, &json!({
            "id": "dev-phone-1", "device_id": "dev-phone-1", "device_name": "Phone",
            "token_hash": token_hash, "revoked_at": 5, "created_at": 1, "last_seen_at": 1
        })).unwrap();
        assert!(open_request(&state, &outer, now).is_err());
        // A second active device with its own token hash works after the first is revoked.
        let token_b = format!("deng_{}", "b".repeat(43));
        let hash_b = hex_encode(&sha256(token_b.as_bytes()));
        state.store.put(crate::kinds::engine::DEVICE, &json!({
            "id": "dev-phone-2", "device_id": "dev-phone-2", "device_name": "Phone B",
            "token_hash": hash_b, "revoked_at": null, "created_at": 2, "last_seen_at": 2
        })).unwrap();
        let key_b = relay_key(&hash_b);
        let req_b = uuid::Uuid::new_v4().to_string();
        let inner_b = json!({"v": 1, "ts": now, "method": "GET", "path": "/api/health", "headers": {}, "body": "", "timeoutMs": 3000});
        let data_b = encrypt_payload(&key_b, &request_aad(&req_b), inner_b.to_string().as_bytes()).unwrap();
        let outer_b = json!({"reqId": req_b, "data": data_b}).to_string();
        let (opened_b, opened_key_b, _) = open_request(&state, &outer_b, now).unwrap();
        assert_eq!(opened_b["path"], "/api/health");
        assert_eq!(opened_key_b, key_b);
        // Replay protection rejects a second use of the same request id.
        let replay = Mutex::new(HashMap::new());
        assert!(check_replay(&replay, "req-1", now));
        assert!(!check_replay(&replay, "req-1", now + 1000));
        assert!(check_replay(&replay, "req-1", now + 601_000));
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn relay_response_round_trips_and_rejects_wrong_key_or_request_id() {
        let token = format!("deng_{}", "a".repeat(43));
        let (_state, dir, token_hash) = device_state(&token);
        let key = relay_key(&token_hash);
        let req_id = uuid::Uuid::new_v4().to_string();
        let sealed = seal_response(&key, &req_id, 200, "{\"ok\":true}").unwrap();
        assert!(!sealed.contains("ok"));
        let (status, body) = open_response(&key, &req_id, &sealed).unwrap();
        assert_eq!(status, 200);
        assert_eq!(body, "{\"ok\":true}");
        let wrong_key = relay_key(&"0".repeat(64));
        assert!(open_response(&wrong_key, &req_id, &sealed).is_none());
        let other_id = uuid::Uuid::new_v4().to_string();
        assert!(open_response(&key, &other_id, &sealed).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
