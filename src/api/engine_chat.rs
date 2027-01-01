//! Inbound `POST /v1/chat/completions` bridge for paired phones.
//!
//! The request/response JSON matches the `cloud-relay` CloudCompletionRequest
//! / CloudCompletionResponse contract (docs/TAILSCALE-PLAN.md §4.2 ⑤) and is
//! validated with the same limits the Android client applies before sending:
//!   * messages 1..12, last role `user`, roles `system`(first only)/`user`/`assistant`,
//!     each content 1..16,000 chars, total UTF-8 ≤ 24,000 bytes
//!   * max_tokens 1..1024 (default 512), stream must be false
//!   * model `[A-Za-z0-9@._:/-]{1,160}`
//!
//! The phone never learns provider keys; this handler resolves the engine's
//! own provider route, forwards the non-streaming completion, records usage
//! and returns the normalized response. There is no automatic cloud fallback.
use crate::api::engine_pair::{authorize_engine, error_json, json_response, touch_device};
use crate::engine::gateway;
use crate::state::AppState;
use axum::{
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::Response,
    Json,
};
use serde_json::{json, Value};
use std::time::Duration;

const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(120);

fn valid_model_id(value: &str) -> bool {
    let length = value.len();
    (1..=160).contains(&length)
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"@._:/-".contains(&byte))
}

fn valid_tool_name(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 64
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'.')
}

struct CompletionRequest {
    model: String,
    messages: Vec<Value>,
    max_tokens: u64,
}

fn validate_request(body: &Value) -> Result<CompletionRequest, String> {
    let Some(object) = body.as_object() else {
        return Err("body".into());
    };
    let model = object
        .get("model")
        .and_then(Value::as_str)
        .filter(|value| valid_model_id(value))
        .ok_or("model")?
        .to_string();
    if object.get("stream").and_then(Value::as_bool).unwrap_or(false) {
        return Err("stream".into());
    }
    let max_tokens = match object.get("max_tokens") {
        None | Some(Value::Null) => 512,
        Some(value) => value
            .as_u64()
            .filter(|value| (1..=1024).contains(value))
            .ok_or("max_tokens")?,
    };
    if let Some(tools) = object.get("native_tools").filter(|value| !value.is_null()) {
        let list = tools.as_array().ok_or("native_tools")?;
        let mut seen = std::collections::HashSet::new();
        if list.len() > 32
            || !list.iter().all(|item| {
                item.as_str()
                    .is_some_and(|name| valid_tool_name(name) && seen.insert(name))
            })
        {
            return Err("native_tools".into());
        }
    }
    let messages = object
        .get("messages")
        .and_then(Value::as_array)
        .filter(|list| (1..=12).contains(&list.len()))
        .ok_or("messages")?;
    let mut total_bytes = 0usize;
    let mut cleaned = Vec::with_capacity(messages.len());
    for (index, message) in messages.iter().enumerate() {
        let role = message["role"].as_str().ok_or("role")?;
        let role_ok = match role {
            "user" | "assistant" => true,
            "system" => index == 0,
            _ => false,
        };
        if !role_ok {
            return Err("role".into());
        }
        let content = message["content"].as_str().ok_or("content")?;
        if content.trim().is_empty() || content.chars().count() > 16_000 {
            return Err("content".into());
        }
        total_bytes += content.len();
        cleaned.push(json!({"role": role, "content": content}));
    }
    if total_bytes > 24_000 {
        return Err("messages".into());
    }
    if messages
        .last()
        .and_then(|message| message["role"].as_str())
        != Some("user")
    {
        return Err("messages".into());
    }
    Ok(CompletionRequest {
        model,
        messages: cleaned,
        max_tokens,
    })
}

/// The inbound bridge speaks the OpenAI-compatible `/chat/completions` wire
/// only. Anthropic-native, Codex WebSocket and CLI transports are cloud-relay
/// / desktop-chat features; the phone gets an honest "model_unavailable".
fn bridge_supported_kind(kind: &str) -> bool {
    !matches!(kind, "cli" | "anthropic" | "codex")
}

