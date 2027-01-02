//! Per-account DOMINION Cloud link.
//!
//! Two things follow the signed-in Google account across the user's machines:
//!
//! * a conflict-safe JSON snapshot of conversations, agents, memories and
//!   assistant settings, stored in Cloudflare D1 under the account id; and
//! * this PC's local models (for example Strata on 127.0.0.1:8080), registered
//!   under the account and relayed to the owner's other signed-in devices.
//!
//! Secrets never leave the machine: provider API keys stay in the vault and
//! only model ids, names and context sizes are sent. Relay requests are served
//! only for the account that registered this device.
use crate::state::AppState;
use axum::{extract::State, http::StatusCode, response::{IntoResponse, Response}, Json};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const CLOUD: &str = "https://dominion-cloud.dominion-hushmind.workers.dev";
const SESSION_SECRET: &str = "cloud_link_session";
const STATE_FILE: &str = "cloud-link.json";
const SYNC_KINDS: [&str; 6] = [
    crate::kinds::session::SESSION,
    crate::kinds::agent::AGENT,
    crate::kinds::agent::SKILL,
    crate::kinds::memory::MEMORY,
    crate::kinds::infrastructure::ASSISTANT_SETTINGS,
    crate::kinds::infrastructure::OWNER_PROFILE,
];
const STRATA_BASE: &str = "http://127.0.0.1:8080/v1";
const SYNC_LIMIT_BYTES: usize = 1_850_000;
const SYNC_MESSAGE_LIMIT: usize = 4000;
/// The D1 snapshot moves between machines, not between turns: automatic sync
/// runs at most once a day. Manual sync (`sync_now`) is never gated.
const AUTO_SYNC_INTERVAL_SECS: i64 = 86_400;
/// How often the idle loop re-checks whether the day's sync is due. Kept short
/// so turning sync on, signing in again or a retry is noticed within a minute.
const AUTO_SYNC_TICK_SECS: u64 = 60;
/// A failed automatic sync is retried later the same day, not after a full day.
const AUTO_SYNC_RETRY_SECS: i64 = 900;
/// Time of the last successful automatic sync, kept in its own file on purpose:
/// the relay loop below periodically saves a `cloud-link.json` copy it read
/// before its 25 s long poll, so a timestamp stored there would be rolled back
/// and the daily sync would repeat.
const AUTO_SYNC_FILE: &str = "cloud-auto-sync";

#[derive(Clone, Serialize, Deserialize, Default)]
struct LinkState {
    device_id: String,
    device_name: String,

    sync_enabled: bool,
    last_version: i64,
    last_sync_at: i64,
    last_error: String,
    last_sync_error: String,
    #[serde(default)]
    devices: Vec<Value>,
    #[serde(default)]
    shared_models: Vec<Value>,
    #[serde(default)]
    truncated: bool,
    #[serde(default)]
    last_hash: String,
}

// Sharing is an explicit, process-local lease. A stale disk snapshot or
// late poll cannot re-enable it after stop, sign-out or restart.
static SHARE: Mutex<Option<std::time::Instant>> = Mutex::new(None);
const SHARE_IDLE: Duration = Duration::from_secs(120);

fn sharing() -> bool {
    SHARE.lock().unwrap().as_ref().is_some_and(|start| start.elapsed() < SHARE_IDLE)
}

fn set_sharing(enabled: bool) {
    *SHARE.lock().unwrap() = enabled.then(std::time::Instant::now);
}

fn accept_relay(lease: &mut Option<std::time::Instant>) -> bool {
    if lease.as_ref().is_some_and(|start| start.elapsed() < SHARE_IDLE) {
        *lease = None;
        return true;
    }
    false
}

static LINK: OnceLock<Mutex<Option<LinkState>>> = OnceLock::new();

fn cell() -> &'static Mutex<Option<LinkState>> {
    LINK.get_or_init(|| Mutex::new(None))
}

fn state_path(state: &AppState) -> std::path::PathBuf {
    state.config.data_dir.join(STATE_FILE)
}

fn device_name() -> String {
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default();
    let host = host.trim().to_string();
    let platform = if cfg!(target_os = "macos") {
        "mac"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    };
    if host.is_empty() {
        format!("DOMINION {platform}")
    } else {
        format!("{host} · {platform}")
    }
}

fn load(state: &AppState) -> LinkState {
    let mut guard = cell().lock().unwrap();
    if let Some(value) = guard.as_ref() {
        return value.clone();
    }
    let path = state_path(state);
    let mut value: LinkState = std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    if value.device_id.len() < 8 {
        value.device_id = uuid::Uuid::new_v4().to_string().replace('-', "");
    }
    if value.device_name.is_empty() {
        value.device_name = device_name();
    }
    *guard = Some(value.clone());
    value
}

fn save(state: &AppState, value: &LinkState) {
    *cell().lock().unwrap() = Some(value.clone());
    let path = state_path(state);
    let write = || -> std::io::Result<()> {
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(value).unwrap_or_default())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&tmp, &path)
    };
    let _ = write();
}

fn token(state: &AppState) -> Option<String> {
    state
        .read_secret(SESSION_SECRET)
        .map(|value| value.trim().to_string())
        .filter(|value| value.len() >= 32)
}

fn url(path: &str) -> String {
    format!("{CLOUD}{path}")
}

