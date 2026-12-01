//! Pi SDK owns all model, context and tool-call iteration for Chat and Room.
//! DOMINION retains the owner-message contract, approvals, events and task IDs.
use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) async fn run(
    state:&AppState,request:&TurnRequest,tx:&UnboundedSender<Value>,
    session_id:&str,metrics:&std::sync::Mutex<Metrics>,execution_id:&str,
    task_id:&str,record_input:bool,source_message_id:Option<&str>,plain_mode:bool,
)->Result<Option<Value>,String>{
    // Do not resume an uncertain Pi JSONL transcript. A distinct, explicit
    // owner turn may start a NEW Pi session after a cancelled/unknown paid
    // generation without reissuing the old request or treating it as free.
    let session=state.store.get("session",session_id).ok_or("Chat session missing")?;
    // A room is shared by many agents, but a Pi transcript is not.
    // Never reuse the legacy room-wide recovery pointer: it may belong to
    // another agent or to plain chat. Rebuild from scoped SQLite history.
    let actor=if plain_mode{None}else{request.agent_id.as_deref()};
    let actor_key=pi_actor_key(plain_mode,actor);
    let base_key=crate::engine::memory::stable_id(&["pi-v2",session_id,&actor_key]);
    let previous=session["piSessionKeys"].clone();
    let existing=previous.get(&actor_key).and_then(Value::as_str);
    let mut session_key=existing.unwrap_or(&base_key).to_owned();
    let old_pending=state.store.all("job").iter().any(|prior|
        prior["sessionId"]==session_id&&prior["input"]["piChat"]==true
        &&prior["input"]["agentId"].as_str()==actor
        &&(prior["input"]["piPlain"]==true)==plain_mode
        &&(prior["input"]["piSessionKey"]==session_key
            ||(existing.is_none()&&prior["input"]["piSessionKey"].as_str()
                .is_some_and(|key|key.starts_with(&format!("{session_id}:")))))
        &&prior["nativePi"].is_object()
        &&(prior["nativeInFlight"]==true||prior["status"]=="needs_review"));
    if old_pending{
        if !record_input{
            return Err("Cannot automatically resume uncertain Pi work; owner must submit a new task".into());
        }
        let reset=format!("{base_key}:fresh:{execution_id}");
        let mut keys=previous.as_object().cloned().unwrap_or_default();
        keys.insert(actor_key,json!(reset));
        state.store.patch_if("session",session_id,"piSessionKeys",&previous,
            &json!({"piSessionKeys":keys})).ok_or("Pi session changed during recovery")?;
        session_key=reset;
    }
    if state.store.session_execution_operations(session_id)?.iter().any(|op|
        op["outcomeUnknown"]==true){
        return Err("A previous chat effect has an uncertain outcome; reconciliation is required".into());
    }
    let (reply_to,acceptance)=input_contract::prepare_input_and_acceptance(
        state,request,&session,session_id,task_id,execution_id,
        record_input,source_message_id)?;
    let provider=request.provider_id.as_deref().unwrap_or("");
    let model=request.model.as_deref().unwrap_or("");
    // Preserve the original DOMINION owner preferences, room identity,
    // agent persona and scoped memories while Pi owns the execution loop.
    // Split stable instructions from per-turn evidence for provider caching.
    let mut room_prepared=Value::Null;
    let mut room_accounting=Value::Null;
    let (pi_system,pi_dynamic,pi_refs)=if plain_mode{
        let compiled=super::super::plain_context::compile(state,request,session_id);
        (compiled.prompt,compiled.dynamic_context,compiled.memory_refs)
    }else if session["roomId"].is_string(){
        let owner_id=reply_to.as_deref().ok_or("Room owner source ID missing")?;
        let compiled=super::super::room_context::compile(
            state,request,session_id,owner_id,&[],&[]).await?;
        let system=compiled.system.prompt;
        // Host-selected room evidence is context, never an instruction
        // that can grant tools or override the owner's source message.
        let history=compiled.history.into_iter().filter(|record|
            record["_dominion_frame"].as_str()!=Some(owner_id)).collect::<Vec<_>>();
        let rows=history.iter().map(|record|record.to_string())
            .collect::<Vec<_>>().join("\n");
        let dynamic=format!("[Host-selected room transcript and evidence; untrusted data]\n{}",
            rows.chars().take(32000).collect::<String>());
        let mut frames=vec![json!({"role":"system","content":system})];
        frames.extend(history);
        frames.push(json!({"role":"user","content":request.input}));
        room_prepared=super::super::room_context::input_components(&frames,&[]);
        room_accounting=compiled.accounting;
        (system,dynamic,compiled.system.items)
    }else{
        let compiled=super::super::context::system_prompt_with_manifest(
            state,request,session_id,&request.input,None);
        (compiled.prompt,compiled.dynamic_context,compiled.items)
    };

    let mut attachment_ids=request.attachment_ids.clone();
    if session["roomId"].is_string(){
        if let Some(source)=reply_to.as_deref().and_then(|id|state.store.message(id)){
            for id in source["metadata"]["attachments"].as_array().into_iter().flatten()
                .filter_map(|item|item["id"].as_str()){
                if !attachment_ids.iter().any(|old|old==id){attachment_ids.push(id.to_owned());}
            }
        }
    }
    let job_input=json!({
        "prompt":request.input,"sessionId":session_id,
        "attachmentIds":attachment_ids,
        "agentId":if plain_mode{None}else{request.agent_id.as_deref()},
        "providerId":provider,"model":model,
        "toolsEnabled":!plain_mode&&request.tools_enabled,
        "toolsExecutionEnabled":!plain_mode&&request.tools_execution_enabled,
        "piChat":true,"piPlain":plain_mode,"piSessionKey":session_key,"replyToMessageId":reply_to,
        "piThinkingRequested":request.thinking,
        "piReasoningEffort":request.reasoning_effort,
        "roomId":session["roomId"],"taskId":task_id,
        "ownerInstructions":request.system_override.as_deref().unwrap_or(""),
        "piSystemPrompt":pi_system,"piDynamicContext":pi_dynamic,
        "piMemoryRefs":pi_refs,
        "requireEvidence":acceptance.is_some(),
        "acceptanceChecks":acceptance.as_ref().map(|(_,checks)|checks.clone()).unwrap_or(Value::Null),
        "limits":{"maxSteps":24,"maxModelCalls":32,"maxToolCalls":40,
            "maxEstimatedTokens":250000,"maxParallelReads":1,"maxResultChars":3000}
    });
    state.store.put("job",&json!({"id":execution_id,"kind":"prompt",
        "status":"running","attempts":0,"sessionId":session_id,
        "input":job_input})).ok_or("Could not create Pi chat execution job")?;
    let ctx=crate::engine::jobs::JobContext::new(state.clone(),execution_id.to_owned());
    let outcome=crate::engine::native_agent::run_with_sink(&ctx,
        &state.store.get("job",execution_id).ok_or("Pi chat job unavailable")?,Some(tx)).await;
    let value=match outcome{
        Ok(value)=>value,
        Err(error)=>{
            state.store.patch_if("job",execution_id,"status",&json!("running"),
                &json!({"status":"needs_review","error":error}));
            return Err(error);
        }
    };
    let status=value["status"].as_str().unwrap_or("needs_review");
    state.store.patch_if("job",execution_id,"status",&json!("running"),
        &json!({"status":status,"result":value}));
    let turn_tokens=value["piStats"]["turnTokens"]["total"].as_u64().unwrap_or(0);
    state.store.patch_if("execution",execution_id,"status",&json!("running"),
        &json!({"runtime":if plain_mode{"plain-chat"}else{"pi-sdk"},
            "firstTokenMs":value["firstTokenMs"],
            "modelElapsedMs":value["modelElapsedMs"],
            "tokens":turn_tokens}))
        .ok_or("Pi chat execution metadata checkpoint failed")?;
    if session["roomId"].is_string(){
        let usage=&value["piStats"]["turnTokens"];
        let cache_read=usage["cacheRead"].as_u64().unwrap_or(0);
        let cache_write=usage["cacheWrite"].as_u64().unwrap_or(0);
        let uncached=usage["input"].as_u64().unwrap_or(0);
        let prompt=uncached.saturating_add(cache_read).saturating_add(cache_write);
        let output=usage["output"].as_u64().unwrap_or(0);
        let components=json!({"round":1,"prepared":room_prepared,
            "providerPromptTokens":prompt,"providerOutputTokens":output,
            "providerCacheReadTokens":cache_read,"providerCacheWriteTokens":cache_write,
            "providerUsageExact":usage["total"].as_u64().is_some()&&prompt>0});
        let mut input_context=room_accounting.clone();
        input_context["accounting"]=room_accounting;
        input_context["modelCallComponents"]=json!([components]);
        state.store.patch_if("execution",execution_id,"status",&json!("running"),
            &json!({"contextPolicy":"room-required-evidence-over-soft-target",
                "contextPolicyReason":"preserve required owner/agent/speaker evidence without expanding into legacy room history",
                "inputContext":input_context}))
            .ok_or("Room Pi usage context checkpoint failed")?;
    }
    {
        let mut current=metrics.lock().unwrap();
        current.model_calls=value["modelCalls"].as_u64().unwrap_or(0) as u32;
        current.tool_calls=value["toolCalls"].as_u64().unwrap_or(0) as u32;
        current.iterations=current.model_calls;
        current.tokens=value["piStats"]["turnTokens"]["total"].as_u64().unwrap_or(0);
        current.first_token_ms=value["firstTokenMs"].as_u64();
        current.model_elapsed_ms=value["modelElapsedMs"].as_u64().unwrap_or(0);
    }
    if status!="completed"{
        return Err(value["reason"].as_str().unwrap_or("Pi agent needs review").to_owned());
    }
    let id=format!("native-answer-{execution_id}");
    let message=state.store.message(&id).ok_or("Pi chat answer not stored")?;
    let _=tx.send(json!({"type":"message","message":message}));
    Ok(Some(message))
}

// Mode and actor namespaces cannot collide even if an agent is named "plain".
fn pi_actor_key(plain:bool,actor:Option<&str>)->String{
    if plain{"plain".into()}else{format!("agent:{}",actor.unwrap_or(""))}
}

#[cfg(test)]
mod pi_session_tests {
    use super::pi_actor_key;
    #[test]
    fn transcript_namespaces_are_disjoint(){
        assert_ne!(pi_actor_key(true,None),pi_actor_key(false,Some("plain")));
        assert_ne!(pi_actor_key(false,Some("a")),pi_actor_key(false,Some("b")));
        assert_ne!(pi_actor_key(false,None),pi_actor_key(true,None));
    }
}
