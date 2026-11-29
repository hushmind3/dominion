//! routing — replaceable provider transport concerns.
use super::*;

pub(crate) const TEXT_TOOL_OPEN: &str = "<tool_call>";
pub(crate) const TEXT_TOOL_CLOSE: &str = "</tool_call>";

/// Chat and native SDK must reject malformed partial Anthropic tool JSON
/// instead of silently converting it into an authorized empty object.
pub(crate) fn parse_anthropic_tool_arguments(partial: &str, initial: &Value) -> Result<Value, String> {
    let value = if partial.trim().is_empty() {
        initial.clone()
    } else {
        serde_json::from_str::<Value>(partial)
            .map_err(|error| format!("Invalid Anthropic streamed tool arguments: {error}"))?
    };
    if !value.is_object() {
        return Err("Anthropic streamed tool arguments must be a JSON object".into());
    }
    Ok(value)
}

/// A broken Codex SSE event is a failed paid model turn, not an ignorable
/// fragment; never infer success from the remaining stream.
pub(crate) fn parse_codex_stream_event(payload: &str) -> Result<Value, String> {
    serde_json::from_str(payload)
        .map_err(|error| format!("Invalid Codex SSE JSON: {error}"))
}

/// Some compatible gateways deliver the complete assistant message in a
/// terminal Chat SSE event instead of delta fragments. Validate typed calls
/// before handing them to the host, and never duplicate earlier deltas.
pub(crate) fn settled_chat_message(message: &Value) -> Result<(Option<String>,Vec<ToolCall>),String> {
    let text=message["content"].as_str().map(str::to_string);
    let mut calls=Vec::new();
    for call in message["tool_calls"].as_array().into_iter().flatten() {
        if calls.len()>=MAX_TOOL_CALLS {
            return Err("Final Chat message exceeds the tool call limit".into());
        }
        let id=call["id"].as_str().filter(|id|!id.is_empty())
            .ok_or("Final Chat tool call has no ID")?;
        let name=call["function"]["name"].as_str().filter(|name|!name.is_empty())
            .ok_or("Final Chat tool call has no name")?;
        let arguments=call["function"]["arguments"].as_str()
            .ok_or("Final Chat tool call has no JSON arguments")?;
        let parsed:Value=serde_json::from_str(arguments)
            .map_err(|e|format!("Invalid final Chat tool arguments: {e}"))?;
        if !parsed.is_object() {
            return Err("Final Chat tool arguments must be a JSON object".into());
        }
        calls.push(ToolCall{id:id.into(),name:name.into(),arguments:arguments.into()});
    }
    Ok((text,calls))
}

pub(crate) fn codex_settled_text(output: &[Value]) -> String {
    let mut text = String::new();
    for item in output {
        if item["type"] != "message" || item["role"] != "assistant" { continue; }
        for part in item["content"].as_array().into_iter().flatten() {
            if matches!(part["type"].as_str(), Some("output_text" | "text")) {
                if let Some(content) = part["text"].as_str() {
                    text.push_str(content);
                }
            }
        }
    }
    text
}

/// Streams visible text while hiding text-protocol tool calls. Small local
/// models emit `<tool_call>...` as ordinary content; without this buffer the
/// user sees the raw JSON before the tool actually runs.
pub(crate) fn stream_visible_text(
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
        .and_then(|id| state.store.get("agent", id));

    let provider_id = request
        .provider_id
        .clone()
        .or_else(|| {
            agent
                .as_ref()
                .and_then(|agent| agent.get("providerId"))
                .and_then(|value| value.as_str())
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
        .or_else(|| {
            if session["roomId"].is_string() {
                return None;
            }
            session
                .get("providerId")
                .and_then(|value| value.as_str())
                .filter(|id| !id.is_empty())
                .map(str::to_string)
        });

    let provider = match provider_id {
        Some(id) => state.store.get("provider", &id),
        None => {
            // Auto mode: no explicit provider/agent/session selection. Pick a
            // deterministic tier from the request instead of the first record.
            let messages = session["id"]
                .as_str()
                .map(|id| state.store.messages(id).len())
                .unwrap_or(0);
            let complexity = crate::engine::router::classify(
                &request.input,
                request.attachment_ids.len(),
                messages,
            );
            crate::engine::router::select_provider(state, complexity)
        }
    };

    let Some(provider) = provider else {
        return Err(
            "선택한 AI 연결을 사용할 수 없습니다. AI 연결에서 서버와 모델 설정을 확인하세요."
                .into(),
        );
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
                    agent["providerId"]
                        .as_str()
                        .is_none_or(|provider_id| provider_id == id)
                })
                .and_then(|agent| agent.get("model"))
                .and_then(|value| value.as_str())
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
        .or_else(|| {
            (session["providerId"].as_str() == Some(id.as_str())
                && session["agentId"].as_str() == request.agent_id.as_deref())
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

    let route = crate::engine::gateway::route_from_provider(state, &provider, Some(&model))?;
    // Capability negotiation happens before provider admission and paid
    // generation. A CLI transport is a complete-result adapter, not SSE.
    if route.kind!="cli" {
        route.capabilities.require_streaming()?;
    }
    if route.tool_mode=="native" && request.tools_enabled
        && request.tools_execution_enabled {
        route.capabilities.require_native_tools()?;
    }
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
        max_output_tokens: route.max_output_tokens,
        requests_per_minute: route.requests_per_minute,
        kind: route.kind,
        account_id: route.account_id,
    })
}


/// 2026 local backends with real server-side prefix reuse, not a generic
/// cache claim. A raw OpenAI-compatible URL can be LM Studio, Ollama or an
/// arbitrary proxy: never attach vendor-specific fields based on localhost.
///
/// The DOMINION-managed llama.cpp runtime is identified by its own host
/// record. External backends require explicit operator configuration; vLLM
/// additionally requires an affirmative cache-enabled setting.
pub(crate) fn local_cache_backend(state:&AppState,provider:&ProviderRef)->Option<&'static str>{
    if !provider.local || provider.kind=="codex"
        || provider.reasoning_protocol=="anthropic" {return None;}
    let record=state.store.get("provider",&provider.id)?;
    if record["enabled"]==false
        || crate::engine::gateway::resolved_base_url(&record)!=provider.base_url {
        return None;
    }
    match record["cacheBackend"].as_str() {
        Some("llama.cpp") if record["kvCacheEnabled"]!=false => Some("llama.cpp"),
        Some("vllm") if record["kvCacheEnabled"]==true => Some("vllm"),
        None if provider.id=="dominion-native"
            && record["description"].as_str()
                .is_some_and(|description|description.starts_with("llama.cpp runtime managed"))
            && record["kvCacheEnabled"]!=false => Some("llama.cpp"),
        _=>None
    }
}

/// Preserve the ENTIRE persona, owner policy and historical evidence on the
/// stateless OpenAI-compatible wire. Only the server is authorized to skip
/// prefix prefill when it has a valid matching KV cache.
