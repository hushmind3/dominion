//! Compatibility facade for the main-branch NativeAgentPanel.
//!
//! There is one authoritative agent engine: the existing durable Rust "prompt"
//! worker. These endpoints expose its jobs and approvals, not a second harness.
//! The external TypeScript SDK and the native Rust SDK retain their own APIs.
use crate::{engine, state::AppState};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest,Sha256};

use super::response::error;

const SOURCE: &str = "native_sdk_panel";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Start {
    instruction: String,
    provider_id: Option<String>,
    model: Option<String>,
    verify_command: Option<String>,
    max_rounds: Option<usize>,
    max_total_tokens: Option<u64>,
    planning_mode: Option<String>,
    mcp_enabled: Option<bool>,
    extensions_enabled: Option<bool>,
    skills_enabled: Option<bool>,
    web_enabled: Option<bool>,
    subagents_enabled: Option<bool>,
}

fn panel_job(state: &AppState, id: &str) -> Option<Value> {
    state.store.get("job", id).filter(|job| {
        job["kind"] == "prompt" && job.pointer("/input/uiSource").and_then(Value::as_str) == Some(SOURCE)
    })
}

fn status_for_panel(job: &Value, pending: bool) -> &'static str {
    if pending && job["status"] == "running" {
        return "awaiting_approval";
    }
    match job["status"].as_str().unwrap_or("") {
        "queued" => "queued",
        "running" => "running",
        "completed" => "completed",
        "cancelled" => "cancelled",
        "needs_review" if job["result"]["reason"].as_str().is_some_and(|reason|{
            reason.contains("토큰 예산") || reason.contains("토큰 한도")
                || reason.contains("token budget")
        }) => "exhausted",
        "needs_review" => "in_doubt",
        _ => "failed",
    }
}

pub(super) fn public_view(state: &AppState, job: &Value) -> Value {
    let session = job["sessionId"].as_str().unwrap_or("");
    // A persisted approval may outlive its in-process waiter after a crash.
    // The main UI's Approve button must be shown only for a real pending
    // Rust tool call that can actually consume the owner's answer.
    // The UI polls this endpoint frequently. Reading every historical
    // approval row on every poll scales with lifetime DB size, not live work.
    // Only IDs with an actual in-process waiter can be actionable.
    let mut live_ids=state.approvals.lock().unwrap().keys().cloned()
        .collect::<Vec<_>>();
    live_ids.sort();
    let pending=if session.is_empty(){None}else{
        live_ids.into_iter().find_map(|id|{
            state.store.get("approval",&id).filter(|record|
                record["sessionId"]==session && record["status"]=="pending")
        })
    };
    let steps = job.pointer("/autonomousState/receipts")
        .and_then(Value::as_array).cloned().unwrap_or_default();
    let calls: usize = steps.iter().map(|step| {
        step["toolSuccess"].as_array().map_or(0, Vec::len)
            + step["toolErrors"].as_array().map_or(0, Vec::len)
    }).sum();
    // The main UI polls this endpoint while the model is still inside its
    // first attempt. Waiting for a finished autonomous receipt leaves both
    // the round count and tool activity stuck at zero for long operations.
    // Read the existing engine-owned execution/operation records instead of
    // fabricating progress from queued job metadata.
    let origin=job["queuedAt"].as_str().unwrap_or("");
    let executions=if session.is_empty(){Vec::new()}else{
        state.store.session_executions(session).unwrap_or_default().into_iter()
            .filter(|run|run["startedAt"].as_str().is_some_and(|at|at>=origin))
            .collect::<Vec<_>>()
    };
    let round_progress=executions.iter().map(|run|
        run["iterations"].as_u64().unwrap_or(0) as usize
    ).sum::<usize>();
    let mut operations=Vec::new();
    for run in &executions {
        if let Some(run_id)=run["id"].as_str(){
            if let Ok(mut items)=state.store.execution_operations(run_id){
                operations.append(&mut items);
            }
        }
    }
    operations.sort_by(|a,b|a["startedAt"].as_str().unwrap_or("")
        .cmp(b["startedAt"].as_str().unwrap_or(""))
        .then_with(||a["opSeq"].as_u64().cmp(&b["opSeq"].as_u64())));
    let tool_count=calls.max(operations.len());
    let usage = if session.is_empty() { Value::Null } else {
        let stats = state.store.session_usage(session);
        if stats["calls"].as_u64().unwrap_or(0) == 0 {
            Value::Null
        } else {
            json!({
                "prompt_tokens": stats["promptTokens"].as_u64().unwrap_or(0),
                "completion_tokens": stats["completionTokens"].as_u64().unwrap_or(0),
                "cached_prompt_tokens": stats["cachedPromptTokens"].as_u64().unwrap_or(0),
            })
        }
    };
    let pending_call = pending.map(|record| json!({
        "id": record["id"],
        "name": record["tool"],
        "arguments": record["args"],
    }));
    let events: Vec<Value> = if operations.is_empty(){
        steps.iter().rev().take(4).rev().map(|step|json!({
            "kind": if step["outcome"]=="accepted" {"verified"} else {"model_started"},
            "detail":step
        })).collect()
    }else{
        // The frontend already renders "tool_started". Each event below is
        // backed by a stored native operation, including in-progress calls.
        operations.iter().rev().take(4).rev().map(|op|json!({
            "kind":"tool_started",
            "detail":{
                "id":op["id"],"tool":op["tool"],"status":op["status"],
                "at":op["startedAt"]
            }
        })).collect()
    };
    // Avoid fetching the full conversation on every progress poll. A job
    // result owns its message ID, and must never display a foreign session's
    // answer. Preserve the old fallback only for terminal legacy receipts
    // without an explicit message ID.
    let answer=if session.is_empty(){Value::Null}
        else if let Some(id)=job.pointer("/result/messageId").and_then(Value::as_str){
            state.store.message(id).filter(|message|
                message["session_id"]==session && message["role"]=="assistant")
                .map(|message|message["content"].clone()).unwrap_or(Value::Null)
        }else if matches!(job["status"].as_str(),
            Some("completed"|"needs_review"|"failed"|"cancelled")){
            state.store.messages(session).into_iter().rev()
                .find(|message|message["role"]=="assistant")
                .map(|message|message["content"].clone()).unwrap_or(Value::Null)
        }else{Value::Null};
    let status = status_for_panel(job, pending_call.is_some());
    json!({
        "id": job["id"],
        "status": status,
        "instruction": job["input"]["prompt"],
        "answer": answer,
        "error": job["error"].as_str()
            .or_else(|| job.pointer("/result/reason").and_then(Value::as_str)),
        "providerId": job["input"]["providerId"],
        "model": job["input"]["model"],
        "planningMode": job["input"]["sdkUiPolicy"]["planningMode"],
        "maxTotalTokens": job["input"]["sdkUiPolicy"]["maxTotalTokens"],
        "createdAt": job["createdAt"],
        "checkpoint": {
            "state": {"state": status},
            "rounds": steps.len().max(round_progress),
            "toolCalls": tool_count,
            "usage": usage,
            "pendingCall": pending_call,
            "events": events,
            "answer": answer,
            "verification": job.pointer("/result/verification"),
            "verified": job.pointer("/result/verified"),
            "unmetChecks": job.pointer("/result/unmetChecks"),
        },
        "reconciliation": job["reconciliation"],
    })
}