fn loopback(base: &str) -> bool {
    let base = base.to_ascii_lowercase();
    base.starts_with("http://127.0.0.1")
        || base.starts_with("http://localhost")
        || base.starts_with("http://[::1]")
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_secs() as i64)
        .unwrap_or(0)
}

fn auto_sync_at(state: &AppState) -> i64 {
    std::fs::read_to_string(state.config.data_dir.join(AUTO_SYNC_FILE))
        .ok()
        .and_then(|text| text.trim().parse::<i64>().ok())
        .unwrap_or(0)
}

fn set_auto_sync_at(state: &AppState, at: i64) {
    let _ = std::fs::write(state.config.data_dir.join(AUTO_SYNC_FILE), at.to_string());
}

/// True when the automatic sync may run: this device never synced, or a full
/// day has passed since the last successful sync. Restarting the app, however
/// often, does not shorten the wait and a clock that jumped backwards keeps the
/// gate closed instead of opening it.
fn auto_sync_due(last_sync_at: i64, at: i64) -> bool {
    last_sync_at <= 0 || at.saturating_sub(last_sync_at) >= AUTO_SYNC_INTERVAL_SECS
}

#[derive(Clone)]
struct LocalModel {
    id: String,
    name: String,
    context: Option<u64>,
    base_url: String,
    api_key: Option<String>,
}

fn provider_base(provider: &Value) -> String {
    provider["baseUrl"]
        .as_str()
        .or_else(|| provider["base_url"].as_str())
        .unwrap_or("")
        .trim()
        .trim_end_matches('/')
        .to_string()
}

