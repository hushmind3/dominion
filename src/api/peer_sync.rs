//! Cloud-free PC-to-PC linking and sync on the local network.
//!
//! Two DOMINION PCs on the same Wi-Fi discover each other over mDNS
//! (`_dominion-peer._tcp`). Linking is a one-time, approval-gated handshake:
//! each PC generates a bearer token for the other, and no cloud account or
//! manual address entry is involved. Once linked, both PCs exchange the same
//! conflict-safe snapshot used by DOMINION Cloud (`session`, `agent`,
//! `memory`, `assistant_settings` records and recent messages). Provider API
//! keys and vault secrets are never part of the snapshot.

use crate::api::{cloud_link, discovery, engine_pair};
use crate::state::AppState;
use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    response::Response,
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use mdns_sd::ServiceEvent;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const STATE_FILE: &str = "peer-sync.json";
const TOKEN_PREFIX: &str = "pcp_";
const LINK_TTL_SECS: i64 = 300;
const MAX_PENDING: usize = 32;
const START_LIMIT_PER_MINUTE: usize = 20;
const SYNC_INTERVAL: Duration = Duration::from_secs(15);
const LINK_POLL_MS: u64 = 2_000;
const NEARBY_STALE_SECS: i64 = 600;
const CONNECTED_WINDOW_SECS: i64 = 45;
const LAST_LINK_VISIBLE_SECS: i64 = 90;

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

fn sha256_hex(value: &str) -> String {
    Sha256::digest(value.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn constant_time_str_eq(left: &str, right: &str) -> bool {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for index in 0..left.len() {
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

fn valid_peer_token(value: &str) -> bool {
    value.strip_prefix(TOKEN_PREFIX).is_some_and(valid_43)
}

fn valid_uuid(value: &str) -> bool {
    uuid::Uuid::parse_str(value)
        .map(|parsed| parsed.to_string() == value)
        .unwrap_or(false)
}

fn sanitize_name(raw: &str) -> Option<String> {
    let cleaned: String = raw.chars().filter(|ch| !ch.is_control()).collect();
    let trimmed = cleaned.trim();
    let count = trimmed.chars().count();
    if count == 0 || count > 40 {
        return None;
    }
    Some(trimmed.to_string())
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|token| valid_peer_token(token))
}

/// Peer origins are either same-Wi-Fi `http://<RFC1918 IPv4>:<port>` or a
/// Tailscale Serve `https://<machine>.<tailnet>.ts.net`. Anything else is
/// rejected before it can be stored or called.
fn validate_peer_origin(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 200 {
        return None;
    }
    if raw.starts_with("http://") {
        let url = reqwest::Url::parse(raw).ok()?;
        if url.scheme() != "http"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || !matches!(url.path(), "" | "/")
        {
            return None;
        }
        let ip = url.host_str()?.parse::<std::net::Ipv4Addr>().ok()?;
        if !ip.is_private() {
            return None;
        }
        let port = url.port()?;
        return Some(format!("http://{ip}:{port}"));
    }
    engine_pair::validate_serve_origin(raw).ok()
}

fn own_lan_origin(state: &AppState) -> Option<String> {
    validate_peer_origin(&format!("http://{}:{}", discovery::local_lan_ipv4()?, state.config.port))
}

fn machine_name() -> String {
    let raw = std::env::var("DOMINION_PC_NAME")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            let host = hostname();
            let host = host.trim_end_matches(".local");
            let platform = if cfg!(target_os = "macos") {
                "mac"
            } else if cfg!(target_os = "windows") {
                "windows"
            } else {
                "linux"
            };
            if host.is_empty() {
                "DOMINION PC".to_string()
            } else {
                format!("{host} · {platform}")
            }
        });
    sanitize_name(&raw).unwrap_or_else(|| "DOMINION PC".to_string())
}

fn hostname() -> String {
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        // SAFETY: buf is a valid writable buffer of the passed length.
        let result = unsafe {
            libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len())
        };
        if result == 0 {
            let end = buf.iter().position(|byte| *byte == 0).unwrap_or(buf.len());
            if let Ok(name) = std::str::from_utf8(&buf[..end]) {
                return name.to_string();
            }
        }
    }
    std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .unwrap_or_default()
}

fn short_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(8))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

fn sync_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

// -------------------------------------------------------------- shared state

#[derive(Clone, Serialize, Deserialize, Default)]
struct Persisted {
    #[serde(default)]
    device_id: String,
    #[serde(default)]
    peers: BTreeMap<String, Peer>,
}

#[derive(Clone, Serialize, Deserialize, Default)]
struct Peer {
    device_id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    origins: Vec<String>,
    /// Bearer token issued by the peer for this PC to call the peer.
    #[serde(default)]
    token: String,
    /// Hash of the bearer token this PC issued for the peer.
    #[serde(default)]
    inbound_token_hash: String,
    /// Digest of the peer's snapshot this PC last applied.
    #[serde(default)]
    remote_digest: String,
    /// Digest of this PC's snapshot the peer last confirmed having.
    #[serde(default)]
    acked_digest: String,
    #[serde(default)]
    paired_at: i64,
    #[serde(default)]
    last_sync_at: Option<i64>,
    #[serde(default)]
    last_error: String,
    #[serde(default)]
    last_seen_at: Option<i64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PairState {
    Pending,
    Approved,
    Denied,
}

#[derive(Clone)]
struct Incoming {
    request_id: String,
    poll_token_hash: String,
    device_id: String,
    device_name: String,
    origins: Vec<String>,
    /// Token the requester issued for this PC (used when this PC calls back).
    peer_token: String,
    requested_at: i64,
    expires_at: i64,
    status: PairState,
    issued_token: Option<String>,
}

#[derive(Clone)]
struct Outgoing {
    request_id: String,
    target_device_id: String,
    target_name: String,
    target_origins: Vec<String>,
    active_origin: String,
    poll_token: String,
    /// Token this PC issued for the target (stored hashed after approval).
    peer_token: String,
    requested_at: i64,
    expires_at: i64,
}

#[derive(Clone)]
struct Nearby {
    device_id: String,
    name: String,
    origins: Vec<String>,
    last_seen: i64,
    fullname: String,
}

#[derive(Clone)]
struct LastLink {
    name: String,
    result: String,
    at: i64,
}

struct Inner {
    path: PathBuf,
    persisted: Persisted,
    name: String,
    incoming: Vec<Incoming>,
    outgoing: Vec<Outgoing>,
    nearby: HashMap<String, Nearby>,
    service_map: HashMap<String, String>,
    start_attempts: VecDeque<Instant>,
    ts_url: Option<String>,
    advertisement: Option<String>,
    last_link: Option<LastLink>,
}

pub struct PeerSyncState {
    path: PathBuf,
    inner: Mutex<Option<Inner>>,
    sync_lock: tokio::sync::Mutex<()>,
}

impl PeerSyncState {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join(STATE_FILE),
            inner: Mutex::new(None),
            sync_lock: tokio::sync::Mutex::new(()),
        }
    }
}

fn load_inner(path: &Path) -> Inner {
    let mut persisted: Persisted = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    if !valid_uuid(&persisted.device_id) {
        persisted.device_id = uuid::Uuid::new_v4().to_string();
    }
    let mut inner = Inner {
        path: path.to_path_buf(),
        persisted,
        name: machine_name(),
        incoming: Vec::new(),
        outgoing: Vec::new(),
        nearby: HashMap::new(),
        service_map: HashMap::new(),
        start_attempts: VecDeque::new(),
        ts_url: None,
        advertisement: None,
        last_link: None,
    };
    save_locked(&mut inner);
    inner
}

