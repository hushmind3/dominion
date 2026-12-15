//! Provider-owned anthropic responsibilities. The harness and provider selection stay in the parent.
use super::*;

pub(super) fn anthropic_message_text(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.to_string();
    }
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| part["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn push_anthropic_message(out: &mut Vec<Value>, role: &str, mut blocks: Vec<Value>) {
    if blocks.is_empty() {
        return;
    }
    if let Some(last) = out.last_mut() {
        if last["role"].as_str() == Some(role) {
            if let Some(content) = last["content"].as_array_mut() {
                content.append(&mut blocks);
                return;
            }
        }
    }
    out.push(json!({"role": role, "content": blocks}));
}

/// Converts the engine's OpenAI-style transcript into Anthropic message
/// blocks: system is separate, tool results become user tool_result blocks,
/// and assistant tool calls become tool_use blocks.
pub(super) fn anthropic_messages(messages: &[Value]) -> (String, Vec<Value>) {
    let mut system = String::new();
    let mut out: Vec<Value> = Vec::new();
    for message in messages {
        match message["role"].as_str().unwrap_or("user") {
            "system" => {
                let text = anthropic_message_text(&message["content"]);
                if !text.trim().is_empty() {
                    if !system.is_empty() {
                        system.push_str("\n\n");
                    }
                    system.push_str(&text);
                }
            }
            "tool" => {
                let content = anthropic_message_text(&message["content"]);
                push_anthropic_message(
                    &mut out,
                    "user",
                    vec![json!({
                        "type": "tool_result",
                        "tool_use_id": message["tool_call_id"].as_str().unwrap_or(""),
                        "content": content,
                    })],
                );
            }
            "assistant" => {
                let mut blocks = Vec::new();
                let text = anthropic_message_text(&message["content"]);
                if !text.trim().is_empty() {
                    blocks.push(json!({"type": "text", "text": text}));
                }
                for call in message["tool_calls"].as_array().into_iter().flatten() {
                    let function = &call["function"];
                    let name = function["name"].as_str().unwrap_or("tool");
                    let input = function["arguments"]
                        .as_str()
                        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
                        .filter(Value::is_object)
                        .unwrap_or_else(|| json!({}));
                    blocks.push(json!({
                        "type": "tool_use",
                        "id": call["id"].as_str().filter(|id| !id.is_empty())
                            .map(str::to_string)
                            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
                        "name": name,
                        "input": input,
                    }));
                }
                push_anthropic_message(&mut out, "assistant", blocks);
            }
            _ => {
                let text = anthropic_message_text(&message["content"]);
                if !text.trim().is_empty() {
                    push_anthropic_message(&mut out, "user", vec![json!({"type": "text", "text": text})]);
                }
            }
        }
    }
    (system.trim().to_string(), out)
}

pub(super) fn anthropic_tools(tools: &[Value]) -> Vec<Value> {
    tools
        .iter()
        .filter_map(|tool| {
            let function = tool.get("function").unwrap_or(tool);
            let name = function["name"].as_str()?;
            Some(json!({
                "name": name,
                "description": function["description"].as_str().unwrap_or(""),
                "input_schema": function["parameters"].clone(),
            }))
        })
        .collect()
}

/// Codex Responses tool schema. The harness stores OpenAI chat-compatible
/// definitions; the Responses wire format moves `name` and `parameters` to the
/// top level of a `function` tool.

