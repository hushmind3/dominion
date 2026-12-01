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
    let base_key=format!("{}:{}",session_id,
        if plain_mode{"plain"}else{request.agent_id.as_deref().unwrap_or("plain")});
    let mut session_key=session["piSessionKey"].as_str()
        .unwrap_or(&base_key).to_owned();
    let old_pending=state.store.all("job").iter().any(|prior|
        prior["sessionId"]==session_id&&prior["input"]["piSessionKey"]==session_key
        &&prior["nativePi"].is_object()
        &&(prior["nativeInFlight"]==true||prior["status"]=="needs_review"));
    if old_pending{
        if !record_input{
            return Err("Cannot automatically resume uncertain Pi work; owner must submit a new task".into());
        }
        let reset=format!("{base_key}:fresh:{execution_id}");
        let previous=session["piSessionKey"].clone();
        state.store.patch_if("session",session_id,"piSessionKey",&previous,
            &json!({"piSessionKey":reset})).ok_or("Pi session changed during recovery")?;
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
    let (pi_system,pi_dynamic,pi_refs)=if plain_mode{
        let compiled=super::super::plain_context::compile(state,request,session_id);
        (compiled.prompt,compiled.dynamic_context,compiled.memory_refs)
    }else{
        let compiled=super::super::context::system_prompt_with_manifest(
            state,request,session_id,&request.input,None);
        (compiled.prompt,compiled.dynamic_context,compiled.items)
    };

    let job_input=json!({
        "prompt":request.input,"sessionId":session_id,
        "attachmentIds":request.attachment_ids,
        "agentId":if plain_mode{None}else{request.agent_id.as_deref()},
        "providerId":provider,"model":model,
        "toolsEnabled":!plain_mode&&request.tools_enabled,
        "toolsExecutionEnabled":!plain_mode&&request.tools_execution_enabled,
        "piChat":true,"piPlain":plain_mode,"piSessionKey":session_key,"replyToMessageId":reply_to,
        "roomId":session["roomId"],"taskId":task_id,
        "ownerInstructions":request.system_override.as_deref().unwrap_or(""),
        "piSystemPrompt":pi_system,"piDynamicContext":pi_dynamic,
        "piMemoryRefs":pi_refs,
        "requireEvidence":acceptance.is_some(),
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
    {
        let mut current=metrics.lock().unwrap();
        current.model_calls=value["modelCalls"].as_u64().unwrap_or(0) as u32;
        current.tool_calls=value["toolCalls"].as_u64().unwrap_or(0) as u32;
        current.iterations=current.model_calls;
        current.tokens=value["piStats"]["turnTokens"]["total"].as_u64().unwrap_or(0);
    }
    if status!="completed"{
        return Err(value["reason"].as_str().unwrap_or("Pi agent needs review").to_owned());
    }
    let id=format!("native-answer-{execution_id}");
    let message=state.store.message(&id).ok_or("Pi chat answer not stored")?;
    let _=tx.send(json!({"type":"message","message":message}));
    Ok(Some(message))
}
