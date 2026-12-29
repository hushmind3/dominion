//! MainTurn model preparation, completion and verification.
use super::*;

// A zero tool budget forbids tools; it must not forbid the model's first answer.
fn tool_budget_exhausted(used: usize, limit: usize) -> bool {
    if limit == 0 { used > 0 } else { used >= limit }
}

fn model_output_allowance(limit: u64, spent: u64, input: u64, output: u64) -> Option<u64> {
    let available=limit.saturating_sub(spent);
    (input<available).then(||output.min(available-input))
}

/// A forced final round (round cap, verified completion, or nearly spent work
/// budget) may exceed the remaining allowance by its own input and one bounded
/// answer. Normal tool rounds never receive that extension.
fn final_round_allowance(force_final: bool, limit: u64, spent: u64, input: u64, output: u64) -> Option<(u64, u64)> {
    if let Some(allowed) = model_output_allowance(limit, spent, input, output) { return Some((limit, allowed)); }
    force_final.then(|| (spent.saturating_add(input).saturating_add(output), output))
}

/// Charge unchanged prepared frames once in the default work allowance.
/// Provider-reported raw/cache/uncached billing is recorded independently.
fn novel_model_input(messages: &[Value], tools: &[Value], previous: &[String], previous_tools: Option<&str>)
    -> (u64,Vec<String>,String) {
    let frames=messages.iter().map(|frame|
        crate::engine::memory::stable_id(&[&frame.to_string()])).collect::<Vec<_>>();
    let common=frames.iter().zip(previous).take_while(|(a,b)|a==b).count();
    let tool_digest=crate::engine::memory::stable_id(&[&json!(tools).to_string()]);
    let new_tools=if previous_tools==Some(tool_digest.as_str()) { &[][..] } else { tools };
    let input=if common==messages.len() && new_tools.is_empty() {0} else {
        crate::engine::chat::room_context::input_estimate(&messages[common..],new_tools) as u64
    };
    (input,frames,tool_digest)
}