pub(super) async fn stream_anthropic_once(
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
    let reclaimed = fit_tool_context(provider, &mut fitted_messages, tool_schema_chars(tools));
    audit_context_edit(state, session_id, provider, "anthropic", reclaimed);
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
        // Thinking is part of the admitted output, never an allowance added
        // after reserving the shared budget.
        let max_tokens = body["max_tokens"].as_u64().unwrap_or(4096);
        if max_tokens <= 1024 {
            return Err("[model_not_started] 남은 출력 예산으로 Anthropic 추론을 시작할 수 없습니다.".into());
        }
        body["thinking"] = json!({"type": "enabled", "budget_tokens": budget.min(max_tokens - 1)});
    }

    let _permit = crate::engine::gateway::acquire(&provider.base_url, provider.local).await;
    let builder = client
        .post(format!("{}/messages", provider.base_url))
        .header("Content-Type", "application/json")
        .header("x-api-key", &provider.api_key)
        .header("anthropic-version", "2023-06-01");
    let response=super::super::continuity::send(state,provider,builder,&body,continuity,super::super::continuity::CacheWire::Ephemeral).await?;
    if !response.status().is_success() {
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        return Err(http_call_error(&provider.name, status, &text));
    }

    let mut completion = Completion::default();
    let mut calls: Vec<ToolCall> = Vec::new();
    let mut blocks = std::collections::BTreeMap::<usize, (String, String, String)>::new();
    let mut terminated = false;
    let mut text_pending = String::new();
    let mut in_text_tool_call = false;
    let mut input_tokens = 0u64;
    let mut input_reported = false;
    let mut output_reported = false;
    let mut cache_read_tokens = 0u64;
    let mut cache_read_reported = false;
    let mut cache_write_tokens = 0u64;
    let mut cache_write_reported = false;
    let mut output_tokens = 0u64;

    drive_sse_stream(state, session_id, response, |step| {
        let payload = match step {
            SseStep::ChunkEnd => {
                ensure_response_within_limit(&completion, 0)?;
                return Ok(SseFlow::Continue);
            }
            SseStep::Payload(payload) => payload,
        };
        {
            if payload.is_empty() || payload == "[DONE]" {
                return Ok(SseFlow::Continue);
            }
            let piece: Value = serde_json::from_str(&payload)
                .map_err(|_| "Anthropic 스트림 JSON이 올바르지 않습니다.")?;
            match piece["type"].as_str().unwrap_or("") {
                "message_start" => {
                    input_reported=piece["message"]["usage"]["input_tokens"].as_u64().is_some();
                    input_tokens = piece["message"]["usage"]["input_tokens"].as_u64().unwrap_or(0);
                    cache_read_reported = piece["message"]["usage"]["cache_read_input_tokens"].as_u64().is_some();
                    cache_read_tokens = piece["message"]["usage"]["cache_read_input_tokens"].as_u64().unwrap_or(0);
                    cache_write_reported = piece["message"]["usage"]["cache_creation_input_tokens"].as_u64().is_some();
                    cache_write_tokens = piece["message"]["usage"]["cache_creation_input_tokens"].as_u64().unwrap_or(0);
                }
                "content_block_start" => {
                    let content = &piece["content_block"];
                    if content["type"].as_str() == Some("tool_use") {
                        let index = piece["index"].as_u64().unwrap_or(0) as usize;
                        let initial = content["input"]
                            .as_object()
                            .filter(|input| !input.is_empty())
                            .map(|_| content["input"].to_string())
                            .unwrap_or_default();
                        blocks.insert(
                            index,
                            (
                                content["id"].as_str().unwrap_or("").to_string(),
                                content["name"].as_str().unwrap_or("tool").to_string(),
                                initial,
                            ),
                        );
                        mark_first_delta(&mut completion, started);
                    }
                }
                "content_block_delta" => {
                    let delta = &piece["delta"];
                    match delta["type"].as_str().unwrap_or("") {
                        "text_delta" => {
                            let text = delta["text"].as_str().unwrap_or("");
                            if !text.is_empty() {
                                mark_first_delta(&mut completion, started);
                                completion.content.push_str(text);
                                stream_visible_text(tx, text, &mut text_pending, &mut in_text_tool_call);
                            }
                        }
                        "thinking_delta" => {
                            push_reasoning_delta(&mut completion, tx, started,
                                delta["thinking"].as_str().unwrap_or(""));
                        }
                        "input_json_delta" => {
                            let index = piece["index"].as_u64().unwrap_or(0) as usize;
                            if let Some(entry) = blocks.get_mut(&index) {
                                entry.2.push_str(delta["partial_json"].as_str().unwrap_or(""));
                            }
                        }
                        _ => {}
                    }
                }
                "content_block_stop" => {
                    let index = piece["index"].as_u64().unwrap_or(0) as usize;
                    if let Some((id, name, raw)) = blocks.remove(&index) {
                        let arguments = if raw.trim().is_empty() {
                            json!({})
                        } else {
                            serde_json::from_str::<Value>(&raw)
                                .ok()
                                .filter(Value::is_object)
                                .unwrap_or_else(|| json!({}))
                        };
                        calls.push(ToolCall {
                            id: if id.is_empty() { uuid::Uuid::new_v4().to_string() } else { id },
                            name,
                            arguments: arguments.to_string(),
                        });
                    }
                }
                "message_delta" => {
                    output_reported|=piece["usage"]["output_tokens"].as_u64().is_some();
                    output_tokens = piece["usage"]["output_tokens"].as_u64().unwrap_or(output_tokens);
                }
                "message_stop" => {
                    terminated = true;
                    return Ok(SseFlow::Break);
                }
                "error" => {
                    return Err(format!("Anthropic 오류: {}", piece["error"]));
                }
                _ => {}
            }
        }
        Ok(SseFlow::Continue)
    }).await?;
    flush_pending_text(tx, &text_pending, in_text_tool_call);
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
    record_chat_usage(state, provider, session_id, &completion,
        cache_write_reported.then_some(cache_write_tokens));
    Ok(completion)
}

