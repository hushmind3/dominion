//! context budget — replaceable provider transport concerns.
use super::*;

pub(crate) fn apply_local_prefix_cache(body:&mut Value,backend:Option<&str>,
    session_id:&str,agent_id:Option<&str>,shared_room_prefix:bool,
    provider:&ProviderRef)->bool{
    match backend {
        Some("llama.cpp")=>{
            body["cache_prompt"]=json!(true);
            true
        }
        Some("vllm")=>{
            // 2026 vLLM APC supports a per-request cache_salt. Members of
            // the SAME verified room share the same public 4k charter and can
            // reuse its KV blocks; their private persona/speech diverges
            // naturally after that common prefix. Different rooms never
            // share a salt. Private sessions remain speaker-isolated.
            let participant=if shared_room_prefix {""}else{agent_id.unwrap_or("")};
            body["cache_salt"]=json!(crate::engine::memory::stable_id(&[
                "dominion-vllm-prefix-v2",session_id,participant,
                &provider.id,&provider.model,
            ]));
            true
        }
        _=>false
    }
}

pub(crate) fn apply_reasoning_options(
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
        if let Some(effort) = effort {
            if !matches!(protocol, "chat_template" | "qwen") {
                body["reasoning_effort"] = json!(effort);
            }
        }
        if let Some(thinking) = thinking.or_else(|| (effort == Some("none")).then_some(false)) {
            match protocol {
                "chat_template" => {
                    body["chat_template_kwargs"] = json!({"enable_thinking":thinking})
                }
                "qwen" => body["enable_thinking"] = json!(thinking),
                _ => {}
            }
        }
    }
}

/// Fail over only when the first provider could not have begun generation.
/// Zero visible deltas does NOT mean zero billed tokens: a transport can fail
/// after hidden reasoning or tool bytes. Never replay those uncertain calls.
pub(crate) fn transient_provider_error(error: &str) -> bool {
    error.contains(" 연결 설정 실패(요청 전):")
        || error.contains("(HTTP 429")
}

/// Estimated input room for the declared model context, leaving its
/// configured generation capacity reserved. No universal character cap.
pub(crate) fn input_char_capacity(tokens: u64, max_output_tokens: Option<u64>) -> usize {
    let reserved = max_output_tokens.unwrap_or(tokens / 8)
        .min(tokens / 4).max(128).min(tokens);
    (tokens.saturating_sub(reserved) as usize).saturating_mul(4)
}

/// Count the fixed prompt without the bodies of prior tool observations.
/// Those are dynamically reduced for each candidate provider at request time.
pub(crate) fn fixed_prompt_chars(messages: &[Value]) -> usize {
    messages.iter().map(|message| {
        if message["role"] == "tool" {
            let mut envelope = message.clone();
            envelope["content"] = json!("");
            envelope.to_string().chars().count()
        } else {
            message.to_string().chars().count()
        }
    }).sum::<usize>()
}

/// Count serialized JSON string characters (without the surrounding quotes).
/// Escaping matters for structured tool results containing JSON or newlines.
pub(crate) fn normalize_assistant_reasoning(messages: &mut [Value], required: bool) {
    for message in messages {
        if message["role"] != "assistant" {
            continue;
        }
        if required {
            if !message["reasoning_content"].is_string() {
                message["reasoning_content"] = json!("");
            }
        } else if let Some(map) = message.as_object_mut() {
            map.remove("reasoning_content");
        }
    }
}

/// Provider protocols require every assistant tool call to be followed
/// immediately by its tool result. Runtime hints are sometimes inserted as
/// system messages while a round is still executing; move those hints after
/// the completed tool exchange without dropping them.
pub(crate) fn order_tool_exchanges(messages: Vec<Value>) -> Vec<Value> {
    let mut out = Vec::with_capacity(messages.len());
    let mut index = 0;
    while index < messages.len() {
        let message = &messages[index];
        let calls = message["tool_calls"]
            .as_array()
            .filter(|calls| !calls.is_empty());
        if message["role"] != "assistant" || calls.is_none() {
            out.push(message.clone());
            index += 1;
            continue;
        }
        let mut expected = calls
            .unwrap()
            .iter()
            .filter_map(|call| call["id"].as_str().map(str::to_string))
            .collect::<std::collections::BTreeSet<_>>();
        let mut tools = Vec::new();
        let mut hints = Vec::new();
        let mut cursor = index + 1;
        while cursor < messages.len()
            && (messages[cursor]["role"] == "tool" || messages[cursor]["role"] == "system")
        {
            if messages[cursor]["role"] == "tool" {
                if let Some(id) = messages[cursor]["tool_call_id"].as_str() {
                    expected.remove(id);
                }
                tools.push(messages[cursor].clone());
            } else {
                hints.push(messages[cursor].clone());
            }
            cursor += 1;
            if expected.is_empty() {
                break;
            }
        }
        out.push(message.clone());
        out.extend(tools);
        out.extend(hints);
        index = cursor;
    }
    out
}