fn provider_model(provider: &Value) -> String {
    provider["model"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Context size this machine will actually honor for a model it shares: owner
/// override or declared capabilities first, then the legacy `context` field,
/// then the runtime's requested/observed window.
fn shared_model_context(provider: &Value, model: &str) -> Option<u64> {
    let positive = |value: Option<u64>| value.filter(|tokens| *tokens > 0);
    positive(provider["contextTokens"].as_u64())
        .or_else(|| positive(crate::engine::gateway::ModelCapabilities::for_route(provider, model).context_window))
        .or_else(|| positive(provider["context"].as_u64()))
        .or_else(|| positive(provider.pointer("/runtimeContext/requestedTokens").and_then(Value::as_u64)))
        .or_else(|| positive(provider.pointer("/runtimeContext/loadedTokens").and_then(Value::as_u64)))
}

/// Every provider that runs on this machine and can be reached without the
/// cloud: a provider marked `local` or whose base URL is a loopback address.
/// Only these are shared; remote APIs the user pays for are never relayed.
async fn discover_local_models(state: &AppState, client: &reqwest::Client) -> Vec<LocalModel> {
    let mut out = Vec::new();
    for provider in state.store.all(crate::kinds::provider::PROVIDER) {
        if provider["enabled"].as_bool() == Some(false) {
            continue;
        }
        let base = provider_base(&provider);
        if base.is_empty() || !(provider["local"].as_bool() == Some(true) || loopback(&base)) {
            continue;
        }
        let id = provider["id"].as_str().unwrap_or("").to_string();
        if id.is_empty() {
            continue;
        }
        let api_key = state.read_secret(&format!("provider:{id}"));
        let provider_label = provider["name"]
            .as_str()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or("로컬")
            .to_string();
        let configured = provider_model(&provider);
        let mut models = Vec::new();
        if !configured.is_empty() {
            models.push(configured);
        } else {
            let endpoint = format!("{base}/models");
            if let Ok(response) = client.get(&endpoint).timeout(Duration::from_secs(3)).send().await {
                if response.status().is_success() {
                    if let Ok(value) = response.json::<Value>().await {
                        for entry in value["data"].as_array().cloned().unwrap_or_default().iter().take(20) {
                            if let Some(model) = entry["id"].as_str() {
                                models.push(model.to_string());
                            }
                        }
                    }
                }
            }
            if models.is_empty() {
                models.push("default".to_string());
            }
        }
        for model in models {
            let context = shared_model_context(&provider, &model);
            out.push(LocalModel {
                name: format!("{provider_label} · {model}"),
                id: model,
                context,
                base_url: base.clone(),
                api_key: api_key.clone(),
            });
        }
    }
    // Strata is not part of this repository, so a running `127.0.0.1:8080`
    // server is detected here even when no provider record points at it.
    if !out.iter().any(|model| model.base_url.starts_with("http://127.0.0.1:8080")) {
        let endpoint = format!("{STRATA_BASE}/models");
        if let Ok(response) = client.get(&endpoint).timeout(Duration::from_secs(3)).send().await {
            if response.status().is_success() {
                if let Ok(value) = response.json::<Value>().await {
                    for entry in value["data"].as_array().cloned().unwrap_or_default().iter().take(20) {
                        let Some(id) = entry["id"].as_str().filter(|id| !id.is_empty()) else { continue };
                        out.push(LocalModel {
                            name: format!("Strata · {id}"),
                            id: id.to_string(),
                            context: entry["context_length"].as_u64()
                                .or_else(|| entry["context"].as_u64())
                                .or_else(|| entry["context_window"].as_u64())
                                .or_else(|| entry["n_ctx"].as_u64()),
                            base_url: STRATA_BASE.to_string(),
                            api_key: None,
                        });
                    }
                }
            }
        }
    }
    out
}

/// A changed model name or context size must be re-registered, not only a
/// changed model id: another device sizes its history window from this value.
fn registration_changed(previous: &[Value], models: &[LocalModel]) -> bool {
    previous.len() != models.len()
        || models.iter().any(|model| {
            !previous.iter().any(|value| {
                value["id"].as_str() == Some(model.id.as_str())
                    && value["name"].as_str() == Some(model.name.as_str())
                    && value.get("context").and_then(Value::as_u64) == model.context
            })
        })
}

/// Device lists from Cloud may carry each model's context size. Copy it onto
/// the matching `device/...` provider as an observed capability; an explicit
/// owner limit still wins because declared fields outrank observed entries.
fn apply_device_model_context(state: &AppState, devices: &[Value]) -> usize {
    let mut updated = 0;
    for device in devices {
        let Some(device_id) = device["device_id"].as_str().filter(|value| !value.is_empty()) else { continue };
        for model in device["models"].as_array().into_iter().flatten() {
            let Some(model_id) = model["id"].as_str().filter(|value| !value.is_empty()) else { continue };
            let Some(context) = model["context"].as_u64().filter(|value| *value > 0) else { continue };
            let routing = format!("device/{device_id}/{model_id}");
            for provider in state.store.all(crate::kinds::provider::PROVIDER) {
                if provider["model"].as_str() != Some(routing.as_str()) { continue; }
                let Some(id) = provider["id"].as_str().map(str::to_string) else { continue };
                let current = provider["observedModelCapabilities"][model_id]["contextTokens"].as_u64();
                if current == Some(context) { continue; }
                if let Ok(saved) = state.store.mutate_record(
                    crate::kinds::provider::PROVIDER, &id, provider.clone(), |row| {
                        row["observedModelCapabilities"][model_id]["contextTokens"] = json!(context);
                        row["observedModelCapabilities"][model_id]["source"] = json!("cloud-relay");
                        Ok(Vec::new())
                    },
                ) {
                    state.bus.record(crate::kinds::provider::PROVIDER, &saved);
                    updated += 1;
                }
            }
        }
    }
    updated
}

async fn register(client: &reqwest::Client, session: &str, link: &mut LinkState, models: &[LocalModel]) -> Result<(), String> {
    let payload_models: Vec<Value> = models
        .iter()
        .map(|model| {
            let mut entry = json!({"id": model.id, "name": model.name});
            if let Some(context) = model.context {
                entry["context"] = json!(context);
            }
            entry
        })
        .collect();
    let response = client
        .post(url("/v1/devices/register"))
        .bearer_auth(session)
        .json(&json!({
            "device_id": link.device_id,
            "name": link.device_name,
            "platform": std::env::consts::OS,
            "models": payload_models,
        }))
        .send()
        .await
        .map_err(|error| format!("기기 등록 실패: {error}"))?;
    link.shared_models = payload_models;
    if response.status() == StatusCode::UNAUTHORIZED {
        return Err("Cloud 세션이 만료됐습니다. 다시 로그인하세요.".into());
    }
    if !response.status().is_success() {
        let detail = response.text().await.unwrap_or_default();
        return Err(format!("기기 등록 거부: {}", detail.chars().take(160).collect::<String>()));
    }
    Ok(())
}

async fn refresh_devices(client: &reqwest::Client, session: &str, link: &mut LinkState) -> Result<(), String> {
    let response = client
        .get(url("/v1/devices"))
        .bearer_auth(session)
        .send()
        .await
        .map_err(|error| format!("기기 목록 조회 실패: {error}"))?;
    if response.status() == StatusCode::UNAUTHORIZED {
        return Err("Cloud 세션이 만료됐습니다. 다시 로그인하세요.".into());
    }
    if !response.status().is_success() {
        return Err(format!("기기 목록 조회 거부: HTTP {}", response.status()));
    }
    let value: Value = response.json().await.map_err(|error| format!("기기 목록 응답 오류: {error}"))?;
    link.devices = value["devices"].as_array().cloned().unwrap_or_default();
    if let Some(version) = value["sync"]["version"].as_i64() {
        if version > link.last_version {
            link.last_version = version;
        }
    }
    Ok(())
}

async fn run_local(model: &LocalModel, body: &Value) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|error| error.to_string())?;
    let endpoint = format!("{}/chat/completions", model.base_url.trim_end_matches('/'));
    let mut request = client.post(&endpoint).json(body);
    if let Some(key) = model.api_key.as_deref().filter(|key| !key.trim().is_empty()) {
        request = request.bearer_auth(key);
    }
    let response = request.send().await.map_err(|error| format!("로컬 모델 연결 실패: {error}"))?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!("로컬 모델 응답 HTTP {status}: {}", text.chars().take(300).collect::<String>()));
    }
    serde_json::from_str::<Value>(&text).map_err(|error| format!("로컬 모델 응답 형식 오류: {error}"))
}

