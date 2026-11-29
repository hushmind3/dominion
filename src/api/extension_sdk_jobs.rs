//! Isolated extension chats and owner-approved extension task proposals share
//! Dominion's durable native prompt-job worker.
use crate::{engine,state::AppState};
use axum::{http::StatusCode,response::{IntoResponse,Response},Json};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use super::response::error;

pub(crate) fn scoped_view(state:&AppState,job:Value)->Value{
    let view=super::sdk_runs::project(state,&job);
    json!({"id":job["id"],"status":view["status"],"answer":view["answer"],
        "taskOutcome":view["taskOutcome"],"verified":view["verified"],
        "providerId":job["input"]["providerId"],"model":job["input"]["model"],
        "extension":job["input"]["sdkExtension"]["id"]})
}

pub(crate) fn start_scoped(state:AppState,registration:dominion_extensions::Registration,
    grant:Value,instruction:String,key:String)->Response{
    let provider=grant["providerId"].as_str().unwrap_or("");
    let model=grant["model"].as_str().unwrap_or("");
    let route=match engine::gateway::resolve(&state,provider,Some(model)){
        Ok(route)=>route,Err(message)=>return error(StatusCode::BAD_REQUEST,&message)
    };
    if matches!(route.kind.as_str(),"cli"|"codex"){
        return error(StatusCode::FORBIDDEN,"Scoped extension chat requires a native text model")
    }
    let generation=grant["generation"].as_str().unwrap_or("");
    let claim_key=format!("extension:{:x}",Sha256::digest(json!([registration.id,generation,key]).to_string().as_bytes()));
    let fingerprint=format!("{:x}",Sha256::digest(json!([instruction,route.id,route.model,grant["tokenBudget"]]).to_string().as_bytes()));
    let id=uuid::Uuid::new_v4().to_string();
    let job=json!({"id":id,"kind":"prompt","status":"queued",
        "queuedAt":chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros,true),
        "input":{"prompt":instruction,"providerId":route.id,"model":route.model,
            "toolsEnabled":false,"toolsExecutionEnabled":false,"clientSurface":"native_agent_panel",
            "tokenBudget":grant["tokenBudget"],"maxSteps":1,"maxModelCalls":1,
            "sdkExtension":{"id":registration.id,"generation":generation}},
        "attempts":0,"stepIndex":0,"stepTotal":0,"events":[]});
    let (saved,created)=match state.store.claim_extension_job(&registration.id,generation,&claim_key,&fingerprint,&job){
        Ok(result)=>result,
        Err(message) if message=="quota_exhausted"=>return error(StatusCode::TOO_MANY_REQUESTS,"Extension request allowance exhausted"),
        Err(message) if message=="retry_conflict"=>return error(StatusCode::CONFLICT,"Idempotency key already used for another request"),
        Err(message) if message=="grant_revoked"=>return error(StatusCode::UNAUTHORIZED,"Extension grant changed"),
        Err(_)=>return error(StatusCode::INTERNAL_SERVER_ERROR,"Extension job could not be committed"),
    };
    if created{
        state.bus.record("job",&saved);
        state.store.audit("job.queued",json!({"kind":"prompt","jobId":saved["id"],"source":"sdk_extension"}));
        state.job_wakeup.notify_one();
        state.bus.record("sdk_extension",&json!({"id":registration.id,"grantChanged":true}));
    }
    (if created{StatusCode::ACCEPTED}else{StatusCode::OK},Json(scoped_view(&state,saved))).into_response()
}

pub(crate) fn approve_request(state:&AppState,proposal:&Value,
    registration:&dominion_extensions::Registration,workspace:&str,max_rounds:usize)->Result<Value,String>{
    if std::path::Path::new(workspace)!=state.config.workspace.as_path(){
        return Err("Extension tasks must use the configured Dominion workspace".into())
    }
    let id=uuid::Uuid::new_v4().to_string();
    let instruction=proposal["instruction"].as_str().ok_or("Missing request instruction")?;
    let route=engine::gateway::resolve(state,proposal["providerId"].as_str().unwrap_or(""),proposal["model"].as_str())?;
    if matches!(route.kind.as_str(),"cli"|"codex"){return Err("Requested model route is no longer eligible".into())}
    let job=json!({"id":id,"kind":"prompt","status":"queued",
        "queuedAt":chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros,true),
        "input":{"prompt":instruction,"providerId":route.id,"model":route.model,
            "toolsEnabled":true,"toolsExecutionEnabled":true,"clientSurface":"native_agent_panel",
            "workspaceDir":workspace,"tokenBudget":proposal["tokenBudget"],
            "maxSteps":max_rounds.clamp(1,24),"maxModelCalls":max_rounds.clamp(1,24),
            "allowedTools":["workspace_list","workspace_read","workspace_read_range",
                "workspace_replace","workspace_replace_range","workspace_write","shell_exec"],
            "sdkExtension":{"id":registration.id,"requestId":proposal["id"],"generation":proposal["credentialGeneration"]}},
        "attempts":0,"stepIndex":0,"stepTotal":0,"events":[]});
    let mut approved=proposal.clone();approved["status"]=json!("approved");
    approved["runId"]=job["id"].clone();approved["reviewedAt"]=json!(chrono::Utc::now().to_rfc3339());
    let proposal_id=proposal["id"].as_str().ok_or("Missing request identity")?;
    if !state.store.transaction_if_status(super::extension_requests::KIND,proposal_id,"pending",&[
        ("job".into(),job.clone()),(super::extension_requests::KIND.into(),approved.clone())
    ])?{return Err("Request has already been reviewed".into())}
    state.bus.record("job",&job);
    state.store.audit("job.queued",json!({"kind":"prompt","jobId":job["id"],"source":"sdk_extension_request"}));
    state.job_wakeup.notify_one();
    Ok(approved)
}