fn with_inner<R>(state: &AppState, f: impl FnOnce(&mut Inner) -> R) -> R {
    let mut guard = state.peer_sync.inner.lock().unwrap();
    if guard.is_none() {
        *guard = Some(load_inner(&state.peer_sync.path));
    }
    f(guard.as_mut().unwrap())
}

fn save_locked(inner: &mut Inner) {
    let path = inner.path.clone();
    let write = || -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&inner.persisted).unwrap_or_default())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&tmp, &path)
    };
    let _ = write();
}

fn prune(inner: &mut Inner, now: i64) {
    inner.incoming.retain(|request| request.expires_at >= now);
    inner.outgoing.retain(|outgoing| outgoing.expires_at >= now);
    inner.nearby.retain(|_, nearby| now - nearby.last_seen <= NEARBY_STALE_SECS);
    if let Some(last) = &inner.last_link {
        if now - last.at > LAST_LINK_VISIBLE_SECS {
            inner.last_link = None;
        }
    }
    while inner
        .start_attempts
        .front()
        .is_some_and(|stamp| stamp.elapsed() >= Duration::from_secs(60))
    {
        inner.start_attempts.pop_front();
    }
}

// ---------------------------------------------------------- local discovery

/// Advertises this PC continuously for other DOMINION PCs on the same Wi-Fi.
fn advertise_peer(state: &AppState) {
    let (device_id, name, ts_url, previous) = with_inner(state, |inner| {
        (
            inner.persisted.device_id.clone(),
            inner.name.clone(),
            inner.ts_url.clone(),
            inner.advertisement.take(),
        )
    });
    if let Some(previous) = previous {
        discovery::unregister(&previous);
    }
    let suffix: String = device_id
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .take(8)
        .collect();
    let label = format!("dominion-{suffix}");
    let mut props = vec![
        ("v", "1".to_string()),
        ("device_id", device_id.clone()),
        ("name", name),
    ];
    if let Some(url) = ts_url.filter(|url| validate_peer_origin(url).is_some()) {
        props.push(("url", url));
    }
    let fullname = discovery::register(
        discovery::PEER_SERVICE,
        &label,
        &label,
        state.config.port,
        &props,
    );
    with_inner(state, |inner| inner.advertisement = fullname);
}

fn start_browse(state: AppState) {
    let Some(daemon) = discovery::daemon() else {
        return;
    };
    let Ok(receiver) = daemon.browse(discovery::PEER_SERVICE) else {
        return;
    };
    let _ = std::thread::Builder::new()
        .name("dominion-peer-browse".into())
        .spawn(move || {
            while let Ok(event) = receiver.recv() {
                match event {
                    ServiceEvent::ServiceResolved(info) => handle_resolved(&state, &info),
                    ServiceEvent::ServiceRemoved(_, fullname) => handle_removed(&state, &fullname),
                    _ => {}
                }
            }
        });
}

fn handle_resolved(state: &AppState, info: &mdns_sd::ResolvedService) {
    let Some(device_id) = info
        .get_property_val_str("device_id")
        .filter(|value| valid_uuid(value))
    else {
        return;
    };
    let Some(name) = info.get_property_val_str("name").and_then(sanitize_name) else {
        return;
    };
    let port = info.get_port();
    let mut ips: Vec<std::net::Ipv4Addr> = info
        .get_addresses_v4()
        .into_iter()
        .filter(|ip| ip.is_private() && !ip.is_link_local())
        .collect();
    ips.sort();
    let Some(ip) = ips.first() else {
        return;
    };
    let Some(lan) = validate_peer_origin(&format!("http://{ip}:{port}")) else {
        return;
    };
    let mut origins = vec![lan];
    if let Some(url) = info
        .get_property_val_str("url")
        .and_then(validate_peer_origin)
    {
        if !origins.contains(&url) {
            origins.push(url);
        }
    }
    let fullname = info.get_fullname().to_string();
    let now = now_secs();
    with_inner(state, |inner| {
        if inner.persisted.device_id == device_id {
            return;
        }
        if let Some(previous) = inner.nearby.get(device_id).cloned() {
            if previous.fullname != fullname {
                inner.service_map.remove(&previous.fullname);
            }
        }
        inner
            .service_map
            .insert(fullname.clone(), device_id.to_string());
        inner.nearby.insert(
            device_id.to_string(),
            Nearby {
                device_id: device_id.to_string(),
                name: name.clone(),
                origins: origins.clone(),
                last_seen: now,
                fullname: fullname.clone(),
            },
        );
        if let Some(peer) = inner.persisted.peers.get_mut(device_id) {
            let mut merged = origins;
            for existing in &peer.origins {
                if !merged.contains(existing) {
                    merged.push(existing.clone());
                }
            }
            if peer.origins != merged {
                peer.origins = merged;
                save_locked(inner);
            }
        }
    });
}

fn handle_removed(state: &AppState, fullname: &str) {
    with_inner(state, |inner| {
        if let Some(device_id) = inner.service_map.remove(fullname) {
            let stale = inner
                .nearby
                .get(&device_id)
                .is_some_and(|nearby| nearby.fullname == fullname);
            if stale {
                inner.nearby.remove(&device_id);
            }
        }
    });
}

// -------------------------------------------------------------- lifecycle

pub fn start(state: AppState) {
    with_inner(&state, |_| {});
    advertise_peer(&state);
    start_browse(state.clone());
    tokio::spawn(async move {
        // Best effort: advertise the Tailscale Serve origin too so linked PCs
        // outside the home LAN can still reach this PC.
        if let Ok(url) = engine_pair::resolve_serve_origin(&state).await {
            if validate_peer_origin(&url).is_some() {
                with_inner(&state, |inner| inner.ts_url = Some(url));
                advertise_peer(&state);
            }
        }
        loop {
            sync_all(&state).await;
            tokio::time::sleep(SYNC_INTERVAL).await;
        }
    });
}

// ------------------------------------------------------- sync protocol core

fn build_sync_request(state: &AppState, peer: &Peer) -> (Value, String, bool) {
    let (self_id, self_name) = with_inner(state, |inner| {
        (inner.persisted.device_id.clone(), inner.name.clone())
    });
    let (document, _) = cloud_link::sync_document(state, &self_id, &self_name);
    let digest = cloud_link::digest(&document);
    let send_payload = digest != peer.acked_digest;
    let body = json!({
        "v": 1,
        "device_id": self_id,
        "device_name": self_name,
        "digest": digest,
        "have_digest": peer.remote_digest,
        "payload": if send_payload { document } else { Value::Null },
    });
    (body, digest, send_payload)
}

fn apply_sync_response(
    state: &AppState,
    device_id: &str,
    sent_digest: &str,
    send_payload: bool,
    value: &Value,
) -> Result<(usize, usize), String> {
    let digest = value["digest"]
        .as_str()
        .filter(|digest| !digest.is_empty() && digest.len() <= 128)
        .ok_or_else(|| "invalid_response".to_string())?
        .to_string();
    let (records, messages) = match value.get("payload").filter(|payload| payload.is_object()) {
        Some(payload) => cloud_link::apply_remote(state, payload),
        None => (0, 0),
    };
    with_inner(state, |inner| {
        if let Some(peer) = inner.persisted.peers.get_mut(device_id) {
            peer.remote_digest = digest;
            if send_payload {
                peer.acked_digest = sent_digest.to_string();
            }
            peer.last_sync_at = Some(now_secs());
            peer.last_error.clear();
            save_locked(inner);
        }
    });
    Ok((records, messages))
}