/// Run a third-party extension's delegated request through Dominion's single
/// durable job worker. It receives no tools, no owner history and a persisted
/// per-run token budget. SQLite charges the grant and records the retry before
/// the worker can observe the queued job.
pub(crate) fn start_extension_scoped(state:AppState,registration:dominion_extensions::Registration,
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
    let claim_key=format!("extension:{}",format!("{:x}",Sha256::digest(json!([registration.id,generation,key]).to_string().as_bytes())));
    let fingerprint=format!("{:x}",Sha256::digest(json!([instruction,route.id,route.model,grant["tokenBudget"]]).to_string().as_bytes()));
    let id=uuid::Uuid::new_v4().to_string();
    let job=json!({
        "id":id,"kind":"prompt","status":"queued",
        "queuedAt":chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros,true),
        "input":{"prompt":instruction,"providerId":route.id,"model":route.model,
            "toolsEnabled":false,"autonomous":false,"tokenBudget":grant["tokenBudget"],
            "maxRounds":1,"uiSource":SOURCE,"sdkExtension":{"id":registration.id,"generation":generation},
            "sdkUiPolicy":{"planningMode":"never","maxRounds":1,"maxTotalTokens":grant["tokenBudget"],
                "mcpEnabled":false,"extensionsEnabled":false,"skillsEnabled":false,"webEnabled":false,"subagentsEnabled":false}},
        "attempts":0,"stepIndex":0,"stepTotal":0,"events":[]
    });
    let (saved,created)=match state.store.claim_extension_job(&registration.id,generation,&claim_key,&fingerprint,&job){
        Ok(result)=>result,
        Err(message) if message=="quota_exhausted"=>return error(StatusCode::TOO_MANY_REQUESTS,"Extension request allowance exhausted"),
        Err(message) if message=="retry_conflict"=>return error(StatusCode::CONFLICT,"Idempotency key already used for another request"),
        Err(message) if message=="grant_revoked"=>return error(StatusCode::UNAUTHORIZED,"Extension grant changed"),
        Err(_)=>return error(StatusCode::INTERNAL_SERVER_ERROR,"Extension job could not be committed"),
    };
    if created{state.bus.record("job",&saved);state.bus.record("sdk_extension",&json!({"id":registration.id,"grantChanged":true}));}
    (if created{StatusCode::ACCEPTED}else{StatusCode::OK},Json(scoped_extension_view(&state,saved))).into_response()
}

