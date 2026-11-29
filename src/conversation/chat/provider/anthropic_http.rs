//! anthropic http — replaceable provider transport concerns.
use super::*;

pub(crate) async fn stream_anthropic_once(
    state: &AppState,
    client: &reqwest::Client,
    provider: &ProviderRef,
    messages: &[Value],
    tools: &[Value],
    request: &TurnRequest,
    session_id: &str,
    tx: &UnboundedSender<Value>,
    continuity: &mut Value,
) -> Result<Completion, String> {
    let started = std::time::Instant::now();
    let mut fitted_messages = messages.to_vec();
    let schema_chars = tools.iter().map(|tool| tool.to_string().chars().count()).sum();
    let reclaimed = fit_tool_context(provider, &mut fitted_messages, schema_chars,
        provider.local && local_cache_backend(state, provider).is_none());
    if reclaimed > 0 {
        state.store.audit("chat.context_edit_prepared", json!({
            "sessionId":session_id,"providerId":provider.id,"model":provider.model,
            "wire":"anthropic","removedJsonCharsEstimate":reclaimed,
            "billedTokenSavings":Value::Null
        }));
    }
    let (system, provider_messages) = anthropic_messages(&fitted_messages);
    let mut body = json!({
        "model": provider.model,
        "messages": provider_messages,
        "stream": true,
        "max_tokens": provider.max_output_tokens.unwrap_or(4096),
    });
    if !system.is_empty() {
        body["system"] = json!(system);
    }
    let tools = anthropic_tools(tools);
    if !tools.is_empty() {
        body["tools"] = json!(tools);
    }
    let effort = request.reasoning_effort.as_deref();
    if request.thinking == Some(true)
        || (request.thinking != Some(false) && matches!(effort, Some("low" | "medium" | "high")))
    {
        let budget = match effort {
            Some("low") => 1024,
            Some("medium") => 2048,
            _ => 4096,
        };
        body["thinking"] = json!({"type": "enabled", "budget_tokens": budget});
        let max_tokens = body["max_tokens"].as_u64().unwrap_or(4096).max(budget + 1024);
        body["max_tokens"] = json!(max_tokens);
    }

    let _permit = crate::engine::gateway::acquire(&provider.base_url, provider.local).await;
    let builder = client
        .post(format!("{}/messages", provider.base_url))
        .header("Content-Type", "application/json")
        .header("x-api-key", &provider.api_key)
        .header("anthropic-version", "2023-06-01");
    let response=super::continuity::send(state,provider,builder,&body,continuity,super::continuity::CacheWire::Ephemeral).await?;
    if !response.status().is_success() {
        let status = response.status();
        let text=crate::integrations::network::read_bounded_text(
            response,256*1024,"Anthropic response error").await?;
        return Err(format!(
            "{} 호출 실패 (HTTP {status}): {}",
            provider.name,
            text.chars().take(600).collect::<String>()
        ));
    }

    let mut completion = Completion::default();
    let mut calls: Vec<ToolCall> = Vec::new();
    let mut blocks = std::collections::BTreeMap::<usize, (String, String, String, Value)>::new();
    let mut buffer = SseBuffer::default();
    let mut stream = response.bytes_stream();
    let mut terminated = false;
    let mut message_started=false;
    let mut stop_reason:Option<String> = None;
    let mut text_pending = String::new();
    let mut in_text_tool_call = false;
    let mut input_tokens = 0u64;
    let mut input_reported = false;
    let mut output_reported = false;
    let mut cache_read_tokens = 0u64;
    let mut cache_read_reported = false;
    let mut cache_write_tokens = 0u64;
    let mut output_tokens = 0u64;

    'stream: while let Some(chunk) = stream.next().await {
        if state.is_cancelled(session_id) {
            return Err("실행이 중단되었습니다.".into());
        }
        let chunk = chunk.map_err(|error| format!("스트림 오류: {error}"))?;
        buffer.push(&chunk)?;
        while let Some(block) = buffer.pop()? {
            let payload = block
                .lines()
                .filter(|line| line.starts_with("data:"))
                .map(|line| line[5..].trim_start())
                .collect::<Vec<_>>()
                .join("\n");
            if payload.is_empty() || payload == "[DONE]" {
                continue;
            }
            let piece: Value = serde_json::from_str(&payload)
                .map_err(|_| "Anthropic 스트림 JSON이 올바르지 않습니다.")?;
            match piece["type"].as_str().unwrap_or("") {
                "message_start" => {
                    // A model gateway must never splice another generation
                    // into an existing paid turn and combine tool arguments.
                    if message_started {
                        return Err("Duplicate Anthropic message_start in a single turn".into());
                    }
                    message_started=true;
                    input_reported=piece["message"]["usage"]["input_tokens"].as_u64().is_some();
                    input_tokens = piece["message"]["usage"]["input_tokens"].as_u64().unwrap_or(0);
                    cache_read_reported = piece["message"]["usage"]["cache_read_input_tokens"].as_u64().is_some();
                    cache_read_tokens = piece["message"]["usage"]["cache_read_input_tokens"].as_u64().unwrap_or(0);
                    cache_write_tokens = piece["message"]["usage"]["cache_creation_input_tokens"].as_u64().unwrap_or(0);
                }
                "content_block_start" => {
                    let content = &piece["content_block"];
                    if content["type"].as_str() == Some("text") {
                        // Native and Chat must expose a complete initial text
                        // block even if the provider omits text_delta frames.
                        let text=content["text"].as_str().unwrap_or("");
                        if !text.is_empty() {
                            completion.first_delta_ms.get_or_insert(started.elapsed().as_millis() as u64);
                            completion.content.push_str(text);
                            if tools.is_empty(){
                                let _=tx.send(json!({"type":"text","text":text}));
                            }else{
                                stream_visible_text(tx,text,&mut text_pending,&mut in_text_tool_call);
                            }
                        }
                    }
                    if content["type"].as_str() == Some("tool_use") {
                        let index = piece["index"].as_u64().unwrap_or(0) as usize;
                        let initial = content.get("input").cloned().unwrap_or_else(|| json!({}));
                        if !initial.is_object() {
                            return Err("Anthropic tool_use initial arguments are not an object".into());
                        }
                        if blocks.insert(index, (
                            content["id"].as_str().unwrap_or("").to_string(),
                            content["name"].as_str().unwrap_or("").to_string(),
                            String::new(), initial,
                        )).is_some() {
                            return Err("Duplicate Anthropic tool_use block index".into());
                        }
                        if completion.first_delta_ms.is_none() {
                            completion.first_delta_ms = Some(started.elapsed().as_millis() as u64);
                        }
                    }
                }
                "content_block_delta" => {
                    let delta = &piece["delta"];
                    match delta["type"].as_str().unwrap_or("") {
                        "text_delta" => {
                            let text = delta["text"].as_str().unwrap_or("");
                            if !text.is_empty() {
                                if completion.first_delta_ms.is_none() {
                                    completion.first_delta_ms = Some(started.elapsed().as_millis() as u64);
                                }
                                completion.content.push_str(text);
                                if tools.is_empty(){
                                    let _=tx.send(json!({"type":"text","text":text}));
                                }else{
                                    stream_visible_text(tx, text, &mut text_pending, &mut in_text_tool_call);
                                }
                            }
                        }
                        "thinking_delta" => {
                            let text = delta["thinking"].as_str().unwrap_or("");
                            if !text.is_empty() {
                                if completion.first_delta_ms.is_none() {
                                    completion.first_delta_ms = Some(started.elapsed().as_millis() as u64);
                                }
                                completion.reasoning.push_str(text);
                                let _ = tx.send(json!({"type": "reasoning", "text": text}));
                            }
                        }
                        "input_json_delta" => {
                            let index = piece["index"].as_u64()
                                .and_then(|n|usize::try_from(n).ok())
                                .ok_or("Anthropic tool input delta has no valid block index")?;
                            let entry=blocks.get_mut(&index)
                                .ok_or("Anthropic tool input delta has no open tool block")?;
                            let fragment=delta["partial_json"].as_str().unwrap_or("");
                            if entry.2.len().saturating_add(fragment.len())>1024*1024 {
                                return Err("Anthropic tool input exceeds 1 MiB".into());
                            }
                            entry.2.push_str(fragment);
                        }
                        _ => {}
                    }
                }
                "content_block_stop" => {
                    let index = piece["index"].as_u64().unwrap_or(0) as usize;
                    if let Some((id, name, raw, initial)) = blocks.remove(&index) {
                        let arguments = parse_anthropic_tool_arguments(&raw, &initial)?;
                        if id.is_empty() || name.is_empty() {
                            return Err("Anthropic tool_use is missing its call ID or name".into());
                        }
                        calls.push(ToolCall {
                            id,
                            name,
                            arguments: arguments.to_string(),
                        });
                    }
                }
                "message_delta" => {
                    if let Some(reason)=piece["delta"]["stop_reason"].as_str() {
                        crate::engine::native_stream::validate_anthropic_stop_reason(reason)?;
                        if stop_reason.as_deref().is_some_and(|prior|prior!=reason) {
                            return Err("Anthropic stop_reason changed during a model turn".into());
                        }
                        stop_reason=Some(reason.into());
                    }
                    // Message deltas carry cumulative usage. Even zero
                    // reported uncached input tokens must replace the initial
                    // value when the rest of the prompt was cache-read.
                    if let Some(input)=piece["usage"]["input_tokens"].as_u64() {
                        input_reported=true;
                        input_tokens=input;
                    }
                    if let Some(cached)=piece["usage"]["cache_read_input_tokens"].as_u64() {
                        cache_read_reported=true;
                        cache_read_tokens=cached;
                    }
                    if let Some(created)=piece["usage"]["cache_creation_input_tokens"].as_u64() {
                        cache_write_tokens=created;
                    }
                    output_reported|=piece["usage"]["output_tokens"].as_u64().is_some();
                    output_tokens = piece["usage"]["output_tokens"].as_u64().unwrap_or(output_tokens);
                }
                "message_stop" => {
                    if !message_started {
                        return Err("Anthropic message_stop without message_start".into());
                    }
                    if !blocks.is_empty() {
                        return Err("Anthropic message_stop arrived before tool_use block was closed".into());
                    }
                    let reason=stop_reason.as_deref()
                        .ok_or("Anthropic message_stop has no settled stop_reason")?;
                    if (reason=="tool_use")!=(!calls.is_empty()) {
                        return Err("Anthropic stop_reason contradicts streamed tool calls".into());
                    }
                    let mut ids=std::collections::HashSet::new();
                    if calls.iter().any(|call| !ids.insert(call.id.as_str())) {
                        return Err("Anthropic returned duplicate tool call IDs".into());
                    }
                    terminated = true;
                    break 'stream;
                }
                "error" => {
                    return Err(format!("Anthropic 오류: {}", piece["error"]));
                }
                _ => {}
            }
        }
        if completion.content.len() + completion.reasoning.len() > 2_000_000 {
            return Err("모델 응답 크기 제한을 초과했습니다.".into());
        }
    }
    if !in_text_tool_call
        && !text_pending.is_empty()
        && !TEXT_TOOL_OPEN.starts_with(&text_pending)
    {
        let _ = tx.send(json!({"type": "text", "text": text_pending}));
    }
    if !terminated {
        return Err("Anthropic 스트림이 완료 신호 없이 종료되었습니다.".into());
    }
    completion.tool_calls = calls;
    completion.prompt_tokens = input_tokens.saturating_add(cache_read_tokens).saturating_add(cache_write_tokens);
    completion.cached_prompt_tokens = cache_read_reported.then_some(cache_read_tokens);
    completion.completion_tokens = output_tokens;
    completion.usage = completion.prompt_tokens + output_tokens;
    completion.usage_exact = input_reported&&output_reported;
    fill_estimated_usage(messages,&tools,&mut completion);
    crate::engine::gateway::record_usage_tokens_with_cache(
        state,
        &provider.id,
        &provider.model,
        provider.local,
        "chat",
        Some(session_id),
        completion.prompt_tokens,
        completion.completion_tokens,
        completion.usage,
        !completion.usage_exact,
    completion.cached_prompt_tokens,
    );
    Ok(completion)
}

// Keep bytes until a whole SSE event arrives; network chunks may split a
// Korean UTF-8 character or the CRLF separator at any byte.