pub(super) fn prepare_model<'a>(
        turn: &'a mut MainTurn<'_>,
        ctx: &'a mut Context<'_>,
    ) -> BoxFuture<'a, Result<Vec<Value>, String>> {
        Box::pin(async move {
            turn.apply_owner_directives().await?;
            let metrics = turn.metrics;
            let max_tools = turn.max_tools;
            // The last allowed round is reserved for the answer. A research
            // loop that spent its earlier rounds on tools still reports what it
            // actually found instead of ending at the hard cap with no reply.
            // Tasks with an explicit acceptance contract keep their last round
            // for the work itself; verified reconciliation can close those.
            if ctx.round + 1 >= turn.max_rounds && turn.max_rounds > 1
                && !turn.force_final && turn.acceptance.is_none() {
                turn.force_final = true;
                turn.messages.push(json!({
                    "role": "system",
                    "content": crate::engine::chat::harness_prompts::render(
                        turn.state, "agent.rounds_final", &[]),
                }));
            }
            if turn.operating_tokens>=turn.max_tokens && !turn.force_final {
                if turn.acceptance.is_none() && turn.max_rounds > 1 {
                    turn.force_final = true;
                    turn.messages.push(json!({"role":"system","content":
                        crate::engine::chat::harness_prompts::render(turn.state,"agent.budget_final",&[])}));
                } else {
                    return Err(format!("이번 실행의 신규 작업량 한도({})에 도달했습니다. 대화와 작업 상태는 같은 세션에 보존했습니다.",turn.max_tokens));
                }
            }

            if turn.budget.expired() {
                return Err("실행 시간 제한(10분)을 초과했습니다.".into());
            }
            if turn.state.is_cancelled(turn.session_id)
                || turn.state.cancellation_generation(turn.session_id) != turn.generation
            {
                return Err("실행이 중단되었습니다.".into());
            }
            if turn.started_at.elapsed() > turn.elapsed_limit {
                return Err("실행 시간 제한(10분)을 초과했습니다.".into());
            }
            if tool_budget_exhausted(turn.metrics.lock().unwrap().tool_calls as usize, turn.max_tools) {
                mark_budget_exhausted(turn.state, turn.execution_id);
                return Err(format!("도구 호출 제한({max_tools}회)을 초과했습니다."));
            }
            // DECIDE: an active durable program supplies the next step; otherwise
            // the model decides. Program steps and model steps share this loop,
            // the same tool gateway and the same checkpoint.
            if !turn.program_finished && turn.request.tools_execution_enabled {
                if let Some(policy) = &turn.program_policy {
                    if let Some(program) = policy["parameters"]["program"].as_object() {
                        let program = crate::engine::program::validate(&json!(program))?;
                        restore_program_state(
                            turn.state,
                            turn.task_id,
                            turn.execution_id,
                            &program,
                        )?;
                        let program_messages = run_program(
                            turn.state,
                            turn.tx,
                            &turn.session,
                            &turn.request,
                            turn.session_id,
                            turn.execution_id,
                            &program,
                            metrics,
                            &mut turn.budget,
                            &mut turn.op_seq,
                            turn.generation,
                        )
                        .await?;
                        turn.messages.extend(program_messages);
                        let status = turn
                            .state
                            .store
                            .get(crate::kinds::execution::EXECUTION, turn.execution_id)
                            .and_then(|execution| {
                                execution["programCheckpoint"]["status"]
                                    .as_str()
                                    .map(str::to_string)
                            });
                        turn.program_finished = status.as_deref() == Some("completed");
                    }
                }
            }

            {
                let chars: usize = turn
                    .messages
                    .iter()
                    .filter_map(|message| message["content"].as_str())
                    .map(str::len)
                    .sum();
                if chars > turn.provider.context_tokens.unwrap_or(16_384) as usize * 4 {
                    if !turn.context_overflow {
                        turn.context_overflow = true;
                        if let Some(mut execution) =
                            turn.state.store.get(crate::kinds::execution::EXECUTION, turn.execution_id)
                        {
                            execution["contextOverflow"] = json!(true);
                            turn.state.store.put(crate::kinds::execution::EXECUTION, &execution);
                        }
                    }
                }
            }
            turn.model_round.model_started = std::time::Instant::now();
            turn.model_round.model_offset_ms = turn.turn_started.elapsed().as_millis() as u64;
            turn.model_round.round_tools = if turn.force_final || turn.max_tools == 0 || turn.plain_answer_only {
                Vec::new()
            } else {
                turn.tool_definitions.clone()
            };
            if !turn.model_round.round_tools.is_empty() {
                let tool_schema_budget = turn
                    .provider
                    .context_tokens
                    .map(|tokens| {
                        let reserve = crate::engine::compact::output_reserve(
                            turn.provider.context_tokens,turn.provider.max_output_tokens);
                        ((tokens.saturating_sub(reserve) as usize) * 4 / 2).clamp(4_000, 60_000)
                    })
                    .unwrap_or(60_000);
                turn.model_round.round_tools = trim_tool_definitions(
                    std::mem::take(&mut turn.model_round.round_tools),
                    tool_schema_budget,
                );
            }
            turn.model_round.wire_messages = turn.messages.clone();
            let (mut input,mut prefix,mut tools_digest)=novel_model_input(
                &turn.model_round.wire_messages,&turn.model_round.round_tools,
                &turn.operating_input_prefix,turn.operating_tools_digest.as_deref());
            // Freeze the actual first input once, including program evidence.
            if turn.operating_input_prefix.is_empty() {
                turn.max_tokens=initial_token_budget(input,turn.provider.max_output_tokens,turn.operating_tokens);
            }
            let output_cap=turn.provider.max_output_tokens.unwrap_or(8192);
            if !turn.force_final && model_output_allowance(turn.max_tokens,turn.operating_tokens,input,output_cap).is_none()
                && turn.acceptance.is_none() && turn.max_rounds > 1 {
                // Remaining work allowance cannot hold another tool round: make this an answer-only round.
                turn.force_final = true;
                turn.messages.push(json!({"role":"system","content":
                    crate::engine::chat::harness_prompts::render(turn.state,"agent.budget_final",&[])}));
                turn.model_round.round_tools = Vec::new();
                turn.model_round.wire_messages = turn.messages.clone();
                (input,prefix,tools_digest)=novel_model_input(&turn.model_round.wire_messages,&turn.model_round.round_tools,
                    &turn.operating_input_prefix,turn.operating_tools_digest.as_deref());
            }
            let (token_limit,output_limit)=final_round_allowance(turn.force_final,
                turn.max_tokens,turn.operating_tokens,input,output_cap)
                .ok_or("이번 실행의 신규 작업량 한도에 도달했습니다. 대화와 작업 상태는 같은 세션에 보존했습니다.")?;
            turn.max_tokens=token_limit;
            turn.operating_tokens=turn.operating_tokens.saturating_add(input);
            turn.operating_input_prefix=prefix;
            turn.operating_tools_digest=Some(tools_digest);
            if output_limit<turn.provider.max_output_tokens.unwrap_or(8192) {
                turn.provider.max_output_tokens=Some(output_limit);
            }
            if let Some(mut execution)=turn.state.store.get(crate::kinds::execution::EXECUTION,turn.execution_id) {
                execution["operatingTokenBudget"]=json!(turn.max_tokens);
                execution["operatingWorkTokensEstimated"]=json!(turn.operating_tokens);
                execution["inputContext"]["novelInputTokensEstimate"]=json!(input);
                turn.state.store.put(crate::kinds::execution::EXECUTION,&execution);
            }
            if turn.is_room {
                if let Some(mut execution) = turn.state.store.get(crate::kinds::execution::EXECUTION, turn.execution_id) {
                    execution["inputContext"]["preparedInputTokensEstimate"] =
                        json!(crate::engine::chat::room_context::input_estimate(
                            &turn.model_round.wire_messages,
                            &turn.model_round.round_tools
                        ));
                    execution["inputContext"]["preProviderDigest"] =
                        json!(crate::engine::memory::stable_id(&[
                            &json!({"messages":turn.model_round.wire_messages,"tools":turn.model_round.round_tools})
                                .to_string()
                        ]));
                    turn.state.store.put(crate::kinds::execution::EXECUTION, &execution);
                }
            }
            Ok(turn.model_round.round_tools.clone())
        })
    }