async fn relay_once(state: &AppState, client: &reqwest::Client, session: &str, link: &mut LinkState, models: &[LocalModel]) {
    // A 25 s long poll turns an idle device into ~3,500 polls a day instead of
    // one every few seconds, and still starts a relayed turn immediately.
    let endpoint = url(&format!("/v1/devices/relay?device_id={}&wait=25&once=1", link.device_id));
    let response = match client.get(&endpoint).bearer_auth(session).send().await {
        Ok(response) => response,
        Err(error) => {
            link.last_error = format!("중계 연결 실패: {error}");
            return;
        }
    };
    if response.status() == StatusCode::UNAUTHORIZED {
        link.last_error = "Cloud 세션이 만료됐습니다. 다시 로그인하세요.".into();
        save(state, link);
        tokio::time::sleep(Duration::from_secs(60)).await;
        return;
    }
    if !response.status().is_success() {
        link.last_error = format!("중계 요청 거부: HTTP {}", response.status());
        return;
    }
    let value: Value = match response.json().await {
        Ok(value) => value,
        Err(error) => {
            link.last_error = format!("중계 응답 오류: {error}");
            return;
        }
    };
    link.last_error.clear();
    let Some(request) = value["request"].as_object() else { return };
    let Some(id) = request.get("id").and_then(Value::as_str).map(str::to_owned) else { return };
    let Some(model_id) = request.get("model").and_then(Value::as_str).map(str::to_owned) else { return };
    let Some(body) = request.get("body").cloned() else { return };
    let Some(model) = models.iter().find(|entry| entry.id == model_id).cloned() else {
        let _ = client
            .post(url(&format!("/v1/devices/relay/{id}")))
            .bearer_auth(session)
            .json(&json!({"device_id": link.device_id, "ok": false, "error": format!("모델을 찾을 수 없습니다: {model_id}")}))
            .send()
            .await;
        return;
    };
    if token(state).as_deref() != Some(session) || !accept_relay(&mut *SHARE.lock().unwrap()) {
        let _ = client.post(url(&format!("/v1/devices/relay/{id}")))
            .bearer_auth(session)
            .json(&json!({"device_id": link.device_id, "ok": false, "error":"Model sharing stopped"}))
            .send().await;
        return;
    }
    // Run the turn and its result upload off the polling loop. A room or a
    // second device can send several requests at once; each one is claimed and
    // started immediately instead of waiting behind the previous turn until
    // the caller's relay deadline passes.
    let client = client.clone();
    let session = session.to_owned();
    let device_id = link.device_id.clone();
    tokio::spawn(async move {
        let result = run_local(&model, &body).await;
        let payload = match result {
            Ok(response) => json!({"device_id": device_id, "ok": true, "response": response}),
            Err(error) => json!({"device_id": device_id, "ok": false, "error": error}),
        };
        let _ = client
            .post(url(&format!("/v1/devices/relay/{id}")))
            .bearer_auth(&session)
            .json(&payload)
            .send()
            .await;
    });
}

fn snapshot(state: &AppState, link: &LinkState) -> (Value, bool) {
    sync_document(state, &link.device_id, &link.device_name)
}

/// Builds the conflict-safe snapshot shared by Cloud sync and PC-to-PC sync.
pub(crate) fn sync_document(state: &AppState, device_id: &str, device_name: &str) -> (Value, bool) {
    let mut records = serde_json::Map::new();
    for kind in SYNC_KINDS {
        records.insert(kind.to_string(), Value::Array(state.store.all(kind)));
    }
    let mut messages = state.store.sync_messages(SYNC_MESSAGE_LIMIT);
    // Oldest first keeps a truncated transcript readable when it is restored.
    messages.sort_by_key(|message| message["created_at"].as_str().unwrap_or("").to_string());
    let mut truncated = messages.len() >= SYNC_MESSAGE_LIMIT;
    let mut document = json!({
        "format": 1,
        "taken_at": now(),
        "device_id": device_id,
        "device_name": device_name,
        "records": records,
        "messages": messages,
        "truncated": truncated,
        "deleted_sync": false,
    });
    let mut size = document.to_string().len();
    // Trim the oldest messages first; a snapshot must stay inside the D1 route limit.
    while size > SYNC_LIMIT_BYTES {
        let Some(list) = document["messages"].as_array_mut() else { break };
        if list.is_empty() {
            break;
        }
        let drop = (list.len() / 10).max(1).min(list.len());
        list.drain(0..drop);
        truncated = true;
        document["truncated"] = json!(true);
        size = document.to_string().len();
    }
    (document, truncated)
}

pub(crate) fn digest(document: &Value) -> String {
    let mut copy = document.clone();
    if let Value::Object(ref mut map) = copy {
        map.remove("taken_at");
    }
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(copy.to_string().as_bytes()))
}

pub(crate) fn apply_remote(state: &AppState, payload: &Value) -> (usize, usize) {
    let mut records = 0;
    let mut messages = 0;
    if let Some(kinds) = payload["records"].as_object() {
        for kind in SYNC_KINDS {
            let Some(list) = kinds.get(kind).and_then(Value::as_array) else { continue };
            for record in list {
                let Some(id) = record["id"].as_str() else { continue };
                let updated = record["updatedAt"].as_str().unwrap_or("");
                let local = state.store.get(kind, id);
                let newer = match local.as_ref().and_then(|value| value["updatedAt"].as_str()) {
                    Some(current) => updated > current,
                    None => true,
                };
                if newer
                    && state.store.put_synced_record(
                        kind,
                        record,
                        record["createdAt"].as_str().unwrap_or(updated),
                        updated,
                    )
                {
                    records += 1;
                }
            }
        }
    }
    if let Some(list) = payload["messages"].as_array() {
        for message in list {
            if state.store.put_synced_message(message) {
                messages += 1;
            }
        }
    }
    (records, messages)
}