/// Reflection Beam requires reasoning_content for assistant turns. If an
/// earlier model/legacy record has no original reasoning, keep its *visible
/// evidence* as an explicitly quoted user record, never invent private
/// reasoning and never erase the entire transcript.
pub(crate) fn preserve_reflection_history(messages: Vec<Value>) -> (Vec<Value>, bool) {
    let mut filled = false;
    let mut out = Vec::with_capacity(messages.len());
    for mut message in messages {
        if message["role"] == "assistant"
            && message["reasoning_content"]
                .as_str()
                .is_none_or(|text| text.is_empty())
        {
            // Reflection requires the field on every earlier assistant turn.
            // A space preserves roles, tool IDs and pairing without inventing
            // a private rationale. Real reasoning is never overwritten.
            message["reasoning_content"] = json!(" ");
            filled = true;
        }
        out.push(message);
    }
    (out, filled)
}

pub(crate) fn cached_prompt_tokens(usage: &Value) -> Option<u64> {
    usage.pointer("/prompt_tokens_details/cached_tokens").and_then(Value::as_u64)
        .or_else(|| usage.pointer("/input_tokens_details/cached_tokens").and_then(Value::as_u64))
        .or_else(|| usage["prompt_cache_hit_tokens"].as_u64())
}

pub(crate) fn escaped_content_chars(text: &str) -> usize {
    text.chars().map(|ch| match ch {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{0008}' | '\u{000c}' => 2,
        '\u{0000}'..='\u{001f}' => 6,
        _ => 1,
    }).sum()
}

/// Trim just the provider-visible copy, retaining the newest observations
/// first. All raw results remain in the runtime/DB and are available when
/// a larger context provider takes over a later round.
pub(crate) fn clip_tool_for_provider(text: &str, allowed_encoded_chars: usize) -> String {
    if escaped_content_chars(text) <= allowed_encoded_chars {
        return text.to_owned();
    }
    const NOTICE: &str = "\n… [this model's context is full; see stored execution_operation]";
    let notice_size = escaped_content_chars(NOTICE);
    if allowed_encoded_chars < notice_size {
        return if allowed_encoded_chars > 0 { "…".to_string() } else { String::new() };
    }
    let mut prefix = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        let width = match ch {
            '"' | '\\' | '\n' | '\r' | '\t' | '\u{0008}' | '\u{000c}' => 2,
            '\u{0000}'..='\u{001f}' => 6,
            _ => 1,
        };
        if used.saturating_add(width) > allowed_encoded_chars - notice_size {
            break;
        }
        prefix.push(ch);
        used += width;
    }
    prefix.push_str(NOTICE);
    prefix
}

