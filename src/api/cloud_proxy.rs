//! Allowlisted proxy for DOMINION Cloud account calls.
//!
//! The browser holds no Cloud session value: billing, identity, model list
//! and app-link calls land here, the engine attaches the session from its
//! vault, and only the JSON answer crosses back. Paths outside the allowlist
//! stay unreachable from the page even with a valid session.
use super::cloud_link::{token, url};
use crate::state::AppState;
use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};
use std::time::Duration;

/// The only Cloud paths the browser may reach through the engine. Anything
/// else stays unreachable from the page even with a valid session.
fn proxy_upstream(path: &str) -> Option<&'static str> {
    Some(match path {
        "billing" => "/v1/billing",
        "identity" => "/v1/identity",
        "identity/start" => "/v1/identity/start",
        "identity/confirm" => "/v1/identity/confirm",
        "billing/checkout" => "/v1/billing/checkout",
        "billing/confirm" => "/v1/billing/confirm",
        "models" => "/v1/models",
        "apps" => "/v1/apps",
        "apps/inspect" => "/v1/apps/inspect",
        "apps/approve" => "/v1/apps/approve",
        "apps/revoke" => "/v1/apps/revoke",
        _ => return None,
    })
}

async fn proxy(state: AppState, method: reqwest::Method, path: &str, body: Option<Value>) -> Response {
    let Some(upstream) = proxy_upstream(path) else {
        return super::response::error(StatusCode::NOT_FOUND, "없는 Cloud 경로입니다.");
    };
    let Some(session) = token(&state) else {
        return super::response::error(StatusCode::UNAUTHORIZED, "먼저 DOMINION Cloud에 로그인하세요.");
    };
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        Ok(client) => client,
        Err(error) => return super::response::error(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    };
    let mut request = client.request(method, url(upstream)).bearer_auth(session);
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = match request.send().await {
        Ok(response) => response,
        Err(error) => return super::response::error(StatusCode::BAD_GATEWAY, &error.to_string()),
    };
    let status = StatusCode::from_u16(response.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let bytes = match response.bytes().await {
        Ok(bytes) => bytes,
        Err(error) => return super::response::error(StatusCode::BAD_GATEWAY, &error.to_string()),
    };
    // Only JSON crosses back; a non-JSON upstream body is an error, not a page
    // the browser should render or a script it should run.
    if serde_json::from_slice::<Value>(&bytes).is_err() {
        return super::response::error(StatusCode::BAD_GATEWAY, "Cloud 응답을 읽지 못했습니다.");
    }
    (status, [(axum::http::header::CONTENT_TYPE, "application/json")], bytes).into_response()
}

pub async fn proxy_billing(State(state): State<AppState>) -> Response {
    proxy(state, reqwest::Method::GET, "billing", None).await
}
pub async fn proxy_identity(State(state): State<AppState>) -> Response {
    proxy(state, reqwest::Method::GET, "identity", None).await
}
pub async fn proxy_identity_start(State(state): State<AppState>) -> Response {
    proxy(state, reqwest::Method::POST, "identity/start", None).await
}
pub async fn proxy_identity_confirm(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    proxy(state, reqwest::Method::POST, "identity/confirm", Some(body)).await
}
pub async fn proxy_billing_checkout(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    proxy(state, reqwest::Method::POST, "billing/checkout", Some(body)).await
}
pub async fn proxy_billing_confirm(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    proxy(state, reqwest::Method::POST, "billing/confirm", Some(body)).await
}
pub async fn proxy_models(State(state): State<AppState>) -> Response {
    proxy(state, reqwest::Method::GET, "models", None).await
}
pub async fn proxy_apps(State(state): State<AppState>) -> Response {
    proxy(state, reqwest::Method::GET, "apps", None).await
}
pub async fn proxy_apps_inspect(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    proxy(state, reqwest::Method::POST, "apps/inspect", Some(body)).await
}
pub async fn proxy_apps_approve(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    proxy(state, reqwest::Method::POST, "apps/approve", Some(body)).await
}
pub async fn proxy_apps_revoke(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    proxy(state, reqwest::Method::POST, "apps/revoke", Some(body)).await
}


/// Session for a provider record pointing at the Cloud `/v1` endpoint, so
/// registering a Cloud model needs no session value in the browser.
pub(crate) fn provider_session(state: &AppState, base_url: &str) -> Option<String> {
    if base_url.trim().trim_end_matches('/') != url("/v1") {
        return None;
    }
    token(state)
}


/// Reports only whether the engine holds a session; the value itself never
/// goes back to the browser (account calls use `cloud_proxy` instead).
pub async fn get_session(State(state): State<AppState>) -> Response {
    Json(json!({"linked": token(&state).is_some()})).into_response()
}


#[cfg(test)]
mod tests {
    use super::{get_session, proxy_upstream};
    use super::super::cloud_link;
    use crate::state::AppState;
    use axum::{extract::State, Json};

    #[test]
    fn proxy_allowlist_covers_account_calls_and_nothing_else() {
        for path in ["billing", "identity", "identity/start", "identity/confirm",
            "billing/checkout", "billing/confirm", "models", "apps",
            "apps/inspect", "apps/approve", "apps/revoke"] {
            assert!(proxy_upstream(path).is_some(), "{path}");
        }
        for path in ["", "auth/google", "chat/completions", "../billing", "billing/../models"] {
            assert!(proxy_upstream(path).is_none(), "{path}");
        }
    }
    #[tokio::test]
    async fn session_status_never_returns_the_session_value() {
        let root = std::env::temp_dir().join(format!("dominion-cloud-proxy-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config = crate::config::Config { port: 0, data_dir: root.clone(), web_dir: root.clone(), workspace: root };
        let state = AppState::new(config.clone(), crate::db::Store::open(&config.db_path()).unwrap(), crate::vault::Vault::open(&config.key_path()));
        let secret = "session-value-that-must-not-leak-0123456789";
        let _ = cloud_link::set_session(State(state.clone()), Json(cloud_link::SessionBody { token: secret.to_string() })).await;
        let response = get_session(State(state)).await;
        let bytes = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(text.contains("\"linked\":true"), "{text}");
        assert!(!text.contains("session-value"), "{text}");
    }
}