async fn sync_session(state: &AppState, client: &reqwest::Client, session: &str, link: &mut LinkState) -> Result<String, String> {
    let (mut document, truncated) = snapshot(state, link);
    link.truncated = truncated;
    let mut hash = digest(&document);
    let pull = client
        .get(url(&format!("/v1/sync?since={}", link.last_version)))
        .bearer_auth(session)
        .send()
        .await
        .map_err(|error| format!("동기화 조회 실패: {error}"))?;
    if pull.status() == StatusCode::UNAUTHORIZED {
        return Err("Cloud 세션이 만료됐습니다. 다시 로그인하세요.".into());
    }
    let mut remote_version = link.last_version;
    let mut local_changed = hash != link.last_hash;
    if pull.status().is_success() {
        let value: Value = pull.json().await.unwrap_or_default();
        remote_version = value["version"].as_i64().unwrap_or(link.last_version);
        if value["unchanged"].as_bool() == Some(true) {
            if !local_changed && remote_version == link.last_version {
                return Ok("변경 없음".into());
            }
        } else if value["payload"].is_object() {
            let (records, messages) = apply_remote(state, &value["payload"]);
            link.last_version = remote_version;
            if records + messages > 0 {
                let (merged, truncated) = snapshot(state, link);
                document = merged;
                link.truncated = truncated;
                hash = digest(&document);
                local_changed = true;
            }
            // Nothing new from the other device and nothing new here: adopt the
            // remote version without writing, so two idle devices do not keep
            // bumping the version against each other.
            if !local_changed {
                return Ok("변경 없음".into());
            }
        }
    } else if pull.status() != StatusCode::NOT_MODIFIED {
        link.last_version = remote_version;
    }
    let version = push_snapshot(client, session, link, &document).await?;
    link.last_version = version;
    link.last_sync_at = now();
    link.last_hash = hash;
    Ok(if link.truncated {
        format!("v{version} 저장 · 오래된 메시지는 전송 한도(2 MB)로 제외")
    } else {
        format!("v{version} 저장")
    })
}

async fn push_snapshot(client: &reqwest::Client, session: &str, link: &LinkState, document: &Value) -> Result<i64, String> {
    for attempt in 0..2 {
        let response = client
            .put(url("/v1/sync"))
            .bearer_auth(session)
            .json(&json!({"base_version": link.last_version, "device_id": link.device_id, "payload": document}))
            .send()
            .await
            .map_err(|error| format!("동기화 연결 실패: {error}"))?;
        if response.status() == StatusCode::UNAUTHORIZED {
            return Err("Cloud 세션이 만료됐습니다. 다시 로그인하세요.".into());
        }
        if response.status() == StatusCode::CONFLICT {
            if attempt == 0 {
                return Err("다른 기기가 먼저 저장했습니다. 다음 주기에 다시 병합합니다.".into());
            }
            return Err("동기화 충돌이 계속됩니다. 잠시 후 다시 시도합니다.".into());
        }
        if !response.status().is_success() {
            let detail = response.text().await.unwrap_or_default();
            return Err(format!("동기화 거부: {}", detail.chars().take(200).collect::<String>()));
        }
        let value: Value = response.json().await.unwrap_or_default();
        return Ok(value["version"].as_i64().unwrap_or(link.last_version + 1));
    }
    Err("동기화를 완료하지 못했습니다.".into())
}

pub fn start(state: AppState) {
    let relay_state = state.clone();
    tokio::spawn(async move {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(40))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let mut registered_at = 0i64;
        let mut refreshed_at = 0i64;
        loop {
            let Some(session) = token(&relay_state) else {
                tokio::time::sleep(Duration::from_secs(5)).await;
                continue;
            };
            let mut link = load(&relay_state);
            if !sharing() {
                registered_at = 0;
                refreshed_at = 0;
                tokio::time::sleep(Duration::from_secs(5)).await;
                continue;
            }
            let models = discover_local_models(&relay_state, &client).await;
            if models.is_empty() {
                link.last_error = "공유할 로컬 모델이 없습니다. 모델 설정에서 127.0.0.1 모델을 확인하세요.".into();
                save(&relay_state, &link);
                tokio::time::sleep(Duration::from_secs(15)).await;
                continue;
            }
            let changed = registration_changed(&link.shared_models, &models);
            if changed || now() - registered_at > 900 {
                match register(&client, &session, &mut link, &models).await {
                    Ok(()) => {
                        registered_at = now();
                        link.last_error.clear();
                    }
                    Err(error) => {
                        link.last_error = error;
                        save(&relay_state, &link);
                        tokio::time::sleep(Duration::from_secs(15)).await;
                        continue;
                    }
                }
            }
            if now() - refreshed_at > 300 {
                if refresh_devices(&client, &session, &mut link).await.is_ok() {
                    apply_device_model_context(&relay_state, &link.devices);
                }
                refreshed_at = now();
            }
            save(&relay_state, &link);
            if !sharing() { continue; }
            relay_once(&relay_state, &client, &session, &mut link, &models).await;
            if !sharing() { registered_at = 0; refreshed_at = 0; }
            if !link.last_error.is_empty() {
                tokio::time::sleep(Duration::from_secs(15)).await;
                registered_at = 0;
            }
            save(&relay_state, &link);
        }
    });
    let sync_state = state.clone();
    tokio::spawn(async move {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let mut first = true;
        let mut retry_at = 0i64;
        loop {
            tokio::time::sleep(Duration::from_secs(if first { 8 } else { AUTO_SYNC_TICK_SECS })).await;
            first = false;
            let Some(session) = token(&sync_state) else { continue };
            let mut link = load(&sync_state);
            if !link.sync_enabled {
                continue;
            }
            // Snapshots are a day's copy, not a 90 s heartbeat; the relay loop
            // above already carries device-to-device turns in real time.
            let last_sync = auto_sync_at(&sync_state).max(link.last_sync_at);
            if !auto_sync_due(last_sync, now()) || now() < retry_at {
                continue;
            }
            match sync_session(&sync_state, &client, &session, &mut link).await {
                Ok(_) => {
                    link.last_sync_error.clear();
                    // "변경 없음" is still the day's check: counting only pushes
                    // would have the loop pull the cloud every minute of the day.
                    link.last_sync_at = now();
                    set_auto_sync_at(&sync_state, link.last_sync_at);
                    retry_at = 0;
                }
                Err(error) => {
                    link.last_sync_error = error;
                    // A failed attempt is not the day's sync: try again later today.
                    retry_at = now() + AUTO_SYNC_RETRY_SECS;
                }
            }
            save(&sync_state, &link);
        }
    });
}