async fn sync_peer_locked(state: &AppState, device_id: &str) -> Result<(usize, usize), String> {
    let peer = with_inner(state, |inner| inner.persisted.peers.get(device_id).cloned())
        .ok_or_else(|| "not_found".to_string())?;
    let (body, sent_digest, send_payload) = build_sync_request(state, &peer);
    let client = sync_client();
    let mut last_error = "offline".to_string();
    for origin in &peer.origins {
        let Some(origin) = validate_peer_origin(origin) else {
            continue;
        };
        let response = match client
            .post(format!("{origin}/api/peer/sync"))
            .bearer_auth(&peer.token)
            .json(&body)
            .send()
            .await
        {
            Ok(response) => response,
            Err(_) => {
                last_error = "offline".to_string();
                continue;
            }
        };
        let status = response.status();
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            last_error = "unauthorized".to_string();
            break;
        }
        if !status.is_success() {
            last_error = "invalid_response".to_string();
            continue;
        }
        let value: Value = match response.json::<Value>().await {
            Ok(value) if value.is_object() => value,
            _ => {
                last_error = "invalid_response".to_string();
                continue;
            }
        };
        match apply_sync_response(state, device_id, &sent_digest, send_payload, &value) {
            Ok(counts) => {
                // Remember the origin that worked first so later syncs skip dead paths.
                with_inner(state, |inner| {
                    if let Some(peer) = inner.persisted.peers.get_mut(device_id) {
                        if peer.origins.first() != Some(&origin) {
                            peer.origins.retain(|candidate| candidate != &origin);
                            peer.origins.insert(0, origin.clone());
                            save_locked(inner);
                        }
                    }
                });
                return Ok(counts);
            }
            Err(code) => {
                last_error = code;
            }
        }
    }
    with_inner(state, |inner| {
        if let Some(peer) = inner.persisted.peers.get_mut(device_id) {
            peer.last_error = last_error.clone();
        }
    });
    Err(last_error)
}

async fn sync_all_locked(state: &AppState) -> Vec<Value> {
    let peers: Vec<(String, String)> = with_inner(state, |inner| {
        inner
            .persisted
            .peers
            .values()
            .map(|peer| (peer.device_id.clone(), peer.name.clone()))
            .collect()
    });
    let mut results = Vec::new();
    for (device_id, name) in peers {
        let result = sync_peer_locked(state, &device_id).await;
        results.push(json!({
            "device_id": device_id,
            "name": name,
            "ok": result.is_ok(),
            "error": result.err().unwrap_or_default(),
        }));
    }
    results
}

async fn sync_all(state: &AppState) {
    let _guard = state.peer_sync.sync_lock.lock().await;
    let _ = sync_all_locked(state).await;
}

// ------------------------------------------------------ public peer routes

