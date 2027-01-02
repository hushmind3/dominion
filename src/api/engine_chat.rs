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
    extract::{Path, State},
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
    /// Optional phone-attached images as `data:image/(jpeg|png|webp);base64,…`
    /// URLs. Applied to the last user message as OpenAI-compatible content
    /// parts and only routed to a vision-declared provider/model.
    images: Vec<String>,
    /// Bounded device-local identity Markdown (SOUL.md/USER.md/MEMORY.md).
    /// Carried into the PC harness or the raw completion so persona persists
    /// regardless of which engine/model handles the request.
    identity: Option<String>,
    /// Optional PC conversation session to continue. Must be a canonical UUID
    /// so a paired phone can open and continue any of this PC's own chat
    /// sessions (and create a new shared one for phone-originated chats).
    session_id: Option<String>,
    /// PC-only request: never fall back to an external API provider.
    local_only: bool,
}

fn valid_image_data_url(value: &str) -> bool {
    const PREFIXES: [&str; 3] = [
        "data:image/jpeg;base64,",
        "data:image/png;base64,",
        "data:image/webp;base64,",
    ];
    let Some(payload) = PREFIXES.iter().find_map(|prefix| value.strip_prefix(prefix)) else {
        return false;
    };
    !payload.is_empty()
        && payload.len() <= 4_000_000
        && payload
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"+/=".contains(&byte))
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
    let images = match object.get("images") {
        None | Some(Value::Null) => Vec::new(),
        Some(value) => {
            let list = value.as_array().ok_or("images")?;
            if list.is_empty() || list.len() > 4 {
                return Err("images".into());
            }
            let mut total = 0usize;
            let mut cleaned = Vec::with_capacity(list.len());
            for item in list {
                let url = item
                    .as_str()
                    .filter(|value| valid_image_data_url(value))
                    .ok_or("images")?;
                total += url.len();
                if total > 8_000_000 {
                    return Err("images".into());
                }
                cleaned.push(url.to_string());
            }
            cleaned
        }
    };
    let identity = match object.get("identity") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let text = value.as_str().ok_or("identity")?.trim();
            if text.is_empty() {
                None
            } else if text.chars().count() > 4_000 {
                return Err("identity".into());
            } else {
                Some(text.to_string())
            }
        }
    };
    let session_id = match object.get("session_id") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let raw = value.as_str().ok_or("session_id")?;
            let parsed = uuid::Uuid::parse_str(raw).map_err(|_| "session_id")?;
            if parsed.to_string() != raw {
                return Err("session_id".into());
            }
            Some(raw.to_string())
        }
    };
    let local_only = object.get("localOnly").and_then(Value::as_bool).unwrap_or(false);
    Ok(CompletionRequest {
        model,
        messages: cleaned,
        session_id,
        local_only,
        max_tokens,
        images,
        identity,
    })
}

/// The inbound bridge speaks the OpenAI-compatible `/chat/completions` wire
/// only. Anthropic-native, Codex WebSocket and CLI transports are cloud-relay
/// / desktop-chat features; the phone gets an honest "model_unavailable".
fn bridge_supported_kind(kind: &str) -> bool {
    !matches!(kind, "cli" | "anthropic" | "codex")
}

fn vision_route_capable(provider: &Value, model: &str) -> bool {
    bridge_supported_kind(provider["kind"].as_str().unwrap_or("openai"))
        && !model.trim().is_empty()
        && gateway::require_vision(provider, model, true).is_ok()
}

/// A provider can declare a vision model in `modelCapabilities` (or
/// `endpointModelCapabilities`) without making it the provider-wide default.
/// Auto image turns select the first declared vision model deterministically.
fn declared_vision_route(state: &AppState, providers: &[Value]) -> Option<gateway::Route> {
    let mut ordered: Vec<(String, &Value)> = providers
        .iter()
        .filter_map(|provider| Some((provider["id"].as_str()?.to_string(), provider)))
        .collect();
    ordered.sort_by(|a, b| a.0.cmp(&b.0));
    for (_, provider) in ordered {
        let mut models: Vec<String> = provider
            .get("modelCapabilities")
            .and_then(Value::as_object)
            .map(|map| map.keys().cloned().collect())
            .unwrap_or_default();
        if let Some(endpoints) = provider
            .get("endpointModelCapabilities")
            .and_then(Value::as_object)
        {
            for inner in endpoints.values().filter_map(Value::as_object) {
                models.extend(inner.keys().cloned());
            }
        }
        models.sort();
        models.dedup();
        for model in models {
            if valid_model_id(&model) && vision_route_capable(provider, &model) {
                if let Ok(route) = gateway::route_from_provider(state, provider, Some(&model)) {
                    return Some(route);
                }
            }
        }
    }
    None
}