#[derive(Deserialize)]
pub struct SessionBody {
    token: String,
}

pub async fn set_session(State(state): State<AppState>, Json(body): Json<SessionBody>) -> Response {
    let value = body.token.trim().to_string();
    if value.len() < 32 || value.len() > 200 || !value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return super::response::error(StatusCode::BAD_REQUEST, "올바른 Cloud 세션 토큰이 아닙니다.");
    }
    if token(&state).as_deref() != Some(value.as_str()) { set_sharing(false); }
    state.save_secret(SESSION_SECRET, &value);
    // Every `DOMINION Cloud` model is one provider record pointing at the same
    // `/v1` endpoint. A new sign-in returns a new bearer session, so without
    // this the models registered by an earlier login keep the expired token
    // and fail with HTTP 401. Rewrite all of them to the session in hand.
    let rotated = rotate_cloud_provider_keys(&state, &value);
    let mut link = load(&state);
    link.last_error.clear();
    link.last_sync_error.clear();
    save(&state, &link);
    Json(json!({"ok": true, "device_id": link.device_id,
        "shared_models": link.shared_models.len(), "updated_providers": rotated})).into_response()
}

/// Replaces the saved API key of every provider that talks to this account's
/// Cloud `/v1` endpoint. Providers on other endpoints are untouched.
fn rotate_cloud_provider_keys(state: &AppState, session: &str) -> usize {
    let target = format!("{CLOUD}/v1");
    let mut rotated = 0;
    for provider in state.store.all(crate::kinds::provider::PROVIDER) {
        if provider_base(&provider) != target {
            continue;
        }
        let Some(id) = provider["id"].as_str().filter(|id| !id.is_empty()) else { continue };
        state.save_secret(&format!("provider:{id}"), session);
        rotated += 1;
    }
    if rotated > 0 {
        state.store.audit("cloud.session_providers_rotated", json!({"providers": rotated}));
    }
    rotated
}

/// Hands the stored session back to the local UI so a new window (or a restart
/// after this browser lost its storage) does not look signed out while the
/// engine still holds a valid session.
pub async fn get_session(State(state): State<AppState>) -> Response {
    Json(json!({"token": token(&state)})).into_response()
}

pub async fn clear_session(State(state): State<AppState>) -> Response {
    state.save_secret(SESSION_SECRET, "");
    let mut link = load(&state);
    set_sharing(false);
    link.sync_enabled = false;
    link.devices.clear();
    save(&state, &link);
    Json(json!({"ok": true})).into_response()
}

#[derive(Deserialize)]
pub struct ShareBody {
    enabled: bool,
    #[serde(default)]
    sync: Option<bool>,
    #[serde(default)]
    sync_only: bool,
}

pub async fn share(State(state): State<AppState>, Json(body): Json<ShareBody>) -> Response {
    if token(&state).is_none() {
        return super::response::error(StatusCode::UNAUTHORIZED, "먼저 DOMINION Cloud에 로그인하세요.");
    }
    let mut link = load(&state);
    if !body.sync_only { set_sharing(body.enabled); }
    if let Some(sync) = body.sync {
        link.sync_enabled = sync;
    }
    if !body.enabled {
        link.last_error.clear();
    }
    save(&state, &link);
    Json(json!({"ok": true, "share_models": sharing(), "sync_enabled": link.sync_enabled})).into_response()
}