/// `POST /api/peer/pair/start` — a nearby PC asks to link. No auth yet; the
/// user on this PC must approve, which is what releases the caller's token.
pub async fn pair_start(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    if engine_pair::pairing_disabled() {
        return engine_pair::error_json(StatusCode::NOT_FOUND, "pairing_disabled");
    }
    if body["v"].as_i64() != Some(1) {
        return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request");
    }
    let Some(request_id) = body["request_id"]
        .as_str()
        .filter(|value| valid_uuid(value))
    else {
        return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let Some(poll_token) = body["poll_token"].as_str().filter(|value| valid_43(value)) else {
        return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let Some(device_id) = body["device_id"].as_str().filter(|value| valid_uuid(value)) else {
        return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let Some(device_name) = body["device_name"].as_str().and_then(sanitize_name) else {
        return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let Some(peer_token) = body["token"].as_str().filter(|value| valid_peer_token(value)) else {
        return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let Some(origins_raw) = body["origins"].as_array() else {
        return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request");
    };
    if origins_raw.is_empty() || origins_raw.len() > 3 {
        return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request");
    }
    let mut origins = Vec::new();
    for value in origins_raw {
        let Some(origin) = value.as_str().and_then(validate_peer_origin) else {
            return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request");
        };
        if !origins.contains(&origin) {
            origins.push(origin);
        }
    }

    let response = with_inner(&state, |inner| {
        let now = now_secs();
        prune(inner, now);
        if inner.persisted.device_id == device_id {
            return Err((StatusCode::BAD_REQUEST, "invalid_request"));
        }
        if inner.start_attempts.len() >= START_LIMIT_PER_MINUTE {
            return Err((StatusCode::TOO_MANY_REQUESTS, "rate_limited"));
        }
        inner.start_attempts.push_back(Instant::now());
        // A newer request from the same PC replaces its older pending ones.
        inner
            .incoming
            .retain(|request| !(request.device_id == device_id && request.status == PairState::Pending));
        if inner.incoming.len() >= MAX_PENDING {
            return Err((StatusCode::TOO_MANY_REQUESTS, "too_many_requests"));
        }
        let expires_at = now + LINK_TTL_SECS;
        inner.incoming.push(Incoming {
            request_id: request_id.to_string(),
            poll_token_hash: sha256_hex(poll_token),
            device_id: device_id.to_string(),
            device_name,
            origins,
            peer_token: peer_token.to_string(),
            requested_at: now,
            expires_at,
            status: PairState::Pending,
            issued_token: None,
        });
        Ok(expires_at)
    });
    match response {
        Ok(_) => engine_pair::json_response(StatusCode::OK, json!({"status": "pending"})),
        Err((status, code)) => engine_pair::error_json(status, code),
    }
}

/// `GET /api/peer/pair/status?request_id=…` with `X-Pair-Token`. Single
/// delivery of the token this PC issued for the requesting PC.
pub async fn pair_status(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Some(request_id) = query.get("request_id").filter(|value| !value.is_empty()) else {
        return engine_pair::error_json(StatusCode::GONE, "expired_or_consumed");
    };
    let Some(poll_token) = headers
        .get("x-pair-token")
        .and_then(|value| value.to_str().ok())
        .filter(|value| valid_43(value))
    else {
        return engine_pair::error_json(StatusCode::FORBIDDEN, "bad_poll_token");
    };
    let presented_hash = sha256_hex(poll_token);
    let result = with_inner(&state, |inner| {
        let now = now_secs();
        prune(inner, now);
        let Some(index) = inner.incoming.iter().position(|request| request.request_id == *request_id) else {
            return Err((StatusCode::GONE, "expired_or_consumed"));
        };
        if !constant_time_str_eq(&inner.incoming[index].poll_token_hash, &presented_hash) {
            return Err((StatusCode::FORBIDDEN, "bad_poll_token"));
        }
        let request = &inner.incoming[index];
        if now > request.expires_at {
            return Err((StatusCode::GONE, "expired_or_consumed"));
        }
        match request.status {
            PairState::Pending => Ok((StatusCode::OK, json!({"status": "pending"}))),
            PairState::Denied => {
                inner.incoming.remove(index);
                Err((StatusCode::FORBIDDEN, "denied"))
            }
            PairState::Approved => {
                let request = inner.incoming.remove(index);
                let Some(token) = request.issued_token else {
                    return Err((StatusCode::GONE, "expired_or_consumed"));
                };
                // The requester already knows its own identity; approval
                // returns THIS PC's identity so the requester can store the peer.
                Ok((
                    StatusCode::OK,
                    json!({
                        "status": "approved",
                        "token": token,
                        "device_id": inner.persisted.device_id,
                        "device_name": inner.name,
                    }),
                ))
            }
        }
    });
    match result {
        Ok((status, body)) => engine_pair::json_response(status, body),
        Err((status, code)) => engine_pair::error_json(status, code),
    }
}

/// `POST /api/peer/sync` — authenticated by the peer token issued during the
/// approved link. Applies the caller's snapshot, then returns this PC's merged
/// snapshot only when the caller does not already have the current digest.
pub async fn sync(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let Some(token) = bearer_token(&headers) else {
        return engine_pair::error_json(StatusCode::UNAUTHORIZED, "unauthorized");
    };
    let token_hash = sha256_hex(token);
    let peer_device_id = with_inner(&state, |inner| {
        inner
            .persisted
            .peers
            .values()
            .find(|peer| constant_time_str_eq(&peer.inbound_token_hash, &token_hash))
            .map(|peer| peer.device_id.clone())
    });
    let Some(peer_device_id) = peer_device_id else {
        return engine_pair::error_json(StatusCode::UNAUTHORIZED, "unauthorized");
    };
    if body["v"].as_i64() != Some(1)
        || body["device_id"].as_str() != Some(peer_device_id.as_str())
    {
        return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request");
    }
    let have_digest = match body.get("have_digest") {
        None | Some(Value::Null) => "",
        Some(Value::String(value)) if value.len() <= 128 => value.as_str(),
        _ => return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request"),
    };
    if let Some(digest) = body.get("digest") {
        if !digest.is_null() && digest.as_str().map_or(true, |value| value.len() > 128) {
            return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request");
        }
    }
    let (applied_records, applied_messages) = match body.get("payload") {
        None | Some(Value::Null) => (0, 0),
        Some(payload) if payload.is_object() => cloud_link::apply_remote(&state, payload),
        _ => return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request"),
    };
    let (self_id, self_name) = with_inner(&state, |inner| {
        (inner.persisted.device_id.clone(), inner.name.clone())
    });
    let (document, _) = cloud_link::sync_document(&state, &self_id, &self_name);
    let own_digest = cloud_link::digest(&document);
    let response_payload = if have_digest == own_digest {
        Value::Null
    } else {
        document
    };
    with_inner(&state, |inner| {
        if let Some(peer) = inner.persisted.peers.get_mut(&peer_device_id) {
            peer.last_seen_at = Some(now_secs());
            peer.last_error.clear();
            if let Some(name) = body["device_name"].as_str().and_then(sanitize_name) {
                if peer.name != name {
                    peer.name = name;
                }
            }
            save_locked(inner);
        }
    });
    engine_pair::json_response(
        StatusCode::OK,
        json!({
            "v": 1,
            "digest": own_digest,
            "payload": response_payload,
            "applied_records": applied_records,
            "applied_messages": applied_messages,
        }),
    )
}

/// `POST /api/peer/unlink` — the linked peer asks to remove this link. Its
/// inbound token authenticates the request; the matching peer record is
/// removed so no stale token stays valid.
pub async fn unlink(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(token) = bearer_token(&headers) else {
        return engine_pair::error_json(StatusCode::UNAUTHORIZED, "unauthorized");
    };
    let token_hash = sha256_hex(token);
    let removed = with_inner(&state, |inner| {
        let id = inner
            .persisted
            .peers
            .values()
            .find(|peer| constant_time_str_eq(&peer.inbound_token_hash, &token_hash))
            .map(|peer| peer.device_id.clone());
        if let Some(id) = id {
            inner.persisted.peers.remove(&id);
            save_locked(inner);
            true
        } else {
            false
        }
    });
    if removed {
        engine_pair::json_response(StatusCode::OK, json!({"status": "unlinked"}))
    } else {
        engine_pair::error_json(StatusCode::UNAUTHORIZED, "unauthorized")
    }
}

// --------------------------------------------------------- admin UI routes

/// `GET /api/peer/status` (admin listener) — nearby PCs, pending requests,
/// linked PCs and their last sync state.
pub async fn admin_status(State(state): State<AppState>) -> Response {
    let now = now_secs();
    let value = with_inner(&state, |inner| {
        prune(inner, now);
        let nearby: Vec<Value> = {
            let mut list: Vec<&Nearby> = inner
                .nearby
                .values()
                .filter(|nearby| nearby.device_id != inner.persisted.device_id)
                .filter(|nearby| !inner.persisted.peers.contains_key(&nearby.device_id))
                .collect();
            list.sort_by(|a, b| a.name.cmp(&b.name));
            list.into_iter()
                .map(|nearby| json!({"device_id": nearby.device_id, "name": nearby.name}))
                .collect()
        };
        let pending: Vec<Value> = inner
            .incoming
            .iter()
            .filter(|request| request.status == PairState::Pending)
            .map(|request| {
                json!({
                    "request_id": request.request_id,
                    "device_id": request.device_id,
                    "device_name": request.device_name,
                    "requested_at": request.requested_at,
                })
            })
            .collect();
        let outgoing: Vec<Value> = inner
            .outgoing
            .iter()
            .map(|outgoing| {
                json!({
                    "request_id": outgoing.request_id,
                    "name": outgoing.target_name,
                    "requested_at": outgoing.requested_at,
                    "expires_at": outgoing.expires_at,
                })
            })
            .collect();
        let peers: Vec<Value> = {
            let mut list: Vec<&Peer> = inner.persisted.peers.values().collect();
            list.sort_by(|a, b| a.name.cmp(&b.name));
            list.into_iter()
                .map(|peer| {
                    let online = inner.nearby.contains_key(&peer.device_id)
                        || peer
                            .last_sync_at
                            .is_some_and(|at| now - at <= CONNECTED_WINDOW_SECS)
                        || peer
                            .last_seen_at
                            .is_some_and(|at| now - at <= CONNECTED_WINDOW_SECS);
                    json!({
                        "device_id": peer.device_id,
                        "name": peer.name,
                        "paired_at": peer.paired_at,
                        "last_sync_at": peer.last_sync_at,
                        "last_error": peer.last_error,
                        "online": online,
                    })
                })
                .collect()
        };
        json!({
            "self": {"device_id": inner.persisted.device_id, "name": inner.name},
            "nearby": nearby,
            "pending": pending,
            "outgoing": outgoing,
            "peers": peers,
            "last_link": inner.last_link.as_ref().map(|last| json!({
                "name": last.name, "result": last.result, "at": last.at
            })),
        })
    });
    engine_pair::json_response(StatusCode::OK, value)
}

/// `POST /api/peer/link` (admin listener) — ask a nearby PC to link. `link`
/// accepts a discovered `device_id` (preferred) or an explicit validated
/// `origin` (used by diagnostics/tests).
pub async fn admin_link(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    if engine_pair::pairing_disabled() {
        return engine_pair::error_json(StatusCode::FORBIDDEN, "pairing_disabled");
    }
    let target = if let Some(device_id) = body["device_id"].as_str().filter(|v| !v.is_empty()) {
        with_inner(&state, |inner| {
            let now = now_secs();
            prune(inner, now);
            inner
                .nearby
                .get(device_id)
                .filter(|nearby| nearby.device_id != inner.persisted.device_id)
                .map(|nearby| (nearby.device_id.clone(), nearby.name.clone(), nearby.origins.clone()))
        })
    } else if let Some(raw_origin) = body["origin"].as_str() {
        let Some(origin) = validate_peer_origin(raw_origin) else {
            return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_origin");
        };
        let name = body["name"]
            .as_str()
            .and_then(sanitize_name)
            .unwrap_or_else(|| "PC".to_string());
        Some((String::new(), name, vec![origin]))
    } else {
        None
    };
    let Some((target_device_id, target_name, target_origins)) = target else {
        return engine_pair::error_json(StatusCode::NOT_FOUND, "not_found");
    };
    let mut origins: Vec<String> = Vec::new();
    for origin in target_origins {
        if let Some(origin) = validate_peer_origin(&origin) {
            if !origins.contains(&origin) {
                origins.push(origin);
            }
        }
    }
    if origins.is_empty() {
        return engine_pair::error_json(StatusCode::NOT_FOUND, "not_found");
    }

    let prep = with_inner(&state, |inner| {
        let now = now_secs();
        prune(inner, now);
        let self_id = inner.persisted.device_id.clone();
        if !target_device_id.is_empty() && target_device_id == self_id {
            return Err((StatusCode::CONFLICT, "self"));
        }
        if !target_device_id.is_empty() && inner.persisted.peers.contains_key(&target_device_id) {
            return Err((StatusCode::CONFLICT, "already_linked"));
        }
        if inner.outgoing.iter().any(|outgoing| {
            (!target_device_id.is_empty() && outgoing.target_device_id == target_device_id)
                || outgoing
                    .target_origins
                    .iter()
                    .any(|origin| origins.contains(origin))
        }) {
            return Err((StatusCode::CONFLICT, "already_pending"));
        }
        let mut own_origins = Vec::new();
        if let Some(lan) = own_lan_origin(&state) {
            own_origins.push(lan);
        }
        if let Some(url) = &inner.ts_url {
            if validate_peer_origin(url).is_some() && !own_origins.contains(url) {
                own_origins.push(url.clone());
            }
        }
        Ok((
            self_id,
            inner.name.clone(),
            own_origins,
            uuid::Uuid::new_v4().to_string(),
            random_43(),
            format!("{TOKEN_PREFIX}{}", random_43()),
            now + LINK_TTL_SECS,
        ))
    });
    let (self_id, self_name, own_origins, request_id, poll_token, peer_token, expires_at) =
        match prep {
            Ok(value) => value,
            Err((status, code)) => return engine_pair::error_json(status, code),
        };
    if own_origins.is_empty() {
        return engine_pair::error_json(StatusCode::SERVICE_UNAVAILABLE, "no_local_address");
    }
    let start_body = json!({
        "v": 1,
        "request_id": request_id,
        "poll_token": poll_token,
        "device_id": self_id,
        "device_name": self_name,
        "origins": own_origins,
        "token": peer_token,
    });
    let client = short_client();
    let mut active_origin: Option<String> = None;
    for origin in &origins {
        match client
            .post(format!("{origin}/api/peer/pair/start"))
            .json(&start_body)
            .send()
            .await
        {
            Ok(response) if response.status().is_success() => {
                active_origin = Some(origin.clone());
                break;
            }
            Ok(response) if response.status().is_client_error() => {
                let status = response.status();
                let code = response
                    .json::<Value>()
                    .await
                    .ok()
                    .and_then(|value| value["error"].as_str().map(str::to_string))
                    .unwrap_or_else(|| "invalid_request".to_string());
                if matches!(
                    code.as_str(),
                    "rate_limited" | "pairing_disabled" | "invalid_request" | "too_many_requests"
                ) {
                    return engine_pair::error_json(status, &code);
                }
            }
            _ => {}
        }
    }
    let Some(active_origin) = active_origin else {
        return engine_pair::error_json(StatusCode::BAD_GATEWAY, "offline");
    };
    let now = now_secs();
    let inserted = with_inner(&state, |inner| {
        prune(inner, now);
        if inner.outgoing.iter().any(|outgoing| outgoing.request_id == request_id) {
            return false;
        }
        inner.outgoing.push(Outgoing {
            request_id: request_id.clone(),
            target_device_id: target_device_id.clone(),
            target_name: target_name.clone(),
            target_origins: origins.clone(),
            active_origin: active_origin.clone(),
            poll_token: poll_token.clone(),
            peer_token: peer_token.clone(),
            requested_at: now,
            expires_at,
        });
        inner.last_link = None;
        true
    });
    if !inserted {
        return engine_pair::error_json(StatusCode::CONFLICT, "already_pending");
    }
    tokio::spawn(run_outgoing_pair(state.clone(), request_id.clone()));
    engine_pair::json_response(
        StatusCode::OK,
        json!({"status": "pending", "request_id": request_id, "name": target_name}),
    )
}

fn finish_link(state: &AppState, request_id: &str, result: &str) {
    with_inner(state, |inner| {
        if let Some(index) = inner
            .outgoing
            .iter()
            .position(|outgoing| outgoing.request_id == request_id)
        {
            let outgoing = inner.outgoing.remove(index);
            inner.last_link = Some(LastLink {
                name: outgoing.target_name,
                result: result.to_string(),
                at: now_secs(),
            });
        }
    });
}

async fn run_outgoing_pair(state: AppState, request_id: String) {
    let client = short_client();
    loop {
        let outgoing = with_inner(&state, |inner| {
            inner
                .outgoing
                .iter()
                .find(|outgoing| outgoing.request_id == request_id)
                .cloned()
        });
        let Some(outgoing) = outgoing else {
            return;
        };
        if now_secs() > outgoing.expires_at {
            finish_link(&state, &request_id, "expired");
            return;
        }
        let url = format!(
            "{}/api/peer/pair/status?request_id={}",
            outgoing.active_origin, outgoing.request_id
        );
        let response = client
            .get(url)
            .header("X-Pair-Token", &outgoing.poll_token)
            .send()
            .await;
        match response {
            Ok(response) if response.status().is_success() => {
                let Ok(value) = response.json::<Value>().await else {
                    tokio::time::sleep(Duration::from_millis(LINK_POLL_MS)).await;
                    continue;
                };
                match value["status"].as_str() {
                    Some("pending") => {}
                    Some("approved") => {
                        let token = value["token"]
                            .as_str()
                            .filter(|token| valid_peer_token(token));
                        let device_id = value["device_id"]
                            .as_str()
                            .filter(|device_id| valid_uuid(device_id));
                        let (Some(token), Some(device_id)) = (token, device_id) else {
                            finish_link(&state, &request_id, "invalid_response");
                            return;
                        };
                        if !outgoing.target_device_id.is_empty()
                            && outgoing.target_device_id != device_id
                        {
                            finish_link(&state, &request_id, "invalid_response");
                            return;
                        }
                        let name = value["device_name"]
                            .as_str()
                            .and_then(sanitize_name)
                            .unwrap_or_else(|| outgoing.target_name.clone());
                        let mut origins = vec![outgoing.active_origin.clone()];
                        for origin in &outgoing.target_origins {
                            if !origins.contains(origin) {
                                origins.push(origin.clone());
                            }
                        }
                        let peer_device_id = device_id.to_string();
                        with_inner(&state, |inner| {
                            prune(inner, now_secs());
                            inner.outgoing.retain(|item| item.request_id != request_id);
                            inner.persisted.peers.insert(
                                peer_device_id.clone(),
                                Peer {
                                    device_id: peer_device_id.clone(),
                                    name,
                                    origins,
                                    token: token.to_string(),
                                    inbound_token_hash: sha256_hex(&outgoing.peer_token),
                                    remote_digest: String::new(),
                                    acked_digest: String::new(),
                                    paired_at: now_secs(),
                                    last_sync_at: None,
                                    last_error: String::new(),
                                    last_seen_at: None,
                                },
                            );
                            save_locked(inner);
                        });
                        let state_for_sync = state.clone();
                        tokio::spawn(async move {
                            let _guard = state_for_sync.peer_sync.sync_lock.lock().await;
                            let _ = sync_peer_locked(&state_for_sync, &peer_device_id).await;
                        });
                        return;
                    }
                    _ => {
                        finish_link(&state, &request_id, "invalid_response");
                        return;
                    }
                }
            }
            Ok(response)
                if response.status() == StatusCode::FORBIDDEN
                    || response.status() == StatusCode::NOT_FOUND
                    || response.status() == StatusCode::GONE =>
            {
                let code = response
                    .json::<Value>()
                    .await
                    .ok()
                    .and_then(|value| value["error"].as_str().map(str::to_string))
                    .unwrap_or_default();
                let result = if code == "denied" { "denied" } else { "expired" };
                finish_link(&state, &request_id, result);
                return;
            }
            _ => {}
        }
        tokio::time::sleep(Duration::from_millis(LINK_POLL_MS)).await;
    }
}

/// `POST /api/peer/cancel` (admin listener) — stop waiting for approval of an
/// outgoing link request.
pub async fn admin_cancel(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let Some(request_id) = body["request_id"].as_str().filter(|value| !value.is_empty()) else {
        return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let removed = with_inner(&state, |inner| {
        let before = inner.outgoing.len();
        inner.outgoing.retain(|outgoing| outgoing.request_id != request_id);
        before != inner.outgoing.len()
    });
    if removed {
        engine_pair::json_response(StatusCode::OK, json!({"status": "cancelled"}))
    } else {
        engine_pair::error_json(StatusCode::NOT_FOUND, "not_found")
    }
}

/// `POST /api/peer/approve` (admin listener) — approve or deny a nearby PC's
/// link request. Approval issues this PC's token for the requester.
pub async fn admin_approve(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let Some(request_id) = body["request_id"].as_str().filter(|value| !value.is_empty()) else {
        return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let decision = body["decision"].as_str().unwrap_or("");
    if !matches!(decision, "approve" | "deny") {
        return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request");
    }
    let result = with_inner(&state, |inner| {
        let now = now_secs();
        prune(inner, now);
        let Some(index) = inner
            .incoming
            .iter()
            .position(|request| request.request_id == request_id)
        else {
            return Err((StatusCode::NOT_FOUND, "not_found"));
        };
        if now > inner.incoming[index].expires_at {
            inner.incoming.remove(index);
            return Err((StatusCode::GONE, "expired_or_consumed"));
        }
        if inner.incoming[index].status != PairState::Pending {
            return Err((StatusCode::CONFLICT, "already_decided"));
        }
        if decision == "deny" {
            inner.incoming[index].status = PairState::Denied;
            return Ok((StatusCode::OK, json!({"status": "denied"})));
        }
        let request = inner.incoming[index].clone();
        let token = format!("{TOKEN_PREFIX}{}", random_43());
        inner.persisted.peers.insert(
            request.device_id.clone(),
            Peer {
                device_id: request.device_id.clone(),
                name: request.device_name.clone(),
                origins: request.origins.clone(),
                token: request.peer_token.clone(),
                inbound_token_hash: sha256_hex(&token),
                remote_digest: String::new(),
                acked_digest: String::new(),
                paired_at: now,
                last_sync_at: None,
                last_error: String::new(),
                last_seen_at: None,
            },
        );
        save_locked(inner);
        let request = &mut inner.incoming[index];
        request.status = PairState::Approved;
        request.issued_token = Some(token);
        Ok((
            StatusCode::OK,
            json!({"status": "approved", "device_id": request.device_id}),
        ))
    });
    match result {
        Ok((status, body)) => engine_pair::json_response(status, body),
        Err((status, code)) => engine_pair::error_json(status, code),
    }
}

/// `POST /api/peer/sync` (admin listener) — sync one linked PC or all of them
/// immediately.
pub async fn admin_sync(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let device_id = body["device_id"]
        .as_str()
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let _guard = state.peer_sync.sync_lock.lock().await;
    if let Some(device_id) = device_id {
        let exists = with_inner(&state, |inner| {
            inner.persisted.peers.contains_key(&device_id)
        });
        if !exists {
            return engine_pair::error_json(StatusCode::NOT_FOUND, "not_found");
        }
        match sync_peer_locked(&state, &device_id).await {
            Ok((records, messages)) => engine_pair::json_response(
                StatusCode::OK,
                json!({"ok": true, "records": records, "messages": messages}),
            ),
            Err(code) => engine_pair::error_json(
                if code == "unauthorized" {
                    StatusCode::UNAUTHORIZED
                } else {
                    StatusCode::BAD_GATEWAY
                },
                &code,
            ),
        }
    } else {
        let results = sync_all_locked(&state).await;
        engine_pair::json_response(StatusCode::OK, json!({"ok": true, "results": results}))
    }
}

/// `POST /api/peer/unlink` (admin listener) — forget a linked PC and ask the
/// peer to forget this PC too.
pub async fn admin_unlink(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let Some(device_id) = body["device_id"].as_str().filter(|value| !value.is_empty()) else {
        return engine_pair::error_json(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let removed = with_inner(&state, |inner| {
        let peer = inner.persisted.peers.remove(device_id);
        if peer.is_some() {
            save_locked(inner);
        }
        peer
    });
    let Some(peer) = removed else {
        return engine_pair::error_json(StatusCode::NOT_FOUND, "not_found");
    };
    tokio::spawn(async move {
        let client = short_client();
        for origin in peer.origins {
            let Some(origin) = validate_peer_origin(&origin) else {
                continue;
            };
            if client
                .post(format!("{origin}/api/peer/unlink"))
                .bearer_auth(&peer.token)
                .send()
                .await
                .is_ok()
            {
                break;
            }
        }
    });
    engine_pair::json_response(StatusCode::OK, json!({"status": "unlinked"}))
}

// -------------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;

    fn test_state(tag: &str) -> AppState {
        let root = std::env::temp_dir().join(format!(
            "dominion-peer-sync-{tag}-{}",
            uuid::Uuid::new_v4()
        ));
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
        AppState::new(
            config.clone(),
            Store::open(&config.db_path()).unwrap(),
            Vault::open(&config.key_path()),
        )
    }

    async fn body_json(response: Response) -> (StatusCode, Value) {
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, value)
    }

    fn self_info(state: &AppState) -> (String, String) {
        with_inner(state, |inner| {
            (inner.persisted.device_id.clone(), inner.name.clone())
        })
    }

    fn link_peer_for_test(
        state: &AppState,
        peer_id: &str,
        name: &str,
        token_for_me: &str,
        my_token_for_peer: &str,
        origin: &str,
    ) {
        with_inner(state, |inner| {
            inner.persisted.peers.insert(
                peer_id.to_string(),
                Peer {
                    device_id: peer_id.to_string(),
                    name: name.to_string(),
                    origins: vec![origin.to_string()],
                    token: token_for_me.to_string(),
                    inbound_token_hash: sha256_hex(my_token_for_peer),
                    ..Default::default()
                },
            );
            save_locked(inner);
        });
    }

    fn outgoing_for_test(
        state: &AppState,
        peer_device_id: &str,
        peer_origins: &[&str],
        request_id: &str,
        poll_token: &str,
        peer_token: &str,
    ) {
        with_inner(state, |inner| {
            inner.outgoing.push(Outgoing {
                request_id: request_id.to_string(),
                target_device_id: peer_device_id.to_string(),
                target_name: "상대 PC".to_string(),
                target_origins: peer_origins.iter().map(|value| value.to_string()).collect(),
                active_origin: peer_origins[0].to_string(),
                poll_token: poll_token.to_string(),
                peer_token: peer_token.to_string(),
                requested_at: now_secs(),
                expires_at: now_secs() + LINK_TTL_SECS,
            });
        });
    }

    #[test]
    fn peer_origins_allow_only_private_lan_or_tailscale_https() {
        assert_eq!(
            validate_peer_origin("http://192.168.1.105:4317").as_deref(),
            Some("http://192.168.1.105:4317")
        );
        assert_eq!(
            validate_peer_origin("http://10.0.0.8:4317/").as_deref(),
            Some("http://10.0.0.8:4317")
        );
        assert_eq!(
            validate_peer_origin("https://house-pc.tail1234.ts.net").as_deref(),
            Some("https://house-pc.tail1234.ts.net")
        );
        for bad in [
            "http://8.8.8.8:4317",
            "http://100.64.1.2:4317",
            "http://192.168.1.105",
            "http://192.168.1.105:4317/path",
            "http://user@192.168.1.105:4317",
            "http://house-pc.tail1234.ts.net",
            "https://192.168.1.105:4317",
            "https://evil.example",
            "ws://192.168.1.105:4317",
        ] {
            assert!(validate_peer_origin(bad).is_none(), "{bad}");
        }
    }

    #[tokio::test]
    async fn link_handshake_issues_one_token_per_side_and_rejects_bad_poll_tokens() {
        let a = test_state("a");
        let b = test_state("b");
        let (a_id, a_name) = self_info(&a);
        let (b_id, b_name) = self_info(&b);
        let request_id = uuid::Uuid::new_v4().to_string();
        let poll_token = random_43();
        let a_token_for_b = format!("{TOKEN_PREFIX}{}", random_43());
        let start = json!({
            "v": 1, "request_id": request_id, "poll_token": poll_token,
            "device_id": a_id, "device_name": a_name,
            "origins": ["http://192.168.1.20:4317"], "token": a_token_for_b,
        });
        let (status, _) = body_json(pair_start(State(b.clone()), Json(start)).await).await;
        assert_eq!(status, StatusCode::OK);

        // A wrong poll token is refused.
        let wrong = pair_status(
            State(b.clone()),
            Query(HashMap::from([("request_id".to_string(), request_id.clone())])),
            HeaderMap::from_iter([(
                header::HeaderName::from_static("x-pair-token"),
                header::HeaderValue::from_str(&random_43()).unwrap(),
            )]),
        )
        .await;
        assert_eq!(wrong.status(), StatusCode::FORBIDDEN);

        let (status, pending) = body_json(
            admin_status(State(b.clone())).await,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(pending["pending"].as_array().unwrap().len(), 1);
        assert_eq!(pending["pending"][0]["device_name"], a_name);

        let (status, _) = body_json(
            admin_approve(
                State(b.clone()),
                Json(json!({"request_id": request_id, "decision": "approve"})),
            )
            .await,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        // B now stores A's token for outbound calls and a hash of its own token.
        with_inner(&b, |inner| {
            let peer = inner.persisted.peers.get(&a_id).unwrap();
            assert_eq!(peer.token, a_token_for_b);
            assert!(valid_peer_token(&peer.token));
            assert_eq!(peer.inbound_token_hash.len(), 64);
        });

        let approved = pair_status(
            State(b.clone()),
            Query(HashMap::from([("request_id".to_string(), request_id.clone())])),
            HeaderMap::from_iter([(
                header::HeaderName::from_static("x-pair-token"),
                header::HeaderValue::from_str(&poll_token).unwrap(),
            )]),
        )
        .await;
        let (status, value) = body_json(approved).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(value["status"], "approved");
        // Approval returns the approving PC's own identity for the requester.
        assert_eq!(value["device_id"], b_id);
        assert_eq!(value["device_name"], b_name);
        let b_token_for_a = value["token"].as_str().unwrap().to_string();
        assert!(valid_peer_token(&b_token_for_a));
        assert_ne!(b_token_for_a, a_token_for_b);

        // Single delivery: polling again must fail.
        let again = pair_status(
            State(b.clone()),
            Query(HashMap::from([("request_id".to_string(), request_id.clone())])),
            HeaderMap::from_iter([(
                header::HeaderName::from_static("x-pair-token"),
                header::HeaderValue::from_str(&poll_token).unwrap(),
            )]),
        )
        .await;
        assert_eq!(again.status(), StatusCode::GONE);

        link_peer_for_test(
            &a,
            &b_id,
            "B PC",
            &b_token_for_a,
            &a_token_for_b,
            "http://192.168.1.30:4317",
        );
        assert!(with_inner(&a, |inner| inner.persisted.peers.contains_key(&b_id)));
        assert!(with_inner(&b, |inner| inner.persisted.peers.contains_key(&a_id)));
    }

    #[tokio::test]
    async fn two_pcs_converge_records_and_messages_without_resending_unchanged_data() {
        let a = test_state("sync-a");
        let b = test_state("sync-b");
        let (a_id, _) = self_info(&a);
        let (b_id, _) = self_info(&b);
        let a_token_for_b = format!("{TOKEN_PREFIX}{}", random_43());
        let b_token_for_a = format!("{TOKEN_PREFIX}{}", random_43());
        link_peer_for_test(
            &a,
            &b_id,
            "B PC",
            &b_token_for_a,
            &a_token_for_b,
            "http://192.168.1.30:4317",
        );
        link_peer_for_test(
            &b,
            &a_id,
            "A PC",
            &a_token_for_b,
            &b_token_for_a,
            "http://192.168.1.20:4317",
        );

        a.store.put(
            crate::kinds::session::SESSION,
            &json!({"id": "session-from-a", "title": "A에서 만든 대화"}),
        );
        a.store.write_message(&json!({
            "id": "msg-from-a", "session_id": "session-from-a", "role": "user", "content": "안녕"
        }));
        let mut settings = b
            .store
            .get(crate::kinds::infrastructure::ASSISTANT_SETTINGS, "global")
            .unwrap_or_else(|| json!({"id": "global", "enabled": true, "instructions": ""}));
        settings["id"] = json!("global");
        settings["instructions"] = json!("B PC에서 설정한 SOUL 지시");
        b.store.put(crate::kinds::infrastructure::ASSISTANT_SETTINGS, &settings);

        // Round 1: A -> B, then B -> A (two HTTP-equivalent exchanges in-process).
        let peer_a_to_b = with_inner(&a, |inner| inner.persisted.peers.get(&b_id).cloned().unwrap());
        let (request, digest_a, sent_a) = build_sync_request(&a, &peer_a_to_b);
        assert!(sent_a);
        let response_b = sync(
            State(b.clone()),
            HeaderMap::from_iter([(
                header::AUTHORIZATION,
                header::HeaderValue::from_str(&format!("Bearer {b_token_for_a}")).unwrap(),
            )]),
            Json(request),
        )
        .await;
        let (status, value_b) = body_json(response_b).await;
        assert_eq!(status, StatusCode::OK);
        assert!(value_b["payload"].is_object());
        assert!(b.store.get(crate::kinds::session::SESSION, "session-from-a").is_some());
        apply_sync_response(&a, &b_id, &digest_a, sent_a, &value_b).unwrap();
        assert_eq!(
            a.store
                .get(crate::kinds::infrastructure::ASSISTANT_SETTINGS, "global")
                .unwrap()["instructions"],
            "B PC에서 설정한 SOUL 지시"
        );
        assert_eq!(a.store.messages("session-from-a").len(), 1);

        // Round 2: after A applied B's merged snapshot, A sends its merged
        // state back; B already applied A's original payload, so A's new
        // digest differs and is pushed once, then both digests settle.
        let peer_a_to_b = with_inner(&a, |inner| inner.persisted.peers.get(&b_id).cloned().unwrap());
        let (request, digest_a, sent_a) = build_sync_request(&a, &peer_a_to_b);
        assert!(sent_a);
        let (status, value_b) = body_json(
            sync(
                State(b.clone()),
                HeaderMap::from_iter([(
                    header::AUTHORIZATION,
                    header::HeaderValue::from_str(&format!("Bearer {b_token_for_a}")).unwrap(),
                )]),
                Json(request),
            )
            .await,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        apply_sync_response(&a, &b_id, &digest_a, sent_a, &value_b).unwrap();

        // Once settled, an idle A sends no payload and B returns no payload.
        let peer_a_to_b = with_inner(&a, |inner| inner.persisted.peers.get(&b_id).cloned().unwrap());
        let (request, digest_a, sent_a) = build_sync_request(&a, &peer_a_to_b);
        assert!(!sent_a, "unchanged snapshot must not resend the payload");
        assert!(request["payload"].is_null());
        let (_, value_b) = body_json(
            sync(
                State(b.clone()),
                HeaderMap::from_iter([(
                    header::AUTHORIZATION,
                    header::HeaderValue::from_str(&format!("Bearer {b_token_for_a}")).unwrap(),
                )]),
                Json(request),
            )
            .await,
        )
        .await;
        assert!(value_b["payload"].is_null(), "peer already has the current digest");
        apply_sync_response(&a, &b_id, &digest_a, sent_a, &value_b).unwrap();

        // B -> A direction carries B's own records when B has something new.
        b.store.put(
            crate::kinds::memory::MEMORY,
            &json!({"id": "memory-from-b", "content": "B의 기억"}),
        );
        let peer_b_to_a = with_inner(&b, |inner| inner.persisted.peers.get(&a_id).cloned().unwrap());
        let (request, digest_b, sent_b) = build_sync_request(&b, &peer_b_to_a);
        assert!(sent_b);
        let (status, value_a) = body_json(
            sync(
                State(a.clone()),
                HeaderMap::from_iter([(
                    header::AUTHORIZATION,
                    header::HeaderValue::from_str(&format!("Bearer {a_token_for_b}")).unwrap(),
                )]),
                Json(request),
            )
            .await,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        apply_sync_response(&b, &a_id, &digest_b, sent_b, &value_a).unwrap();
        assert!(a.store.get(crate::kinds::memory::MEMORY, "memory-from-b").is_some());
        assert!(b.store.get(crate::kinds::session::SESSION, "session-from-a").is_some());
    }

    #[tokio::test]
    async fn sync_rejects_wrong_token_device_mismatch_and_unlink_revokes() {
        let a = test_state("auth-a");
        let b = test_state("auth-b");
        let (a_id, _) = self_info(&a);
        let (b_id, _) = self_info(&b);
        let a_token_for_b = format!("{TOKEN_PREFIX}{}", random_43());
        let b_token_for_a = format!("{TOKEN_PREFIX}{}", random_43());
        link_peer_for_test(
            &a,
            &b_id,
            "B PC",
            &b_token_for_a,
            &a_token_for_b,
            "http://192.168.1.30:4317",
        );
        link_peer_for_test(
            &b,
            &a_id,
            "A PC",
            &a_token_for_b,
            &b_token_for_a,
            "http://192.168.1.20:4317",
        );
        let request = json!({
            "v": 1, "device_id": a_id, "digest": "d", "have_digest": "", "payload": null
        });
        let no_token = sync(State(b.clone()), HeaderMap::new(), Json(request.clone())).await;
        assert_eq!(no_token.status(), StatusCode::UNAUTHORIZED);
        let wrong_token = sync(
            State(b.clone()),
            HeaderMap::from_iter([(
                header::AUTHORIZATION,
                header::HeaderValue::from_str(&format!(
                    "Bearer {}{}",
                    TOKEN_PREFIX,
                    random_43()
                ))
                .unwrap(),
            )]),
            Json(request.clone()),
        )
        .await;
        assert_eq!(wrong_token.status(), StatusCode::UNAUTHORIZED);
        // A token issued by A for B is not valid when presented to A itself.
        let wrong_direction = sync(
            State(a.clone()),
            HeaderMap::from_iter([(
                header::AUTHORIZATION,
                header::HeaderValue::from_str(&format!("Bearer {b_token_for_a}")).unwrap(),
            )]),
            Json(request.clone()),
        )
        .await;
        assert_eq!(wrong_direction.status(), StatusCode::UNAUTHORIZED);
        // Valid token but mismatched device id.
        let mismatch = sync(
            State(b.clone()),
            HeaderMap::from_iter([(
                header::AUTHORIZATION,
                header::HeaderValue::from_str(&format!("Bearer {b_token_for_a}")).unwrap(),
            )]),
            Json(json!({"v": 1, "device_id": b_id, "digest": "d", "have_digest": ""})),
        )
        .await;
        assert_eq!(mismatch.status(), StatusCode::BAD_REQUEST);

        // Unlink authenticated with A's token removes A from B.
        let unlinked = unlink(
            State(b.clone()),
            HeaderMap::from_iter([(
                header::AUTHORIZATION,
                header::HeaderValue::from_str(&format!("Bearer {b_token_for_a}")).unwrap(),
            )]),
        )
        .await;
        assert_eq!(unlinked.status(), StatusCode::OK);
        assert!(!with_inner(&b, |inner| inner.persisted.peers.contains_key(&a_id)));
        let after = sync(
            State(b.clone()),
            HeaderMap::from_iter([(
                header::AUTHORIZATION,
                header::HeaderValue::from_str(&format!("Bearer {b_token_for_a}")).unwrap(),
            )]),
            Json(request),
        )
        .await;
        assert_eq!(after.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn outgoing_pair_completes_after_remote_approval() {
        // Set up B as the remote admin surface and A's outgoing request directly
        // (skipping real HTTP by polling B's status through the same helpers).
        let a = test_state("out-a");
        let b = test_state("out-b");
        let (a_id, a_name) = self_info(&a);
        let (b_id, _) = self_info(&b);
        let request_id = uuid::Uuid::new_v4().to_string();
        let poll_token = random_43();
        let peer_token = format!("{TOKEN_PREFIX}{}", random_43());
        let (status, _) = body_json(
            pair_start(
                State(b.clone()),
                Json(json!({
                    "v": 1, "request_id": request_id, "poll_token": poll_token,
                    "device_id": a_id, "device_name": a_name,
                    "origins": ["http://192.168.1.20:4317"], "token": peer_token,
                })),
            )
            .await,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        outgoing_for_test(
            &a,
            &b_id,
            &["http://192.168.1.30:4317"],
            &request_id,
            &poll_token,
            &peer_token,
        );
        let (status, _) = body_json(
            admin_approve(
                State(b.clone()),
                Json(json!({"request_id": request_id, "decision": "approve"})),
            )
            .await,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let (status, approved) = body_json(
            pair_status(
                State(b.clone()),
                Query(HashMap::from([("request_id".to_string(), request_id.clone())])),
                HeaderMap::from_iter([(
                    header::HeaderName::from_static("x-pair-token"),
                    header::HeaderValue::from_str(&poll_token).unwrap(),
                )]),
            )
            .await,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(approved["status"], "approved");
        let token = approved["token"].as_str().unwrap();
        assert!(valid_peer_token(token));
        // The status payload and admin status never leak stored tokens.
        let (_, status_value) = body_json(admin_status(State(a.clone())).await).await;
        assert!(!status_value.to_string().contains(&peer_token));
        let (_, status_b) = body_json(admin_status(State(b.clone())).await).await;
        assert!(!status_b.to_string().contains(&peer_token));
        assert!(!status_b.to_string().contains(token));
    }
}