pub(crate) fn scoped_extension_view(state:&AppState,job:Value)->Value{
    let view=public_view(state,&job);
    json!({"id":job["id"],"status":view["status"],"answer":view["answer"],
        "taskOutcome":job["result"]["taskOutcome"],"verified":job["result"]["verified"],
        "providerId":job["input"]["providerId"],"model":job["input"]["model"],
        "extension":job["input"]["sdkExtension"]["id"]})
}

pub(super) fn approve_extension_request(state:&AppState,proposal:&Value,
    registration:&dominion_extensions::Registration,workspace:&str,max_rounds:usize)->Result<Value,String>{
    if std::path::Path::new(workspace)!=state.config.workspace.as_path(){
        return Err("Extension tasks must use the configured Dominion workspace".into())
    }
    let id=uuid::Uuid::new_v4().to_string();
    let instruction=proposal["instruction"].as_str().ok_or("Missing request instruction")?;
    let input=json!({"prompt":instruction,"providerId":proposal["providerId"],"model":proposal["model"],
        "toolsEnabled":true,"autonomous":true,"maxAutonomousAttempts":max_rounds.clamp(1,3),
        "executionStrategy":"focused","workspaceDir":workspace,"tokenBudget":proposal["tokenBudget"],
        "uiSource":SOURCE,"sdkExtension":{"id":registration.id,"requestId":proposal["id"],"generation":proposal["credentialGeneration"]},
        "sdkUiPolicy":{"planningMode":"never","maxRounds":max_rounds.clamp(1,24),
            "maxTotalTokens":proposal["tokenBudget"],"mcpEnabled":false,"extensionsEnabled":false,
            "skillsEnabled":false,"webEnabled":false,"subagentsEnabled":false}});
    let job=json!({"id":id,"kind":"prompt","status":"queued",
        "queuedAt":chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros,true),
        "input":input,"attempts":0,"stepIndex":0,"stepTotal":0,"events":[]});
    let mut approved=proposal.clone();approved["status"]=json!("approved");
    approved["runId"]=job["id"].clone();approved["reviewedAt"]=json!(chrono::Utc::now().to_rfc3339());
    let proposal_id=proposal["id"].as_str().ok_or("Missing request identity")?;
    if !state.store.transaction_if_status(super::extension_requests::KIND,proposal_id,"pending",&[
        ("job".into(),job.clone()),(super::extension_requests::KIND.into(),approved.clone())
    ])?{return Err("Request has already been reviewed".into())}
    state.bus.record("job",&job);
    Ok(approved)
}

/// List only jobs created through this specific UI; do not claim that arbitrary
/// prompt jobs originated in the native-agent panel.
pub async fn list(State(state): State<AppState>) -> Json<Value> {
    let mut jobs = state.store.all("job").into_iter().filter(|job| {
        job["kind"] == "prompt" && job.pointer("/input/uiSource").and_then(Value::as_str) == Some(SOURCE)
    }).collect::<Vec<_>>();
    jobs.sort_by(|a, b| b["createdAt"].as_str().unwrap_or("")
        .cmp(a["createdAt"].as_str().unwrap_or("")));
    Json(json!(jobs.iter().take(30).map(|job| public_view(&state, job))
        .collect::<Vec<_>>()))
}

pub async fn one(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match panel_job(&state, &id) {
        Some(job) => Json(public_view(&state, &job)).into_response(),
        None => error(StatusCode::NOT_FOUND, "해당 자동 작업을 찾을 수 없습니다."),
    }
}

