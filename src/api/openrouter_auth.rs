//! Optional "Sign in with Google" path for OpenRouter (OAuth PKCE).
//!
//! Users who do not have a local model or another API key can click one
//! button in Models → AI 연결, sign in to OpenRouter with their Google
//! account, and approve. OpenRouter returns an API key tied to the user's own
//! account (billed to their own credits/free tier); DOMINION stores it only in
//! this PC's vault and never pays for or proxies inference.
use crate::state::AppState;
use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{Html, IntoResponse, Response},
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use rand::RngCore;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const PROVIDER_ID: &str = "openrouter";
const BASE_URL: &str = "https://openrouter.ai/api/v1";
const DEFAULT_MODEL: &str = "openrouter/free";
const PENDING_TTL_SECS: i64 = 600;

#[derive(Default)]
struct Pending {
    verifier: String,
    created_at: i64,
}

#[derive(Clone)]
struct ResultState {
    status: String,
    error: String,
    model: String,
}

#[derive(Default)]
struct OrState {
    pending: Option<Pending>,
    result: Option<ResultState>,
}

fn cell() -> &'static Mutex<OrState> {
    static STATE: OnceLock<Mutex<OrState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(OrState::default()))
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn random_verifier() -> String {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn set_result(status: &str, error: &str, model: &str) {
    cell().lock().unwrap().result = Some(ResultState {
        status: status.to_string(),
        error: error.to_string(),
        model: model.to_string(),
    });
}

fn html_page(title: &str, message: &str, success: bool) -> Response {
    let color = if success { "#047857" } else { "#b91c1c" };
    let body = format!(
        "<!doctype html><html lang=\"ko\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title}</title></head>\
<body style=\"font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;display:grid;place-items:center;min-height:100vh;margin:0;background:#f8fafc;color:#0f172a\">\
<main style=\"max-width:420px;padding:28px;text-align:center;background:white;border:1px solid #e2e8f0;border-radius:18px\">\
<h1 style=\"font-size:18px;margin:0 0 10px;color:{color}\">{title}</h1>\
<p style=\"font-size:14px;line-height:1.6;color:#475569;margin:0 0 16px\">{message}</p>\
<p style=\"font-size:12px;color:#94a3b8;margin:0\">이 창은 자동으로 닫힙니다. 닫히지 않으면 직접 닫고 DOMINION으로 돌아가세요.</p>\
</main>{script}</body></html>",
        title = escape_html(title),
        message = escape_html(message),
        color = color,
        script = if success {
            "<script>setTimeout(function(){window.close()},900)</script>"
        } else {
            ""
        },
    );
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
        body,
    )
        .into_response()
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn error_json(status: StatusCode, code: &str) -> Response {
    (status, Json(json!({"error": code}))).into_response()
}

/// `GET /api/providers/openrouter/oauth/start` — returns the OpenRouter auth
/// URL with a server-side PKCE verifier. Only one flow is pending at a time.
pub async fn start(State(state): State<AppState>) -> Response {
    let verifier = random_verifier();
    let code_challenge = challenge(&verifier);
    {
        let mut guard = cell().lock().unwrap();
        guard.pending = Some(Pending {
            verifier,
            created_at: now_secs(),
        });
        guard.result = Some(ResultState {
            status: "pending".into(),
            error: String::new(),
            model: String::new(),
        });
    }
    let callback = format!(
        "http://127.0.0.1:{}/api/providers/openrouter/oauth/callback",
        state.config.port
    );
    let mut url = match reqwest::Url::parse("https://openrouter.ai/auth") {
        Ok(url) => url,
        Err(_) => return error_json(StatusCode::INTERNAL_SERVER_ERROR, "oauth_unavailable"),
    };
    url.query_pairs_mut()
        .append_pair("callback_url", &callback)
        .append_pair("code_challenge", &code_challenge)
        .append_pair("code_challenge_method", "S256");
    Json(json!({"status": "pending", "url": url.to_string()})).into_response()
}

/// `GET /api/providers/openrouter/oauth/status` — polled by the Models page.
pub async fn status(State(state): State<AppState>) -> Response {
    let existing_model = state
        .store
        .get(crate::kinds::provider::PROVIDER, PROVIDER_ID)
        .and_then(|provider| provider["model"].as_str().map(str::to_string))
        .unwrap_or_default();
    let connected = state
        .store
        .get(crate::kinds::provider::PROVIDER, PROVIDER_ID)
        .is_some()
        && state.store.has_secret(&format!("provider:{PROVIDER_ID}"));
    let result = cell().lock().unwrap().result.clone();
    let (status, error, model) = match result {
        Some(result) => (
            result.status,
            result.error,
            if result.model.is_empty() {
                existing_model.clone()
            } else {
                result.model
            },
        ),
        None if connected => (
            "connected".to_string(),
            String::new(),
            existing_model.clone(),
        ),
        None => ("idle".to_string(), String::new(), existing_model.clone()),
    };
    Json(json!({
        "status": status,
        "error": error,
        "providerId": PROVIDER_ID,
        "model": if model.is_empty() { DEFAULT_MODEL } else { model.as_str() },
    }))
    .into_response()
}

/// `GET /api/providers/openrouter/oauth/callback` — OpenRouter redirects the
/// browser here with a one-time code. Exchange it with the PKCE verifier and
/// store the resulting user-owned API key in the local vault.
pub async fn callback(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Some(error) = query.get("error").filter(|value| !value.is_empty()) {
        let message = if error == "access_denied" {
            "OpenRouter 연결이 취소되었습니다."
        } else {
            "OpenRouter 로그인을 완료하지 못했습니다."
        };
        set_result("error", message, "");
        return html_page("OpenRouter 연결 취소", message, false);
    }
    let Some(code) = query
        .get("code")
        .map(|value| value.trim().to_string())
        .filter(|value| (8..=512).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_graphic()))
    else {
        let message = "OpenRouter 승인 코드가 올바르지 않습니다.";
        set_result("error", message, "");
        return html_page("OpenRouter 연결 실패", message, false);
    };
    let verifier = {
        let mut guard = cell().lock().unwrap();
        match guard.pending.take() {
            Some(pending) if now_secs() - pending.created_at <= PENDING_TTL_SECS => pending.verifier,
            Some(_) => {
                guard.result = Some(ResultState {
                    status: "error".into(),
                    error: "로그인 요청이 만료되었습니다. 다시 시도해 주세요.".into(),
                    model: String::new(),
                });
                return html_page(
                    "OpenRouter 연결 실패",
                    "로그인 요청이 만료되었습니다. DOMINION에서 다시 시도해 주세요.",
                    false,
                );
            }
            None => {
                guard.result = Some(ResultState {
                    status: "error".into(),
                    error: "진행 중인 OpenRouter 로그인이 없습니다.".into(),
                    model: String::new(),
                });
                return html_page(
                    "OpenRouter 연결 실패",
                    "진행 중인 로그인이 없습니다. DOMINION에서 다시 시작해 주세요.",
                    false,
                );
            }
        }
    };
    let client = match state.provider_http_client(25) {
        Ok(client) => client,
        Err(_) => {
            let message = "OpenRouter 연결에 필요한 네트워크를 준비하지 못했습니다.";
            set_result("error", message, "");
            return html_page("OpenRouter 연결 실패", message, false);
        }
    };
    let response = match client
        .post("https://openrouter.ai/api/v1/auth/keys")
        .json(&json!({
            "code": code,
            "code_verifier": verifier,
            "code_challenge_method": "S256",
        }))
        .send()
        .await
    {
        Ok(response) => response,
        Err(_) => {
            let message = "OpenRouter에 연결하지 못했습니다. 네트워크를 확인한 뒤 다시 시도해 주세요.";
            set_result("error", message, "");
            return html_page("OpenRouter 연결 실패", message, false);
        }
    };
    if !response.status().is_success() {
        let message = "OpenRouter 승인을 확인하지 못했습니다. 다시 시도해 주세요.";
        set_result("error", message, "");
        return html_page("OpenRouter 연결 실패", message, false);
    }
    let value: Value = response.json().await.unwrap_or(Value::Null);
    let Some(key) = value["key"]
        .as_str()
        .map(str::trim)
        .filter(|key| (8..=512).contains(&key.len()) && key.bytes().all(|byte| byte.is_ascii_graphic() && byte != b' '))
    else {
        let message = "OpenRouter가 API 키를 반환하지 않았습니다.";
        set_result("error", message, "");
        return html_page("OpenRouter 연결 실패", message, false);
    };
    match save_connected_provider(&state, key) {
        Ok(model) => {
            set_result("connected", "", &model);
            html_page(
                "OpenRouter 연결 완료",
                "Google 계정으로 OpenRouter가 연결되었습니다. DOMINION 창으로 돌아가면 바로 사용할 수 있습니다.",
                true,
            )
        }
        Err(message) => {
            set_result("error", &message, "");
            html_page("OpenRouter 연결 실패", &message, false)
        }
    }
}