/// Context editing for long tool-heavy sessions. Only provider-facing copies
/// are changed: execution_operation and durable chat history remain exact.
/// Inspired by 2026 context-editing practice, but uses no added model call.
///
/// Keep recent observations and all writes/errors intact. Older large reads
/// are reduced only near a declared context limit AND when the reduction is
/// large enough to justify losing a prompt-cache prefix.
pub(crate) fn edit_stale_read_context(messages: &mut [Value], capacity: usize, schema_chars: usize, uncached_local: bool) -> usize {
    if capacity < 4096 { return 0; }
    let mut total = fixed_prompt_chars(messages)
        .saturating_add(schema_chars)
        .saturating_add(512);
    total = total.saturating_add(messages.iter()
        .filter(|row| row["role"] == "tool")
        .filter_map(|row| row["content"].as_str())
        .map(escaped_content_chars).sum::<usize>());
    // Cache hits are not an unlimited context budget. A large provider may
    // have 128k+ context, so waiting until 75% full causes old HTML/file
    // dumps to survive dozens of short replies. Retire an oversized *old*
    // read on its own merits while retaining the last three read results,
    // write effects and error diagnostics at their original fidelity.
    let threshold = if uncached_local { 2 } else { 3 };
    let divisor = if uncached_local { 5 } else { 4 };
    let capacity_pressure = total > capacity.saturating_mul(threshold) / divisor;
    let aging_evidence_pressure = !uncached_local && total > 32_000;
    if !capacity_pressure && !aging_evidence_pressure { return 0; }

    // IDs are only unique within their assistant tool batch. Providers may
    // reuse an ID in a later turn: never reclassify an older WRITE as a READ.
    let mut pending = std::collections::HashMap::<String, String>::new();
    let mut names_by_result = std::collections::HashMap::<usize, String>::new();
    for (index, message) in messages.iter().enumerate() {
        match message["role"].as_str() {
            Some("assistant") => {
                pending.clear();
                for call in message["tool_calls"].as_array().into_iter().flatten() {
                    if let (Some(id), Some(name)) = (call["id"].as_str(),
                        call["function"]["name"].as_str().or_else(|| call["name"].as_str())) {
                        pending.insert(id.to_owned(), name.to_owned());
                    }
                }
            }
            Some("tool") => {
                if let Some(id) = message["tool_call_id"].as_str() {
                    if let Some(name) = pending.remove(id) {
                        names_by_result.insert(index, name);
                    }
                }
            }
            Some("user") => pending.clear(),
            _ => {}
        }
    }
    let mut recent = 0usize;
    let mut candidates = Vec::<(usize, String, usize)>::new();
    for (index, message) in messages.iter().enumerate().rev() {
        if message["role"] != "tool" { continue; }
        recent += 1;
        if recent <= 3 { continue; }
        let Some(id) = message["tool_call_id"].as_str() else { continue; };
        let Some(tool) = names_by_result.get(&index) else { continue; };
        if !matches!(tool.as_str(), "workspace_read" | "workspace_read_range"
            | "workspace_list" | "file_read" | "file_list" | "web_search" | "http_fetch") {
            continue;
        }
        let Some(content) = message["content"].as_str() else { continue; };
        let size = escaped_content_chars(content);
        if size < 2400 || content.starts_with("Error:")
            || serde_json::from_str::<Value>(content).ok().is_some_and(|value|
                value.get("error").is_some() || value.get("ok") == Some(&json!(false))) {
            continue;
        }
        let begin: String = content.chars().take(240).collect();
        let end: String = content.chars().rev().take(120).collect::<Vec<_>>()
            .into_iter().rev().collect();
        let compact = format!(
            "[Older {tool} result compacted, call={id}, original_chars={}. \
             Original observation remains in durable execution history; \
             re-read if exact bytes are needed.]\n{begin}\n…\n{end}",
            content.chars().count(),
        );
        let saving = size.saturating_sub(escaped_content_chars(&compact));
        if saving > 1000 { candidates.push((index, compact, saving)); }
    }
    // Do not churn provider cache for tiny observations. Significant stale
    // reads can be retired even at 20%-30% model occupancy; a high-capacity
    // route is not a reason to repeatedly send yesterday's full page HTML.
    let early_bulk_read = aging_evidence_pressure && candidates.iter()
        .any(|(_, _, saving)| *saving >= 8_000);
    if !capacity_pressure && !early_bulk_read { return 0; }
    let minimum = if !capacity_pressure && early_bulk_read { 8_000 }
        else if uncached_local { (capacity / 20).clamp(2_000, 12_000) }
        else { (capacity / 12).clamp(8_000, 24_000) };
    if candidates.iter().map(|(_, _, saving)| saving).sum::<usize>() < minimum {
        return 0;
    }
    // Cacheless local routes pay full prefill on each model call: shrink stale
    // read-only evidence to a tighter target, while keeping the last three
    // observations, mutations and errors untouched. Cache-capable routes
    // retain the existing gentler threshold to preserve stable prefixes.
    // Retire every old oversized observation in early-bulk mode, rather
    // than stopping after one result and carrying the next giant HTML dump
    // into every subsequent request. Recent observations stay untouched.
    let stale_savings=candidates.iter().map(|(_,_,saving)|saving).sum::<usize>();
    candidates.reverse();
    let target = if !capacity_pressure && early_bulk_read {
        total.saturating_sub(stale_savings)
    } else if uncached_local { capacity / 4 }
    else { capacity.saturating_mul(3) / 5 };
    let mut cleared = 0usize;
    for (index, compact, saving) in candidates {
        if total <= target && cleared >= minimum { break; }
        messages[index]["content"] = json!(compact);
        total = total.saturating_sub(saving);
        cleared = cleared.saturating_add(saving);
    }
    cleared
}

/// Prepare a different model's copy from the original, unabridged tool
/// observations. No 6k/20k/80k magic limits or local/cloud distinction.
pub(crate) fn fit_tool_context(provider: &ProviderRef, messages: &mut [Value], schema_chars: usize, uncached_local: bool) -> usize {
    let Some(tokens) = provider.context_tokens else { return 0 };
    let fixed = fixed_prompt_chars(messages)
        .saturating_add(schema_chars)
        .saturating_add(512);
    let capacity = input_char_capacity(tokens, provider.max_output_tokens);
    let reclaimed = edit_stale_read_context(messages, capacity, schema_chars, uncached_local);
    let mut available = capacity.saturating_sub(fixed);
    // Preserve the most recent observation; old tool outputs get the
    // remaining space, with each tool-call ID kept intact.
    for message in messages.iter_mut().rev() {
        if message["role"] != "tool" {
            continue;
        }
        let Some(original) = message["content"].as_str() else { continue };
        let clipped = clip_tool_for_provider(original, available);
        available = available.saturating_sub(escaped_content_chars(&clipped));
        message["content"] = json!(clipped);
    }
    reclaimed
}

