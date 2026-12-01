//! Manual compaction API adapter. Pi Durable alone selects, summarizes and
//! commits the context checkpoint. Historical DOMINION records are retained.
use crate::{state::AppState,engine::jobs::JobContext};
use serde_json::{json,Value};

pub async fn run(state:&AppState,session_id:&str,provider_id:&str,model:&str)->Result<Value,String>{
    let session=state.store.get("session",session_id).ok_or("세션을 찾을 수 없습니다.")?;
    if provider_id.is_empty()||model.is_empty(){
        return Err("컨텍스트 압축에는 연결된 모델이 필요합니다.".into());
    }
    if session["roomId"].is_string()||session["channelContext"].is_object(){
        return Err("공유 대화는 해당 대화의 작업에서 관리해야 합니다.".into());
    }
    if state.store.session_execution_operations(session_id)?.iter().any(|op|op["outcomeUnknown"]==true){
        return Err("Previous external effect needs review before compaction".into());
    }
    let plain=session["mode"]=="chat"||session["agentId"].is_null();
    let actor=if plain{None}else{session["agentId"].as_str()};
    let actor_key=if plain{"plain".into()}else{format!("agent:{}",actor.unwrap_or(""))};
    let base=crate::engine::memory::stable_id(&["pi-v2",session_id,&actor_key]);
    let key=session["piSessionKeys"].get(&actor_key).and_then(Value::as_str).unwrap_or(&base);
    let id=uuid::Uuid::new_v4().to_string();
    let job=json!({"id":id,"kind":"prompt","status":"running","attempts":0,
        "sessionId":session_id,"input":{"prompt":"Compact this conversation",
            "sessionId":session_id,"providerId":provider_id,"model":model,"agentId":actor,
            "piChat":true,"piPlain":plain,"piCompact":true,"piSessionKey":key,
            "piThinkingRequested":false,"toolsEnabled":false,"toolsExecutionEnabled":false,
            "requireEvidence":false,"limits":{"maxSteps":1,"maxModelCalls":1,"maxToolCalls":1,
                "maxEstimatedTokens":250000,"maxParallelReads":1,"maxResultChars":3000}}});
    state.store.put_if_absent("execution",&json!({"id":id,"status":"running",
        "sessionId":session_id,"runtime":"pi-durable-1.7.0","task":"compact",
        "startedAt":chrono::Utc::now().to_rfc3339()}))
        .ok_or("Cannot admit Pi compaction")?;
    if state.store.put_if_absent("job",&job).is_none(){
        state.store.patch_if("execution",&id,"status",&json!("running"),&json!({"status":"failed"}));
        return Err("Cannot create Pi compaction job".into());
    }
    let context=JobContext::new(state.clone(),id.clone());
    let result=crate::host::execution::pi_agent::run(&context,&job).await;
    let (status,error)=match &result{
        Ok(value)=>(value["status"].as_str().unwrap_or("needs_review"),value["reason"].clone()),
        Err(error)=>("needs_review",json!(error)),
    };
    state.store.patch_if("execution",&id,"status",&json!("running"),&json!({
        "status":status,"reason":error,"finishedAt":chrono::Utc::now().to_rfc3339()}));
    state.store.patch_if("job",&id,"status",&json!("running"),&json!({
        "status":status,"error":error,"result":result.as_ref().ok(),
        "finishedAt":chrono::Utc::now().to_rfc3339()}));
    let value=result?;
    if value["status"]!="completed" {return Err(value["reason"].as_str().unwrap_or("Pi compaction needs review").to_owned())}
    let mut projection=value["piStats"]["compaction"].clone();
    if !projection.is_object(){return Err("Pi did not return a compaction receipt".into())}
    projection["sessionId"]=json!(session_id);
    projection["runtime"]=json!("pi-durable-1.7.0");
    state.store.audit("session.compacted",projection.clone());
    Ok(projection)
}
