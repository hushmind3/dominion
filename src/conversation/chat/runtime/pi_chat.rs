//! Pi SDK owns all model, context and tool-call iteration for Chat and Room.
//! DOMINION retains the owner-message contract, approvals, events and task IDs.
use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) async fn run(
    state:&AppState,request:&TurnRequest,tx:&UnboundedSender<Value>,
    session_id:&str,metrics:&std::sync::Mutex<Metrics>,execution_id:&str,
    task_id:&str,record_input:bool,source_message_id:Option<&str>,plain_mode:bool,
)->Result<Option<Value>,String>{
    // A new chat turn must not continue a Pi session with unobserved paid
    // generation or host effects from an earlier crashed invocation.
    if state.store.all("job").iter().any(|prior|
        prior["sessionId"]==session_id&&prior["nativePi"].is_object()
        &&(prior["nativeInFlight"]==true||prior["status"]=="needs_review")){
        return Err("An earlier Pi session has uncertain model/tool work; inspect its receipts before continuing".into());
    }
    if state.store.session_execution_operations(session_id)?.iter().any(|op|
        op["outcomeUnknown"]==true){
        return Err("A previous chat effect has an uncertain outcome; reconciliation is required".into());
    }
    let session=state.store.get("session",session_id).ok_or("Chat session missing")?;
    let (reply_to,acceptance)=input_contract::prepare_input_and_acceptance(
        state,request,&session,session_id,task_id,execution_id,
        record_input,source_message_id)?;
    if !request.attachment_ids.is_empty(){
        return Err("Pi chat attachment conversion is not available in this build".into());
    }
    let provider=request.provider_id.as_deref().unwrap_or("");
    let model=request.model.as_deref().unwrap_or("");
    let session_key=format!("{}:{}",session_id,request.agent_id.as_deref().unwrap_or("plain"));
    let job_input=json!({
        "prompt":request.input,"sessionId":session_id,
        "agentId":if plain_mode{None}else{request.agent_id.as_deref()},
        "providerId":provider,"model":model,
        "toolsEnabled":!plain_mode&&request.tools_enabled,
        "toolsExecutionEnabled":!plain_mode&&request.tools_execution_enabled,
        "piChat":true,"piSessionKey":session_key,"replyToMessageId":reply_to,
        "roomId":session["roomId"],"taskId":task_id,
        "ownerInstructions":request.system_override.as_deref().unwrap_or(""),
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