fn save_connected_provider(state: &AppState, key: &str) -> Result<String, String> {
    let existing = state
        .store
        .get(crate::kinds::provider::PROVIDER, PROVIDER_ID);
    let model = existing
        .as_ref()
        .and_then(|provider| provider["model"].as_str())
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .unwrap_or(DEFAULT_MODEL)
        .to_string();
    let mut record = existing.unwrap_or_else(|| json!({}));
    if !record.is_object() {
        record = json!({});
    }
    record["id"] = json!(PROVIDER_ID);
    record["name"] = json!("OpenRouter");
    record["baseUrl"] = json!(BASE_URL);
    record["kind"] = json!("openai");
    record["enabled"] = json!(true);
    record["local"] = json!(false);
    record["model"] = json!(model);
    if record
        .get("toolMode")
        .and_then(Value::as_str)
        .is_none_or(|mode| mode.is_empty())
    {
        record["toolMode"] = json!("auto");
    }
    if let Some(map) = record.as_object_mut() {
        map.remove("apiKey");
        map.remove("hasKey");
    }
    state.save_secret(&format!("provider:{PROVIDER_ID}"), key);
    let Some(saved) = state
        .store
        .put(crate::kinds::provider::PROVIDER, &record)
    else {
        return Err("OpenRouter 연결 정보를 저장하지 못했습니다.".into());
    };
    state.store.audit(
        "provider.saved",
        json!({"providerId": PROVIDER_ID, "source": "openrouter-oauth"}),
    );
    state.bus.record(crate::kinds::provider::PROVIDER, &saved);
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;

    fn test_state() -> AppState {
        let root = std::env::temp_dir().join(format!("dominion-or-oauth-{}", uuid::Uuid::new_v4()));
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

    #[test]
    fn pkce_challenge_is_url_safe_sha256_of_verifier() {
        let verifier = random_verifier();
        assert_eq!(verifier.len(), 43);
        let code = challenge(&verifier);
        assert_eq!(code.len(), 43);
        assert!(code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'));
        assert_ne!(code, verifier);
        assert_ne!(random_verifier(), verifier);
    }

    #[tokio::test]
    async fn saving_oauth_key_stores_secret_and_marks_openrouter_without_leaking_key() {
        let state = test_state();
        let model = save_connected_provider(&state, "sk-or-v1-test-oauth-key-123456").unwrap();
        assert_eq!(model, DEFAULT_MODEL);
        let provider = state
            .store
            .get(crate::kinds::provider::PROVIDER, PROVIDER_ID)
            .unwrap();
        assert_eq!(provider["baseUrl"], BASE_URL);
        assert_eq!(provider["enabled"], true);
        assert_eq!(provider["hasKey"], Value::Null);
        assert_eq!(
            state.read_secret("provider:openrouter").as_deref(),
            Some("sk-or-v1-test-oauth-key-123456")
        );
        // Status never exposes the stored key.
        let response = status(State(state.clone())).await;
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(text.contains("connected"));
        assert!(!text.contains("sk-or-v1-test-oauth-key"));
    }
}