pub async fn sync_now(State(state): State<AppState>) -> Response {
    let Some(session) = token(&state) else {
        return super::response::error(StatusCode::UNAUTHORIZED, "먼저 DOMINION Cloud에 로그인하세요.");
    };
    let client = match reqwest::Client::builder().timeout(Duration::from_secs(60)).build() {
        Ok(client) => client,
        Err(error) => return super::response::error(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    };
    let mut link = load(&state);
    // Manual sync does not opt this device into background sync.
    match sync_session(&state, &client, &session, &mut link).await {
        Ok(message) => {
            link.last_sync_error.clear();
            // Asking for a sync here is that day's sync too, so the automatic
            // loop does not repeat it a minute later.
            link.last_sync_at = now();
            set_auto_sync_at(&state, link.last_sync_at);
            save(&state, &link);
            Json(json!({"ok": true, "message": message, "version": link.last_version, "truncated": link.truncated})).into_response()
        }
        Err(error) => {
            link.last_sync_error = error.clone();
            save(&state, &link);
            super::response::error(StatusCode::BAD_GATEWAY, &error)
        }
    }
}

pub async fn status(State(state): State<AppState>) -> Json<Value> {
    let linked = token(&state).is_some();
    let link = load(&state);
    let probe = reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());
    let local = discover_local_models(&state, &probe).await;
    let models: Vec<Value> = local
        .iter()
        .map(|model| json!({"id": model.id, "name": model.name, "context": model.context}))
        .collect();
    Json(json!({
        "linked": linked,
        "device_id": link.device_id,
        "device_name": link.device_name,
        "share_models": sharing(),
        "sync_enabled": link.sync_enabled,
        "last_version": link.last_version,
        "last_sync_at": link.last_sync_at,
        "last_error": link.last_error,
        "last_sync_error": link.last_sync_error,
        "local_models": models,
        "devices": link.devices,
        "cloud": CLOUD,
        "deletions_synced": false,
    }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn relay_cannot_wake_stopped_or_expired_sharing() {
        let mut stopped = None;
        assert!(!super::accept_relay(&mut stopped));
        let mut expired = Some(std::time::Instant::now() - super::SHARE_IDLE);
        assert!(!super::accept_relay(&mut expired));
        let mut active = Some(std::time::Instant::now());
        assert!(super::accept_relay(&mut active));
        assert!(!super::accept_relay(&mut active));
    }

    use super::*;
    use crate::config::Config;

    fn temp_state(name: &str) -> AppState {
        let root = std::env::temp_dir().join(format!("dominion-cloud-link-{}-{name}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config = Config {
            port: 0,
            data_dir: root.clone(),
            web_dir: root.clone(),
            workspace: root,
        };
        let store = crate::db::Store::open(&config.db_path()).unwrap();
        let vault = crate::vault::Vault::open(&config.key_path());
        AppState::new(config, store, vault)
    }

    #[tokio::test]
    async fn a_new_session_rekeys_every_cloud_provider_and_nothing_else() {
        let state = temp_state("rotate");
        for (id, base) in [
            ("cloud-a", format!("{CLOUD}/v1")),
            ("cloud-b", format!("{CLOUD}/v1/")),
            ("openai", "https://api.openai.com/v1".to_string()),
        ] {
            state.store.put(crate::kinds::provider::PROVIDER, &json!({
                "id": id, "name": id, "baseUrl": base, "model": "m", "enabled": true
            })).unwrap();
            state.save_secret(&format!("provider:{id}"), "old-session");
        }
        let rotated = rotate_cloud_provider_keys(&state, "new-session-after-relogin");
        assert_eq!(rotated, 2);
        assert_eq!(state.read_secret("provider:cloud-a").as_deref(), Some("new-session-after-relogin"));
        assert_eq!(state.read_secret("provider:cloud-b").as_deref(), Some("new-session-after-relogin"));
        assert_eq!(state.read_secret("provider:openai").as_deref(), Some("old-session"));
    }

    #[test]
    fn loopback_only_shares_the_machines_own_models() {
        assert!(loopback("http://127.0.0.1:8080/v1"));
        assert!(loopback("http://localhost:11434/v1"));
        assert!(!loopback("https://api.openai.com/v1"));
        assert!(!loopback("https://127.0.0.1.example.com/v1"));
    }

    #[test]
    fn automatic_sync_waits_a_whole_day_after_a_successful_one() {
        let synced_at = 1_800_000_000i64;
        assert!(auto_sync_due(0, synced_at), "a device that never synced runs right away");
        assert!(!auto_sync_due(synced_at, synced_at));
        assert!(!auto_sync_due(synced_at, synced_at + 3_600));
        assert!(!auto_sync_due(synced_at, synced_at + AUTO_SYNC_INTERVAL_SECS - 1));
        assert!(auto_sync_due(synced_at, synced_at + AUTO_SYNC_INTERVAL_SECS));
        assert!(auto_sync_due(synced_at, synced_at + AUTO_SYNC_INTERVAL_SECS * 2));
        // A clock that jumped backwards keeps the gate closed instead of opening it.
        assert!(!auto_sync_due(synced_at, synced_at - 600));
    }

    #[test]
    fn restarting_the_app_does_not_shorten_the_daily_sync_wait() {
        let state = temp_state("auto-sync-gate");
        let synced_at = 1_800_000_000i64;
        set_auto_sync_at(&state, synced_at);
        assert_eq!(auto_sync_at(&state), synced_at);
        // Eight starts spread over the same day: each re-reads the file, stays quiet.
        for hours in 0..8 {
            let started_at = synced_at + hours * 3_600;
            assert!(!auto_sync_due(auto_sync_at(&state), started_at), "start after {hours}h");
        }
        // The first start of the next day syncs.
        assert!(auto_sync_due(auto_sync_at(&state), synced_at + AUTO_SYNC_INTERVAL_SECS));
        // A sync the user asked for counts as that day's sync.
        set_auto_sync_at(&state, synced_at + 7_200);
        assert!(!auto_sync_due(auto_sync_at(&state), synced_at + 10_800));
    }

    #[tokio::test]
    async fn a_relay_state_write_cannot_reopen_the_daily_sync_gate() {
        let state = temp_state("auto-sync-relay");
        let synced_at = 1_800_000_000i64;
        set_auto_sync_at(&state, synced_at);
        // The relay loop saves a LinkState it read before its long poll, still
        // carrying the previous day's last_sync_at.
        let saved = LinkState {
            device_id: "dev-relay-0001".into(),
            sync_enabled: true,
            last_sync_at: synced_at - AUTO_SYNC_INTERVAL_SECS * 3,
            ..Default::default()
        };
        std::fs::write(state_path(&state), serde_json::to_vec(&saved).unwrap()).unwrap();
        let reread: LinkState = serde_json::from_slice(&std::fs::read(state_path(&state)).unwrap()).unwrap();
        assert_eq!(reread.last_sync_at, synced_at - AUTO_SYNC_INTERVAL_SECS * 3);
        assert!(reread.sync_enabled);
        let gate = auto_sync_at(&state).max(reread.last_sync_at);
        assert!(!auto_sync_due(gate, synced_at + 60));
    }

    #[tokio::test]
    async fn snapshot_round_trip_preserves_records_and_messages() {
        let state = temp_state("snapshot");
        state.store.put("session", &json!({"id":"s1","title":"기기 간 대화"}));
        state.store.write_message(&json!({"id":"m1","session_id":"s1","role":"user","content":"안녕"}));
        let mut link = load(&state);
        link.device_id = "dev-test-0001".into();
        let (document, _) = snapshot(&state, &link);
        assert_eq!(document["records"]["session"].as_array().unwrap().len(), 1);
        assert_eq!(document["messages"].as_array().unwrap().len(), 1);

        let other = temp_state("snapshot-other");
        let (records, messages) = apply_remote(&other, &document);
        assert!(records >= 1 && messages == 1);
        assert_eq!(other.store.get("session", "s1").unwrap()["title"], "기기 간 대화");
        assert_eq!(other.store.messages("s1").len(), 1);
    }

    #[test]
    fn shared_models_report_the_context_this_machine_actually_honors() {
        let owner = json!({"model":"m","contextTokens":262144,"capabilities":{"contextTokens":32768}});
        assert_eq!(shared_model_context(&owner, "m"), Some(262144), "explicit owner limit wins");
        let observed = json!({"model":"m","observedModelCapabilities":{"m":{"contextTokens":131072}}});
        assert_eq!(shared_model_context(&observed, "m"), Some(131072));
        let runtime = json!({"model":"m","runtimeContext":{"requestedTokens":8192,"loadedTokens":65536}});
        assert_eq!(shared_model_context(&runtime, "m"), Some(8192));
        let loaded = json!({"model":"m","runtimeContext":{"loadedTokens":65536}});
        assert_eq!(shared_model_context(&loaded, "m"), Some(65536));
        let legacy = json!({"model":"m","context":4096});
        assert_eq!(shared_model_context(&legacy, "m"), Some(4096));
        assert_eq!(shared_model_context(&json!({"model":"m"}), "m"), None);
    }

    #[test]
    fn registration_is_resent_when_a_shared_model_context_changes() {
        let model = |context: Option<u64>| LocalModel {
            id: "qwen".into(), name: "Local · qwen".into(), context,
            base_url: "http://127.0.0.1:8080/v1".into(), api_key: None,
        };
        let previous = vec![json!({"id":"qwen","name":"Local · qwen","context":8192})];
        assert!(!registration_changed(&previous, &[model(Some(8192))]));
        assert!(registration_changed(&previous, &[model(Some(262144))]),
            "raising the context must re-register so other devices see it");
        assert!(registration_changed(&[], &[model(None)]));
        let unnamed = vec![json!({"id":"qwen","name":"Local · qwen"})];
        assert!(!registration_changed(&unnamed, &[model(None)]));
        assert!(registration_changed(&unnamed, &[model(Some(65536))]));
    }

    #[tokio::test]
    async fn device_context_updates_observed_capability_without_overriding_the_owner() {
        let state = temp_state("device-context");
        let device = "20f557d124784ee98a4fdaf2dcbcad0d";
        let routing = format!("device/{device}/qwen");
        for (id, extra) in [("auto", json!({})), ("owner", json!({"contextTokens":32768}))] {
            let mut provider = json!({
                "id": id, "name": id, "baseUrl": format!("{CLOUD}/v1"),
                "model": routing, "enabled": true
            });
            if let Some(map) = provider.as_object_mut() {
                if let Some(extra) = extra.as_object() { map.extend(extra.clone()); }
            }
            state.store.put(crate::kinds::provider::PROVIDER, &provider).unwrap();
        }
        let devices = vec![json!({
            "device_id": device, "name": "뫼비우스 · windows",
            "models": [{"id":"qwen","name":"Strata · qwen","context":262144}]
        })];
        assert_eq!(apply_device_model_context(&state, &devices), 2);
        assert_eq!(apply_device_model_context(&state, &devices), 0, "unchanged context is not rewritten");
        let auto = state.store.get(crate::kinds::provider::PROVIDER, "auto").unwrap();
        assert_eq!(auto["observedModelCapabilities"]["qwen"]["contextTokens"], 262144);
        let owner = state.store.get(crate::kinds::provider::PROVIDER, "owner").unwrap();
        assert_eq!(owner["observedModelCapabilities"]["qwen"]["contextTokens"], 262144);
        assert_eq!(
            shared_model_context(&owner, &routing),
            Some(32768),
            "the owner's explicit limit still outranks the reported value"
        );
    }
}
