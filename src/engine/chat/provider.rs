//! OpenAI-compatible provider resolution, native thinking controls and HTTP streaming.
use super::{protocol::SseBuffer, Completion, ProviderRef, ToolCall, TurnRequest, MAX_TOOL_CALLS};
use crate::state::AppState;
use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedSender;

#[path = "provider/context_budget.rs"]
mod context_budget;
#[path = "provider/compat.rs"]
mod compat;
#[path = "provider/anthropic.rs"]
mod anthropic;
#[path = "provider/codex.rs"]
mod codex;
#[path = "provider/stream_common.rs"]
mod stream_common;

use context_budget::{input_char_capacity, fixed_prompt_chars, normalize_assistant_reasoning, order_tool_exchanges, preserve_reflection_history, validate_wire_context, escaped_content_chars, fit_tool_context};
#[cfg(test)]
use context_budget::{clip_tool_for_provider, edit_stale_read_context};
pub(super) use context_budget::cached_prompt_tokens;
use compat::stream_completion_once_body;
#[cfg(test)]
use compat::compat_messages;
use anthropic::{anthropic_message_text, stream_anthropic_once};
use codex::stream_codex_once;
#[cfg(test)]
use codex::{codex_tools, codex_input, codex_ws_persistent_input};
pub(super) use codex::{apply_codex_usage, codex_function_call_item, codex_tool_calls,
    codex_terminal_error, merge_codex_tool_calls};
pub(super) use stream_common::{audit_context_edit, drive_sse_stream, ensure_not_cancelled,
    ensure_response_within_limit, flush_pending_text, http_call_error, mark_first_delta,
    push_reasoning_delta, push_text_delta, record_chat_usage, record_chat_usage_tokens,
    tool_schema_chars, SseFlow, SseStep, CANCELLED_MESSAGE};

const TEXT_TOOL_OPEN: &str = "<tool_call>";
const TEXT_TOOL_CLOSE: &str = "</tool_call>";

/// Streams visible text while hiding text-protocol tool calls. Small local
/// models emit `<tool_call>...` as ordinary content; without this buffer the
/// user sees the raw JSON before the tool actually runs.
fn stream_visible_text(
    tx: &UnboundedSender<Value>,
    content: &str,
    pending: &mut String,
    in_tool: &mut bool,
) {
    pending.push_str(content);
    loop {
        if *in_tool {
            if let Some(end) = pending.find(TEXT_TOOL_CLOSE) {
                pending.drain(..end + TEXT_TOOL_CLOSE.len());
                *in_tool = false;
                continue;
            }
            break;
        }
        if let Some(start) = pending.find(TEXT_TOOL_OPEN) {
            let before = pending[..start].to_string();
            if !before.is_empty() {
                let _ = tx.send(json!({ "type": "text", "text": before }));
            }
            pending.drain(..start + TEXT_TOOL_OPEN.len());
            *in_tool = true;
            continue;
        }
        // A tag may be split across deltas. Hold only a suffix that can still
        // become `<tool_call>`.
        let hold = (1..TEXT_TOOL_OPEN.len())
            .rev()
            .find(|length| {
                pending.len() >= *length && pending.ends_with(&TEXT_TOOL_OPEN[..*length])
            })
            .unwrap_or(0);
        let emit = pending.len() - hold;
        if emit > 0 {
            let text = pending[..emit].to_string();
            let _ = tx.send(json!({ "type": "text", "text": text }));
            pending.drain(..emit);
        }
        break;
    }
}