/// Start the SAME durable Rust prompt worker used by the rest of Dominion.
pub async fn start(State(state): State<AppState>, Json(input): Json<Start>) -> Response {
    let instruction = input.instruction.trim();
    if instruction.is_empty() || instruction.len() > 64_000 {
        return error(StatusCode::BAD_REQUEST, "작업 지시는 1~64000자로 입력하세요.");
    }
    if input.verify_command.as_ref().is_some_and(|command| command.len() > 2048) {
        return error(StatusCode::BAD_REQUEST, "검증 명령은 최대 2048자입니다.");
    }
    let route = match engine::gateway::resolve(
        &state, input.provider_id.as_deref().unwrap_or(""), input.model.as_deref()
    ) {
        Ok(route) => route,
        Err(message) => return error(StatusCode::BAD_REQUEST, &message),
    };
    // The unchanged Home panel exposes no round selector. Keep the default
    // within the general Rust chat budget; honor explicit API overrides.
    let rounds=input.max_rounds.unwrap_or(8);
    if !(1..=80).contains(&rounds) {
        return error(StatusCode::BAD_REQUEST, "최대 모델 판단 횟수는 1~80회입니다.");
    }
    let tokens=input.max_total_tokens.unwrap_or(120_000);
    if !(1_000..=2_000_000).contains(&tokens) {
        return error(StatusCode::BAD_REQUEST, "전체 토큰 한도는 1,000~2,000,000입니다.");
    }
    let planning=input.planning_mode.as_deref().unwrap_or("automatic");
    if !matches!(planning,"automatic"|"always"|"never") {
        return error(StatusCode::BAD_REQUEST, "작업 계획 모드를 확인하세요.");
    }
    // A model-round ceiling and a full repair retry are different expenses.
    // The main UI's default previously paid for six entire passes because
    // the round count was mistakenly reused as its repair-attempt count.
    let attempts=input.max_rounds.map(|rounds|rounds.clamp(1,3))
        .unwrap_or(3);
    let mut job_input = json!({
        "prompt": instruction,
        "providerId": route.id,
        "model": route.model,
        "toolsEnabled": true,
        "autonomous": true,
        "maxAutonomousAttempts": attempts,
        "executionStrategy": "focused",
        "uiSource": SOURCE,
        "sdkUiPolicy":{
            "planningMode":planning,"maxRounds":rounds,"maxTotalTokens":tokens,
            "mcpEnabled":input.mcp_enabled.unwrap_or(false),
            "extensionsEnabled":input.extensions_enabled.unwrap_or(false),
            "skillsEnabled":input.skills_enabled.unwrap_or(true),
            "webEnabled":input.web_enabled.unwrap_or(false),
            "subagentsEnabled":input.subagents_enabled.unwrap_or(false),
        }
    });
    if let Some(command) = input.verify_command.filter(|command| !command.trim().is_empty()) {
        job_input["verifyCommand"] = json!(command.trim());
    }
    match engine::jobs::enqueue(&state, "prompt", job_input) {
        Some(job) => (StatusCode::ACCEPTED, Json(public_view(&state, &job))).into_response(),
        None => error(StatusCode::INTERNAL_SERVER_ERROR, "작업을 저장하지 못했습니다."),
    }
}

pub async fn cancel(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    if panel_job(&state, &id).is_none() {
        return error(StatusCode::NOT_FOUND, "해당 자동 작업을 찾을 수 없습니다.");
    }
    let result = super::jobs::cancel(State(state.clone()), Path(id.clone())).await;
    if !result.status().is_success() {
        return result;
    }
    one(State(state), Path(id)).await
}

/// Approvals stay bound to the existing session's durable tool request.
pub async fn approve(
    State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<Value>
) -> Response {
    let Some(job) = panel_job(&state, &id) else {
        return error(StatusCode::NOT_FOUND, "해당 자동 작업을 찾을 수 없습니다.");
    };
    let Some(call_id) = body["callId"].as_str().filter(|id| !id.is_empty()) else {
        return error(StatusCode::BAD_REQUEST, "승인할 도구의 callId가 필요합니다.");
    };
    let Some(approval) = state.store.get("approval", call_id) else {
        return error(StatusCode::NOT_FOUND, "승인 요청을 찾을 수 없습니다.");
    };
    if approval["status"] != "pending"
        || job["status"] != "running"
        || job["sessionId"].as_str().is_none_or(|session| approval["sessionId"] != session)
        || !state.approvals.lock().unwrap().contains_key(call_id)
    {
        return error(StatusCode::CONFLICT, "현재 작업에서 실행 대기 중인 승인만 처리할 수 있습니다.");
    }
    super::approvals::resolve_approval(
        State(state), Json(json!({"id":call_id,"allow":true}))
    ).await
}

/// The visible main-frontend Resume button also needs to work for a pure
/// provider/model failure, where NO native tool operation was recorded.
/// Refuse automatic retry if any tool may have started: its outcome is not
/// inferred from a model error, and owner reconciliation stays mandatory.
fn model_only_retry_evidence(state:&AppState,job:&Value)->Option<Value>{
    if job["status"]!="failed" || !job["result"].is_null(){return None;}
    let session=job["sessionId"].as_str().filter(|s|!s.is_empty())?;
    state.store.get("session",session)?;
    let started=job["startedAt"].as_str().filter(|s|!s.is_empty())?;
    let no_tools=state.store.try_all("execution_operation").ok()?.iter().all(|operation|{
        operation["sessionId"].as_str()!=Some(session)
            || operation["startedAt"].as_str().is_some_and(|at|at<started)
    });
    if !no_tools{return None;}
    let no_claims=job.pointer("/autonomousState/receipts")
        .and_then(Value::as_array).is_none_or(|steps|steps.iter().all(|step|
            step["evidenceCount"].as_u64().unwrap_or(0)==0
            && step["toolSuccess"].as_array().is_none_or(Vec::is_empty)
            && step["toolErrors"].as_array().is_none_or(Vec::is_empty)
        ));
    if !no_claims{return None;}
    Some(json!({
        "source":"engine_no_tool_observations",
        "applied":false,
        "details":"이전 시도는 도구 실행 기록 없이 중단되었습니다.",
        "verifiedByEngine":true,
        "recordedAt":chrono::Utc::now().to_rfc3339()
    }))
}