fn resolve_route(state: &AppState, request: &CompletionRequest) -> Result<gateway::Route, String> {
    let providers: Vec<Value> = state
        .store
        .all(crate::kinds::provider::PROVIDER)
        .into_iter()
        .filter(gateway::provider_eligible)
        .filter(|provider| provider["enabled"] != false)
        .collect();
    if providers.is_empty() {
        return Err("no_model_configured".into());
    }
    if request.model == "dominion/free-auto" {
        let input = request
            .messages
            .last()
            .and_then(|message| message["content"].as_str())
            .unwrap_or("");
        let complexity = crate::engine::router::classify(input, 0, request.messages.len());
        let auto = crate::engine::router::select_provider_for_modality(state, complexity, false)
            .filter(|provider| {
                bridge_supported_kind(provider["kind"].as_str().unwrap_or("openai"))
            });
        let selected = auto
            .or_else(|| {
                providers.iter().find(|provider| {
                    bridge_supported_kind(provider["kind"].as_str().unwrap_or("openai"))
                }).cloned()
            })
            .ok_or("provider_unsupported")?;
        return gateway::route_from_provider(state, &selected, None);
    }
    // Explicit model: prefer the provider that already serves that model.
    if let Some(provider) = providers.iter().find(|provider| {
        provider["model"].as_str() == Some(request.model.as_str())
            && bridge_supported_kind(provider["kind"].as_str().unwrap_or("openai"))
    }) {
        return gateway::route_from_provider(state, provider, Some(&request.model));
    }
    // Otherwise let a bridge-compatible provider without a fixed model run the
    // requested model id. Never silently swap a requested model for another.
    let provider = providers
        .iter()
        .find(|provider| {
            bridge_supported_kind(provider["kind"].as_str().unwrap_or("openai"))
                && provider["model"]
                    .as_str()
                    .map(str::trim)
                    .filter(|model| !model.is_empty())
                    .is_none()
        })
        .ok_or("model_not_configured")?;
    gateway::route_from_provider(state, provider, Some(&request.model))
}

fn apply_thinking_options(route: &gateway::Route, body: &mut Value) {
    if !route.disable_thinking {
        return;
    }
    match route.reasoning_protocol.as_str() {
        "deepseek" => {
            body["thinking"] = json!({"type": "disabled"});
        }
        "chat_template" | "qwen" => {
            body["think"] = json!(false);
            body["chat_template_kwargs"] = json!({"enable_thinking": false});
        }
        _ => {}
    }
}