fn resolve_route(state: &AppState, request: &CompletionRequest) -> Result<gateway::Route, String> {
    let providers: Vec<Value> = state
        .store
        .all(crate::kinds::provider::PROVIDER)
        .into_iter()
        .filter(gateway::provider_eligible)
        .filter(|provider| provider["enabled"] != false)
        .filter(|provider| !request.local_only || provider["local"].as_bool() == Some(true))
        .collect();
    if providers.is_empty() {
        return Err("no_model_configured".into());
    }
    let has_images = !request.images.is_empty();
    if request.model == "dominion/free-auto" {
        let input = request
            .messages
            .last()
            .and_then(|message| message["content"].as_str())
            .unwrap_or("");
        let complexity = crate::engine::router::classify(input, 0, request.messages.len());
        if has_images {
            let auto = crate::engine::router::select_provider_for_modality(state, complexity, true)
                .and_then(|provider| gateway::route_from_provider(state, &provider, None).ok());
            return auto
                .or_else(|| declared_vision_route(state, &providers))
                .ok_or_else(|| "vision_unavailable".to_string());
        }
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
    if has_images {
        // An explicit image model must be vision-declared; never silently swap
        // the requested model for a different one.
        if let Some(provider) = providers.iter().find(|provider| {
            provider["model"].as_str() == Some(request.model.as_str())
                && vision_route_capable(provider, &request.model)
        }) {
            return gateway::route_from_provider(state, provider, Some(&request.model));
        }
        if let Some(provider) = providers.iter().find(|provider| {
            provider["model"]
                .as_str()
                .map(str::trim)
                .filter(|model| !model.is_empty())
                .is_none()
                && vision_route_capable(provider, &request.model)
        }) {
            return gateway::route_from_provider(state, provider, Some(&request.model));
        }
        return Err("vision_unavailable".into());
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

fn attach_device_identity(mut messages: Vec<Value>, identity: Option<&str>) -> Vec<Value> {
    let Some(identity) = identity.map(str::trim).filter(|text| !text.is_empty()) else {
        return messages;
    };
    if let Some(first) = messages
        .first_mut()
        .filter(|message| message["role"] == "system")
    {
        let existing = first["content"].as_str().unwrap_or("");
        // The phone's own system prompt already carries these documents.
        if existing.contains(identity) {
            return messages;
        }
        first["content"] = json!(format!(
            "{existing}\n\n[Device identity documents — persistent across models/engines/APIs]\n{identity}"
        ));
    } else {
        messages.insert(
            0,
            json!({
                "role": "system",
                "content": format!("[Device identity documents — persistent across models/engines/APIs]\n{identity}")
            }),
        );
    }
    messages
}

fn attach_pc_identity_context(mut messages: Vec<Value>, context: Option<&str>) -> Vec<Value> {
    let Some(context) = context.filter(|text| !text.is_empty()) else {
        return messages;
    };
    if let Some(first) = messages
        .first_mut()
        .filter(|message| message["role"] == "system")
    {
        let existing = first["content"].as_str().unwrap_or("");
        first["content"] = json!(format!("{existing}\n\n{context}"));
    } else {
        messages.insert(0, json!({"role": "system", "content": context}));
    }
    messages
}

/// Phone-attached images are applied to the final user message as standard
/// OpenAI-compatible multimodal content parts. Text-only turns stay strings.
fn attach_images(mut messages: Vec<Value>, images: &[String]) -> Vec<Value> {
    if images.is_empty() {
        return messages;
    }
    if let Some(last) = messages
        .iter_mut()
        .rev()
        .find(|message| message["role"] == "user")
    {
        let text = last["content"].as_str().unwrap_or("").to_string();
        let mut parts = vec![json!({"type": "text", "text": text})];
        for url in images {
            parts.push(json!({"type": "image_url", "image_url": {"url": url}}));
        }
        last["content"] = Value::Array(parts);
    }
    messages
}

const HARNESS_TIMEOUT: Duration = Duration::from_secs(110);

fn ensure_mobile_session(state: &AppState, device: &Value) -> String {
    let device_id = device["device_id"].as_str().unwrap_or("device");
    let session_id = format!("mobile-{device_id}");
    let name = device["device_name"]
        .as_str()
        .unwrap_or("기기")
        .chars()
        .take(40)
        .collect::<String>();
    state.store.put_if_absent(
        crate::kinds::session::SESSION,
        &json!({
            "id": session_id,
            "title": format!("휴대폰 · {name}"),
            "agentId": null,
            "providerId": null,
            "model": null,
            "archived": false,
        }),
    );
    session_id
}

/// A phone may continue and create ordinary PC chat sessions (canonical UUID).
/// It can never attach to a room-bound transcript or legacy `mobile-*` record.
fn valid_chat_session_id(value: &str) -> bool {
    uuid::Uuid::parse_str(value)
        .map(|parsed| parsed.to_string() == value)
        .unwrap_or(false)
}

fn ensure_phone_session(
    state: &AppState,
    device: &Value,
    session_id: Option<&str>,
    first_message: &str,
) -> Result<String, &'static str> {
    let Some(session_id) = session_id else {
        return Ok(ensure_mobile_session(state, device));
    };
    if !valid_chat_session_id(session_id) {
        return Err("invalid_session");
    }
    if let Some(existing) = state.store.get(crate::kinds::session::SESSION, session_id) {
        if existing.get(crate::fields::identity::ROOM_ID).is_some_and(|value| !value.is_null()) {
            return Err("invalid_session");
        }
        return Ok(session_id.to_string());
    }
    let title = first_message
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(40)
        .collect::<String>();
    state.store.put_if_absent(
        crate::kinds::session::SESSION,
        &json!({
            "id": session_id,
            "title": if title.is_empty() { "새 대화".to_string() } else { title },
            "agentId": null,
            "providerId": null,
            "model": null,
            "archived": false,
        }),
    );
    Ok(session_id.to_string())
}

/// Text turns from a paired phone run through the owner's PC chat harness:
/// the same session engine, memory/living documents, skills and PC tools /
/// MCP / API connectors as the PC web chat. With `session_id` the turn runs in
/// that PC chat session (phone and PC continue one transcript); legacy clients
/// without the field keep the per-device `휴대폰 · <device>` session.
/// Image turns keep the vision completion bridge; gated tool approvals are
/// not silently auto-approved from the phone.
async fn harness_completion(
    state: &AppState,
    device: &mut Value,
    request: &CompletionRequest,
    pinned_route: Option<&gateway::Route>,
) -> Response {
    let query = request
        .messages
        .last()
        .and_then(|message| message["content"].as_str())
        .unwrap_or("")
        .to_string();
    let session_id = match ensure_phone_session(state, device, request.session_id.as_deref(), &query) {
        Ok(session_id) => session_id,
        Err(code) => return error_json(StatusCode::BAD_REQUEST, code),
    };
    let mut input = json!({
        "sessionId": session_id,
        "clientTurnId": uuid::Uuid::new_v4().to_string(),
        "input": query,
        "interactionMode": "auto",
        "toolsEnabled": true,
        "toolsExecutionEnabled": true,
        "autoLearning": false,
        "reasoningLanguage": "ko",
    });
    if let Some(route) = pinned_route {
        input["providerId"] = json!(route.id);
        input["model"] = json!(route.model);
        input["localOnly"] = json!(true);
    }
    // Device-local identity Markdown (SOUL/USER/MEMORY) travels with the
    // request so the PC harness keeps the phone's persona as well.
    if let Some(identity) = &request.identity {
        input["systemOverride"] = json!(identity);
    }
    let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel::<Value>();
    let run_state = state.clone();
    tokio::spawn(async move {
        crate::engine::chat::run_with_http_epoch(run_state, input, sender, None).await;
    });
    let collected = tokio::time::timeout(HARNESS_TIMEOUT, async {
        let mut text = String::new();
        let mut error: Option<String> = None;
        let mut approval = false;
        let mut message_id: Option<String> = None;
        while let Some(event) = receiver.recv().await {
            match event["type"].as_str() {
                Some("text") => text.push_str(event["text"].as_str().unwrap_or("")),
                Some("assistant_saved") => {
                    message_id = event["messageId"].as_str().map(str::to_string);
                }
                Some("approval") => {
                    approval = true;
                    break;
                }
                Some("error") => {
                    error = Some(event["message"].as_str().unwrap_or("").to_string());
                }
                Some("done") => break,
                _ => {}
            }
        }
        (text, error, approval, message_id)
    })
    .await;
    let Ok((mut text, error, approval, message_id)) = collected else {
        state.cancel_session(&session_id);
        return error_json(StatusCode::GATEWAY_TIMEOUT, "timeout");
    };
    if approval {
        state.cancel_session(&session_id);
        return error_json(StatusCode::BAD_GATEWAY, "approval_required");
    }
    if let Some(message) = error {
        let code = if message.contains("제공자") || message.contains("모델") {
            "model_unavailable"
        } else {
            "harness_error"
        };
        return error_json(StatusCode::BAD_GATEWAY, code);
    }
    let messages = state.store.try_messages(&session_id).unwrap_or_default();
    let saved = message_id
        .as_deref()
        .and_then(|id| messages.iter().find(|message| message["id"].as_str() == Some(id)));
    if text.trim().is_empty() {
        text = saved
            .and_then(|message| message["content"].as_str())
            .unwrap_or("")
            .to_string();
    }
    if text.trim().is_empty() {
        return error_json(StatusCode::BAD_GATEWAY, "empty_response");
    }
    let actual_model = saved
        .and_then(|message| message["model"].as_str())
        .filter(|model| valid_model_id(model))
        .unwrap_or("dominion/free-auto")
        .to_string();
    let id = message_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    touch_device(state, device);
    json_response(
        StatusCode::OK,
        json!({
            "id": id,
            "model": actual_model,
            "choices": [{"message": {"role": "assistant", "content": text}}],
        }),
    )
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

fn flattened_excerpt(text: &str, max_chars: usize) -> String {
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    one_line.chars().take(max_chars).collect()
}

fn clamp_chars(mut text: String, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text;
    }
    text.chars().take(max_chars.saturating_sub(1)).collect::<String>() + "…"
}

pub(crate) fn paired_user_doc(state: &AppState) -> String {
    let profile = state
        .store
        .get(crate::kinds::infrastructure::OWNER_PROFILE, "global")
        .unwrap_or(Value::Null);
    let name = profile["name"].as_str().unwrap_or("").trim();
    if name.is_empty() || matches!(name, "나" | "me" | "Me" | "user" | "User" | "DOMINION") {
        return String::new();
    }
    format!("# USER\n\n- 이름: {}", flattened_excerpt(name, 60))
}

/// Bounded PC memory summary for the phone's local MEMORY.md.
pub(crate) fn paired_memory_doc(state: &AppState) -> String {
    let mut records: Vec<Value> = state
        .store
        .all(crate::kinds::memory::MEMORY)
        .into_iter()
        .filter(|record| record["format"].as_str() != Some("markdown"))
        .filter(crate::engine::memory::retrieval_eligible)
        .filter(|record| {
            record["text"]
                .as_str()
                .is_some_and(|text| !text.trim().is_empty() && !crate::engine::memory::contains_secret(text))
        })
        .collect();
    records.sort_by(|left, right| {
        let left_importance = left["importance"].as_f64().unwrap_or(0.0);
        let right_importance = right["importance"].as_f64().unwrap_or(0.0);
        right_importance
            .partial_cmp(&left_importance)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                right["updatedAt"]
                    .as_str()
                    .unwrap_or("")
                    .cmp(left["updatedAt"].as_str().unwrap_or(""))
            })
    });
    if records.is_empty() {
        return String::new();
    }
    let mut out = String::from("# MEMORY\n");
    for record in records.iter().take(12) {
        out.push_str("\n- ");
        out.push_str(&flattened_excerpt(record["text"].as_str().unwrap_or(""), 170));
    }
    clamp_chars(out, 2_100)
}