pub(super) fn model<'a>(
        turn: &'a mut MainTurn<'_>,
        ctx: &'a mut Context<'_>,
    ) -> BoxFuture<'a, Result<ProviderReply, String>> {
        Box::pin(async move {
            let round = ctx.round;
            {
                let mut counters = turn.metrics.lock().unwrap();
                counters.model_calls += 1;
                counters.iterations = round as u32 + 1;
            }
            let completion_result = stream_completion(
                turn.state,
                &turn.client,
                &turn.provider,
                &turn.model_round.wire_messages,
                &turn.model_round.round_tools,
                &turn.request,
                turn.session_id,
                turn.tx,
                turn.allow_provider_fallback,
            )
            .await;
            {
                let mut counters = turn.metrics.lock().unwrap();
                counters.model_elapsed_ms += turn.model_round.model_started.elapsed().as_millis() as u64;
                if counters.first_token_ms.is_none() {
                    if let Ok((completion, _effective_provider)) = &completion_result {
                        counters.first_token_ms = completion
                            .first_delta_ms
                            .map(|ms| turn.model_round.model_offset_ms + ms);
                    }
                }
            }

            completion_result
        })
    }

pub(super) fn observe_model<'a>(
        turn: &'a mut MainTurn<'_>,
        _ctx: &'a mut Context<'_>,
        reply: ProviderReply,
    ) -> BoxFuture<'a, Result<ModelDecision, String>> {
        Box::pin(async move {
            let (mut completion, selected_provider) = reply;
            if selected_provider.id != turn.provider.id {
                // The streamed response came from a fallback route; later rounds
                // must continue on that route rather than retrying the dead one.
                if let Some(mut execution) = turn.state.store.get(crate::kinds::execution::EXECUTION, turn.execution_id) {
                    execution["effectiveProviderId"] = json!(selected_provider.id);
                    execution["effectiveModel"] = json!(selected_provider.model);
                    execution["failoverAt"] = json!(chrono::Utc::now().to_rfc3339());
                    turn.state
                        .store
                        .put(crate::kinds::execution::EXECUTION, &execution)
                        .ok_or("대체 모델을 실행 기록에 저장할 수 없습니다.")?;
                }
                if let Some(agent_id) = turn.request.agent_id.as_deref() {
                    crate::engine::router::rotate_agent_route(
                        turn.state,
                        agent_id,
                        &selected_provider.id,
                        &selected_provider.model,
                    );
                }
                turn.provider = selected_provider;
            }

            let has_dsml_call = completion.content.contains("invoke name=\"")
                && completion.content.contains("parameter name=\"");
            if (!turn.request.tools_enabled || !turn.request.tools_execution_enabled)
                && (!completion.tool_calls.is_empty() || has_dsml_call)
            {
                return Err("도구가 비활성인 대화에서 모델이 도구 실행을 요청했습니다.".into());
            }
            turn.metadata["continuity"] = completion.continuity.clone().unwrap_or(Value::Null);
            turn.continuation_projection = completion.projection.take();
            if let Some(mut execution) = turn.state.store.get(crate::kinds::execution::EXECUTION, turn.execution_id) {
                execution["modelContinuity"] = turn.metadata["continuity"].clone();
                if let Some(estimate) =
                    turn.metadata["continuity"]["workingView"]["estimatedInputTokens"].as_u64()
                {
                    execution["inputContext"]["projectedInputTokensEstimate"] = json!(estimate);
                }
                turn.state.store.put(crate::kinds::execution::EXECUTION, &execution);
            }

            if !completion.reasoning.is_empty() {
                turn.final_reasoning.push_str(&completion.reasoning);
            }
            turn.last_reasoning = completion.reasoning.clone();
            // Intermediate preambles are stored with their tool-call message, so
            // the final message keeps only the last substantive answer.
            // Exact provider usage when available; otherwise estimate from the
            // prompt and the streamed output so the UI always shows a number.
            let (call_prompt, call_completion) = if completion.usage_exact {
                (completion.prompt_tokens, completion.completion_tokens)
            } else {
                turn.usage_estimated = true;
                (
                    if completion.prompt_tokens>0 {
                        completion.prompt_tokens
                    } else {
                        turn.metadata["continuity"]["workingView"]["estimatedInputTokens"]
                            .as_u64()
                            .unwrap_or_else(|| {
                                crate::engine::chat::room_context::input_estimate(
                                    &turn.model_round.wire_messages,&turn.model_round.round_tools,
                                ) as u64
                            })
                    },
                    if completion.completion_tokens>0 {
                        completion.completion_tokens
                    } else {
                        crate::engine::chat::room_context::estimate(&format!(
                            "{}{}",completion.content,completion.reasoning
                        )).max(1) as u64
                    },
                )
            };
            turn.prompt_tokens_total += call_prompt;
            turn.completion_tokens_total += call_completion;
            if completion.usage_exact {
                if let Some(cached) = completion.cached_prompt_tokens {
                    turn.cached_prompt_tokens_total = turn
                        .cached_prompt_tokens_total
                        .saturating_add(cached.min(call_prompt));
                } else {
                    turn.cache_reporting_complete = false;
                }
            } else {
                turn.cache_reporting_complete = false;
            }
            let call_total = if completion.usage > 0 {
                completion.usage
            } else {
                call_prompt + call_completion
            };
            turn.total_tokens += call_total;
            turn.operating_tokens=turn.operating_tokens.saturating_add(call_completion);
            if let Some(mut execution) = turn.state.store.get(crate::kinds::execution::EXECUTION, turn.execution_id) {
                    // Attribute each actual provider model call, including
                    // ordinary 1:1 chat, not only group-room speakers.
                    // A missing cache field stays unknown, never a fake zero.
                    let cached = if completion.usage_exact {
                        completion.cached_prompt_tokens.map(|value|value.min(call_prompt))
                    } else { None };
                    let mut calls=execution["inputContext"]["modelCallUsage"]
                        .as_array().cloned().unwrap_or_default();
                    calls.push(json!({
                        "completedCallIndex":calls.len()+1,
                        "providerId":turn.provider.id,"model":turn.provider.model,
                        "promptTokens":completion.usage_exact.then_some(call_prompt),
                        "cachedPromptTokens":cached,
                        "newPromptTokens":cached.map(|value|call_prompt.saturating_sub(value)),
                        "outputTokens":completion.usage_exact.then_some(call_completion),
                        "estimatedPromptTokens":(!completion.usage_exact).then_some(call_prompt),
                        "estimatedOutputTokens":(!completion.usage_exact).then_some(call_completion),
                        "usageExact":completion.usage_exact,
                        "finishReason":completion.finish_reason,
                        "workingView":{
                            "rebaseReason":turn.metadata["continuity"]["workingView"]["rebaseReason"],
                            "reusedFrames":turn.metadata["continuity"]["workingView"]["reusedFrames"],
                            "appendedFrames":turn.metadata["continuity"]["workingView"]["appendedFrames"],
                            "estimatedReusedHistoryTokens":turn.metadata["continuity"]["workingView"]["estimatedReusedHistoryTokens"],
                            "estimatedNewHistoryTokens":turn.metadata["continuity"]["workingView"]["estimatedNewHistoryTokens"]
                        },
                        "incrementalTransport":turn.metadata["continuity"]["incrementalTransport"]
                    }));
                    execution["inputContext"]["modelCallUsage"]=json!(calls);
                    execution["inputContext"]["providerPromptTokens"] =
                        json!(turn.prompt_tokens_total);
                    execution["inputContext"]["providerCachedPromptTokens"] =
                        if turn.cache_reporting_complete {
                            json!(turn.cached_prompt_tokens_total)
                        } else {
                            Value::Null
                        };
                    execution["inputContext"]["providerNewPromptTokens"] =
                        if turn.cache_reporting_complete {
                            json!(turn
                                .prompt_tokens_total
                                .saturating_sub(turn.cached_prompt_tokens_total))
                        } else {
                            Value::Null
                        };
                    execution["inputContext"]["providerOutputTokens"] =
                        json!(turn.completion_tokens_total);
                    execution["operatingWorkTokensEstimated"]=json!(turn.operating_tokens);
                    execution["inputContext"]["providerUsageExact"] = json!(!turn.usage_estimated);
                    execution["lastModelFinishReason"] = json!(completion.finish_reason);
                    turn.state.store.put(crate::kinds::execution::EXECUTION, &execution);
            }
            turn.metrics.lock().unwrap().tokens = turn.total_tokens;
            // Raw/cache/uncached usage remains fully recorded above. Repeated
            // input is excluded only from the default work allowance; explicit
            // token/USD budgets still admit the full provider request cost.

            if turn.owner_changed()? {
                // Cancellation/owner revision wins over a late empty model
                // frame. The charged call is already in the usage ledger.
                turn.state.store.audit(
                    "job.stale_model_reply",
                    json!({"executionId":turn.execution_id,"revision":turn.owner_revision}),
                );
                return Ok(ModelDecision::Continue);
            }
            if let Some(error) = terminal_model_error(&completion) {
                return Err(error.to_string());
            }
            if turn.force_final {
                // The deterministic checks already passed. Ignore any late tool
                // request and let the model produce the final answer.
                completion.tool_calls.clear();
            }

            if has_dsml_call && turn.model_round.round_tools.is_empty() {
                return Err("모델이 이번 턴에 제공되지 않은 도구를 호출하려 했습니다.".into());
            }
            // A text-protocol request (`<tool_call>…`, DSML, fenced JSON) is
            // protocol, not answer text. Remove the block from the visible
            // content in every tool mode, so a call that cannot be executed is
            // never shown to the owner as raw JSON while it is visible in the
            // transcript. Native-mode relays (for example a `device/` model)
            // still emit this form, so the cleanup cannot depend on tool mode.
            let known = turn.model_round
                .round_tools
                .iter()
                .map(tool_name)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .collect::<std::collections::HashSet<_>>();
            let text_calls = crate::engine::chat::protocol::split_text_tool_calls(
                &completion.content,
                &known,
                turn.provider.tool_mode == "native",
            );
            let had_text_block = text_calls.cleaned != completion.content.trim();
            let raw_preview = if had_text_block { completion.content.chars().take(400).collect::<String>() } else { String::new() };
            if had_text_block {
                completion.content = text_calls.cleaned;
            }
            let requested_tool = !text_calls.executable.is_empty()
                || !text_calls.unoffered.is_empty();
            if requested_tool && completion.tool_calls.is_empty() && !turn.force_final {
                if !turn.request.tools_enabled || !turn.request.tools_execution_enabled {
                    return Err("도구가 비활성인 대화에서 모델이 도구 실행을 요청했습니다.".into());
                }
                if !text_calls.unoffered.is_empty() {
                    // The model asked for a tool this round did not offer.
                    // Never run it. When the discovery gateway is available,
                    // give one correction round instead of failing the whole
                    // turn: local models often remember a tool name from
                    // earlier context. A repeated request still fails with
                    // the explicit reason.
                    let names = text_calls.unoffered.join(", ");
                    let discovery = turn.model_round.round_tools.iter().any(|tool|
                        tool.pointer("/function/name").and_then(Value::as_str)
                            == Some(crate::engine::capability::SEARCH))
                        && turn.unoffered_tool_retries < 1;
                    turn.state.store.audit(
                        "chat.text_tool_call_unoffered",
                        json!({"sessionId":turn.session_id,"executionId":turn.execution_id,
                            "tools":text_calls.unoffered,"willRetry":discovery}),
                    );
                    if discovery {
                        turn.unoffered_tool_retries += 1;
                        if !completion.content.trim().is_empty() {
                            turn.messages.push(json!({
                                "role":"assistant","content":completion.content
                            }));
                        }
                        turn.messages.push(json!({
                            "role":"system",
                            "content":format!(
                                "이번 턴에 제공되지 않은 도구를 호출하려 했습니다: {names}. 제공되지 않은 도구는 직접 실행할 수 없습니다. 필요한 기능이면 dominion_tool_search로 먼저 검색해 스키마를 확인한 뒤 dominion_tool_call로 실행하고, 도구가 필요 없으면 지금 가진 정보로 답하십시오."
                            )
                        }));
                        return Ok(ModelDecision::Continue);
                    }
                    return Err(format!(
                        "모델이 이번 턴에 제공되지 않은 도구를 호출하려 했습니다: {names}"
                    ));
                }
                completion.tool_calls = text_calls.executable
                    .into_iter()
                    .map(|(name, arguments)| ToolCall {
                        id: uuid::Uuid::new_v4().to_string(),
                        name,
                        arguments,
                    })
                    .collect();
            } else if had_text_block {
                // Drop unusable tool-call syntax; never leave the owner with a blank reply.
                turn.state.store.audit("chat.text_tool_call_stripped",json!({"sessionId":turn.session_id,"executionId":turn.execution_id,"forceFinal":turn.force_final,"preview":raw_preview}));
                if completion.content.trim().is_empty()&&!turn.force_final {
                    if turn.retry_blank_tool_syntax(){return Ok(ModelDecision::Continue);}
                    return Err("모델이 도구 호출 형식만 반환하고 답변을 비워 두었습니다. 다시 시도해 주세요.".into());
                }
            }

            let decision = if completion.tool_calls.is_empty() {
                ModelDecision::Verify
            } else {
                ModelDecision::Tools
            };
            turn.model_round.completion = Some(completion);
            Ok(decision)
        })
    }