pub async fn chat_completions(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let mut device = match authorize_engine(&state, &headers) {
        Ok(device) => device,
        Err(response) => return response,
    };
    let request = match validate_request(&body) {
        Ok(request) => request,
        Err(_) => return error_json(StatusCode::BAD_REQUEST, "invalid_request"),
    };
    let route = match resolve_route(&state, &request) {
        Ok(route) => route,
        Err(reason) => {
            return match reason.as_str() {
                "provider_unsupported" | "model_not_configured" => {
                    error_json(StatusCode::BAD_GATEWAY, "model_unavailable")
                }
                _ => error_json(StatusCode::SERVICE_UNAVAILABLE, "no_model_configured"),
            }
        }
    };
    let mut upstream = json!({
        "model": route.model,
        "messages": request.messages,
        "max_tokens": request.max_tokens,
        "stream": false,
    });
    apply_thinking_options(&route, &mut upstream);
    let client = match state.provider_http_client(130) {
        Ok(client) => client,
        Err(_) => return error_json(StatusCode::BAD_GATEWAY, "model_unavailable"),
    };
    // OpenCode Go's relay requires a stable session header on every request;
    // key it by this paired device, never by a secret.
    let opencode_session = state
        .store
        .get(crate::kinds::provider::PROVIDER, &route.id)
        .filter(|provider| provider["integration"] == "opencode-go")
        .map(|_| format!("dominion-mobile-{}", device["device_id"].as_str().unwrap_or("device")));
    let response = match gateway::send_with_affinity(
        &route,
        &client,
        &upstream,
        UPSTREAM_TIMEOUT,
        opencode_session.as_deref(),
    )
    .await
    {
        Ok(response) => response,
        Err(_) => return error_json(StatusCode::BAD_GATEWAY, "model_unavailable"),
    };
    let status = response.response.status();
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return error_json(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    }
    if !status.is_success() {
        return error_json(StatusCode::BAD_GATEWAY, "model_unavailable");
    }
    let value: Value = match response.response.json().await {
        Ok(value) => value,
        Err(_) => return error_json(StatusCode::BAD_GATEWAY, "model_unavailable"),
    };
    let content = value["choices"][0]["message"]["content"]
        .as_str()
        .filter(|content| !content.trim().is_empty() && content.chars().count() <= 16_000);
    let Some(content) = content else {
        return error_json(StatusCode::BAD_GATEWAY, "model_unavailable");
    };
    let id = value["id"]
        .as_str()
        .filter(|id| !id.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let actual_model = value["model"]
        .as_str()
        .filter(|model| valid_model_id(model))
        .map(str::to_string)
        .unwrap_or_else(|| route.model.clone());
    gateway::record_usage(&state, &route, gateway::usage_from(&value), "mobile", None);
    touch_device(&state, &mut device);
    let mut response = json_response(
        StatusCode::OK,
        json!({
            "id": id,
            "model": actual_model,
            "choices": [{"message": {"role": "assistant", "content": content}}],
        }),
    );
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("application/json; charset=utf-8"),
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::engine_pair::valid_device_token;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;
    use axum::routing::post;
    use axum::Router;
    use sha2::{Digest, Sha256};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    fn test_state() -> AppState {
        let root = std::env::temp_dir().join(format!("dominion-engine-chat-{}", uuid::Uuid::new_v4()));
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

    async fn mock_upstream(reply: Value) -> (String, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = calls.clone();
        let app = Router::new().route(
            "/chat/completions",
            post(move |Json(body): Json<Value>| {
                let calls = seen.clone();
                let reply = reply.clone();
                async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    assert_eq!(body["stream"], false);
                    assert!(body["messages"].as_array().is_some());
                    Json(reply)
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        (format!("http://127.0.0.1:{port}"), calls)
    }

    async fn spawn_public(state: &AppState) -> String {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let router = crate::api::router(state.clone());
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        format!("http://127.0.0.1:{port}")
    }

    fn issue_device(state: &AppState) -> String {
        let token = format!("deng_{}", "A".repeat(43));
        let digest = Sha256::digest(token.as_bytes());
        let hash: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        let record = json!({
            "id": "device-1", "device_id": "device-1", "device_name": "phone",
            "token_hash": hash,
            "created_at": 1, "last_seen_at": null, "revoked_at": null,
        });
        state.store.put(crate::kinds::engine::DEVICE, &record).unwrap();
        token
    }

    fn add_provider(state: &AppState, base_url: &str) {
        state.store.put(
            crate::kinds::provider::PROVIDER,
            &json!({
                "id": "p1", "name": "Mock", "kind": "openai", "baseUrl": base_url,
                "model": "mock/model-a", "enabled": true, "local": true,
            }),
        );
        state.save_secret("provider:p1", "sk-test-secret");
    }

    #[test]
    fn request_validation_matches_client_limits() {
        let ok = json!({
            "model": "dominion/free-auto",
            "messages": [{"role": "system", "content": "sys"}, {"role": "user", "content": "hi"}],
            "max_tokens": 512, "stream": false
        });
        let request = validate_request(&ok).unwrap();
        assert_eq!(request.max_tokens, 512);
        assert_eq!(request.messages.len(), 2);
        assert_eq!(request.model, "dominion/free-auto");
        for bad in [
            json!({"model": "dominion/free-auto", "messages": [{"role": "assistant", "content": "hi"}]}),
            json!({"model": "dominion/free-auto", "messages": []}),
            json!({"model": "dominion/free-auto", "messages": [{"role": "user", "content": "hi"}], "stream": true}),
            json!({"model": "dominion/free-auto", "messages": [{"role": "user", "content": "hi"}], "max_tokens": 0}),
            json!({"model": "dominion/free-auto", "messages": [{"role": "user", "content": "hi"}], "max_tokens": 1025}),
            json!({"model": "bad model!", "messages": [{"role": "user", "content": "hi"}]}),
            json!({"model": "dominion/free-auto", "messages": [{"role": "system", "content": "x"}, {"role": "system", "content": "y"}, {"role": "user", "content": "hi"}]}),
            json!({"model": "dominion/free-auto", "messages": [{"role": "user", "content": "   "}]}),
            json!({"model": "dominion/free-auto", "messages": [{"role": "user", "content": "x".repeat(16001)}]}),
            json!({"model": "dominion/free-auto", "messages": [{"role": "user", "content": "가".repeat(9000)}]}),
            json!({"model": "dominion/free-auto", "messages": [{"role": "user", "content": "hi"}], "native_tools": ["Tools-Bad"]}),
        ] {
            assert!(validate_request(&bad).is_err(), "{bad}");
        }
        let with_tools = json!({
            "model": "dominion/free-auto",
            "messages": [{"role": "user", "content": "hi"}],
            "native_tools": ["web.search", "calendar.read"]
        });
        assert!(validate_request(&with_tools).is_ok());
    }

    #[tokio::test]
    async fn chat_completions_requires_engine_bearer_and_returns_cloud_shape() {
        let state = test_state();
        let reply = json!({
            "id": "chatcmpl-1", "model": "mock/model-a",
            "choices": [{"message": {"role": "assistant", "content": "안녕하세요"}}],
            "usage": {"prompt_tokens": 5, "completion_tokens": 3, "total_tokens": 8}
        });
        let (base_url, calls) = mock_upstream(reply).await;
        add_provider(&state, &base_url);
        let token = issue_device(&state);
        assert!(valid_device_token(&token));
        let public = spawn_public(&state).await;
        let http = reqwest::Client::new();
        let body = json!({
            "model": "dominion/free-auto",
            "messages": [{"role": "user", "content": "안녕"}],
            "max_tokens": 512, "stream": false
        });

        let unauthorized = http
            .post(format!("{public}/v1/chat/completions"))
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(unauthorized.status(), 401);
        assert_eq!(unauthorized.json::<Value>().await.unwrap()["error"], "unauthorized");

        let wrong = http
            .post(format!("{public}/v1/chat/completions"))
            .bearer_auth("dapp_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(wrong.status(), 401);

        // Invalid request body → 400 before any model call.
        let bad = http
            .post(format!("{public}/v1/chat/completions"))
            .bearer_auth(&token)
            .json(&json!({"model": "dominion/free-auto", "messages": []}))
            .send()
            .await
            .unwrap();
        assert_eq!(bad.status(), 400);
        assert_eq!(calls.load(Ordering::SeqCst), 0);

        let ok = http
            .post(format!("{public}/v1/chat/completions"))
            .bearer_auth(&token)
            .header("Host", "house-pc.tail1234.ts.net")
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(ok.status(), 200);
        assert_eq!(
            ok.headers().get("cache-control").and_then(|v| v.to_str().ok()),
            Some("no-store")
        );
        let answer: Value = ok.json().await.unwrap();
        assert_eq!(answer["id"], "chatcmpl-1");
        assert_eq!(answer["model"], "mock/model-a");
        assert_eq!(answer["choices"][0]["message"]["role"], "assistant");
        assert_eq!(answer["choices"][0]["message"]["content"], "안녕하세요");
        assert!(answer.get("usage").is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        let device = state.store.get(crate::kinds::engine::DEVICE, "device-1").unwrap();
        assert!(device["last_seen_at"].as_i64().is_some());

        // Revoked device token → 401 revoked.
        state
            .store
            .put(
                crate::kinds::engine::DEVICE,
                &json!({
                    "id": "device-1", "device_id": "device-1", "device_name": "phone",
                    "token_hash": device["token_hash"], "created_at": 1,
                    "last_seen_at": 1, "revoked_at": 2,
                }),
            )
            .unwrap();
        let revoked = http
            .post(format!("{public}/v1/chat/completions"))
            .bearer_auth(&token)
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(revoked.status(), 401);
        assert_eq!(revoked.json::<Value>().await.unwrap()["error"], "revoked");
    }

    #[tokio::test]
    async fn upstream_failure_is_reported_without_leaking_provider_details() {
        let state = test_state();
        let reply = json!({"error": "boom", "detail": "sk-test-secret leaked"});
        let app = Router::new().route(
            "/chat/completions",
            post(move || {
                let reply = reply.clone();
                async move { (StatusCode::UNAUTHORIZED, Json(reply)) }
            }),
        );
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        add_provider(&state, &format!("http://127.0.0.1:{port}"));
        let token = issue_device(&state);
        let public = spawn_public(&state).await;
        let http = reqwest::Client::new();
        let response = http
            .post(format!("{public}/v1/chat/completions"))
            .bearer_auth(&token)
            .json(&json!({
                "model": "dominion/free-auto",
                "messages": [{"role": "user", "content": "hi"}]
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 502);
        let text = response.text().await.unwrap();
        assert!(text.contains("model_unavailable"));
        assert!(!text.contains("sk-test-secret"));
        assert!(!text.contains("boom"));
    }

    #[tokio::test]
    async fn no_provider_returns_503_without_panicking() {
        let state = test_state();
        let token = issue_device(&state);
        let public = spawn_public(&state).await;
        let http = reqwest::Client::new();
        let response = http
            .post(format!("{public}/v1/chat/completions"))
            .bearer_auth(&token)
            .json(&json!({
                "model": "dominion/free-auto",
                "messages": [{"role": "user", "content": "hi"}]
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 503);
        assert_eq!(response.json::<Value>().await.unwrap()["error"], "no_model_configured");
    }
}