/// Enabled PC skills summary for the phone's local SKILLS.md.
pub(crate) fn paired_skills_doc(state: &AppState) -> String {
    let scope = crate::engine::memory::MemoryScope::for_session(&state.store, "paired-device", None);
    let mut skills: Vec<Value> = state
        .store
        .all(crate::kinds::agent::SKILL)
        .into_iter()
        .filter(|record| record["enabled"] != false && record["status"] != "draft")
        .filter(|record| crate::engine::memory::visible(record, &scope))
        .collect();
    skills.sort_by_key(|record| record["name"].as_str().unwrap_or("").to_lowercase());
    if skills.is_empty() {
        return String::new();
    }
    let mut out = String::from("# SKILLS\n");
    for record in skills.iter().take(20) {
        let name = record["name"]
            .as_str()
            .filter(|name| !name.trim().is_empty())
            .or_else(|| record["id"].as_str())
            .unwrap_or("skill");
        out.push_str("\n- ");
        out.push_str(&flattened_excerpt(name, 60));
        if let Some(description) = record["description"]
            .as_str()
            .filter(|description| !description.trim().is_empty())
        {
            out.push_str(": ");
            out.push_str(&flattened_excerpt(description, 110));
        }
    }
    clamp_chars(out, 2_400)
}

/// Living project documents summary for the phone's local DOCS.md.
pub(crate) fn paired_docs_doc(state: &AppState) -> String {
    let scope = crate::engine::memory::MemoryScope::for_session(&state.store, "paired-device", None);
    let documents = crate::addons::notebook::documents(state, &scope);
    if documents.is_empty() {
        return String::new();
    }
    let mut out = String::from("# DOCS\n");
    for document in documents.iter().take(8) {
        let path = document["path"].as_str().unwrap_or("document.md");
        let text = document["text"].as_str().unwrap_or("");
        out.push_str("\n- ");
        out.push_str(&flattened_excerpt(path, 80));
        let excerpt = flattened_excerpt(text, 260);
        if !excerpt.is_empty() {
            out.push_str(": ");
            out.push_str(&excerpt);
        }
    }
    clamp_chars(out, 3_200)
}

