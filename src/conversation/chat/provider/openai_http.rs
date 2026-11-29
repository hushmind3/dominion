//! openai http — replaceable provider transport concerns.
use super::*;

pub(crate) async fn stream_completion_once(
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
    let settings=json!({"thinking":request.thinking,"effort":request.reasoning_effort,
        "tools":ordered_tools,"toolMode":provider.tool_mode});
    let mut continuity=super::continuity::prepare(state,provider,request,session_id,&instructions,&settings)?;
    let (projected, projection)=super::continuity::project(state,provider,messages,&ordered_tools,session_id,&mut continuity);
    let mut completion=stream_completion_once_body(state,client,provider,&projected,&ordered_tools,
        request,session_id,tx,convert_native_history,&mut continuity).await?;
    completion.projection=projection;
    completion.continuity=Some(continuity);
    Ok(completion)
}

pub(crate) async fn stream_completion_once_body(
    state:&AppState,client:&reqwest::Client,provider:&ProviderRef,messages:&[Value],tools:&[Value],
    request:&TurnRequest,session_id:&str,tx:&UnboundedSender<Value>,convert_native_history:bool,
    continuity:&mut Value,
) -> Result<Completion,String> {
    // Re-evaluate the exact endpoint at the network boundary: an automatic
    // fallback or model switch cannot bypass the first provider's capability
    // checks. The same Gateway owns negotiation, not each wire adapter.
    if let Some(record)=state.store.get("provider",&provider.id){
        let route=crate::engine::gateway::route_from_provider(
            state,&record,Some(&provider.model))?;
        if provider.kind!="cli"{route.capabilities.require_streaming()?;}
        if !tools.is_empty()&&provider.tool_mode=="native"{
            route.capabilities.require_native_tools()?;
        }
    }
    if provider.kind == "cli" {
        let started=std::time::Instant::now();
        let source=provider.base_url.strip_prefix("cli://").ok_or("CLI 제공자 주소가 올바르지 않습니다.")?;
        let mut projected=messages.to_vec();
        if !tools.is_empty(){
            let manual=super::protocol::tool_manual(state,tools,&request.input).await;
            projected.insert(0,json!({"role":"system","content":manual}));
        }
        let content=crate::engine::cli_model::generate(source,&provider.model,&projected).await?;
        if state.is_cancelled(session_id){return Err("실행이 중단되었습니다.".into());}
        // A direct conversation with no advertised tools is ordinary text:
        // it may quote tool-call syntax as an example and must not treat it
        // as an instruction or hide those bytes from the owner.
        let (calls,visible)=if tools.is_empty(){
            (Vec::new(),content)
        }else{
            super::protocol::parse_text_tool_calls(&content)
        };
        let mut completed=Completion::default();
        completed.content=visible;
        completed.tool_calls=calls.into_iter().map(|(name,arguments)|ToolCall{id:uuid::Uuid::new_v4().to_string(),name,arguments}).collect();
        if !completed.content.is_empty(){let _=tx.send(json!({"type":"text","text":completed.content}));}
        let (prompt_tokens,completion_tokens)=estimate_usage(&projected,&[],&completed);
        completed.prompt_tokens=prompt_tokens;
        completed.completion_tokens=completion_tokens;
        completed.usage=prompt_tokens+completion_tokens;
        completed.first_delta_ms=Some(started.elapsed().as_millis() as u64);
        crate::engine::gateway::record_usage_tokens(state,&provider.id,&provider.model,false,"chat",Some(session_id),
            prompt_tokens,completion_tokens,completed.usage,true);
        return Ok(completed);
    }
    if provider.kind == "codex" {
        return stream_codex_once(
            state, client, provider, messages, tools, request, session_id, tx, continuity,
        )
        .await;
    }
    if provider.reasoning_protocol == "anthropic" {
        return stream_anthropic_once(
            state, client, provider, messages, tools, request, session_id, tx, continuity,
        )
        .await;
    }
    let started = std::time::Instant::now();
    let compatible = provider.tool_mode == "compat";
    let manual = if compatible && !tools.is_empty() {
        Some(super::protocol::tool_manual(state, tools, &request.input).await)
    } else {
        None
    };
    let schema_chars = if let Some(text) = manual.as_deref() {
        escaped_content_chars(text)
    } else {
        tools.iter().map(|tool| tool.to_string().chars().count()).sum::<usize>()
    };
    let mut provider_messages = messages.to_vec();
    let reclaimed = fit_tool_context(provider, &mut provider_messages, schema_chars,
        provider.local && local_cache_backend(state, provider).is_none());
    if reclaimed > 0 {
        state.store.audit("chat.context_edit_prepared", json!({
            "sessionId":session_id,"providerId":provider.id,"model":provider.model,
            "wire":if compatible {"openai-compat"} else {"openai-native"},
            "removedJsonCharsEstimate":reclaimed,
            "billedTokenSavings":Value::Null
        }));
    }
    if convert_native_history {
        provider_messages = compat_messages(&provider_messages);
    }
    if let Some(manual) = manual {
        if let Some(first_system) = provider_messages.iter_mut()
            .find(|message| message["role"] == "system")
        {
            let existing = first_system["content"].as_str().unwrap_or("");
            first_system["content"] = json!(format!("{existing}\n\n{manual}"));
        }
    }
    // DeepSeek and Reflection require `reasoning_content` on every earlier
    // assistant message. Most other OpenAI-compatible endpoints reject
    // unknown fields, so only send it where the provider requires it.
    let reflection_provider = provider.base_url.contains("api.reflection.ai");
    let requires_reasoning_content =
        provider.reasoning_protocol == "deepseek" || reflection_provider;
    provider_messages = order_tool_exchanges(provider_messages);
    normalize_assistant_reasoning(&mut provider_messages, requires_reasoning_content);
    if reflection_provider {
        let (preserved, quoted_legacy) = preserve_reflection_history(provider_messages);
        provider_messages = preserved;
        if quoted_legacy {
            state.store.audit(
                "reflection.history_preserved",
                json!({
                    "sessionId": session_id,
                    "reason": "assistant reasoning missing; sent placeholder to preserve roles and tool pairing",
                }),
            );
        }
    }
    let mut body = json!({
        "model": provider.model,
        "messages": provider_messages,
        "stream": true,
        "stream_options": { "include_usage": true },
    });
    if !compatible && !tools.is_empty() {
        body["tools"] = json!(tools);
    }
    if let Some(limit) = provider.max_output_tokens {
        body["max_tokens"] = json!(limit);
    }
    apply_reasoning_options(
        &mut body,
        &provider.reasoning_protocol,
        request.thinking,
        request.reasoning_effort.as_deref(),
    );

    let local_kv_backend=local_cache_backend(state,provider);
    let shared_room_prefix=state.store.get("session",session_id)
        .is_some_and(|session|session["roomId"].is_string());
    if apply_local_prefix_cache(&mut body,local_kv_backend,session_id,
        request.agent_id.as_deref(),shared_room_prefix,provider) {
        continuity["localPrefixCacheBackend"]=json!(local_kv_backend);
        continuity["localPrefixCacheMode"]=json!("server-side-kv-prefill;full-wire-prompt");
    }

    // The same admission slot is shared with helper (non-streaming) calls, so
    // one local model instance is never asked to run two generations at once.
    crate::engine::gateway::reserve_generation(
        &provider.base_url,
        &provider.model,
        provider.requests_per_minute,
    )?;
    let _permit = crate::engine::gateway::acquire(&provider.base_url, provider.local).await;
    let builder = crate::engine::gateway::benchmark_request(
        client.post(format!("{}/chat/completions", provider.base_url)),
    )
        .header("Content-Type", "application/json")
        .header("Authorization", format!("Bearer {}", provider.api_key));
    let response=super::continuity::send(state,provider,builder,&body,continuity,super::continuity::CacheWire::Key).await?;

    crate::engine::gateway::verify_benchmark_route(&response)?;

    if !response.status().is_success() {
        let status = response.status();
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            crate::engine::gateway::mark_rate_limited(&provider.base_url, &provider.model);
        }
        let text=crate::integrations::network::read_bounded_text(
            response,256*1024,"Provider error").await?;
        let lower = text.to_ascii_lowercase();
        if text.contains("1305") || lower.contains("temporarily overloaded") {
            return Err(format!(
                "{}가 혼잡합니다(1305). 다른 무료 모델을 선택하거나 잠시 후 다시 시도하세요.",
                provider.name
            ));
        }
        if matches!(status.as_u16(), 401 | 403) && provider.base_url.contains("cloudflare") {
            return Err(format!(
                "{} 키가 거부되었습니다. Workers AI 권한이 있는 Cloudflare API 토큰인지 확인하세요.",
                provider.name
            ));
        }
        return Err(format!(
            "{} 호출 실패 (HTTP {status}): {}",
            provider.name,
            text.chars().take(600).collect::<String>()
        ));
    }

    let mut completion = Completion::default();
    let mut calls: Vec<ToolCall> = Vec::new();
    let mut buffer = SseBuffer::default();
    let mut stream = response.bytes_stream();
    let mut terminated = false;
    let mut final_reason: Option<String> = None;
    let mut text_pending = String::new();
    let mut in_text_tool_call = false;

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
            if payload == "[DONE]" {
                terminated = true;
                break 'stream;
            }
            if payload.is_empty() {
                continue;
            }
            let piece: Value = serde_json::from_str(&payload)
                .map_err(|_| "모델 스트림 JSON이 올바르지 않습니다.")?;
            if let Some(error) = piece.get("error") {
                return Err(format!("모델 오류: {error}"));
            }
            if let Some(usage) = piece.get("usage").filter(|value| value.is_object()) {
                completion.cached_prompt_tokens = cached_prompt_tokens(usage);
                let prompt = usage.get("prompt_tokens").and_then(Value::as_u64);
                let generated = usage.get("completion_tokens").and_then(Value::as_u64);
                if let Some(total) = usage.get("total_tokens").and_then(Value::as_u64) {
                    completion.usage = total;
                }
                if let (Some(prompt), Some(generated)) = (prompt, generated) {
                    completion.prompt_tokens = prompt;
                    completion.completion_tokens = generated;
                    if completion.usage == 0 {
                        completion.usage = prompt + generated;
                    }
                    completion.usage_exact = true;
                }
            }
            // 2026 llama.cpp reports actual server-side KV prefix reuse as
            // timings.cache_n, even when an OpenAI-compatible stream omits
            // prompt_tokens_details.cached_tokens. Only trust this vendor
            // extension for a persisted, recognized llama.cpp backend.
            if local_kv_backend == Some("llama.cpp") {
                if let Some(cached) = piece.pointer("/timings/cache_n").and_then(Value::as_u64) {
                    completion.cached_prompt_tokens = Some(cached);
                    if !completion.usage_exact {
                        if let (Some(fresh), Some(generated)) = (
                            piece.pointer("/timings/prompt_n").and_then(Value::as_u64),
                            piece.pointer("/timings/predicted_n").and_then(Value::as_u64),
                        ) {
                            completion.prompt_tokens = fresh.saturating_add(cached);
                            completion.completion_tokens = generated;
                            completion.usage = completion.prompt_tokens.saturating_add(generated);
                            completion.usage_exact = true;
                        }
                    }
                }
            }
            let already_finished = final_reason.is_some();
            if let Some(reason) = piece["choices"][0]["finish_reason"].as_str() {
                if let Some(previous) = final_reason.as_deref() {
                    if previous != reason {
                        return Err("모델 스트림의 종료 이유가 중간에 변경되었습니다.".into());
                    }
                }
                match reason {
                    "stop" | "tool_calls" => {
                        terminated = true;
                        final_reason = Some(reason.to_owned());
                    }
                    "length" => return Err(
                        "모델 응답이 출력 제한으로 잘렸습니다. 미완성 답변은 완료로 저장하지 않습니다.".into()),
                    "content_filter" => return Err(
                        "모델 응답이 콘텐츠 필터로 중단되었습니다.".into()),
                    _ => return Err(format!(
                        "모델 응답이 정상 종료되지 않았습니다 (finish_reason={reason}).")),
                }
            }
            if already_finished {
                let delta = &piece["choices"][0]["delta"];
                if delta["content"].as_str().is_some_and(|text| !text.is_empty())
                    || delta["reasoning_content"].as_str()
                        .is_some_and(|text| !text.is_empty())
                    || delta["reasoning"].as_str()
                        .is_some_and(|text| !text.is_empty())
                    || delta["tool_calls"].as_array()
                        .is_some_and(|tools| !tools.is_empty())
                    || piece["choices"][0].get("message").is_some()
                {
                    return Err("모델이 종료 이후 새로운 응답이나 도구 호출을 보냈습니다.".into());
                }
            }
            // Complete-message-only Chat compatibility, including a final
            // usage-only packet with empty choices. Never append a settled
            // body or tool call a second time after streaming its deltas.
            let live_delta=&piece["choices"][0]["delta"];
            let has_live_delta=live_delta["content"].as_str()
                .is_some_and(|text|!text.is_empty())
                || live_delta["tool_calls"].as_array()
                    .is_some_and(|tools|!tools.is_empty());
            if !has_live_delta {
                if let Some(message)=piece["choices"][0].get("message") {
                    let (text,final_calls)=settled_chat_message(message)?;
                    if completion.content.is_empty() {
                        if let Some(text)=text.filter(|text|!text.is_empty()) {
                            completion.first_delta_ms.get_or_insert(started.elapsed().as_millis() as u64);
                            completion.content.push_str(&text);
                            if tools.is_empty(){
                                let _=tx.send(json!({"type":"text","text":text}));
                            }else{
                                stream_visible_text(tx,&text,&mut text_pending,&mut in_text_tool_call);
                            }
                        }
                    }
                    if calls.is_empty() && !final_calls.is_empty() {
                        completion.first_delta_ms.get_or_insert(started.elapsed().as_millis() as u64);
                        calls=final_calls;
                    }
                }
            }
            let Some(delta) = piece
                .get("choices")
                .and_then(|choices| choices.get(0))
                .and_then(|choice| choice.get("delta"))
            else {
                continue;
            };
            if completion.first_delta_ms.is_none()
                && (delta["content"]
                    .as_str()
                    .is_some_and(|text| !text.is_empty())
                    || delta["reasoning_content"]
                        .as_str()
                        .or_else(|| delta["reasoning"].as_str())
                        .is_some_and(|text| !text.is_empty())
                    || delta["tool_calls"]
                        .as_array()
                        .is_some_and(|calls| !calls.is_empty()))
            {
                completion.first_delta_ms = Some(started.elapsed().as_millis() as u64);
            }

            if let Some(content) = delta.get("content").and_then(|value| value.as_str()) {
                if !content.is_empty() {
                    completion.content.push_str(content);
                    if tools.is_empty(){
                        let _=tx.send(json!({"type":"text","text":content}));
                    }else{
                        stream_visible_text(tx, content, &mut text_pending, &mut in_text_tool_call);
                    }
                }
            }

            let reasoning = delta
                .get("reasoning_content")
                .or_else(|| delta.get("reasoning"))
                .and_then(|value| value.as_str())
                .unwrap_or("");
            if !reasoning.is_empty() {
                completion.reasoning.push_str(reasoning);
                let _ = tx.send(json!({ "type": "reasoning", "text": reasoning }));
            }

            if let Some(tool_calls) = delta.get("tool_calls").and_then(|value| value.as_array()) {
                for call in tool_calls {
                    let index = if let Some(index) = call.get("index").and_then(Value::as_u64) {
                        usize::try_from(index).map_err(|_| "도구 호출 인덱스가 범위를 벗어났습니다.")?
                    } else {
                        // Only a known, unique call ID can restore an indexless
                        // fragment. Array-position guesses can cross-wire writes.
                        let id = call.get("id").and_then(Value::as_str)
                            .filter(|id| !id.is_empty())
                            .ok_or("인덱스 없는 도구 조각에 호출 ID도 없습니다.")?;
                        let matches = calls.iter().enumerate()
                            .filter(|(_, existing)| existing.id == id)
                            .map(|(index, _)| index).collect::<Vec<_>>();
                        if matches.len() != 1 {
                            return Err("인덱스 없는 도구 조각의 호출 대상을 확정할 수 없습니다.".into());
                        }
                        matches[0]
                    };
                    if index >= MAX_TOOL_CALLS {
                        return Err("모델이 너무 많은 도구 호출을 반환했습니다.".into());
                    }
                    while calls.len() <= index {
                        calls.push(ToolCall {
                            id: String::new(),
                            name: String::new(),
                            arguments: String::new(),
                        });
                    }
                    let slot = &mut calls[index];
                    if let Some(id) = call.get("id").and_then(|value| value.as_str()) {
                        if !id.is_empty() {
                            if !slot.id.is_empty() && slot.id != id {
                                return Err("모델 도구 호출 ID가 같은 인덱스에서 바뀌었습니다.".into());
                            }
                            slot.id = id.to_string();
                        }
                    }
                    if let Some(function) = call.get("function") {
                        if let Some(name) = function.get("name").and_then(|value| value.as_str()) {
                            if slot.name != name {
                                slot.name.push_str(name);
                            }
                        }
                        if let Some(arguments) =
                            function.get("arguments").and_then(|value| value.as_str())
                        {
                            slot.arguments.push_str(arguments);
                        }
                    }
                }
            }
        }
        if completion.content.len()
            + completion.reasoning.len()
            + calls.iter().map(|call| call.arguments.len()).sum::<usize>()
            > 2_000_000
        {
            return Err("모델 응답 크기 제한을 초과했습니다.".into());
        }
    }
    // Flush text held for a possible tag, unless it is a dangling prefix.
    if !in_text_tool_call
        && !text_pending.is_empty()
        && !TEXT_TOOL_OPEN.starts_with(&text_pending)
    {
        let _ = tx.send(json!({ "type": "text", "text": text_pending }));
    }
    if !terminated || final_reason.is_none() {
        return Err("모델 스트림이 정상 완료 신호 없이 종료되었습니다.".into());
    }
    if (final_reason.as_deref() == Some("tool_calls")) != !calls.is_empty() {
        return Err("모델 스트림 종료 이유와 도구 호출이 일치하지 않습니다.".into());
    }
    let mut seen_call_ids = std::collections::HashSet::new();
    for call in &calls {
        if call.id.is_empty() || call.name.is_empty() || call.arguments.is_empty() {
            return Err("모델 도구 호출의 ID·이름·인수가 완성되지 않았습니다.".into());
        }
        if !seen_call_ids.insert(call.id.as_str()) {
            return Err("모델이 중복된 도구 호출 ID를 반환했습니다.".into());
        }
        let args: Value = serde_json::from_str(&call.arguments)
            .map_err(|_| "모델이 완성되지 않은 도구 인수를 반환했습니다.")?;
        if !args.is_object() {
            return Err("모델 도구 인수는 JSON 객체여야 합니다.".into());
        }
    }
    completion.tool_calls = calls;

    let (prompt_tokens, completion_tokens) = if completion.usage_exact {
        (completion.prompt_tokens, completion.completion_tokens)
    } else {
        estimate_usage(&provider_messages, if compatible { &[] } else { tools }, &completion)
    };
    let total_tokens = if completion.usage > 0 {
        completion.usage
    } else {
        prompt_tokens + completion_tokens
    };
    crate::engine::gateway::record_usage_tokens_with_cache(
        state,
        &provider.id,
        &provider.model,
        provider.local,
        "chat",
        Some(session_id),
        prompt_tokens,
        completion_tokens,
        total_tokens,
        !completion.usage_exact,
    completion.cached_prompt_tokens,
    );
    Ok(completion)
}