/// A previously interrupted turn can be retried only after the owner
/// explicitly reconciled its unknown effects as NOT APPLIED. A provider-only
/// failure with zero recorded tool calls is also eligible for safe retry. 
/// This always starts a new decision turn, never replays an old tool call.
pub async fn resume(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let Some(job) = panel_job(&state, &id) else {
        return error(StatusCode::NOT_FOUND, "해당 자동 작업을 찾을 수 없습니다.");
    };
    let owner_reconciled=job["reconciliation"]["source"]=="owner_attestation"
        && job["reconciliation"]["applied"]==false;
    let safe_model_failure=if owner_reconciled {None}
        else {model_only_retry_evidence(&state,&job)};
    if job["status"]!="failed" || job["cancelRequested"]==true
        || (!owner_reconciled && safe_model_failure.is_none()){
        return error(StatusCode::CONFLICT,
            "도구 부작용이 불확실한 작업은 수동 확인 후 재개하세요. 도구 실행이 없었던 모델 오류만 즉시 재시도할 수 있습니다.");
    }
    let resumed = job["resumeCount"].as_u64().unwrap_or(0);
    if resumed >= 2 {
        return error(StatusCode::CONFLICT,
            "재개 한도를 초과했습니다. 검증 기록을 확인한 뒤 새로운 작업을 시작하세요.");
    }
    // A prior external effect was explicitly attested NOT APPLIED. Preserve
    // that statement across the CAS and worker restart: clearing the UI
    // reconciliation without passing it into the model would silently replay
    // the original owner request as if this were a new task.
    let prior=if owner_reconciled {
        job["reconciliation"].clone()
    }else{
        safe_model_failure.expect("safe retry was checked")
    };
    let mut history=job["resumeHistory"].as_array().cloned().unwrap_or_default();
    if let Some(checkpoint)=job.get("autonomousState").filter(|v|!v.is_null()) {
        history.push(json!({"resumeNumber":resumed+1,
            "previousAutonomousState":checkpoint,
            "reconciliation":prior}));
        if history.len()>2{history.drain(..history.len()-2);}
    }
    let patch = json!({
        "status": "queued",
        "error": null,
        "result": null,
        "finishedAt": null,
        "startedAt": null,
        "recovered": false,
        "resumeCount": resumed + 1,
        "resumeEvidence": prior,
        "resumeHistory": history,
        "reconciliation": null,
        "steeringGate": {
            "revision":job["steeringRevision"].as_u64().unwrap_or(0),
            "closed":false,
        },
        "promptState": {"inFlight": false},
        "autonomousState": null,
    });
    match state.store.patch_if("job", &id, "status", &json!("failed"), &patch) {
        Some(saved) => {
            state.bus.record("job", &saved);
            state.store.audit("job.owner_authorized_resume", json!({
                "jobId":id,"resumeCount":resumed+1,
            }));
            Json(public_view(&state, &saved)).into_response()
        }
        None => error(StatusCode::CONFLICT, "다른 실행기가 작업 상태를 변경했습니다."),
    }
}