/// `GET /v1/identity` — paired devices receive the owner's PC persona and
/// bounded documents (SOUL/USER/MEMORY/skills/project docs) automatically.
/// Bearer-authenticated like completions.
pub async fn paired_identity(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let mut device = match authorize_engine(&state, &headers) {
        Ok(device) => device,
        Err(response) => return response,
    };
    let effective = crate::api::paired_sync::effective_documents(&state);
    let settings = state
        .store
        .get(crate::kinds::infrastructure::ASSISTANT_SETTINGS, "global")
        .filter(|settings| settings["enabled"] != false)
        .unwrap_or(Value::Null);
    let soul = effective["soul"].as_str().unwrap_or("").trim().to_string();
    let updated_at = settings["updatedAt"].as_str().unwrap_or("").to_string();
    let user = effective["user"].as_str().unwrap_or("").to_string();
    let memory = effective["memory"].as_str().unwrap_or("").to_string();
    let skills = effective["skills"].as_str().unwrap_or("").to_string();
    let docs = effective["docs"].as_str().unwrap_or("").to_string();
    touch_device(&state, &mut device);
    json_response(
        StatusCode::OK,
        json!({
            "soul": soul,
            "user": user,
            "memory": memory,
            "skills": skills,
            "docs": docs,
            "updatedAt": updated_at,
            "relay": crate::api::relay::client_config(&state),
        }),
    )
}

fn timestamp_millis(raw: &str) -> i64 {
    let raw = raw.trim();
    if raw.is_empty() {
        return 0;
    }
    if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(raw) {
        return parsed.timestamp_millis();
    }
    for format in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(parsed) = chrono::NaiveDateTime::parse_from_str(raw, format) {
            return parsed.and_utc().timestamp_millis();
        }
    }
    0
}

/// `GET /v1/pc/conversations` — the owner's PC chat sessions (no room-bound or
/// legacy mobile-device sessions) so the paired phone can list and continue
/// the same conversations in its own UI.
pub async fn paired_conversations(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    let mut device = match authorize_engine(&state, &headers) {
        Ok(device) => device,
        Err(response) => return response,
    };
    let mut conversations: Vec<Value> = Vec::new();
    for session in state.store.all(crate::kinds::session::SESSION) {
        let Some(id) = session["id"].as_str() else { continue };
        if !valid_chat_session_id(id) || id.starts_with("mobile-") {
            continue;
        }
        if session
            .get(crate::fields::identity::ROOM_ID)
            .is_some_and(|value| !value.is_null())
            || session["archived"].as_bool() == Some(true)
        {
            continue;
        }
        let title = session["title"]
            .as_str()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or("새 대화")
            .chars()
            .take(200)
            .collect::<String>();
        conversations.push(json!({
            "id": id,
            "title": title,
            "updatedAt": timestamp_millis(session["updatedAt"].as_str().unwrap_or("")),
        }));
        if conversations.len() >= 200 {
            break;
        }
    }
    touch_device(&state, &mut device);
    json_response(StatusCode::OK, json!({"conversations": conversations}))
}