pub(crate) fn room_route_keys(state: &AppState, session_id: &str) -> Option<std::collections::HashSet<String>> {
    let session = state.store.get("session", session_id)?;
    let room = state.store.get("room", session["roomId"].as_str()?)?;
    let mut keys = std::collections::HashSet::new();
    for entry in room["models"].as_array().into_iter().flatten() {
        if let (Some(provider), Some(model)) =
            (entry["providerId"].as_str(), entry["model"].as_str())
        {
            keys.insert(format!("{provider}|{model}"));
        }
    }
    if !keys.is_empty() {
        return Some(keys);
    }
    for id in room["agentIds"].as_array()? {
        let Some(agent) = id.as_str().and_then(|id| state.store.get("agent", id)) else {
            continue;
        };
        if let (Some(provider), Some(model)) =
            (agent["providerId"].as_str(), agent["model"].as_str())
        {
            keys.insert(format!("{provider}|{model}"));
        }
    }
    Some(keys)
}

pub(crate) async fn fallback_candidates(
    state: &AppState,
    primary: &ProviderRef,
    request: &TurnRequest,
    messages: &[Value],
    tools: &[Value],
) -> Vec<ProviderRef> {
    let fixed_chars = fixed_prompt_chars(messages);
    let native_schema_chars = tools.iter()
        .map(|tool| tool.to_string().chars().count()).sum::<usize>();
    let compat_schema_chars = if tools.is_empty() {
        0
    } else {
        escaped_content_chars(&super::protocol::tool_manual(state, tools, &request.input).await)
    };
    // A room may only fall back to its own participants' routes. Otherwise a
    // dead free model silently escalates to whatever paid provider happens to
    // rank highest, which is exactly the surprise bill to avoid.
    let room_routes = request
        .session_id
        .as_deref()
        .and_then(|session_id| room_route_keys(state, session_id));
    crate::engine::gateway::ordered_alternatives(state, &primary.id)
        .into_iter()
        .filter(|route| {
            room_routes.as_ref().is_none_or(|allowed| {
                allowed.contains(&format!("{}|{}", route.id, route.model))
            })
        })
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
            if request.attachment_ids.is_empty() {
                return true;
            }
            // Never silently send an image turn to a text-only route.
            state.store.get("provider", &route.id).is_some_and(|item| {
                item["capabilities"]["vision"] == true
                    || item["capabilities"]["images"] == true
            })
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
pub(crate) fn estimate_usage(messages: &[Value], tools: &[Value], completion: &Completion) -> (u64, u64) {
    (
        super::room_context::input_estimate(messages, tools) as u64,
        super::room_context::estimate(&format!("{}{}",completion.content,completion.reasoning)).max(1) as u64,
    )
}

pub(crate) fn fill_estimated_usage(messages:&[Value],tools:&[Value],completion:&mut Completion){
    if !completion.usage_exact {
        let(prompt,output)=estimate_usage(messages,tools,completion);
        completion.prompt_tokens=prompt;
        completion.completion_tokens=output;
        completion.usage=prompt.saturating_add(output);
        completion.cached_prompt_tokens=None;
    }
}

pub(crate) async fn stream_completion(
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
        .and_then(|id| state.store.get("provider", id))
        .and_then(|item| crate::engine::gateway::route_from_provider(state, &item, request.model.as_deref()).ok())
        .map(|route| route.tool_mode)
        .unwrap_or_else(|| provider.tool_mode.clone());
    let mut failed = Vec::new();

    for candidate in candidates {
        if state.is_cancelled(session_id) {
            return Err("실행이 중단되었습니다.".into());
        }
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
        if candidate_started.elapsed() >= std::time::Duration::from_secs(60) {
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
pub(crate) fn compat_messages(messages: &[Value]) -> Vec<Value> {
    messages.iter().map(|message| {
        match message["role"].as_str() {
            Some("tool") => json!({
                "role":"user",
                "content": format!(
                    "Tool observation (tool_call_id={}): {}",
                    message["tool_call_id"].as_str().unwrap_or("unknown"),
                    message["content"].as_str().unwrap_or(""),
                ),
            }),
            Some("assistant") if message["tool_calls"].is_array() => {
                let calls = message["tool_calls"].as_array().unwrap();
                let content = message["content"].as_str().unwrap_or("");
                json!({
                    "role":"assistant",
                    "content": format!(
                        "{content}\nTool requests issued: {}",
                        serde_json::to_string(calls).unwrap_or_default()
                    ),
                })
            }
            _ => message.clone(),
        }
    }).collect()
}