/// Owner reconciliation is explicitly owner-attested, NEVER engine-verified.
pub async fn reconcile(
    State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<Value>
) -> Response {
    let Some(job) = panel_job(&state, &id) else {
        return error(StatusCode::NOT_FOUND, "해당 자동 작업을 찾을 수 없습니다.");
    };
    let Some(applied) = body["applied"].as_bool() else {
        return error(StatusCode::BAD_REQUEST, "변경 적용 여부를 지정하세요.");
    };
    let Some(details) = body["details"].as_str().map(str::trim).filter(|s| !s.is_empty() && s.len() <= 8192) else {
        return error(StatusCode::BAD_REQUEST, "실제 확인한 결과를 1~8192자로 입력하세요.");
    };
    if job["status"] != "needs_review" {
        return error(StatusCode::CONFLICT, "수동 확인이 필요한 작업만 조정할 수 있습니다.");
    }
    let patch = json!({
        "status": if applied { "completed" } else { "failed" },
        "reconciliation": {
            "source": "owner_attestation",
            "applied": applied,
            "details": details,
            "verifiedByEngine": false,
            "recordedAt": chrono::Utc::now().to_rfc3339(),
        },
    });
    match state.store.patch_if("job", &id, "status", &json!("needs_review"), &patch) {
        Some(saved) => {
            state.bus.record("job", &saved);
            state.store.audit("job.owner_reconciled", json!({"jobId":id,"applied":applied}));
            Json(public_view(&state, &saved)).into_response()
        }
        None => error(StatusCode::CONFLICT, "작업 상태가 동시에 변경되었습니다."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> AppState {
        let root = std::env::temp_dir().join(format!("dominion-panel-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: root.clone(),
            web_dir: root.join("web"),
            workspace: root.clone(),
        };
        AppState::new(config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()))
    }
    #[test]
    fn stale_restart_approval_does_not_show_an_unusable_main_ui_button(){
        let state=state();
        let session=state.store.put("session",&json!({"title":"Run"})).unwrap();
        let session_id=session["id"].as_str().unwrap().to_string();
        let job=engine::jobs::enqueue(&state,"prompt",json!({
            "prompt":"Edit the file","uiSource":SOURCE,"autonomous":true
        })).unwrap();
        let id=job["id"].as_str().unwrap().to_string();
        let running=state.store.patch_if("job",&id,"status",&json!("queued"),
            &json!({"status":"running","sessionId":session_id})).unwrap();
        state.store.put("approval",&json!({
            "id":"old-call","status":"pending","sessionId":session_id,
            "tool":"workspace_write","args":{"path":"a.txt"}
        })).unwrap();
        let view=public_view(&state,&running);
        assert_eq!(view["status"],"running");
        assert_eq!(view["checkpoint"]["pendingCall"],Value::Null);
    }

    #[test]
    fn panel_poll_uses_live_approval_ids_and_scoped_answer_receipts(){
        let state=state();
        let session=state.store.put("session",&json!({"title":"Live"})).unwrap();
        let session_id=session["id"].as_str().unwrap().to_owned();
        let other_session=state.store.put("session",&json!({"title":"Other"})).unwrap();
        let foreign=state.store.write_message(&json!({
            "session_id":other_session["id"],"role":"assistant",
            "content":"Do not leak another session's answer"
        })).unwrap();
        let prior=state.store.write_message(&json!({
            "session_id":session_id,"role":"assistant",
            "content":"Previous run's answer"
        })).unwrap();
        let job=engine::jobs::enqueue(&state,"prompt",json!({
            "prompt":"New task","uiSource":SOURCE,"autonomous":true
        })).unwrap();
        let id=job["id"].as_str().unwrap().to_owned();
        let running=state.store.patch_if("job",&id,"status",&json!("queued"),
            &json!({"status":"running","sessionId":session_id})).unwrap();
        state.store.put("approval",&json!({
            "id":"historic","status":"pending","sessionId":session_id,
            "tool":"workspace_write","args":{"path":"historic.txt"}
        })).unwrap();
        let view=public_view(&state,&running);
        assert_eq!(view["checkpoint"]["pendingCall"],Value::Null);
        assert_eq!(view["answer"],Value::Null,"in-progress work must not show an old answer");

        let (sender,_rx)=tokio::sync::oneshot::channel::<bool>();
        state.approvals.lock().unwrap().insert("live-request".into(),sender);
        state.store.put("approval",&json!({
            "id":"live-request","status":"pending","sessionId":session_id,
            "tool":"workspace_read","args":{"path":"project"}
        })).unwrap();
        let view=public_view(&state,&running);
        assert_eq!(view["checkpoint"]["pendingCall"]["id"],"live-request");
        let done=state.store.patch_if("job",&id,"status",&json!("running"),
            &json!({"status":"completed","result":{"messageId":foreign["id"]}})).unwrap();
        assert_eq!(public_view(&state,&done)["answer"],Value::Null,
            "a message from another session may not satisfy this job");
        let corrected=state.store.put("job",&json!({
            "id":id,"kind":"prompt","status":"completed","sessionId":session_id,
            "result":{"messageId":prior["id"]}
        })).unwrap();
        assert_eq!(public_view(&state,&corrected)["answer"],"Previous run's answer");
    }

    #[tokio::test]
    async fn main_home_default_uses_eight_model_rounds_and_three_repair_attempts(){
        let state=state();
        state.store.put("provider",&json!({
            "id":"model","name":"Model","enabled":true,
            "kind":"openai","baseUrl":"http://127.0.0.1:9/v1",
            "model":"local-test"
        }));
        let response=start(State(state.clone()),Json(Start{
            instruction:"Inspect a repository".into(),
            provider_id:Some("model".into()),model:None,verify_command:None,
            max_rounds:None,max_total_tokens:None,planning_mode:None,
            mcp_enabled:None,extensions_enabled:None,skills_enabled:None,web_enabled:None,
            subagents_enabled:None,
        })).await;
        assert_eq!(response.status(),StatusCode::ACCEPTED);
        let jobs=state.store.all("job");
        assert_eq!(jobs.len(),1);
        assert_eq!(jobs[0]["input"]["sdkUiPolicy"]["maxRounds"],8);
        assert_eq!(jobs[0]["input"]["maxAutonomousAttempts"],3);
    }

    #[test]
    fn main_ui_progress_is_driven_by_persisted_operations_not_mock_events(){
        let state=state();
        let session=state.store.put("session",&json!({"title":"UI work"})).unwrap();
        let session_id=session["id"].as_str().unwrap().to_owned();
        let job=engine::jobs::enqueue(&state,"prompt",json!({
            "prompt":"Inspect project","uiSource":SOURCE,"autonomous":true
        })).unwrap();
        let id=job["id"].as_str().unwrap().to_owned();
        let updated=state.store.patch_if("job",&id,"status",&json!("queued"),
            &json!({"status":"running","sessionId":session_id})).unwrap();
        // A persisted execution must begin after the queued job's real
        // creation time; a hard-coded clock from earlier that day is not
        // evidence of progress for this job.
        let started=(chrono::Utc::now()+chrono::Duration::seconds(1)).to_rfc3339();
        let tool_started=(chrono::Utc::now()+chrono::Duration::seconds(2)).to_rfc3339();
        let execution=state.store.put("execution",&json!({
            "sessionId":session_id,"status":"running",
            "startedAt":started,"iterations":2
        })).unwrap();
        state.store.put("execution_operation",&json!({
            "runId":execution["id"],"sessionId":session_id,
            "tool":"workspace_read","status":"running",
            "opSeq":1,"startedAt":tool_started
        })).unwrap();
        let view=public_view(&state,&updated);
        assert_eq!(view["checkpoint"]["rounds"],2);
        assert_eq!(view["checkpoint"]["toolCalls"],1);
        assert_eq!(view["checkpoint"]["events"][0]["kind"],"tool_started");
        assert_eq!(view["checkpoint"]["events"][0]["detail"]["tool"],"workspace_read");
    }

    #[test]
    fn main_ui_budget_review_has_its_existing_limit_reached_state(){
        let job=json!({"status":"needs_review","result":{
            "reason":"사용자가 설정한 작업 토큰 예산에 도달했습니다."
        }});
        assert_eq!(status_for_panel(&job,false),"exhausted");
        assert_eq!(status_for_panel(&json!({"status":"needs_review",
            "result":{"reason":"Remote side effect unknown"}}),false),"in_doubt");
    }

    #[test]
    fn main_ui_reads_real_prompt_job_and_requires_genuine_approval() {
        let state = state();
        let job = engine::jobs::enqueue(&state, "prompt", json!({
            "prompt":"inspect", "uiSource": SOURCE, "autonomous": true
        })).unwrap();
        let id = job["id"].as_str().unwrap();
        let view = public_view(&state, &job);
        assert_eq!(view["status"], "queued");
        assert_eq!(view["instruction"], "inspect");
        assert_eq!(view["checkpoint"]["rounds"], 0);
        assert_eq!(view["checkpoint"]["pendingCall"], Value::Null);
        assert!(panel_job(&state, id).is_some());
        let other = engine::jobs::enqueue(&state, "prompt", json!({"prompt":"other"})).unwrap();
        assert!(panel_job(&state, other["id"].as_str().unwrap()).is_none());
    }
    #[tokio::test]
    async fn main_ui_creation_and_owner_reconciliation_have_one_rust_source_of_truth() {
        let state = state();
        state.store.put("provider", &json!({
            "id":"test-provider","name":"test","enabled":true,"baseUrl":"http://127.0.0.1:9/v1",
            "kind":"openai","model":"test-model"
        }));
        let created = start(State(state.clone()), Json(Start {
            instruction:"Inspect then fix a file".into(),
            provider_id: Some("test-provider".into()),
            model: None,
            verify_command: Some("cargo test".into()),
            max_rounds: Some(2),
            max_total_tokens: Some(50_000),
            planning_mode: Some("always".into()),
            mcp_enabled: Some(false),extensions_enabled:Some(true),skills_enabled: Some(true),
            web_enabled: Some(false),subagents_enabled: Some(false),
        })).await;
        assert_eq!(created.status(), StatusCode::ACCEPTED);
        let jobs = state.store.all("job");
        assert_eq!(jobs.len(), 1);
        let job = &jobs[0];
        let id = job["id"].as_str().unwrap();
        assert_eq!(job["input"]["providerId"], "test-provider");
        assert_eq!(job["input"]["verifyCommand"], "cargo test");
        assert_eq!(job["input"]["maxAutonomousAttempts"], 2);
        assert_eq!(job["input"]["sdkUiPolicy"]["maxTotalTokens"],50_000);
        assert_eq!(job["input"]["sdkUiPolicy"]["planningMode"],"always");
        assert_eq!(one(State(state.clone()), Path(id.to_string())).await.status(), StatusCode::OK);
        state.store.patch_if("job", id, "status", &json!("queued"), &json!({
            "status":"needs_review", "result":{"verified":false}
        }));
        let result = reconcile(State(state.clone()), Path(id.to_string()), Json(json!({
            "applied":true,"details":"Inspected the file manually"
        }))).await;
        assert_eq!(result.status(), StatusCode::OK);
        let stored = state.store.get("job", id).unwrap();
        assert_eq!(stored["status"], "completed");
        assert_eq!(stored["reconciliation"]["verifiedByEngine"], false);
        assert_eq!(stored["result"]["verified"], false);
    }
    #[tokio::test]
    async fn main_frontend_resume_retries_a_provider_failure_without_tool_effects(){
        let state=state();
        let session=state.store.put("session",&json!({"title":"A coding task"})).unwrap();
        let session_id=session["id"].as_str().unwrap().to_string();
        let job=engine::jobs::enqueue(&state,"prompt",json!({
            "prompt":"Fix the build", "uiSource":SOURCE, "autonomous":true
        })).unwrap();
        let id=job["id"].as_str().unwrap().to_string();
        state.store.patch_if("job",&id,"status",&json!("queued"),&json!({
            "status":"failed","sessionId":session_id,
            "startedAt":"2026-11-15T12:00:00Z",
            "error":"provider connection failed"
        }));
        let resumed=resume(State(state.clone()),Path(id.clone())).await;
        assert_eq!(resumed.status(),StatusCode::OK);
        let record=state.store.get("job",&id).unwrap();
        assert_eq!(record["status"],"queued");
        assert_eq!(record["resumeEvidence"]["source"],"engine_no_tool_observations");
        assert_eq!(record["resumeEvidence"]["applied"],false);
    }

    #[tokio::test]
    async fn model_error_with_tool_records_cannot_bypass_owner_review(){
        let state=state();
        let session=state.store.put("session",&json!({"title":"A coding task"})).unwrap();
        let session_id=session["id"].as_str().unwrap().to_string();
        let job=engine::jobs::enqueue(&state,"prompt",json!({
            "prompt":"Send a remote update", "uiSource":SOURCE, "autonomous":true
        })).unwrap();
        let id=job["id"].as_str().unwrap().to_string();
        state.store.patch_if("job",&id,"status",&json!("queued"),&json!({
            "status":"failed","sessionId":session_id,
            "startedAt":"2026-11-15T12:00:00Z","error":"provider connection failed"
        }));
        state.store.put("execution_operation",&json!({
            "runId":"run-x","sessionId":session_id,
            "tool":"http_fetch","status":"running",
            "startedAt":"2026-11-15T12:00:01Z"
        }));
        assert_eq!(resume(State(state.clone()),Path(id.clone())).await.status(),
            StatusCode::CONFLICT);
        assert_eq!(state.store.get("job",&id).unwrap()["status"],"failed");
    }

    #[tokio::test]
    async fn interrupted_effect_requires_owner_attestation_before_resume() {
        let state=state();
        let job=engine::jobs::enqueue(&state,"prompt",json!({
            "prompt":"Fix the source", "uiSource":SOURCE, "autonomous":true
        })).unwrap();
        let id=job["id"].as_str().unwrap().to_string();
        state.store.patch_if("job",&id,"status",&json!("queued"),&json!({
            "status":"needs_review","promptState":{"inFlight":true},
            "autonomousState":{"receipts":[{"outcome":"needs_review","toolSuccess":["shell_exec"],"toolErrors":[]}]}
        }));
        assert_eq!(resume(State(state.clone()),Path(id.clone())).await.status(),StatusCode::CONFLICT);
        assert_eq!(reconcile(State(state.clone()),Path(id.clone()),Json(json!({
            "applied":false,"details":"The remote operation did not happen"
        }))).await.status(),StatusCode::OK);
        let resumed=resume(State(state.clone()),Path(id.clone())).await;
        assert_eq!(resumed.status(),StatusCode::OK);
        let record=state.store.get("job",&id).unwrap();
        assert_eq!(record["status"],"queued");
        assert_eq!(record["promptState"]["inFlight"],false);
        assert_eq!(record["resumeCount"],1);
        assert_eq!(record["steeringGate"]["closed"],false);
        assert_eq!(record["resumeEvidence"]["applied"],false);
        assert_eq!(record["resumeEvidence"]["source"],"owner_attestation");
        assert_eq!(record["resumeHistory"][0]["previousAutonomousState"]["receipts"][0]["outcome"],
            "needs_review");
        assert_eq!(record["autonomousState"],Value::Null);
        assert_eq!(resume(State(state.clone()),Path(id.clone())).await.status(),StatusCode::CONFLICT);
    }
}