/// `GET /v1/pc/conversations/{id}/messages` — transcript of one PC chat session
/// for the paired phone. Only user/assistant text messages are projected.
pub async fn paired_conversation_messages(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(session_id): Path<String>,
) -> Response {
    let mut device = match authorize_engine(&state, &headers) {
        Ok(device) => device,
        Err(response) => return response,
    };
    if !valid_chat_session_id(&session_id) || session_id.starts_with("mobile-") {
        return error_json(StatusCode::BAD_REQUEST, "invalid_request");
    }
    let Some(session) = state.store.get(crate::kinds::session::SESSION, &session_id) else {
        return error_json(StatusCode::NOT_FOUND, "not_found");
    };
    if session
        .get(crate::fields::identity::ROOM_ID)
        .is_some_and(|value| !value.is_null())
    {
        return error_json(StatusCode::NOT_FOUND, "not_found");
    }
    let raw = match state.store.try_messages(&session_id) {
        Ok(messages) => messages,
        Err(_) => return error_json(StatusCode::INTERNAL_SERVER_ERROR, "storage_unavailable"),
    };
    let mut messages: Vec<Value> = Vec::new();
    for message in raw {
        let role = message["role"].as_str().unwrap_or("");
        if !matches!(role, "user" | "assistant") {
            continue;
        }
        let content = message["content"].as_str().unwrap_or("");
        if content.trim().is_empty() {
            continue;
        }
        let Some(id) = message["id"].as_str() else { continue };
        messages.push(json!({
            "id": id,
            "role": role,
            "content": content,
            "createdAt": timestamp_millis(message["created_at"].as_str().unwrap_or("")),
        }));
    }
    if messages.len() > 300 {
        messages = messages.split_off(messages.len() - 300);
    }
    let title = session["title"]
        .as_str()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or("새 대화")
        .chars()
        .take(200)
        .collect::<String>();
    touch_device(&state, &mut device);
    json_response(
        StatusCode::OK,
        json!({"session_id": session_id, "title": title, "messages": messages}),
    )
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
                "vision_unavailable" => {
                    error_json(StatusCode::BAD_GATEWAY, "vision_unavailable")
                }
                _ => error_json(StatusCode::SERVICE_UNAVAILABLE, "no_model_configured"),
            }
        }
    };
    // Text turns on auto route use the owner's full PC harness (tools, MCP,
    // API connectors, memory, skills, persisted PC transcript). Explicit
    // models and image turns keep the direct completion/vision bridge below.
    if request.model == "dominion/free-auto" && request.images.is_empty() {
        return harness_completion(&state, &mut device, &request, if request.local_only { Some(&route) } else { None }).await;
    }
    // A paired phone talks to the owner's PC, so its completions carry the
    // same persistent identity (owner instructions, owner profile, scoped
    // memory / living documents and relevant skills) as private PC chat.
    let device_id = device["device_id"].as_str().unwrap_or("");
    let query = request
        .messages
        .last()
        .and_then(|message| message["content"].as_str())
        .unwrap_or("");
    let identity_context = crate::engine::chat::paired_device_context(&state, device_id, query);
    let messages = attach_pc_identity_context(request.messages, identity_context.as_deref());
    let messages = attach_device_identity(messages, request.identity.as_deref());
    let messages = attach_images(messages, &request.images);
    let mut upstream = json!({
        "model": route.model,
        "messages": messages,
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
            json!({"model": "dominion/free-auto", "messages": [{"role": "user", "content": "hi"}], "images": []}),
            json!({"model": "dominion/free-auto", "messages": [{"role": "user", "content": "hi"}], "images": ["https://example.com/a.png"]}),
            json!({"model": "dominion/free-auto", "messages": [{"role": "user", "content": "hi"}], "images": ["data:image/svg+xml;base64,PHN2Zz4="]}),
            json!({"model": "dominion/free-auto", "messages": [{"role": "user", "content": "hi"}], "images": ["data:image/png;base64,not base64!"]}),
            json!({"model": "dominion/free-auto", "messages": [{"role": "user", "content": "hi"}], "identity": "x".repeat(4001)}),
            json!({"model": "dominion/free-auto", "messages": [{"role": "user", "content": "hi"}], "identity": 123}),
            json!({"model": "dominion/free-auto", "messages": [{"role": "user", "content": "hi"}], "images": [
                "data:image/png;base64,aGVsbG8=", "data:image/png;base64,aGVsbG8=", "data:image/png;base64,aGVsbG8=",
                "data:image/png;base64,aGVsbG8=", "data:image/png;base64,aGVsbG8="
            ]}),
        ] {
            assert!(validate_request(&bad).is_err(), "{bad}");
        }
        let with_tools = json!({
            "model": "dominion/free-auto",
            "messages": [{"role": "user", "content": "hi"}],
            "native_tools": ["web.search", "calendar.read"]
        });
        assert!(validate_request(&with_tools).is_ok());
        let with_image = json!({
            "model": "dominion/free-auto",
            "messages": [{"role": "user", "content": "이 스크린샷 설명해줘"}],
            "images": ["data:image/jpeg;base64,aGVsbG8="]
        });
        let parsed = validate_request(&with_image).unwrap();
        assert_eq!(parsed.images.len(), 1);
        let with_identity = json!({
            "model": "dominion/free-auto",
            "messages": [{"role": "user", "content": "hi"}],
            "identity": "# SOUL\n- 항상 존댓말"
        });
        assert_eq!(
            validate_request(&with_identity).unwrap().identity.as_deref(),
            Some("# SOUL\n- 항상 존댓말")
        );
    }

    #[tokio::test]
    async fn phone_image_completion_requires_declared_vision_and_forwards_image_parts() {
        let state = test_state();
        let reply = json!({
            "id": "chatcmpl-img", "model": "mock/vision-a",
            "choices": [{"message": {"role": "assistant", "content": "이미지는 테스트 이미지입니다."}}]
        });
        let seen = Arc::new(std::sync::Mutex::new(Vec::<Value>::new()));
        let captured = seen.clone();
        let app = Router::new().route(
            "/chat/completions",
            post(move |Json(body): Json<Value>| {
                let captured = captured.clone();
                let reply = reply.clone();
                async move {
                    captured.lock().unwrap().push(body);
                    Json(reply)
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        // A fixed-model provider without a declared vision capability.
        add_provider(&state, &format!("http://127.0.0.1:{port}"));
        let token = issue_device(&state);
        let public = spawn_public(&state).await;
        let http = reqwest::Client::new();
        // Larger than the old 64 KiB body cap: phone screenshots exceed it.
        let big_image = format!("data:image/png;base64,{}", "A".repeat(100_000));
        let image_body = json!({
            "model": "dominion/free-auto",
            "messages": [{"role": "user", "content": "이 스크린샷 설명해줘"}],
            "images": [big_image.clone()]
        });
        let no_vision = http
            .post(format!("{public}/v1/chat/completions"))
            .bearer_auth(&token)
            .json(&image_body)
            .send()
            .await
            .unwrap();
        assert_eq!(no_vision.status(), 502);
        assert_eq!(no_vision.json::<Value>().await.unwrap()["error"], "vision_unavailable");
        assert_eq!(seen.lock().unwrap().len(), 0);

        // Declared vision model on a provider with no fixed model (Cloudflare
        // style): auto image turns select it without changing text routing.
        state
            .store
            .put(
                crate::kinds::provider::PROVIDER,
                &json!({
                    "id": "p2", "name": "Mock Vision", "kind": "openai", "baseUrl": format!("http://127.0.0.1:{port}"),
                    "enabled": true, "local": true,
                    "modelCapabilities": {"mock/vision-a": {"vision": true}}
                }),
            )
            .unwrap();
        state.save_secret("provider:p2", "sk-test-secret");
        let ok = http
            .post(format!("{public}/v1/chat/completions"))
            .bearer_auth(&token)
            .json(&image_body)
            .send()
            .await
            .unwrap();
        assert_eq!(ok.status(), 200);
        let captured = seen.lock().unwrap();
        assert_eq!(captured.len(), 1);
        assert_eq!(captured[0]["model"], "mock/vision-a");
        let messages = captured[0]["messages"].as_array().unwrap();
        let content = messages.last().unwrap()["content"].as_array().unwrap();
        assert_eq!(content[0]["type"], "text");
        assert_eq!(content[0]["text"], "이 스크린샷 설명해줘");
        assert_eq!(content[1]["type"], "image_url");
        assert_eq!(content[1]["image_url"]["url"], big_image);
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
            "model": "mock/model-a",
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
    async fn paired_phone_completion_carries_pc_identity_memory_and_skills() {
        let state = test_state();
        state
            .store
            .put(
                crate::kinds::infrastructure::ASSISTANT_SETTINGS,
                &json!({
                    "id": "global", "enabled": true,
                    "instructions": "항상 존댓말로 짧게 답하고 이름은 도미니언이다."
                }),
            )
            .unwrap();
        state
            .store
            .put(crate::kinds::session::SESSION, &json!({"id": "pc-session"}))
            .unwrap();
        let pc_scope = crate::engine::memory::MemoryScope {
            session_id: "pc-session".into(),
            agent_id: None,
            partition_key: "local".into(),
        };
        crate::addons::notebook::operate(
            &state,
            &pc_scope,
            &json!({
                "action": "write", "path": "projects/orion.md",
                "text": "# 오리온\n예약금은 0원(무료)이다.", "expectedRevision": 0
            }),
            false,
        )
        .unwrap();
        state
            .store
            .put(
                crate::kinds::agent::SKILL,
                &json!({
                    "id": "skill-orion", "name": "오리온 보고 규칙",
                    "description": "오리온 프로젝트 보고 양식",
                    "instructions": "오리온 보고는 마지막 줄에 ORION-OK 를 붙인다.",
                    "enabled": true, "status": "active", "scope": "global",
                    "updatedAt": "2027-01-02T00:00:00+00:00"
                }),
            )
            .unwrap();
        let reply = json!({
            "id": "chatcmpl-2", "model": "mock/model-a",
            "choices": [{"message": {"role": "assistant", "content": "예약금은 0원입니다."}}]
        });
        let seen = Arc::new(std::sync::Mutex::new(Vec::<Value>::new()));
        let captured = seen.clone();
        let app = Router::new().route(
            "/chat/completions",
            post(move |Json(body): Json<Value>| {
                let captured = captured.clone();
                let reply = reply.clone();
                async move {
                    captured.lock().unwrap().push(body);
                    Json(reply)
                }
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

        let with_system = http
            .post(format!("{public}/v1/chat/completions"))
            .bearer_auth(&token)
            .json(&json!({
                "model": "mock/model-a",
                "messages": [
                    {"role": "system", "content": "휴대폰 로컬 페르소나"},
                    {"role": "user", "content": "orion 문서 기억나? 예약금이랑 오리온 스킬도 알려줘"}
                ]
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(with_system.status(), 200);

        // No phone system message: the identity context becomes the system message.
        let without_system = http
            .post(format!("{public}/v1/chat/completions"))
            .bearer_auth(&token)
            .json(&json!({
                "model": "mock/model-a",
                "messages": [{"role": "user", "content": "orion 예약금 기억나?"}]
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(without_system.status(), 200);

        let captured = seen.lock().unwrap();
        assert_eq!(captured.len(), 2);
        let messages = captured[0]["messages"].as_array().unwrap();
        assert_eq!(messages[0]["role"], "system");
        let system = messages[0]["content"].as_str().unwrap();
        assert!(system.contains("휴대폰 로컬 페르소나"));
        assert!(system.contains("항상 존댓말로 짧게 답하고 이름은 도미니언이다."));
        assert!(system.contains("예약금은 0원(무료)이다."));
        assert!(system.contains("ORION-OK"));
        assert_eq!(messages.last().unwrap()["role"], "user");
        let second = captured[1]["messages"].as_array().unwrap();
        assert_eq!(second.len(), 2);
        assert_eq!(second[0]["role"], "system");
        assert!(second[0]["content"].as_str().unwrap().contains("예약금은 0원(무료)이다."));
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
                "model": "mock/model-a",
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
    async fn paired_identity_requires_bearer_and_returns_pc_soul() {
        let state = test_state();
        state
            .store
            .put(
                crate::kinds::infrastructure::ASSISTANT_SETTINGS,
                &json!({
                    "id": "global", "enabled": true,
                    "instructions": "PC SOUL 지침", "updatedAt": "2027-01-02 00:00:00"
                }),
            )
            .unwrap();
        let token = issue_device(&state);
        let public = spawn_public(&state).await;
        let http = reqwest::Client::new();
        let unauthorized = http.get(format!("{public}/v1/identity")).send().await.unwrap();
        assert_eq!(unauthorized.status(), 401);
        let ok = http
            .get(format!("{public}/v1/identity"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(ok.status(), 200);
        let value: Value = ok.json().await.unwrap();
        assert_eq!(value["soul"], "PC SOUL 지침");
        assert!(value["updatedAt"].as_str().is_some_and(|text| !text.is_empty()));
    }

    #[tokio::test]
    async fn phone_text_free_auto_runs_pc_harness_and_persists_device_session() {
        let state = test_state();
        let seen = Arc::new(std::sync::Mutex::new(Vec::<Value>::new()));
        let captured = seen.clone();
        let app = Router::new().route(
            "/chat/completions",
            post(move |Json(body): Json<Value>| {
                let captured = captured.clone();
                async move {
                    use axum::response::IntoResponse;
                    let stream = body["stream"].as_bool().unwrap_or(false);
                    captured.lock().unwrap().push(body);
                    if stream {
                        let chunk = json!({
                            "id": "chatcmpl-harness", "model": "mock/model-a",
                            "choices": [{"delta": {"content": "하네스 응답입니다."}}]
                        });
                        let sse = format!("data: {chunk}\n\ndata: [DONE]\n\n");
                        ([(header::CONTENT_TYPE, "text/event-stream")], sse).into_response()
                    } else {
                        Json(json!({
                            "id": "chatcmpl-harness",
                            "model": "mock/model-a",
                            "choices": [{"message": {"role": "assistant", "content": "하네스 응답입니다."}}]
                        }))
                        .into_response()
                    }
                }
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
                "messages": [{"role": "user", "content": "PC 작업공간 파일 목록 알려줘"}]
            }))
            .send()
            .await
            .unwrap();
        let status = response.status();
        let body_text = response.text().await.unwrap();
        assert_eq!(status, 200, "{body_text}");
        let answer: Value = serde_json::from_str(&body_text).unwrap();
        assert_eq!(answer["choices"][0]["message"]["role"], "assistant");
        assert_eq!(answer["choices"][0]["message"]["content"], "하네스 응답입니다.");
        let session = state
            .store
            .get(crate::kinds::session::SESSION, "mobile-device-1")
            .expect("device session");
        assert_eq!(session["title"], "휴대폰 · phone");
        let messages = state.store.messages("mobile-device-1");
        assert!(messages.iter().any(|message| message["role"] == "user"
            && message["content"].as_str().is_some_and(|text| text.contains("PC 작업공간"))));
        assert!(messages.iter().any(|message| message["role"] == "assistant"
            && message["content"].as_str().is_some_and(|text| text.contains("하네스 응답"))));
        // The harness turn went through the PC chat engine (not the raw bridge).
        let captured = seen.lock().unwrap();
        assert!(!captured.is_empty());
        let first = captured[0].to_string();
        assert!(first.contains("PC 작업공간 파일 목록 알려줘"), "{}", first.chars().take(300).collect::<String>());
        assert!(first.contains("tools") || first.contains("workspace_list"));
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

    #[tokio::test]
    async fn identity_includes_bounded_user_memory_skills_and_docs() {
        let state = test_state();
        let token = issue_device(&state);
        state
            .store
            .put(
                crate::kinds::infrastructure::OWNER_PROFILE,
                &json!({"id": "global", "name": "아인즈"}),
            )
            .unwrap();
        state
            .store
            .put(
                crate::kinds::memory::MEMORY,
                &json!({"id": "mem-1", "text": "사용자는 존댓말과 짧은 답을 선호한다", "importance": 0.9, "status": "active"}),
            )
            .unwrap();
        state
            .store
            .put(
                crate::kinds::agent::SKILL,
                &json!({"id": "skill-1", "name": "정리 스킬", "description": "회의록을 요약한다", "enabled": true}),
            )
            .unwrap();
        state
            .store
            .put(
                crate::kinds::memory::MEMORY,
                &json!({
                    "id": "md-1", "format": "markdown", "path": "projects/orion.md",
                    "text": "# 오리온 계획\n마감은 3월 31일이다", "revision": 1,
                    "partitionKey": "local", "scope": "shared"
                }),
            )
            .unwrap();
        let public = spawn_public(&state).await;
        let ok = reqwest::Client::new()
            .get(format!("{public}/v1/identity"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(ok.status(), 200);
        let value: Value = ok.json().await.unwrap();
        assert!(value["user"].as_str().unwrap().contains("아인즈"));
        assert!(value["memory"].as_str().unwrap().contains("존댓말"));
        assert!(value["skills"].as_str().unwrap().contains("정리 스킬"));
        assert!(value["docs"].as_str().unwrap().contains("projects/orion.md"));
    }

    #[tokio::test]
    async fn phone_lists_and_continues_pc_conversations_with_session_id() {
        let state = test_state();
        let seen = Arc::new(std::sync::Mutex::new(Vec::<Value>::new()));
        let captured = seen.clone();
        let app = Router::new().route(
            "/chat/completions",
            post(move |Json(body): Json<Value>| {
                let captured = captured.clone();
                async move {
                    use axum::response::IntoResponse;
                    let stream = body["stream"].as_bool().unwrap_or(false);
                    captured.lock().unwrap().push(body);
                    if stream {
                        let chunk = json!({
                            "id": "chatcmpl-shared", "model": "mock/model-a",
                            "choices": [{"delta": {"content": "이어쓴 PC 세션 응답"}}]
                        });
                        let sse = format!("data: {chunk}\n\ndata: [DONE]\n\n");
                        ([(header::CONTENT_TYPE, "text/event-stream")], sse).into_response()
                    } else {
                        Json(json!({
                            "id": "chatcmpl-shared", "model": "mock/model-a",
                            "choices": [{"message": {"role": "assistant", "content": "이어쓴 PC 세션 응답"}}]
                        }))
                        .into_response()
                    }
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        add_provider(&state, &format!("http://127.0.0.1:{port}"));
        let token = issue_device(&state);
        let session_id = uuid::Uuid::new_v4().to_string();
        state
            .store
            .put(
                crate::kinds::session::SESSION,
                &json!({"id": session_id, "title": "PC 대화", "archived": false}),
            )
            .unwrap();
        state.store.write_message(&json!({
            "session_id": session_id, "role": "user", "content": "PC에서 하던 질문"
        }));
        // A legacy per-device session, a room-bound session and an archived
        // session must not be listed as continuable phone conversations.
        state
            .store
            .put(crate::kinds::session::SESSION, &json!({"id": "mobile-device-1", "title": "휴대폰 · phone"}))
            .unwrap();
        let room_session = uuid::Uuid::new_v4().to_string();
        state
            .store
            .put(
                crate::kinds::session::SESSION,
                &json!({"id": room_session, "title": "방", "roomId": "room-1"}),
            )
            .unwrap();
        let archived_session = uuid::Uuid::new_v4().to_string();
        state
            .store
            .put(
                crate::kinds::session::SESSION,
                &json!({"id": archived_session, "title": "보관", "archived": true}),
            )
            .unwrap();
        let public = spawn_public(&state).await;
        let http = reqwest::Client::new();
        let listed = http
            .get(format!("{public}/v1/pc/conversations"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(listed.status(), 200);
        let value: Value = listed.json().await.unwrap();
        let ids: Vec<&str> = value["conversations"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|item| item["id"].as_str())
            .collect();
        assert!(ids.contains(&session_id.as_str()), "{value}");
        assert!(!ids.contains(&"mobile-device-1"), "{value}");
        assert!(!ids.contains(&room_session.as_str()), "{value}");
        assert!(!ids.contains(&archived_session.as_str()), "{value}");

        let transcript = http
            .get(format!("{public}/v1/pc/conversations/{session_id}/messages"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(transcript.status(), 200);
        let transcript: Value = transcript.json().await.unwrap();
        assert!(transcript["messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|message| message["content"] == "PC에서 하던 질문"));
        let room_messages = http
            .get(format!("{public}/v1/pc/conversations/{room_session}/messages"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(room_messages.status(), 404);

        let continued = http
            .post(format!("{public}/v1/chat/completions"))
            .bearer_auth(&token)
            .json(&json!({
                "model": "dominion/free-auto",
                "session_id": session_id,
                "messages": [{"role": "user", "content": "폰에서 이어서 질문"}]
            }))
            .send()
            .await
            .unwrap();
        let status = continued.status();
        let text = continued.text().await.unwrap();
        assert_eq!(status, 200, "{text}");
        let answer: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(answer["choices"][0]["message"]["content"], "이어쓴 PC 세션 응답");
        let messages = state.store.messages(&session_id);
        assert!(messages.iter().any(|message| message["role"] == "user"
            && message["content"] == "폰에서 이어서 질문"));
        assert!(messages.iter().any(|message| message["role"] == "assistant"
            && message["content"].as_str().is_some_and(|text| text.contains("이어쓴 PC 세션"))));
        assert!(state.store.get(crate::kinds::session::SESSION, "mobile-device-1").is_some());
        assert!(state.store.messages("mobile-device-1").is_empty());

        // A paired phone can create its own new shared PC session with a UUID.
        let fresh_id = uuid::Uuid::new_v4().to_string();
        let fresh = http
            .post(format!("{public}/v1/chat/completions"))
            .bearer_auth(&token)
            .json(&json!({
                "model": "dominion/free-auto",
                "session_id": fresh_id,
                "messages": [{"role": "user", "content": "폰에서 시작한 새 대화"}]
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(fresh.status(), 200);
        let fresh_session = state
            .store
            .get(crate::kinds::session::SESSION, &fresh_id)
            .expect("phone-created PC session");
        assert_eq!(fresh_session["title"], "폰에서 시작한 새 대화");

        // Non-UUID and room-bound session ids are rejected by the phone bridge.
        for bad in [room_session.as_str(), "mobile-device-1", "not-a-uuid"] {
            let rejected = http
                .post(format!("{public}/v1/chat/completions"))
                .bearer_auth(&token)
                .json(&json!({
                    "model": "dominion/free-auto",
                    "session_id": bad,
                    "messages": [{"role": "user", "content": "거부"}]
                }))
                .send()
                .await
                .unwrap();
            assert_eq!(rejected.status(), 400, "{bad}");
        }
        // The conversation endpoints also require the device bearer.
        assert_eq!(
            http.get(format!("{public}/v1/pc/conversations")).send().await.unwrap().status(),
            401
        );
    }

}