pub(crate) fn select_provider(
    state: &AppState,
    request: &TurnRequest,
    session: &Value,
) -> Result<ProviderRef, String> {
    let agent = request
        .agent_id
        .as_deref()
        .and_then(|id| state.store.get(crate::kinds::agent::AGENT, id));

    let provider_id = request
        .provider_id
        .clone()
        .or_else(|| {
            agent
                .as_ref()
                .and_then(|agent| agent.get(crate::fields::identity::PROVIDER_ID))
                .and_then(|value| value.as_str())
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
        .or_else(|| {
            if session[crate::fields::identity::ROOM_ID].is_string() {
                return None;
            }
            session
                .get(crate::fields::identity::PROVIDER_ID)
                .and_then(|value| value.as_str())
                .filter(|id| state.store.get(crate::kinds::provider::PROVIDER, id)
                    .is_some_and(|provider| provider["enabled"] != false))
                .map(str::to_string)
        });

    let needs_vision=request.attachment_ids.iter().any(|id|
        state.store.get(crate::kinds::infrastructure::ATTACHMENT,id)
            .is_some_and(|attachment|attachment["isImage"]==true));
    let provider = match provider_id {
        Some(id) => state.store.get(crate::kinds::provider::PROVIDER, &id),
        None => {
            // Auto mode: no explicit provider/agent/session selection. Pick a
            // deterministic tier from the request instead of the first record.
            // Route admission needs only transcript depth. Deserializing the
            // entire lifetime of a long chat here turns a 50ms send into a
            // proportional scan before any provider even starts.
            let messages = session["id"]
                .as_str()
                .map(|id| state.store.message_count(id))
                .unwrap_or(0);
            let complexity = crate::engine::router::classify(
                &request.input,
                request.attachment_ids.len(),
                messages,
            );
            crate::engine::router::select_provider_for_modality(
                state, complexity, needs_vision)
            // A generic text-only fallback here used to hide the real reason
            // image chat failed. Do not silently lose the user's attachment.
        }
    };

    let Some(provider) = provider else {
        return Err(if needs_vision{
            "이미지 첨부를 처리할 수 있는 비전 모델이 없습니다. 모델 관리에서 이미지 입력을 지원하는 엔드포인트를 연결하세요.".to_string()
        }else{
            "모델 제공자가 설정되지 않았습니다. 모델 관리에서 OpenAI 호환 제공자를 추가하세요.".to_string()
        });
    };

    if provider.get("enabled").and_then(|value| value.as_bool()) == Some(false) {
        return Err("선택한 제공자가 비활성 상태입니다.".into());
    }

    let id = provider
        .get("id")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string();
    let base_url = provider
        .get("baseUrl")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .trim_end_matches('/')
        .to_string();
    if base_url.is_empty() {
        return Err("제공자에 baseUrl 이 없습니다.".into());
    }

    let model = request
        .model
        .clone()
        .filter(|value| !value.is_empty())
        .or_else(|| {
            agent
                .as_ref()
                .filter(|agent| {
                    agent[crate::fields::identity::PROVIDER_ID]
                        .as_str()
                        .is_none_or(|provider_id| provider_id == id)
                })
                .and_then(|agent| agent.get("model"))
                .and_then(|value| value.as_str())
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
        .or_else(|| {
            (session[crate::fields::identity::PROVIDER_ID].as_str() == Some(id.as_str())
                && session[crate::fields::identity::AGENT_ID].as_str() == request.agent_id.as_deref())
            .then(|| {
                session["model"]
                    .as_str()
                    .filter(|value| !value.is_empty())
                    .map(str::to_string)
            })
            .flatten()
        })
        .or_else(|| {
            provider
                .get("model")
                .and_then(|value| value.as_str())
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
        .ok_or("이 API에서 사용할 모델을 선택하거나 모델 ID를 입력하세요.")?;

    crate::engine::gateway::require_vision(&provider,&model,needs_vision)?;
    let route = crate::engine::gateway::route_from_provider(state, &provider, Some(&model))?;
    Ok(ProviderRef {
        id: route.id,
        name: route.name,
        base_url: route.base_url,
        api_key: route.api_key,
        model: route.model,
        tool_mode: route.tool_mode,
        reasoning_protocol: route.reasoning_protocol,
        local: route.local,
        context_tokens: route.context_tokens,
        max_output_tokens: match (route.max_output_tokens, request.max_output_tokens) {
            (Some(route_cap), Some(turn_cap)) => Some(route_cap.min(turn_cap)),
            (route_cap, turn_cap) => turn_cap.or(route_cap),
        },
        requests_per_minute: route.requests_per_minute,
        kind: route.kind,
        account_id: route.account_id,
    })
}

pub(super) fn apply_reasoning_options(
    body: &mut Value,
    protocol: &str,
    thinking: Option<bool>,
    effort: Option<&str>,
) {
    if protocol == "deepseek" {
        let enabled = if thinking == Some(false) || effort == Some("none") {
            Some(false)
        } else {
            thinking
        };
        if let Some(enabled) = enabled {
            body["thinking"] = json!({"type":if enabled{"enabled"}else{"disabled"}});
        }
        if enabled != Some(false) {
            if let Some(effort) = effort {
                body["reasoning_effort"] = json!(match effort {
                    "minimal" | "low" => "low",
                    _ => "high",
                });
            }
        }
    } else {
        // Ollama and Qwen templates expose thinking through enable_thinking.
        // Sending OpenAI's reasoning_effort to those endpoints makes Ollama
        // reject non-thinking models with "does not support thinking".
        if matches!(protocol,"chat_template"|"qwen") {
            let mut config=serde_json::Map::new();
            if let Some(effort)=effort.filter(|value|*value!="none") {
                config.insert("reasoning_effort".into(),json!(effort));
            }
            if let Some(thinking)=thinking.or_else(||(effort==Some("none")).then_some(false)) {
                config.insert("enable_thinking".into(),json!(thinking));
                // Ollama reads its own `think` flag; llama.cpp and the other
                // template servers ignore it. Send it only for an explicit
                // off so a non-thinking model is never asked to think.
                if !thinking { body["think"] = json!(false); }
            }
            if !config.is_empty(){body["chat_template_kwargs"]=json!(config);}
        }else if let Some(effort)=effort {body["reasoning_effort"]=json!(effort);}

    }
}

/// OpenAI-compatible servers may send the entire final choice as
/// choices[0].message rather than streaming it through delta. Only fill
/// fields that did not arrive through deltas; otherwise the final snapshot
/// duplicates content already visible to the user.
fn merge_final_chat_message(
    completion: &mut Completion,
    calls: &mut Vec<ToolCall>,
    message: &Value,
) -> Result<(String, String), String> {
    let mut new_text = String::new();
    let mut new_reasoning = String::new();
    if let Some(text) = message["content"].as_str().filter(|text| !text.is_empty()) {
        // Some relays send delta prefixes and later a complete message.
        // Append only a proven missing suffix, never replay an old prefix.
        let suffix = if completion.content.is_empty() {
            Some(text)
        } else {
            text.strip_prefix(completion.content.as_str())
        };
        if let Some(suffix) = suffix.filter(|value| !value.is_empty()) {
            completion.content.push_str(suffix);
            new_text.push_str(suffix);
        }
    }
    if let Some(text) = message["reasoning_content"]
        .as_str()
        .or_else(|| message["reasoning"].as_str())
        .filter(|text| !text.is_empty())
    {
        let suffix = if completion.reasoning.is_empty() {
            Some(text)
        } else {
            text.strip_prefix(completion.reasoning.as_str())
        };
        if let Some(suffix) = suffix.filter(|value| !value.is_empty()) {
            completion.reasoning.push_str(suffix);
            new_reasoning.push_str(suffix);
        }
    }
    if let Some(final_calls) = message["tool_calls"].as_array() {
        if final_calls.len() > MAX_TOOL_CALLS {
            return Err("모델이 너무 많은 도구 호출을 반환했습니다.".into());
        }
        if !final_calls.is_empty() {
            let mut parsed = Vec::with_capacity(final_calls.len());
            for (index, item) in final_calls.iter().enumerate() {
                let name = item["function"]["name"]
                    .as_str()
                    .filter(|name| !name.is_empty())
                    .ok_or("모델의 최종 도구 호출에 이름이 없습니다.")?;
                let id = item["id"].as_str().filter(|id| !id.is_empty())
                    .or_else(|| calls.get(index).map(|call| call.id.as_str())
                        .filter(|id| !id.is_empty()))
                    .map(str::to_string)
                    .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
                parsed.push(ToolCall {
                    id,
                    name: name.to_string(),
                    arguments: item["function"]["arguments"]
                        .as_str().unwrap_or("{}").to_string(),
                });
            }
            // Some compatible relays send the full snapshot after streaming
            // only the first tool, or while an argument is still incomplete.
            // Complete only a proven prefix; conflicting snapshots must never
            // replace an already observed tool request.
            let aligned = parsed.len() >= calls.len()
                && calls.iter().zip(parsed.iter()).all(|(partial, full)| {
                    (partial.id.is_empty() || partial.id == full.id)
                        && full.name.starts_with(partial.name.as_str())
                        && full.arguments.starts_with(partial.arguments.as_str())
                });
            if aligned {
                *calls = parsed;
            }
        }
    }
    Ok((new_text, new_reasoning))
}

/// Retry transient provider/stream failures only before any content was
/// published to the client. Replaying a partially streamed answer could repeat
/// visible text, reasoning, or a tool request, so that case always stops.
fn transient_provider_error(error: &str) -> bool {
    error.contains(" 연결 실패:")
        || error.contains("스트림 오류:")
        || error.contains("모델 스트림이 완료 신호 없이 종료")
        || error.contains("(HTTP 408")
        || error.contains("(HTTP 429")
        || error.contains("(HTTP 5")
}

/// Estimated input room for the declared model context, leaving its
/// configured generation capacity reserved. No universal character cap.
fn room_route_keys(state: &AppState, session_id: &str) -> Option<std::collections::HashSet<String>> {
    let session = state.store.get(crate::kinds::session::SESSION, session_id)?;
    let room = state.store.get(crate::kinds::room::ROOM, session[crate::fields::identity::ROOM_ID].as_str()?)?;
    let mut keys = std::collections::HashSet::new();
    for entry in room["models"].as_array().into_iter().flatten() {
        if let (Some(provider), Some(model)) =
            (entry[crate::fields::identity::PROVIDER_ID].as_str(), entry["model"].as_str())
        {
            keys.insert(format!("{provider}|{model}"));
        }
    }
    if !keys.is_empty() {
        return Some(keys);
    }
    for id in room["agentIds"].as_array()? {
        let Some(agent) = id.as_str().and_then(|id| state.store.get(crate::kinds::agent::AGENT, id)) else {
            continue;
        };
        if let (Some(provider), Some(model)) =
            (agent[crate::fields::identity::PROVIDER_ID].as_str(), agent["model"].as_str())
        {
            keys.insert(format!("{provider}|{model}"));
        }
    }
    Some(keys)
}

/// A clean transient failure is not permission to export local transcripts
/// to a cloud model or silently switch a keyless/free route to a credentialed
/// API. Such changes require an explicit setting on the originating route.
/// Cloud-to-local and same-class failover remain available.
fn private_model_endpoint(base_url:&str,kind:&str)->bool {
    if kind=="cli" {return true;}
    let Some(host)=reqwest::Url::parse(base_url).ok()
        .and_then(|url|url.host_str().map(str::to_owned)) else {return false;};
    let host=host.trim_matches(&['[',']'][..]);
    if host.eq_ignore_ascii_case("localhost") ||
        host.to_ascii_lowercase().ends_with(".localhost") {return true;}
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip))=>ip.is_private()||ip.is_loopback()||ip.is_link_local(),
        Ok(std::net::IpAddr::V6(ip))=>ip.is_loopback()||ip.is_unique_local()
            ||ip.is_unicast_link_local(),
        Err(_)=>false,
    }
}
/// A `device/...` model is another of the owner's machines behind the relay,
/// so a miss or timeout there shows its own error instead of a hosted model.
fn is_device_relay_model(model:&str)->bool {
    model.trim().to_ascii_lowercase().starts_with("device/")
}
fn fallback_crosses_owner_boundary(
    primary:&ProviderRef,alternative:&crate::engine::gateway::Route,origin:&Value,
)->bool {
    // The user-editable `local` display flag is not proof of the destination.
    // A public Internet URL labeled local is still a remote API for privacy.
    let source_private=private_model_endpoint(&primary.base_url,&primary.kind);
    let target_private=private_model_endpoint(&alternative.base_url,&alternative.kind);
    if source_private && !target_private && origin["allowRemoteFallback"]!=true {
        return true;
    }
    if primary.api_key.trim().is_empty() && !alternative.api_key.trim().is_empty()
        && origin["allowCredentialedFallback"]!=true {
        return true;
    }
    false
}

async fn fallback_candidates(
    state: &AppState,
    primary: &ProviderRef,
    request: &TurnRequest,
    messages: &[Value],
    tools: &[Value],
) -> Vec<ProviderRef> {
    // A device relay is bound to one machine and one model.
    if is_device_relay_model(&primary.model) { return Vec::new(); }
    let fixed_chars = fixed_prompt_chars(messages);
    let native_schema_chars = tool_schema_chars(tools);
    let compat_schema_chars = if tools.is_empty() {
        0
    } else {
        escaped_content_chars(&super::protocol::tool_manual(state, tools, &request.input).await)
    };
    // A room may only fall back to its own participants' routes. Otherwise a
    // dead free model silently escalates to whatever paid provider happens to
    // rank highest, which is exactly the surprise bill to avoid.
    let needs_vision=request.attachment_ids.iter().any(|id|
        state.store.get(crate::kinds::infrastructure::ATTACHMENT,id)
            .is_some_and(|attachment|attachment["isImage"]==true));
    let origin=state.store.get(crate::kinds::provider::PROVIDER,&primary.id).unwrap_or(Value::Null);
    let room_routes = request
        .session_id
        .as_deref()
        .and_then(|session_id| room_route_keys(state, session_id));
    crate::engine::gateway::ordered_alternatives_for(state, &primary.id, &primary.model)
        .into_iter()
        .filter_map(|mut route| {
            let record=state.store.get(crate::kinds::provider::PROVIDER,&route.id)?;
            crate::engine::gateway::require_streaming(
                &record,&route.model,route.kind!="cli").ok()?;
            route.tool_mode=crate::engine::gateway::negotiate_tool_mode(
                &record,&route.model,&route.tool_mode,!tools.is_empty()).ok()?;
            Some(route)
        })
        .filter(|route| {
            room_routes.as_ref().is_none_or(|allowed| {
                allowed.contains(&format!("{}|{}", route.id, route.model))
            })
        })
        .filter(|route| !fallback_crosses_owner_boundary(primary,route,&origin))
        // Native/API and compat/local models can take over the same turn.
        // A smaller context clips *only tool observations* for that attempt;
        // it does not prevent a local fallback when the tool output is large.
        .filter(|route| {
            route.context_tokens.is_none_or(|tokens| {
                let schema_chars = if route.tool_mode == "compat" {
                    compat_schema_chars
                } else {
                    native_schema_chars
                };
                fixed_chars.saturating_add(schema_chars).saturating_add(512)
                    <= input_char_capacity(tokens, route.max_output_tokens)
            })
        })
        .filter(|route| {
            // An image requires the exact endpoint + selected model to
            // declare vision. Text-only attachments do not trigger this gate.
            state.store.get(crate::kinds::provider::PROVIDER,&route.id).is_some_and(|provider|
                crate::engine::gateway::require_vision(
                    &provider,&route.model,needs_vision).is_ok())
        })
        .map(|route| ProviderRef {
            id: route.id,
            name: route.name,
            base_url: route.base_url,
            api_key: route.api_key,
            model: route.model,
            tool_mode: route.tool_mode,
            reasoning_protocol: route.reasoning_protocol,
            local: route.local,
            context_tokens: route.context_tokens,
            max_output_tokens: route.max_output_tokens,
            requests_per_minute: route.requests_per_minute,
            kind: route.kind,
            account_id: route.account_id,
        })
        .collect()
}

/// Returns the completed response and the route which actually generated it.
/// A private relay preserves streaming to the user while detecting whether any
/// output was emitted before a provider failed.
/// Providers that omit usage during streaming still need a cost signal, so
/// prompt/output characters provide a conservative estimate. The flag stored
/// with the message keeps the estimate distinguishable from exact usage.
fn estimate_usage(messages: &[Value], tools: &[Value], completion: &Completion) -> (u64, u64) {
    (
        super::room_context::input_estimate(messages, tools) as u64,
        super::room_context::estimate(&format!("{}{}",completion.content,completion.reasoning)).max(1) as u64,
    )
}

/// Final provider-wire estimate is returned to the execution journal as well
/// as the provider usage counters. The native/compat transport must not
/// silently fall back to the pre-serialization schema estimate.
fn finalize_usage_estimate(completion:&mut Completion,prompt:u64,output:u64)->u64{
    let total=if completion.usage>0 {completion.usage}
        else{prompt.saturating_add(output)};
    if !completion.usage_exact{
        completion.prompt_tokens=prompt;
        completion.completion_tokens=output;
        completion.usage=total;
    }
    total
}

fn fill_estimated_usage(messages:&[Value],tools:&[Value],completion:&mut Completion){
    if !completion.usage_exact {
        let(prompt,output)=estimate_usage(messages,tools,completion);
        completion.prompt_tokens=prompt;
        completion.completion_tokens=output;
        completion.usage=prompt.saturating_add(output);
        completion.cached_prompt_tokens=None;
    }
}

/// Slow-marking exists so multi-provider rotation stops paying latency on a
/// route that proved unusably slow. A local route is the only brain of a
/// personal workspace: parking it for fifteen minutes kills every room turn,
/// and a cold local GPU (prompt prefill + KV build) is legitimately slow
/// without being unhealthy. Local routes are therefore never marked slow.
fn should_mark_slow(candidate: &ProviderRef, elapsed: std::time::Duration) -> bool {
    // A device relay is the owner's own machine behind a slow link, and the
    // relay deadline is 100 s, so do not park it as an unhealthy cloud route.
    if candidate.local || is_device_relay_model(&candidate.model) { return false; }
    elapsed >= std::time::Duration::from_secs(60)
}

pub(super) async fn stream_completion(
    state: &AppState,
    client: &reqwest::Client,
    provider: &ProviderRef,
    messages: &[Value],
    tools: &[Value],
    request: &TurnRequest,
    session_id: &str,
    tx: &UnboundedSender<Value>,
    allow_fallback: bool,
) -> Result<(Completion, ProviderRef), String> {
    let mut candidates = vec![provider.clone()];
    if allow_fallback {
        candidates.extend(fallback_candidates(state, provider, request, messages, tools).await);
    }
    // Keep normal compat sessions untouched. Translate native tool history
    // only when a turn originally started in native mode and falls back to a
    // compat model (also on later rounds of that same turn).
    let original_mode = request.provider_id.as_deref()
        .and_then(|id| state.store.get(crate::kinds::provider::PROVIDER, id))
        .and_then(|item| crate::engine::gateway::route_from_provider(state, &item, request.model.as_deref()).ok())
        .map(|route| route.tool_mode)
        .unwrap_or_else(|| provider.tool_mode.clone());
    let mut failed = Vec::new();

    for candidate in candidates {
        ensure_not_cancelled(state, session_id)?;
        let (relay, mut relay_rx) = tokio::sync::mpsc::unbounded_channel();
        let candidate_started = std::time::Instant::now();
        let (result, exposed) = {
            let attempt = stream_completion_once(
                state, client, &candidate, messages, tools, request, session_id, &relay,
                candidate.tool_mode == "compat" && original_mode != "compat",
            );
            tokio::pin!(attempt);
            let mut exposed = false;
            let result = loop {
                tokio::select! {
                    biased;
                    event = relay_rx.recv() => {
                        if let Some(event) = event {
                            exposed = true;
                            let _ = tx.send(event);
                        }
                    }
                    complete = &mut attempt => break complete,
                }
            };
            // The model may finish and enqueue its last delta in the same tick.
            // Forward those deltas before deciding whether replay is safe.
            while let Ok(event) = relay_rx.try_recv() {
                exposed = true;
                let _ = tx.send(event);
            }
            (result, exposed)
        };
        // A two-minute answer is not a usable room participant. Remember it
        // so the next round does not pay the same price again.
        if should_mark_slow(&candidate, candidate_started.elapsed()) {
            crate::engine::gateway::mark_slow(&candidate.base_url, &candidate.model);
        }
        match result {
            Ok(completion) => {
                if candidate.id != provider.id {
                    state.store.audit("chat.provider_failover", json!({
                        "sessionId":session_id, "from":provider.id, "to":candidate.id,
                        "model":candidate.model, "previousFailures":failed,
                    }));
                    let _ = tx.send(json!({
                        "type":"provider_failover",
                        "from":provider.id, "to":candidate.id,
                        "model":candidate.model,
                    }));
                }
                return Ok((completion, candidate));
            }
            Err(error) => {
                // No replay after partial visible content or a policy/cancel
                // error. The next provider is only allowed to retry a clean
                // transient failure with zero externally observed output.
                if exposed || !transient_provider_error(&error) || state.is_cancelled(session_id) {
                    return Err(error);
                }
                failed.push(json!({"providerId":candidate.id,"error":error}));
            }
        }
    }
    Err(format!("사용 가능한 제공자가 모두 실패했습니다: {}", json!(failed)))
}

/// Compatibility models consume text protocol rather than OpenAI tool-call
/// message roles. Convert native tool history into ordinary labeled evidence,
/// preserving it across cloud-to-local failover.
async fn stream_completion_once(
    state: &AppState,
    client: &reqwest::Client,
    provider: &ProviderRef,
    messages: &[Value],
    tools: &[Value],
    request: &TurnRequest,
    session_id: &str,
    tx: &UnboundedSender<Value>,
    convert_native_history: bool,
) -> Result<Completion, String> {
    // Every provider uses the same participant state and route binding.
    // Adapters only translate the optional cache hint into their wire schema.
    let instructions=messages.iter().filter(|row|row["role"]=="system")
        .map(|row|anthropic_message_text(&row["content"]))
        .collect::<Vec<_>>().join("\n\n");
    // Tool order is part of the execution contract: compatibility menus may
    // use that priority when their schema budget is limited.
    let ordered_tools=tools.to_vec();
    let mut selected_route=provider.clone();
    if let Some(record)=state.store.get(crate::kinds::provider::PROVIDER,&provider.id){
        crate::engine::gateway::require_streaming(
            &record,&provider.model,provider.kind!="cli")?;
        let needs_vision=request.attachment_ids.iter().any(|id|
            state.store.get(crate::kinds::infrastructure::ATTACHMENT,id)
                .is_some_and(|attachment|attachment["isImage"]==true));
        crate::engine::gateway::require_vision(
            &record,&provider.model,needs_vision)?;
        selected_route.tool_mode=crate::engine::gateway::negotiate_tool_mode(
            &record,&provider.model,&provider.tool_mode,!ordered_tools.is_empty())?;
        if selected_route.tool_mode!=provider.tool_mode {
            state.store.audit("model.capability_tool_mode_negotiated",json!({
                "providerId":provider.id,"model":provider.model,
                "requested":provider.tool_mode,"effective":selected_route.tool_mode,
                "executionSessionId":session_id}));
        }
    }
    let settings=json!({"thinking":request.thinking,"effort":request.reasoning_effort,
        "tools":ordered_tools,"toolMode":selected_route.tool_mode});
    let mut continuity=super::continuity::prepare(state,&selected_route,request,session_id,&instructions,&settings)?;
    let (projected, projection)=super::continuity::project(state,&selected_route,messages,&ordered_tools,session_id,&mut continuity);
    let input=super::room_context::input_estimate(&projected,&ordered_tools) as u64;
    let (budget_call,output)=crate::engine::execution_budget::prepare_call(state,session_id.strip_prefix("__dominion_compact__:").unwrap_or(session_id),
        &provider.id,&provider.model,provider.local,input,provider.max_output_tokens.unwrap_or(8192))?;
    let mut selected=selected_route;
    if output<provider.max_output_tokens.unwrap_or(8192){selected.max_output_tokens=Some(output);}
    let result=stream_completion_once_body(state,client,&selected,&projected,&ordered_tools,
        request,session_id,tx,convert_native_history,&mut continuity).await;
    crate::engine::execution_budget::finish_call(budget_call,result.is_ok(),result.as_ref().err().map(String::as_str))?;
    let mut completion=result?;
    completion.projection=projection;
    completion.continuity=Some(continuity);
    Ok(completion)
}

// Keep bytes until a whole SSE event arrives; network chunks may split a
// Korean UTF-8 character or the CRLF separator at any byte.

#[cfg(test)]
#[path = "provider/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "provider/final_chat_message_tests.rs"]
mod final_chat_message_tests;
#[cfg(test)]
mod fallback_privacy_tests {
    use super::*;
    use crate::{config::Config,db::Store,vault::Vault};
    fn setup()->(AppState,std::path::PathBuf){
        let dir=std::env::temp_dir().join(format!("dominion-fallback-boundary-{}",uuid::Uuid::new_v4()));
        let cfg=Config{port:0,data_dir:dir.clone(),web_dir:dir.join("web"),workspace:dir.clone()};
        let state=AppState::new(cfg.clone(),Store::open(&cfg.db_path()).unwrap(),Vault::open(&cfg.key_path()));
        (state,dir)
    }
    #[tokio::test]
    async fn keyless_local_failure_does_not_export_to_remote_or_credentialed_api(){
        let (state,dir)=setup();
        for (id,url,model) in [
            ("local","http://127.0.0.1:1234/v1","offline"),
            ("another-local","http://127.0.0.1:4321/v1","local"),
            ("remote-free","https://free.example/v1","free"),
            ("remote-keyed","https://paid.example/v1","paid"),
        ]{
            state.store.put(crate::kinds::provider::PROVIDER,&json!({"id":id,"name":id,"baseUrl":url,
                "model":model,"enabled":true,"toolMode":"native"})).unwrap();
        }
        state.save_secret("provider:remote-keyed","secret");
        // The UI can mark a public URL as local for GPU concurrency, but this
        // cannot bypass the actual destination boundary.
        let mut disguised=state.store.get(crate::kinds::provider::PROVIDER,"remote-free").unwrap();
        disguised["local"]=json!(true);
        state.store.put(crate::kinds::provider::PROVIDER,&disguised).unwrap();
        let request=TurnRequest::from_value(&json!({"input":"private note",
            "providerId":"local","toolsEnabled":false})).unwrap();
        let primary=select_provider(&state,&request,&json!({"id":"session"})).unwrap();
        let candidates=fallback_candidates(&state,&primary,&request,&[],&[]).await;
        assert_eq!(candidates.iter().map(|candidate|candidate.id.as_str())
            .collect::<Vec<_>>(),vec!["another-local"]);
        let mut origin=state.store.get(crate::kinds::provider::PROVIDER,"local").unwrap();
        origin["allowRemoteFallback"]=json!(true);
        state.store.put(crate::kinds::provider::PROVIDER,&origin).unwrap();
        let remote=fallback_candidates(&state,&primary,&request,&[],&[]).await;
        assert!(remote.iter().any(|candidate|candidate.id=="remote-free"));
        assert!(!remote.iter().any(|candidate|candidate.id=="remote-keyed"));
        origin["allowCredentialedFallback"]=json!(true);
        state.store.put(crate::kinds::provider::PROVIDER,&origin).unwrap();
        let authorized=fallback_candidates(&state,&primary,&request,&[],&[]).await;
        assert!(authorized.iter().any(|candidate|candidate.id=="remote-keyed"));
        let _=std::fs::remove_dir_all(dir);
    }
    #[tokio::test]
    async fn device_relay_turn_never_substitutes_a_hosted_model(){
        let (state,dir)=setup();
        for (id,url,model) in [
            ("pc-device","https://dominion-cloud.dominion-hushmind.workers.dev/v1","device/ab12cd34ef56/Qwen4-35B-A3B"),
            ("cloud-free","https://free.example/v1","free"),
            ("another-device","https://dominion-cloud.dominion-hushmind.workers.dev/v1","device/99887766/the-other-pc"),
        ]{
            state.store.put(crate::kinds::provider::PROVIDER,&json!({"id":id,"name":id,"baseUrl":url,
                "model":model,"enabled":true,"local":false,"toolMode":"native"})).unwrap();
        }
        state.save_secret("provider:pc-device","session");
        state.save_secret("provider:cloud-free","key");
        let request=TurnRequest::from_value(&json!({"input":"hello",
            "providerId":"pc-device","toolsEnabled":false})).unwrap();
        let primary=select_provider(&state,&request,&json!({"id":"session"})).unwrap();
        assert!(is_device_relay_model(&primary.model));
        let candidates=fallback_candidates(&state,&primary,&request,&[],&[]).await;
        assert!(candidates.is_empty(),
            "a device relay miss must surface its own error, not a hosted model");
        let _=std::fs::remove_dir_all(dir);
    }
    #[test]
    fn only_device_prefixed_models_count_as_relays(){
        assert!(is_device_relay_model("device/ab12cd34ef56/qwen"));
        assert!(is_device_relay_model(" DEVICE/ab12cd34ef56/qwen "));
        assert!(!is_device_relay_model("@cf/meta/llama-3.1-8b-instruct-fast"));
        assert!(!is_device_relay_model("devicelike/model"));
        assert!(!is_device_relay_model(""));
    }
}

#[cfg(test)]
mod indexed_routing_tests {
    use super::*;
    #[test]
    fn long_chat_auto_model_selection_uses_bounded_session_count(){
        let dir=std::env::temp_dir().join(format!("dominion-route-count-{}",uuid::Uuid::new_v4()));
        let cfg=crate::config::Config{port:0,data_dir:dir.clone(),
            web_dir:dir.join("web"),workspace:dir.clone()};
        let state=AppState::new(cfg.clone(),
            crate::db::Store::open(&cfg.db_path()).unwrap(),
            crate::vault::Vault::open(&cfg.key_path()));
        state.store.put(crate::kinds::session::SESSION,&json!({"id":"long-chat"})).unwrap();
        for (id,model,quality) in [("free","basic",0.1),("deep","capable",0.9)] {
            state.store.put(crate::kinds::provider::PROVIDER,&json!({"id":id,"name":id,
                "baseUrl":format!("https://{id}.example/v1"),
                "model":model,"enabled":true,
                "capabilities":{"quality":quality}})).unwrap();
        }
        state.save_secret("provider:deep","paid-provider-token");
        let session=state.store.get(crate::kinds::session::SESSION,"long-chat").unwrap();
        let request=TurnRequest::from_value(&json!({
            "sessionId":"long-chat","input":"안녕","toolsEnabled":false,
        })).unwrap();
        assert_eq!(select_provider(&state,&request,&session).unwrap().id,"free");
        for index in 0..22 {
            state.store.write_message(&json!({
                "session_id":"long-chat","role":"user",
                "content":format!("history {index}"),
            })).unwrap();
        }
        assert_eq!(state.store.message_count("long-chat"),22);
        assert_eq!(select_provider(&state,&request,&session).unwrap().id,"deep");
        let _=std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod cache_accounting_tests {
    use super::*;
    #[test]
    fn provider_cache_counts_are_optional_and_never_invent_zero_hits() {
        assert_eq!(cached_prompt_tokens(&json!({})),None);
        assert_eq!(cached_prompt_tokens(&json!({"prompt_tokens":1200})),None);
        assert_eq!(cached_prompt_tokens(&json!({"cached_tokens":512})),Some(512));
        assert_eq!(cached_prompt_tokens(&json!({"cache_read_input_tokens":256})),Some(256));
        assert_eq!(cached_prompt_tokens(&json!({"prompt_tokens_details":{"cached_tokens":0}})),Some(0));
        assert_eq!(cached_prompt_tokens(&json!({"prompt_tokens_details":{"cached_tokens":1024},
            "cached_tokens":900})),Some(1024));
    }
}

#[cfg(test)]
mod wire_context_admission_tests {
    use super::*;
    #[test]
    fn compat_manual_cannot_overflow_wire_before_http() {
        assert!(validate_wire_context(1388,Some(1024),Some(256)).is_err());
        assert!(validate_wire_context(1857,Some(1024),Some(256)).is_err());
        assert!(validate_wire_context(92,Some(1024),Some(256)).is_ok());
        assert!(validate_wire_context(2000,None,Some(256)).is_ok());
        assert!(validate_wire_context(3072,Some(4096),Some(2048)).is_err(),
            "requested output must not shrink to one quarter of context");
        assert!(validate_wire_context(200_000,Some(262_144),Some(8192)).is_ok());
        assert!(validate_wire_context(2048,Some(4096),None).is_ok(),
            "small routes without output metadata retain their adapter fallback");
    }
    #[test]
    fn wire_fallback_usage_is_returned_to_execution_not_only_gateway_counters(){
        let mut completion=Completion::default();
        assert_eq!(finalize_usage_estimate(&mut completion,1857,45),1902);
        assert_eq!(completion.prompt_tokens,1857);
        assert_eq!(completion.completion_tokens,45);
        assert_eq!(completion.usage,1902);
        assert!(!completion.usage_exact);
        completion.usage_exact=true;
        completion.prompt_tokens=100;
        completion.completion_tokens=20;
        completion.usage=120;
        assert_eq!(finalize_usage_estimate(&mut completion,1857,45),120);
        assert_eq!(completion.prompt_tokens,100);
    }
}

/// Auxiliary summaries reuse native Codex/Anthropic/CLI adapters, but never
/// inherit the main conversation's response chain or tool catalog.
pub(crate) async fn summarize_context(state:&AppState,session:&str,provider_id:&str,model:&str,messages:&[Value],max_output:u64)->Result<(String,u64),String>{
    let request=TurnRequest::from_value(&json!({"input":"대화 요약","directChat":true,"providerId":provider_id,"model":model,"thinking":false}))?;
    let session_record=state.store.get(crate::kinds::session::SESSION,session).ok_or("세션을 찾을 수 없습니다.")?;
    let mut provider=select_provider(state,&request,&session_record)?;
    provider.max_output_tokens=Some(max_output);
    let isolated=format!("__dominion_compact__:{session}");
    let (tx,_rx)=tokio::sync::mpsc::unbounded_channel();
    let completion=tokio::time::timeout(std::time::Duration::from_secs(90),stream_completion_once(state,&reqwest::Client::new(),&provider,messages,&[],&request,&isolated,&tx,false))
        .await.map_err(|_|"대화 요약 응답 시간이 초과됐습니다.")??;
    if matches!(completion.finish_reason.as_deref(),Some("length"|"max_tokens"|"max_output_tokens")){
        return Err("요약이 출력 한도에서 잘려 이전 대화 원문을 보존했습니다.".into());
    }
    if !completion.tool_calls.is_empty(){return Err("요약 중 도구 실행 요청을 거부했습니다.".into());}
    Ok((completion.content,completion.usage))
}
