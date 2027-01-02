//! Home-PC engine pairing contract (docs/TAILSCALE-PLAN.md §4).
//!
//! Public listener (`127.0.0.1:4317`, proxied by Tailscale Serve):
//!   GET  /api/health              (bearer-aware minimal projection lives in system::health)
//!   POST /api/pair/start          (no auth; one-time setup code proves possession)
//!   GET  /api/pair/status         (X-Pair-Token)
//!   POST /api/pair/revoke         (Bearer deng_…)
//!   POST /v1/chat/completions     (Bearer deng_…; see engine_chat.rs)
//!
//! Admin listener (`127.0.0.1:4318`, NEVER exposed through Serve):
//!   POST /api/pair/code
//!   POST /api/engine/devices/token
//!   GET  /api/pair/pending
//!   POST /api/pair/approve
//!   GET  /api/engine/devices
//!   POST /api/engine/devices/{device_id}/revoke
//!
//! Only SHA-256 hashes of setup codes, poll tokens and device tokens are kept
//! (in memory for the short-lived pairing flow, in SQLite records for
//! devices). Plaintext device tokens exist only in the single approve → status
//! response and are never logged.
use crate::state::AppState;
use axum::{
    extract::{Path, Query, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use rand::RngCore;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tower_http::cors::CorsLayer;

pub const API_VERSION: u64 = 1;
pub const PAIR_CODE_TTL_SECONDS: i64 = 300;
const PAIR_START_LIMIT_PER_MINUTE: usize = 10;
const PAIR_CODE_MAX_FAILURES: u32 = 5;
pub const PAIR_TOKEN_PREFIX: &str = "pair_";
pub const DEVICE_TOKEN_PREFIX: &str = "deng_";

#[derive(Default)]
struct PairInner {
    code: Option<ActiveCode>,
    requests: HashMap<String, PairRequest>,
    /// Failure counter keyed by SHA-256 of the submitted setup code. Five
    /// failures for the same code discard it (410) until a new code is issued.
    failures: HashMap<[u8; 32], u32>,
    /// Sliding one-minute window of `/api/pair/start` attempts. Tailscale
    /// Serve terminates every inbound connection on loopback, so all forwarded
    /// attempts share this listener-wide bucket.
    start_attempts: VecDeque<Instant>,
}

struct ActiveCode {
    hash: [u8; 32],
    exp: i64,
    consumed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PairStatus {
    Pending,
    Approved,
    Denied,
}

struct PairRequest {
    request_id: String,
    poll_token_hash: [u8; 32],
    device_id: String,
    device_name: String,
    requested_at: i64,
    expires_at: i64,
    status: PairStatus,
    token_delivered: bool,
    issued_token: Option<String>,
}

/// In-memory pairing state shared by the public and admin listeners.
#[derive(Default)]
pub struct EnginePairState {
    inner: Mutex<PairInner>,
    #[cfg(test)]
    serve_origin_override: Mutex<Option<String>>,
}

impl EnginePairState {
    #[cfg(test)]
    pub fn set_serve_origin_for_test(&self, origin: Option<&str>) {
        *self.serve_origin_override.lock().unwrap() = origin.map(str::to_string);
    }
}

// ------------------------------------------------------------------ helpers

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn random_43() -> String {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn random_token(prefix: &str) -> String {
    format!("{prefix}{}", random_43())
}

fn sha256_bytes(value: &str) -> [u8; 32] {
    let digest = Sha256::digest(value.as_bytes());
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

fn sha256_hex(value: &str) -> String {
    sha256_bytes(value).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn constant_time_eq(left: &[u8; 32], right: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for index in 0..32 {
        diff |= left[index] ^ right[index];
    }
    diff == 0
}

fn valid_43(value: &str) -> bool {
    value.len() == 43
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// `pair_` + 43 base64url characters (32 random bytes).
pub fn valid_pair_code(value: &str) -> bool {
    value
        .strip_prefix(PAIR_TOKEN_PREFIX)
        .is_some_and(valid_43)
}

/// `deng_` + 43 base64url characters (32 random bytes).
pub fn valid_device_token(value: &str) -> bool {
    value
        .strip_prefix(DEVICE_TOKEN_PREFIX)
        .is_some_and(valid_43)
}

fn sanitize_display_name(raw: &str, max_chars: usize) -> Option<String> {
    let cleaned: String = raw.chars().filter(|ch| !ch.is_control()).collect();
    let trimmed = cleaned.trim();
    let count = trimmed.chars().count();
    if count == 0 || count > max_chars {
        return None;
    }
    Some(trimmed.to_string())
}

/// Consumer-facing PC name (1..40 chars, no control characters).
pub fn public_name() -> String {
    let raw = std::env::var("DOMINION_ENGINE_NAME")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "집 PC".to_string());
    sanitize_display_name(&raw, 40).unwrap_or_else(|| "집 PC".to_string())
}

pub fn pairing_disabled() -> bool {
    std::env::var("DOMINION_PAIRING_DISABLED")
        .map(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
        .unwrap_or(false)
}

pub(crate) fn json_response(status: StatusCode, value: Value) -> Response {
    let mut response = (status, Json(value)).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

pub(crate) fn error_json(status: StatusCode, code: &str) -> Response {
    json_response(status, json!({ "error": code }))
}

// -------------------------------------------------------------- device auth

fn device_kind() -> &'static str {
    crate::kinds::engine::DEVICE
}

fn find_device_by_token_hash(state: &AppState, hash_hex: &str) -> Option<Value> {
    state
        .store
        .all(device_kind())
        .into_iter()
        .find(|device| device["token_hash"].as_str() == Some(hash_hex))
}

fn device_revoked(device: &Value) -> bool {
    !device["revoked_at"].is_null()
}

/// Verifies `Authorization: Bearer deng_…` against stored token hashes.
/// Returns the device record or the contract 401 response.
pub fn authorize_engine(state: &AppState, headers: &HeaderMap) -> Result<Value, Response> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|token| valid_device_token(token));
    let Some(token) = token else {
        return Err(error_json(StatusCode::UNAUTHORIZED, "unauthorized"));
    };
    let hash = sha256_hex(token);
    match find_device_by_token_hash(state, &hash) {
        Some(device) if !device_revoked(&device) => Ok(device),
        Some(_) => Err(error_json(StatusCode::UNAUTHORIZED, "revoked")),
        None => Err(error_json(StatusCode::UNAUTHORIZED, "unauthorized")),
    }
}

pub fn touch_device(state: &AppState, device: &mut Value) {
    device["last_seen_at"] = json!(now_secs());
    let _ = state.store.put(device_kind(), device);
}

fn issue_device(state: &AppState, device_id: &str, device_name: &str) -> Result<(Value, String), Response> {
    let token = random_token(DEVICE_TOKEN_PREFIX);
    let now = now_secs();
    let record = json!({
        "id": device_id,
        "device_id": device_id,
        "device_name": device_name,
        "token_hash": sha256_hex(&token),
        "created_at": now,
        "last_seen_at": Value::Null,
        "revoked_at": Value::Null,
    });
    if state.store.put(device_kind(), &record).is_none() {
        return Err(error_json(StatusCode::INTERNAL_SERVER_ERROR, "storage_unavailable"));
    }
    Ok((record, token))
}

fn public_device(record: &Value) -> Value {
    json!({
        "device_id": record["device_id"],
        "device_name": record["device_name"],
        "created_at": record["created_at"],
        "last_seen_at": record["last_seen_at"],
        "revoked_at": record["revoked_at"],
    })
}

// ------------------------------------------------------------ public routes

/// `POST /api/pair/start` — no auth; the one-time setup code is the proof.
pub async fn pair_start(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    if pairing_disabled() {
        return error_json(StatusCode::NOT_FOUND, "pairing_disabled");
    }
    {
        let mut inner = state.engine_pair.inner.lock().unwrap();
        let now = Instant::now();
        while inner
            .start_attempts
            .front()
            .is_some_and(|stamp| now.duration_since(*stamp) >= Duration::from_secs(60))
        {
            inner.start_attempts.pop_front();
        }
        if inner.start_attempts.len() >= PAIR_START_LIMIT_PER_MINUTE {
            return error_json(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
        }
        inner.start_attempts.push_back(now);
    }

    if body["v"].as_i64() != Some(API_VERSION as i64) {
        return error_json(StatusCode::BAD_REQUEST, "invalid_request");
    }
    let Some(code) = body["code"].as_str().filter(|code| valid_pair_code(code)) else {
        return error_json(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let Some(device_id) = body["device_id"]
        .as_str()
        .and_then(|value| uuid::Uuid::parse_str(value).ok())
        .map(|value| value.to_string())
    else {
        return error_json(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let Some(device_name) = body["device_name"]
        .as_str()
        .and_then(|value| sanitize_display_name(value, 60))
    else {
        return error_json(StatusCode::BAD_REQUEST, "invalid_request");
    };
    for field in ["app", "app_version"] {
        if let Some(value) = body.get(field).and_then(Value::as_str) {
            if value.chars().count() > 64 || value.chars().any(char::is_control) {
                return error_json(StatusCode::BAD_REQUEST, "invalid_request");
            }
        }
    }

    let code_hash = sha256_bytes(code);
    let now = now_secs();
    let mut inner = state.engine_pair.inner.lock().unwrap();
    if inner.failures.get(&code_hash).is_some_and(|count| *count >= PAIR_CODE_MAX_FAILURES) {
        return error_json(StatusCode::GONE, "code_expired");
    }
    let Some(active) = inner.code.as_ref() else {
        return if record_code_failure(&mut inner, code_hash) {
            error_json(StatusCode::GONE, "code_expired")
        } else {
            error_json(StatusCode::UNAUTHORIZED, "invalid_code")
        };
    };
    if !constant_time_eq(&code_hash, &active.hash) {
        return if record_code_failure(&mut inner, code_hash) {
            error_json(StatusCode::GONE, "code_expired")
        } else {
            error_json(StatusCode::UNAUTHORIZED, "invalid_code")
        };
    }
    if active.consumed {
        return error_json(StatusCode::CONFLICT, "code_in_use");
    }
    if now > active.exp {
        inner.code = None;
        return error_json(StatusCode::GONE, "code_expired");
    }
    let exp = active.exp;
    if let Some(active) = inner.code.as_mut() {
        active.consumed = true;
    }
    let request_id = uuid::Uuid::new_v4().to_string();
    let poll_token = random_43();
    inner.requests.insert(
        request_id.clone(),
        PairRequest {
            request_id: request_id.clone(),
            poll_token_hash: sha256_bytes(&poll_token),
            device_id,
            device_name,
            requested_at: now,
            expires_at: exp,
            status: PairStatus::Pending,
            token_delivered: false,
            issued_token: None,
        },
    );
    drop(inner);
    json_response(
        StatusCode::OK,
        json!({
            "request_id": request_id,
            "poll_token": poll_token,
            "expires_in": (exp - now).clamp(1, PAIR_CODE_TTL_SECONDS),
        }),
    )
}

/// Returns true once this code hash reached the failure limit and is discarded.
fn record_code_failure(inner: &mut PairInner, code_hash: [u8; 32]) -> bool {
    if inner.failures.len() > 4096 {
        inner.failures.retain(|_, count| *count < PAIR_CODE_MAX_FAILURES);
    }
    let count = inner.failures.entry(code_hash).or_insert(0);
    *count = count.saturating_add(1);
    *count >= PAIR_CODE_MAX_FAILURES
}

/// `GET /api/pair/status?request_id=…` with header `X-Pair-Token`.
pub async fn pair_status(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Some(request_id) = query.get("request_id").filter(|value| !value.is_empty()) else {
        return error_json(StatusCode::GONE, "expired_or_consumed");
    };
    let mut inner = state.engine_pair.inner.lock().unwrap();
    let Some(request) = inner.requests.get(request_id) else {
        return error_json(StatusCode::GONE, "expired_or_consumed");
    };
    let presented = headers
        .get("x-pair-token")
        .and_then(|value| value.to_str().ok())
        .filter(|value| valid_43(value))
        .map(sha256_bytes);
    if !presented
        .map(|hash| constant_time_eq(&hash, &request.poll_token_hash))
        .unwrap_or(false)
    {
        return error_json(StatusCode::FORBIDDEN, "bad_poll_token");
    }
    let now = now_secs();
    if now > request.expires_at {
        inner.requests.remove(request_id);
        return error_json(StatusCode::GONE, "expired_or_consumed");
    }
    match request.status {
        PairStatus::Pending => json_response(StatusCode::OK, json!({"status": "pending"})),
        PairStatus::Denied => error_json(StatusCode::FORBIDDEN, "denied"),
        PairStatus::Approved => {
            if request.token_delivered {
                inner.requests.remove(request_id);
                return error_json(StatusCode::GONE, "expired_or_consumed");
            }
            let Some(token) = request.issued_token.clone() else {
                inner.requests.remove(request_id);
                return error_json(StatusCode::GONE, "expired_or_consumed");
            };
            // Single delivery: forget the request and the plaintext token as
            // soon as the body is built.
            inner.requests.remove(request_id);
            #[cfg(not(test))]
            {
                drop(inner);
                clear_pairing_advertisement();
            }
            json_response(
                StatusCode::OK,
                json!({"status": "approved", "device_token": token}),
            )
        }
    }
}

/// `POST /api/pair/revoke` — the calling device's own token is revoked.
pub async fn pair_revoke(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let mut device = match authorize_engine(&state, &headers) {
        Ok(device) => device,
        Err(response) => return response,
    };
    device["revoked_at"] = json!(now_secs());
    device["last_seen_at"] = json!(now_secs());
    if state.store.put(device_kind(), &device).is_none() {
        return error_json(StatusCode::INTERNAL_SERVER_ERROR, "storage_unavailable");
    }
    json_response(StatusCode::OK, json!({"status": "revoked"}))
}

// ------------------------------------------------------------- admin routes

pub(crate) async fn resolve_serve_origin(state: &AppState) -> Result<String, String> {
    #[cfg(test)]
    if let Some(origin) = state.engine_pair.serve_origin_override.lock().unwrap().clone() {
        return validate_serve_origin(&origin);
    }
    if let Ok(value) = std::env::var("DOMINION_SERVE_URL") {
        let value = value.trim();
        if !value.is_empty() {
            return validate_serve_origin(value);
        }
    }
    for binary in ["tailscale", "/Applications/Tailscale.app/Contents/MacOS/Tailscale"] {
        let output = tokio::time::timeout(
            Duration::from_secs(2),
            tokio::process::Command::new(binary)
                .args(["serve", "status", "--json"])
                .output(),
        )
        .await;
        let Ok(Ok(output)) = output else { continue };
        if !output.status.success() {
            continue;
        }
        let Ok(status) = serde_json::from_slice::<Value>(&output.stdout) else {
            continue;
        };
        if let Some(origin) = origin_from_serve_status(&status, state.config.port) {
            return Ok(origin);
        }
    }
    Err("tailscale serve status unavailable; run `tailscale serve --bg 4317` or set DOMINION_SERVE_URL".into())
}

fn origin_from_serve_status(status: &Value, port: u16) -> Option<String> {
    let web = status.get("Web")?.as_object()?;
    for (host_port, entry) in web {
        let Some(host) = host_port.strip_suffix(":443") else { continue };
        let handlers = entry.get("Handlers")?.as_object()?;
        let proxies_here = handlers.values().any(|handler| {
            handler
                .get("Proxy")
                .and_then(Value::as_str)
                .is_some_and(|proxy| {
                    let proxy = proxy.trim_end_matches('/');
                    proxy == format!("http://127.0.0.1:{port}")
                        || proxy == format!("http://localhost:{port}")
                })
        });
        if proxies_here {
            if let Ok(origin) = validate_serve_origin(&format!("https://{host}")) {
                return Some(origin);
            }
        }
    }
    None
}

/// True when port 443 on this node is already owned by something other than
/// this engine's loopback listener. Consumer pairing must never clobber an
/// unrelated Tailscale Serve/Funnel-style configuration automatically.
fn serve_port_443_foreign(status: &Value, port: u16) -> bool {
    let expected_loopback = format!("http://127.0.0.1:{port}");
    let expected_localhost = format!("http://localhost:{port}");
    if let Some(web) = status.get("Web").and_then(Value::as_object) {
        for (host_port, entry) in web {
            if !host_port.ends_with(":443") {
                continue;
            }
            let root_proxy = entry
                .get("Handlers")
                .and_then(Value::as_object)
                .and_then(|handlers| handlers.get("/"))
                .and_then(|root| root.get("Proxy"))
                .and_then(Value::as_str)
                .map(|proxy| proxy.trim_end_matches('/').to_string());
            match root_proxy {
                Some(proxy) if proxy == expected_loopback || proxy == expected_localhost => {}
                _ => return true,
            }
        }
    }
    let has_tcp_443 = status
        .get("TCP")
        .and_then(Value::as_object)
        .is_some_and(|tcp| tcp.contains_key("443"));
    if has_tcp_443 && origin_from_serve_status(status, port).is_none() {
        return true;
    }
    false
}

async fn tailscale_json(args: &[&str]) -> Option<Value> {
    for binary in ["tailscale", "/Applications/Tailscale.app/Contents/MacOS/Tailscale"] {
        let output = tokio::time::timeout(
            Duration::from_secs(3),
            tokio::process::Command::new(binary).args(args).output(),
        )
        .await;
        let Ok(Ok(output)) = output else { continue };
        if !output.status.success() {
            continue;
        }
        if let Ok(value) = serde_json::from_slice::<Value>(&output.stdout) {
            return Some(value);
        }
    }
    None
}

async fn run_tailscale(args: &[&str]) -> bool {
    for binary in ["tailscale", "/Applications/Tailscale.app/Contents/MacOS/Tailscale"] {
        let output = tokio::time::timeout(
            Duration::from_secs(5),
            tokio::process::Command::new(binary).args(args).output(),
        )
        .await;
        if let Ok(Ok(output)) = output {
            if output.status.success() {
                return true;
            }
        }
    }
    false
}

/// Resolves the public Serve URL, enabling `tailscale serve --bg <port>` on
/// demand for consumer users when port 443 is free. Never overrides another
/// service already using 443 and never uses Tailscale Funnel.
async fn ensure_serve_origin(state: &AppState) -> Result<String, String> {
    if let Ok(origin) = resolve_serve_origin(state).await {
        return Ok(origin);
    }
    #[cfg(test)]
    {
        Err("serve_url_unavailable".into())
    }
    #[cfg(not(test))]
    {
        let port = state.config.port;
        let Some(status) = tailscale_json(&["serve", "status", "--json"]).await else {
            return Err("serve_url_unavailable".into());
        };
        if origin_from_serve_status(&status, port).is_none() && serve_port_443_foreign(&status, port) {
            return Err("serve_port_in_use".into());
        }
        let port_text = port.to_string();
        if !run_tailscale(&["serve", "--bg", &port_text]).await {
            return Err("serve_url_unavailable".into());
        }
        for _ in 0..10 {
            if let Ok(origin) = resolve_serve_origin(state).await {
                return Ok(origin);
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        Err("serve_url_unavailable".into())
    }
}

/// Validates a Tailscale Serve HTTPS origin (`https://*.ts.net`, no port).
pub fn validate_serve_origin(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return Err("serve origin must use https".into());
    };
    if rest.is_empty()
        || rest.contains('@')
        || rest.contains('?')
        || rest.contains('#')
        || rest.contains('/')
        || rest.chars().any(char::is_control)
    {
        return Err("serve origin must be scheme://host only".into());
    }
    let host = rest.to_ascii_lowercase();
    // Allow an explicit :443, drop it for the normalized origin.
    let host = host.strip_suffix(":443").unwrap_or(&host).to_string();
    if host.len() > 253 || !host.ends_with(".ts.net") {
        return Err("serve origin must be a *.ts.net MagicDNS name".into());
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() != 4 {
        return Err("serve origin must be https://<machine>.<tailnet>.ts.net".into());
    }
    for label in &labels {
        if label.is_empty()
            || label.len() > 63
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            return Err("invalid MagicDNS label".into());
        }
    }
    Ok(format!("https://{host}"))
}

/// Local-only mDNS advertisement (`_dominion._tcp`) so a phone on the same
/// Wi-Fi can find this PC and pair without typing an address or scanning QR.
static PAIR_ADVERTISEMENT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn advertise_pairing(port: u16, name: &str, code: &str, exp: i64, url: &str) {
    let suffix: String = sha256_hex(code).chars().take(8).collect();
    let label = format!("dominion-{suffix}");
    let mut props = vec![
        ("v", "1".to_string()),
        ("name", name.to_string()),
        ("code", code.to_string()),
        ("exp", exp.to_string()),
    ];
    // The phone stores this Tailscale Serve origin as a fallback so a LAN
    // pairing keeps working outside the home Wi-Fi when Tailscale is on.
    if validate_serve_origin(url).is_ok() {
        props.push(("url", url.to_string()));
    }
    let mut guard = PAIR_ADVERTISEMENT.lock().unwrap();
    if let Some(previous) = guard.take() {
        crate::api::discovery::unregister(&previous);
    }
    *guard = crate::api::discovery::register(
        crate::api::discovery::PAIR_SERVICE,
        &label,
        &label,
        port,
        &props,
    );
}

fn clear_pairing_advertisement() {
    if let Some(previous) = PAIR_ADVERTISEMENT.lock().unwrap().take() {
        crate::api::discovery::unregister(&previous);
    }
}

/// `POST /api/pair/code` — issues a new one-time setup code/QR payload.
pub async fn admin_pair_code(State(state): State<AppState>, Json(_body): Json<Value>) -> Response {
    if pairing_disabled() {
        return error_json(StatusCode::FORBIDDEN, "pairing_disabled");
    }
    let origin = match ensure_serve_origin(&state).await {
        Ok(origin) => origin,
        Err(code) => return error_json(StatusCode::SERVICE_UNAVAILABLE, &code),
    };
    let code = random_token(PAIR_TOKEN_PREFIX);
    let exp = now_secs() + PAIR_CODE_TTL_SECONDS;
    let name = public_name();
    #[cfg(not(test))]
    advertise_pairing(state.config.port, &name, &code, exp, &origin);
    {
        let mut inner = state.engine_pair.inner.lock().unwrap();
        inner.code = Some(ActiveCode {
            hash: sha256_bytes(&code),
            exp,
            consumed: false,
        });
        inner.failures.clear();
        let now = now_secs();
        inner.requests.retain(|_, request| request.expires_at >= now);
    }
    json_response(
        StatusCode::OK,
        json!({
            "code": code,
            "exp": exp,
            "payload": {
                "v": API_VERSION,
                "url": origin,
                "code": code,
                "exp": exp,
                "name": name,
            },
        }),
    )
}

/// `POST /api/engine/devices/token` — Step 1 manual URL + token issuance.
pub async fn admin_create_device_token(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let Some(device_name) = body["device_name"]
        .as_str()
        .and_then(|value| sanitize_display_name(value, 60))
    else {
        return error_json(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let device_id = uuid::Uuid::new_v4().to_string();
    match issue_device(&state, &device_id, &device_name) {
        Ok((_record, token)) => json_response(
            StatusCode::OK,
            json!({"device_id": device_id, "device_token": token}),
        ),
        Err(response) => response,
    }
}

/// `GET /api/pair/pending` — approval list for the PC screen.
pub async fn admin_pending(State(state): State<AppState>) -> Response {
    let inner = state.engine_pair.inner.lock().unwrap();
    let now = now_secs();
    let mut pending: Vec<&PairRequest> = inner
        .requests
        .values()
        .filter(|request| request.status == PairStatus::Pending && request.expires_at >= now)
        .collect();
    pending.sort_by_key(|request| request.requested_at);
    json_response(
        StatusCode::OK,
        json!({
            "pending": pending
                .iter()
                .map(|request| json!({
                    "request_id": request.request_id,
                    "device_id": request.device_id,
                    "device_name": request.device_name,
                    "requested_at": request.requested_at,
                }))
                .collect::<Vec<_>>(),
        }),
    )
}

/// `POST /api/pair/approve` — admin-only approve/deny. Loops back through the
/// pending list only; the phone can never reach this route.
pub async fn admin_approve(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let Some(request_id) = body["request_id"].as_str().filter(|value| !value.is_empty()) else {
        return error_json(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let decision = body["decision"].as_str().unwrap_or("");
    if !matches!(decision, "approve" | "deny") {
        return error_json(StatusCode::BAD_REQUEST, "invalid_request");
    }
    let mut inner = state.engine_pair.inner.lock().unwrap();
    let Some(request) = inner.requests.get(request_id) else {
        return error_json(StatusCode::NOT_FOUND, "not_found");
    };
    if now_secs() > request.expires_at {
        inner.requests.remove(request_id);
        return error_json(StatusCode::GONE, "expired_or_consumed");
    }
    if request.status != PairStatus::Pending {
        return error_json(StatusCode::CONFLICT, "already_decided");
    }
    let device_id = request.device_id.clone();
    let device_name = request.device_name.clone();
    if decision == "deny" {
        if let Some(request) = inner.requests.get_mut(request_id) {
            request.status = PairStatus::Denied;
        }
        #[cfg(not(test))]
        clear_pairing_advertisement();
        return json_response(
            StatusCode::OK,
            json!({"status": "denied", "device_id": device_id}),
        );
    }
    let token = match issue_device(&state, &device_id, &device_name) {
        Ok((_record, token)) => token,
        Err(response) => return response,
    };
    if let Some(request) = inner.requests.get_mut(request_id) {
        request.status = PairStatus::Approved;
        request.issued_token = Some(token);
        request.token_delivered = false;
    }
    #[cfg(not(test))]
    clear_pairing_advertisement();
    json_response(
        StatusCode::OK,
        json!({"status": "approved", "device_id": device_id}),
    )
}

/// `GET /api/engine/devices` — device list with hashes stripped.
pub async fn admin_devices(State(state): State<AppState>) -> Response {
    let mut devices: Vec<Value> = state
        .store
        .all(device_kind())
        .iter()
        .map(public_device)
        .collect();
    devices.sort_by(|left, right| {
        right["created_at"]
            .as_i64()
            .unwrap_or(0)
            .cmp(&left["created_at"].as_i64().unwrap_or(0))
    });
    json_response(StatusCode::OK, json!({ "devices": devices }))
}

/// `POST /api/engine/devices/{device_id}/revoke`.
pub async fn admin_revoke_device(
    State(state): State<AppState>,
    Path(device_id): Path<String>,
) -> Response {
    let Some(mut record) = state.store.get(device_kind(), &device_id) else {
        return error_json(StatusCode::NOT_FOUND, "not_found");
    };
    if record["revoked_at"].is_null() {
        record["revoked_at"] = json!(now_secs());
        if state.store.put(device_kind(), &record).is_none() {
            return error_json(StatusCode::INTERNAL_SERVER_ERROR, "storage_unavailable");
        }
    }
    json_response(StatusCode::OK, json!({"status": "revoked"}))
}

// --------------------------------------------------------------- admin guard

async fn admin_guard(
    State((main_port, admin_port)): State<(u16, u16)>,
    request: Request,
    next: Next,
) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .map(str::to_ascii_lowercase);
    let host_ok = match host.as_deref() {
        Some(host) => {
            host == format!("127.0.0.1:{admin_port}") || host == format!("localhost:{admin_port}")
        }
        // In-process Router::oneshot tests omit the Host header entirely.
        None => cfg!(test),
    };
    if !host_ok {
        return error_json(StatusCode::FORBIDDEN, "untrusted_host");
    }
    if let Some(origin) = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
    {
        let allowed = [
            format!("http://127.0.0.1:{main_port}"),
            format!("http://localhost:{main_port}"),
            format!("http://127.0.0.1:{admin_port}"),
            format!("http://localhost:{admin_port}"),
        ];
        if !allowed.iter().any(|candidate| candidate == origin) {
            return error_json(StatusCode::FORBIDDEN, "untrusted_origin");
        }
    }
    next.run(request).await
}

/// Router for the loopback-only admin listener (`127.0.0.1:4318`). It must
/// never be mounted on the public engine listener.
pub fn admin_router(state: AppState, admin_port: u16) -> Router {
    let main_port = state.config.port;
    let mut origins = Vec::new();
    for port in [main_port, admin_port] {
        for host in ["127.0.0.1", "localhost"] {
            if let Ok(origin) = format!("http://{host}:{port}").parse::<HeaderValue>() {
                origins.push(origin);
            }
        }
    }
    let cors = CorsLayer::new()
        .allow_origin(origins)
        .allow_methods([
            axum::http::Method::GET,
            axum::http::Method::POST,
            axum::http::Method::OPTIONS,
        ])
        .allow_headers([header::CONTENT_TYPE]);
    Router::new()
        .route("/api/pair/code", post(admin_pair_code))
        .route("/api/engine/devices/token", post(admin_create_device_token))
        .route("/api/pair/pending", get(admin_pending))
        .route("/api/pair/approve", post(admin_approve))
        .route("/api/engine/devices", get(admin_devices))
        .route(
            "/api/engine/devices/:device_id/revoke",
            post(admin_revoke_device),
        )
        // PC-to-PC linking/sync management (loopback admin only).
        .route("/api/peer/status", get(crate::api::peer_sync::admin_status))
        .route("/api/peer/link", post(crate::api::peer_sync::admin_link))
        .route("/api/peer/approve", post(crate::api::peer_sync::admin_approve))
        .route("/api/peer/cancel", post(crate::api::peer_sync::admin_cancel))
        .route("/api/peer/sync", post(crate::api::peer_sync::admin_sync))
        .route("/api/peer/unlink", post(crate::api::peer_sync::admin_unlink))
        .layer(axum::extract::DefaultBodyLimit::max(16 * 1024))
        .layer(middleware::from_fn_with_state(
            (main_port, admin_port),
            admin_guard,
        ))
        .layer(cors)
        .with_state(state)
}

// -------------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;

    fn test_state() -> AppState {
        let root = std::env::temp_dir().join(format!("dominion-engine-pair-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let config = Config {
            port,
            data_dir: root.clone(),
            web_dir: root.join("web"),
            workspace: root,
        };
        let state = AppState::new(
            config.clone(),
            Store::open(&config.db_path()).unwrap(),
            Vault::open(&config.key_path()),
        );
        state
            .engine_pair
            .set_serve_origin_for_test(Some("https://house-pc.tailXXXX.ts.net"));
        state
    }

    async fn spawn(router: Router) -> String {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        format!("http://127.0.0.1:{port}")
    }

    async fn spawn_public(state: &AppState) -> String {
        spawn(crate::api::router(state.clone())).await
    }

    async fn spawn_admin(state: &AppState) -> String {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let router = admin_router(state.clone(), port);
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        format!("http://127.0.0.1:{port}")
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap()
    }

    #[test]
    fn token_shapes_match_contract() {
        let pair = random_token(PAIR_TOKEN_PREFIX);
        let device = random_token(DEVICE_TOKEN_PREFIX);
        assert!(valid_pair_code(&pair));
        assert!(valid_device_token(&device));
        assert!(!valid_pair_code(&device));
        assert!(!valid_device_token(&pair));
        assert!(!valid_pair_code("pair_short"));
        assert!(!valid_device_token(&"deng_".repeat(2)));
        assert_eq!(sha256_hex("a").len(), 64);
    }

    #[test]
    fn serve_origin_accepts_only_https_ts_net() {
        assert_eq!(
            validate_serve_origin("https://house-pc.tail1234.ts.net").unwrap(),
            "https://house-pc.tail1234.ts.net"
        );
        assert_eq!(
            validate_serve_origin("https://House-PC.tail1234.ts.net:443/").unwrap(),
            "https://house-pc.tail1234.ts.net"
        );
        for rejected in [
            "http://house-pc.tail1234.ts.net",
            "https://house-pc.example.com",
            "https://100.64.1.2",
            "https://house-pc.tail1234.ts.net/path",
            "https://user@house-pc.tail1234.ts.net",
            "https://house-pc.tail1234.ts.net?q=1",
            "https://ts.net",
            "https://a.b.c.d.ts.net",
            "https://-bad.tail1234.ts.net",
        ] {
            assert!(validate_serve_origin(rejected).is_err(), "{rejected}");
        }
    }

    #[test]
    fn serve_status_selects_proxy_for_this_engine_port() {
        let status = json!({
            "Web": {
                "house-pc.tail1234.ts.net:443": {
                    "Handlers": { "/": { "Proxy": "http://127.0.0.1:4317" } }
                },
                "other.tail9999.ts.net:443": {
                    "Handlers": { "/": { "Proxy": "http://127.0.0.1:9999" } }
                }
            }
        });
        assert_eq!(
            origin_from_serve_status(&status, 4317).unwrap(),
            "https://house-pc.tail1234.ts.net"
        );
        assert!(origin_from_serve_status(&status, 4319).is_none());
    }

    #[tokio::test]
    async fn manual_token_health_and_revoke_contract() {
        let state = test_state();
        let admin = spawn_admin(&state).await;
        let public = spawn_public(&state).await;
        let http = client();

        // Health without a bearer on a forwarded (non-local) host is minimal.
        let minimal: Value = http
            .get(format!("{public}/api/health"))
            .header("Host", "house-pc.tail1234.ts.net")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(minimal["status"], "ok");
        assert_eq!(minimal["api_version"], 1);
        assert!(minimal.get("commit").is_none());
        assert!(minimal.get("version").is_none());

        // Local desktop UI keeps the legacy full health shape.
        let legacy: Value = http
            .get(format!("{public}/api/health"))
            .header("Host", format!("127.0.0.1:{}", state.config.port))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(legacy["ok"], true);
        assert_eq!(legacy["service"], "dominion");

        let issued: Value = http
            .post(format!("{admin}/api/engine/devices/token"))
            .json(&json!({"device_name": "내 폰"}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let token = issued["device_token"].as_str().unwrap().to_string();
        assert!(valid_device_token(&token));
        assert!(issued["device_id"].as_str().is_some());

        // Token hash only is persisted.
        let stored = state.store.all(device_kind());
        assert_eq!(stored.len(), 1);
        assert!(stored[0].get("token").is_none());
        assert_eq!(stored[0]["token_hash"], sha256_hex(&token));
        assert!(!stored[0].to_string().contains(&token));

        let ok: Value = http
            .get(format!("{public}/api/health"))
            .header("Host", "house-pc.tail1234.ts.net")
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(ok["authenticated"], true);
        assert_eq!(ok["status"], "ok");

        let wrong = http
            .get(format!("{public}/api/health"))
            .bearer_auth(random_token(DEVICE_TOKEN_PREFIX))
            .send()
            .await
            .unwrap();
        assert_eq!(wrong.status(), 401);
        assert_eq!(wrong.json::<Value>().await.unwrap()["error"], "unauthorized");

        let revoked: Value = http
            .post(format!("{public}/api/pair/revoke"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(revoked["status"], "revoked");
        let after = http
            .get(format!("{public}/api/health"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(after.status(), 401);
        assert_eq!(after.json::<Value>().await.unwrap()["error"], "revoked");

        let devices: Value = http
            .get(format!("{admin}/api/engine/devices"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(devices["devices"][0]["device_id"], issued["device_id"]);
        assert!(devices["devices"][0]["revoked_at"].is_i64());
        assert!(devices["devices"][0].get("token_hash").is_none());
    }

    #[tokio::test]
    async fn qr_pairing_flow_delivers_token_once_and_blocks_public_admin_routes() {
        let state = test_state();
        let admin = spawn_admin(&state).await;
        let public = spawn_public(&state).await;
        let http = client();

        // Admin routes must not exist on the public listener (404, not 403),
        // including when reached through a forwarded ts.net Host.
        for (method, path) in [
            ("POST", "/api/pair/approve"),
            ("GET", "/api/pair/pending"),
            ("POST", "/api/pair/code"),
            ("GET", "/api/engine/devices"),
            ("POST", "/api/engine/devices/token"),
            ("POST", "/api/engine/devices/x/revoke"),
        ] {
            let request = if method == "POST" {
                http.post(format!("{public}{path}"))
            } else {
                http.get(format!("{public}{path}"))
            };
            let response = request
                .header("Host", "house-pc.tail1234.ts.net")
                .json(&json!({}))
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), 404, "{method} {path}");
        }

        let issued: Value = http
            .post(format!("{admin}/api/pair/code"))
            .json(&json!({}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let code = issued["code"].as_str().unwrap().to_string();
        assert!(valid_pair_code(&code));
        let payload = &issued["payload"];
        let keys: Vec<&String> = payload.as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 5);
        assert_eq!(payload["v"], 1);
        assert_eq!(payload["url"], "https://house-pc.tailxxxx.ts.net");
        assert_eq!(payload["code"], code);
        assert!(payload["exp"].as_i64().unwrap() > now_secs());
        assert_eq!(payload["name"], "집 PC");
        assert!(!payload.to_string().contains("deng_"));

        let device_id = uuid::Uuid::new_v4().to_string();
        let started: Value = http
            .post(format!("{public}/api/pair/start"))
            .header("Host", "house-pc.tail1234.ts.net")
            .json(&json!({
                "v": 1, "code": code, "device_id": device_id,
                "device_name": "내 폰", "app": "dominion-app", "app_version": "0.1.0"
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let request_id = started["request_id"].as_str().unwrap().to_string();
        let poll_token = started["poll_token"].as_str().unwrap().to_string();
        assert!(valid_43(&poll_token));
        assert!(started["expires_in"].as_i64().unwrap() <= 300);

        // Second device with the same QR gets 409 code_in_use.
        let reuse = http
            .post(format!("{public}/api/pair/start"))
            .json(&json!({
                "v": 1, "code": code, "device_id": uuid::Uuid::new_v4().to_string(),
                "device_name": "다른 폰", "app": "dominion-app", "app_version": "0.1.0"
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(reuse.status(), 409);
        assert_eq!(reuse.json::<Value>().await.unwrap()["error"], "code_in_use");

        // Pending list is visible to the PC screen only.
        let pending: Value = http
            .get(format!("{admin}/api/pair/pending"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(pending["pending"][0]["request_id"], request_id);
        assert_eq!(pending["pending"][0]["device_name"], "내 폰");

        // Status requires the poll token and stays pending before approval.
        let no_token = http
            .get(format!("{public}/api/pair/status?request_id={request_id}"))
            .send()
            .await
            .unwrap();
        assert_eq!(no_token.status(), 403);
        let pending_status: Value = http
            .get(format!("{public}/api/pair/status?request_id={request_id}"))
            .header("X-Pair-Token", &poll_token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(pending_status["status"], "pending");

        let approved: Value = http
            .post(format!("{admin}/api/pair/approve"))
            .json(&json!({"request_id": request_id, "decision": "approve"}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(approved["status"], "approved");
        assert_eq!(approved["device_id"], device_id);

        let delivered: Value = http
            .get(format!("{public}/api/pair/status?request_id={request_id}"))
            .header("X-Pair-Token", &poll_token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let token = delivered["device_token"].as_str().unwrap().to_string();
        assert!(valid_device_token(&token));

        // The token is delivered exactly once; the next poll is 410.
        let again = http
            .get(format!("{public}/api/pair/status?request_id={request_id}"))
            .header("X-Pair-Token", &poll_token)
            .send()
            .await
            .unwrap();
        assert_eq!(again.status(), 410);

        let health = http
            .get(format!("{public}/api/health"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(health.status(), 200);
        assert_eq!(health.json::<Value>().await.unwrap()["authenticated"], true);
    }

    #[tokio::test]
    async fn denied_expired_and_invalid_codes_follow_contract() {
        let state = test_state();
        let admin = spawn_admin(&state).await;
        let public = spawn_public(&state).await;
        let http = client();

        for _ in 0..4 {
            let response = http
                .post(format!("{public}/api/pair/start"))
                .json(&json!({
                    "v": 1, "code": random_token(PAIR_TOKEN_PREFIX),
                    "device_id": uuid::Uuid::new_v4().to_string(),
                    "device_name": "phone", "app": "dominion-app", "app_version": "1"
                }))
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), 401);
            assert_eq!(response.json::<Value>().await.unwrap()["error"], "invalid_code");
        }

        // Issuing a new code resets the failure bucket for brute-forced codes.
        let issued: Value = http
            .post(format!("{admin}/api/pair/code"))
            .json(&json!({}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let code = issued["code"].as_str().unwrap().to_string();
        let started: Value = http
            .post(format!("{public}/api/pair/start"))
            .json(&json!({
                "v": 1, "code": code, "device_id": uuid::Uuid::new_v4().to_string(),
                "device_name": "phone", "app": "dominion-app", "app_version": "1"
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let request_id = started["request_id"].as_str().unwrap().to_string();
        let poll_token = started["poll_token"].as_str().unwrap().to_string();

        let denied: Value = http
            .post(format!("{admin}/api/pair/approve"))
            .json(&json!({"request_id": request_id, "decision": "deny"}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(denied["status"], "denied");
        let status = http
            .get(format!("{public}/api/pair/status?request_id={request_id}"))
            .header("X-Pair-Token", &poll_token)
            .send()
            .await
            .unwrap();
        assert_eq!(status.status(), 403);
        assert_eq!(status.json::<Value>().await.unwrap()["error"], "denied");

        // Expired code -> 410 code_expired.
        let issued: Value = http
            .post(format!("{admin}/api/pair/code"))
            .json(&json!({}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let code = issued["code"].as_str().unwrap().to_string();
        {
            let mut inner = state.engine_pair.inner.lock().unwrap();
            inner.code.as_mut().unwrap().exp = now_secs() - 1;
            inner.start_attempts.clear();
        }
        let expired = http
            .post(format!("{public}/api/pair/start"))
            .json(&json!({
                "v": 1, "code": code, "device_id": uuid::Uuid::new_v4().to_string(),
                "device_name": "phone", "app": "dominion-app", "app_version": "1"
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(expired.status(), 410);
        assert_eq!(expired.json::<Value>().await.unwrap()["error"], "code_expired");

        // The same bad code five times is discarded (410) after the 5th.
        {
            let mut inner = state.engine_pair.inner.lock().unwrap();
            inner.start_attempts.clear();
        }
        let bad = random_token(PAIR_TOKEN_PREFIX);
        let mut last_status = 0;
        for _ in 0..5 {
            let response = http
                .post(format!("{public}/api/pair/start"))
                .json(&json!({
                    "v": 1, "code": bad, "device_id": uuid::Uuid::new_v4().to_string(),
                    "device_name": "phone", "app": "dominion-app", "app_version": "1"
                }))
                .send()
                .await
                .unwrap();
            last_status = response.status().as_u16();
        }
        assert_eq!(last_status, 410);

        // Eleven attempts in one minute hit the listener rate limit.
        {
            let mut inner = state.engine_pair.inner.lock().unwrap();
            inner.start_attempts.clear();
        }
        let mut limited = false;
        for _ in 0..11 {
            let response = http
                .post(format!("{public}/api/pair/start"))
                .json(&json!({"v": 1, "code": bad, "device_id": uuid::Uuid::new_v4().to_string(), "device_name": "phone"}))
                .send()
                .await
                .unwrap();
            if response.status() == 429 {
                limited = true;
                assert_eq!(response.json::<Value>().await.unwrap()["error"], "rate_limited");
                break;
            }
        }
        assert!(limited, "listener-wide start rate limit must engage");
    }

    #[tokio::test]
    async fn admin_listener_rejects_untrusted_host_and_origin() {
        let state = test_state();
        let admin = spawn_admin(&state).await;
        let http = client();
        let response = http
            .get(format!("{admin}/api/engine/devices"))
            .header("Host", "evil.example")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 403);
        let response = http
            .post(format!("{admin}/api/pair/code"))
            .header("Origin", "https://evil.example")
            .json(&json!({}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 403);
    }

    #[test]
    fn automatic_serve_enable_never_clobbers_foreign_port_443() {
        let ours = json!({
            "Web": {"house-pc.tail1234.ts.net:443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:4317"}}}}
        });
        assert!(!serve_port_443_foreign(&ours, 4317));
        assert!(serve_port_443_foreign(&ours, 4319));
        let other = json!({
            "Web": {"house-pc.tail1234.ts.net:443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:11434"}}}}
        });
        assert!(serve_port_443_foreign(&other, 4317));
        let text_root = json!({
            "Web": {"house-pc.tail1234.ts.net:443": {"Handlers": {"/": {"Text": "hello"}}}}
        });
        assert!(serve_port_443_foreign(&text_root, 4317));
        let tcp_only = json!({"TCP": {"443": {"TCPForward": "127.0.0.1:8443"}}});
        assert!(serve_port_443_foreign(&tcp_only, 4317));
        let existing_other_port = json!({
            "TCP": {"11434": {"HTTPS": true}},
            "Web": {"house-pc.tail1234.ts.net:11434": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:11434"}}}}
        });
        assert!(!serve_port_443_foreign(&existing_other_port, 4317));
    }

    #[test]
    fn only_public_engine_paths_are_exempted_from_owner_host_guard() {
        assert!(super::super::is_engine_public_path("/api/health"));
        assert!(super::super::is_engine_public_path("/v1/chat/completions"));
        for path in ["/api/chat", "/api/providers", "/v1/me", "/api/system/status", "/api/pair/approve"] {
            assert!(!super::super::is_engine_public_path(path), "{path}");
        }
        assert!(super::super::is_engine_untrusted_host_route("/api/pair/approve"));
        assert!(super::super::is_engine_untrusted_host_route("/api/engine/devices"));
    }
}