pub(super) fn verify<'a>(turn: &'a mut MainTurn<'_>, ctx: &'a mut Context<'_>) -> BoxFuture<'a, Result<Flow, String>> {
        Box::pin(async move {
            if turn.owner_changed()? {
                return Ok(Flow::Continue);
            }

            let round = ctx.round;
            let completion = turn.model_round.completion.take().ok_or("모델 응답이 없습니다.")?;

            {
                let mut operations = turn
                    .state
                    .store
                    .execution_operations(turn.execution_id)?
                    .into_iter()
                    .filter(|operation| operation["status"].as_str() == Some("completed"))
                    .collect::<Vec<_>>();
                crate::engine::procedure::sort_operations(&mut operations);
                let violations = turn
                    .strategy_candidates
                    .iter()
                    .filter(|strategy| {
                        crate::engine::procedure::applies(strategy, &turn.request.input, None, None)
                    })
                    .filter_map(|strategy| {
                        let result = crate::engine::procedure::evaluate(
                            strategy,
                            &operations,
                            &turn.state.config.workspace,
                        );
                        if result["verified"].as_bool() == Some(true)
                            && result["followed"].as_bool() == Some(false)
                        {
                            Some(json!({
                                "strategyId": strategy["id"],
                                "text": strategy["text"],
                                "authority": strategy["authority"],
                                "violations": result["violations"],
                            }))
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>();
                if !violations.is_empty() {
                    let standing = violations
                        .iter()
                        .any(|violation| violation["authority"].as_str() == Some("standing"));
                    if !turn.force_final && turn.procedure_repairs < turn.max_procedure_repairs {
                        turn.procedure_repairs += 1;
                        let _ = turn.tx.send(json!({
                            "type": "procedure_retry",
                            "violations": violations,
                        }));
                        turn.messages.push(json!({
                            "role":"system",
                            "content": crate::engine::chat::harness_prompts::render(
                                turn.state,
                                "agent.procedure_retry",
                                &[("violations", &serde_json::to_string(&violations).unwrap_or_default())],
                            ),
                        }));
                        return Ok(Flow::Continue);
                    }
                    if standing {
                        return Err(format!(
                            "필수 절차 위반으로 완료할 수 없습니다: {}",
                            serde_json::to_string(&violations).unwrap_or_default()
                        ));
                    }
                }
            }
            turn.final_content = if turn.force_final {
                // Never save a raw tool-call fragment as the answer.
                let (_, cleaned) = parse_text_tool_calls(&completion.content);
                cleaned
            } else {
                completion.content
            };

            // Ordinary-chat evidence gate: a model cannot complete an action
            // request by claiming success without successful tool results.
            if let Some((acceptance_text, checks)) = &turn.acceptance {
                let evidence = turn
                    .reply_to
                    .as_deref()
                    .map(|source| {
                        evidence_for_source(turn.state, turn.session_id, source, turn.execution_id)
                    })
                    .unwrap_or_default();
                let mut gaps =
                    verification::check_acceptance(turn.state, acceptance_text, checks, &evidence);
                let progress = crate::engine::recovery::acceptance_progress(
                    turn.state, turn.execution_id, round, &gaps, &evidence,
                )?;
                let mut next_action = progress["nextAction"]
                    .as_str().unwrap_or("").to_string();
                if !gaps.is_empty() {
                    let can_retry = turn.request.tools_enabled
                        && turn.request.tools_execution_enabled
                        && turn.acceptance_retries < turn.max_acceptance_retries
                        && round + 1 < turn.max_rounds
                        && turn.budget.can_execute_tool();
                    let repair = acceptance_repair(&progress, checks, can_retry);
                    turn.state.store.audit("acceptance.repair_strategy", json!({
                        "executionId":turn.execution_id,"round":round,
                        "strategy":format!("{repair:?}"),"canRetry":can_retry,
                        "stagnantRounds":progress["stagnantRounds"]
                    }));
                    if repair == AcceptanceRepair::Reconcile {
                        return Err(
                            "검증 대상에 결과가 확정되지 않은 외부 변경이 있습니다. \
                             기존 실행의 실제 효과를 먼저 확인·조정해야 하므로 자동 재시도를 중단합니다.".into()
                        );
                    }
                    // Prefer a verifier-derived, receipt-scoped next action.
                    // Pay for independent model review only when there is
                    // actual retry budget and no fresh typed repair frontier.
                    let review = if repair != AcceptanceRepair::Reviewer {
                        None
                    } else {
                        {
                            let mut counters=turn.metrics.lock().unwrap();
                            counters.model_calls+=1;
                            counters.auxiliary_calls+=1;
                        }
                        dominion_algorithms::engine::model_call(
                            &mut ctx.snapshot,
                            ctx.journal,
                            "acceptance_review",
                            review_action(
                                turn.state,
                                &turn.request,
                                acceptance_text,
                                &turn.final_content,
                                &evidence,
                                &gaps,
                                turn.execution_id,
                            ),
                        )
                        .await?
                    };
                    if turn.owner_changed()? {
                        return Ok(Flow::Continue);
                    }
                    if let Some(review) = review {
                        gaps.extend(review.gaps);
                        gaps.sort();
                        gaps.dedup();
                        if let Some(review_action) = review.next_action
                            .filter(|text| !text.trim().is_empty()) {
                            next_action = format!("{}\nReviewer proposal: {}",
                                next_action, review_action);
                            // Only independent reviewer suggestions are
                            // candidates for reusable learning.
                            let scope = crate::engine::memory::MemoryScope::for_session(
                                &turn.state.store,
                                turn.session_id,
                                turn.request.agent_id.as_deref(),
                            );
                            let mut evidence_ids = evidence
                                .iter()
                                .filter_map(|operation| {
                                    operation["id"].as_str().map(str::to_string)
                                })
                                .take(8)
                                .collect::<Vec<_>>();
                            if evidence_ids.is_empty() {
                                evidence_ids.push(turn.execution_id.to_string());
                            }
                            let _ = crate::engine::improve::propose(
                                turn.state,
                                &scope,
                                "strategy",
                                &next_action,
                                &format!("리뷰어가 실패 원인을 분석해 제안: {}", gaps.join("; ")),
                                &evidence_ids,
                                None,
                                "shared",
                            );
                        }
                        turn.state.store.audit(
                            "acceptance.review",
                            json!({
                                "sessionId": turn.session_id,
                                "executionId": turn.execution_id,
                                "gaps": gaps,
                                "nextAction": next_action,
                            }),
                        );
                    }
                    if !turn.request.tools_enabled {
                        return Err(format!(
                            "도구가 비활성 상태라 요청한 작업을 실제로 수행할 수 없습니다: {}",
                            gaps.join("; ")
                        ));
                    }
                    if can_retry {
                        turn.acceptance_retries += 1;
                        let _ = turn.tx.send(json!({
                            "type": "acceptance_retry",
                            "attempt": turn.acceptance_retries,
                            "gaps": gaps,
                            "progress": progress,
                        }));
                        turn.state.store.audit(
                            "acceptance.retry",
                            json!({
                                "sessionId": turn.session_id,
                                "executionId": turn.execution_id,
                                "round": round,
                                "gaps": gaps,
                            }),
                        );
                        let guidance = if next_action.trim().is_empty() {
                            "전략을 바꿔 다시 시도하세요.".to_string()
                        } else {
                            format!("다음 전략: {next_action}")
                        };
                        turn.messages.push(json!({
                            "role": "user",
                            "content": crate::engine::chat::harness_prompts::render(
                                turn.state,
                                "agent.acceptance_retry",
                                &[("gaps", &gaps.join("\n- ")), ("guidance", &guidance)],
                            ),
                        }));
                        return Ok(Flow::Continue);
                    }
                    turn.state.store.audit(
                        "acceptance.failed",
                        json!({
                            "sessionId": turn.session_id,
                            "executionId": turn.execution_id,
                            "gaps": gaps,
                        }),
                    );
                    return Err(format!(
                        "실행 증거가 부족하여 완료하지 못했습니다: {}",
                        gaps.join("; ")
                    ));
                }
                turn.acceptance_passed = true;
                turn.state.store.audit(
                    "acceptance.passed",
                    json!({"sessionId": turn.session_id, "executionId": turn.execution_id, "round": round}),
                );
            }

            return Ok(Flow::Complete);
        })
    }


#[cfg(test)]
mod direct_chat_budget_tests {
    use super::{tool_budget_exhausted,model_output_allowance,novel_model_input,initial_token_budget,final_round_allowance};
    use serde_json::json;

    #[test]
    fn operating_budget_adds_fixed_new_work_without_multiplying_context_capacity() {
        assert_eq!(initial_token_budget(2_000,Some(8_192),0),66_000);
        assert_eq!(initial_token_budget(100_000,Some(8_192),0),164_000);
        assert_eq!(initial_token_budget(100_000,Some(2_048),3_000),167_000);
        assert_eq!(initial_token_budget(2_000,None,0),66_000);
    }

    #[test]
    fn new_work_allowance_stops_new_data_and_output_when_exhausted() {
        assert_eq!(model_output_allowance(164_000,104_000,500,8_192),Some(8_192));
        assert_eq!(model_output_allowance(164_000,104_000,60_000,8_192),None);
        assert_eq!(model_output_allowance(64_000,50_000,10_000,8_192),Some(4_000));
        assert_eq!(model_output_allowance(64_000,64_000,0,8_192),None);
    }

    #[test]
    fn forced_final_round_gets_a_bounded_answer_allowance_after_budget_runs_out() {
        assert_eq!(final_round_allowance(false,64_000,63_000,2_000,8_192),None);
        assert_eq!(final_round_allowance(true,64_000,63_000,2_000,8_192),Some((73_192,8_192)),"final answer uses its own input and one bounded output");
        assert_eq!(final_round_allowance(true,164_000,104_000,500,8_192),Some((164_000,8_192)),"remaining allowance stays normal");
    }

    #[test]
    fn hundred_k_context_can_call_a_tool_then_produce_the_final_answer() {
        let mut messages=vec![json!({"role":"user","content":"x".repeat(400_000)})];
        let (first,prefix,tools)=novel_model_input(&messages,&[],&[],None);
        assert!((100_000..100_100).contains(&first));
        let limit=initial_token_budget(first,Some(8192),0);
        let spent=first+4_000; // First assistant output is charged in full.
        messages.push(json!({"role":"assistant","tool_calls":[{
            "id":"read","type":"function","function":{"name":"workspace_read","arguments":"{}"}
        }]}));
        messages.push(json!({"role":"tool","tool_call_id":"read","content":"y".repeat(2_000)}));
        let (new_data,prefix,tools)=novel_model_input(&messages,&[],&prefix,Some(&tools));
        assert!((500..1000).contains(&new_data),"only the new complete tool exchange is charged");
        assert_eq!(model_output_allowance(limit,spent,new_data,8192),Some(8192),
            "the 100K existing context must not prevent the final model answer");
        let (unchanged,_,_)=novel_model_input(&messages,&[],&prefix,Some(&tools));
        assert_eq!(unchanged,0);
        assert_eq!(model_output_allowance(limit,limit-100,unchanged,8192),Some(100));
        assert_eq!(model_output_allowance(limit,limit,unchanged,8192),None,
            "unchanged inputs cannot create unbounded output allowance");
        messages[0]["content"]=json!("z".repeat(400_000));
        let (changed,_,_)=novel_model_input(&messages,&[],&prefix,Some(&tools));
        assert!(changed>100_000,"a changed old prefix is conservatively charged again");
    }

    #[test]
    fn zero_tool_budget_allows_model_answer_but_never_a_tool_call() {
        assert!(!tool_budget_exhausted(0, 0));
        assert!(tool_budget_exhausted(1, 0));
        assert!(!tool_budget_exhausted(0, 1));
        assert!(tool_budget_exhausted(1, 1));
    }
}
