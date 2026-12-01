//! Compatibility API for the frontend pinned to main commit 879dc23d.
//! Delegates to the existing Rust jobs and approval engines: no second harness.
use crate::state::AppState;
use axum::{body::to_bytes,extract::{Path,Query,State},http::StatusCode,response::{IntoResponse,Response},Json};
use serde_json::{json,Value};
use super::{approvals,jobs,response::error};
use crate::engine::gateway;

/// Keep the main frontend's provider selector honest: a model entry must
/// support this native Rust tool protocol *before* queueing an owner task.
/// No probe API call is made and no paid generation is consumed.
pub(crate) fn native_panel_provider(state:&AppState,provider_id:Option<&str>)->Result<String,String>{
    let supported=|route:&gateway::Route|{
        route.kind!="cli" && route.tool_mode!="compat"
            && route.capabilities.require_native_tools().is_ok()
            && (route.kind!="codex" || route.account_id.is_some())
    };
    if let Some(id)=provider_id.filter(|id|!id.is_empty()){
        let route=gateway::resolve(state,id,None)?;
        if !supported(&route) {
            return Err("선택한 제공자는 Rust 자율 작업용 네이티브 도구 호출을 지원하지 않습니다. 모델 설정에서 네이티브 도구 모델을 선택하세요.".into());
        }
        return Ok(route.id);
    }
    // Respect the product's default provider when it actually works.
    if let Ok(route)=gateway::resolve(state,"",None) {
        if supported(&route){return Ok(route.id);}
    }
    // The frontend labels this choice 'Automatic selection'. Skip models
    // that would fail their very first native tool call; preserve order.
    for provider in state.store.all("provider"){
        if let Ok(route)=gateway::route_from_provider(state,&provider,None){
            if supported(&route){return Ok(route.id);}
        }
    }
    Err("자동 작업에 연결된 네이티브 도구 지원 모델이 없습니다. 모델 설정에서 제공자를 연결해 주세요.".into())
}


fn prompt_job(state:&AppState,id:&str)->Option<Value>{
    state.store.get("job",id).filter(|j|
        j["kind"]=="prompt"
            && j["input"]["clientSurface"]=="native_agent_panel")
}
// Reuse the same sealed witness for the Native panel and its read-only
// artifact viewer. A model claim or a standalone path never authorizes reads.
fn settled_witness(job:&Value)->(&Value,&'static str){
    let kernel=&job["nativeEvidenceKernelFinal"];
    if kernel["scope"]=="acceptance_artifact_paths_only"
        && kernel["entries"].as_object().is_some_and(|rows|!rows.is_empty()) {
        (kernel,"kernel_checks")
    }else{(&job["nativeEvidenceFinal"],"owner_checks")}
}
fn pending(state:&AppState,job:&Value)->Option<Value>{
    if job["status"]!="running"{return None;}
    let session=job["sessionId"].as_str()?;
    let id=job["id"].as_str()?;
    state.store.pending_run_approvals(id,session).ok()?.into_iter().find(|a|
        a["id"].as_str().is_some_and(|approval|
            state.approvals.lock().unwrap().contains_key(approval)))
}
/// The receipt is an actual kernel record; show its identity and status
/// without returning tool input arguments, raw file contents or secret output.
fn project_tool_receipt(receipt:&Value)->Value{
    json!({"id":receipt["id"],"tool":receipt["tool"],
        "success":receipt["success"],"step":receipt["step"]})
}

/// One owner-facing projection for both the bounded run snapshot and
/// explicitly requested historical pages; raw event journal is never changed.
fn project_run_event(event:&Value)->Value{
    json!({"kind":event["kind"].as_str().or_else(||event["type"].as_str())
        .unwrap_or("event"),"detail":event})
}

/// Only offer the two manual-observation buttons for a *single* uncertain
/// tool. A paid model outcome or generic verification failure is not a tool
/// effect the owner can safely reconcile.
fn reconciliable_tool(job:&Value)->bool{
    job["status"]=="needs_review"
        && job["cancelRequested"]!=true
        && job["nativeState"]["status"]=="needs_review"
        && job["nativeState"]["modelInFlight"]!=true
        && job["nativeState"]["inFlight"].as_array()
            .is_some_and(|calls|calls.len()==1
                && !job["nativeState"]["receipts"].as_array().is_some_and(|receipts|
                    receipts.iter().any(|r|r["id"]==calls[0]["id"])))
}
fn safe_native_resume(state:&AppState,job:&Value)->bool{
    matches!(job["status"].as_str(),Some("failed"|"interrupted"))
        && job["nativeState"]["status"]=="running"
        && job["nativeState"]["modelInFlight"]!=true
        && job["nativeState"]["inFlight"].as_array().is_some_and(Vec::is_empty)
        && job["nativeInFlight"]!=true && job["cancelRequested"]!=true
        // Do not trust only the snapshot: a separately journaled host effect
        // may still have an unknown outcome after a torn write/checkpoint.
        && job["id"].as_str().is_some_and(|id|
            state.store.run_has_uncertain_operation(id).is_ok_and(|unknown|!unknown))
}
pub(crate) fn project(state:&AppState,job:&Value)->Value{
    let snapshot=&job["nativeState"];
    let result=&job["result"];
    let awaiting=pending(state,job);
    let status=if awaiting.is_some(){"awaiting_approval"}else {
        match job["status"].as_str().unwrap_or("queued"){
            "needs_review" if reconciliable_tool(job)=>"in_doubt",
            "needs_review" if snapshot["error"].as_str()
                .is_some_and(|e|e.contains("budget")||e.contains("limit"))=>"exhausted",
            "needs_review"=>"needs_review",
            "failed"|"interrupted" if safe_native_resume(state,job)=>"interrupted",
            "failed"=>"failed",
            "interrupted"=>"needs_review",
            "queued"=>"queued","running"=>"running",
            "completed"=>"completed","cancelled"=>"cancelled",
            other=>other
        }
    };
    // Preserve legacy display status while exposing the shared Chat/Room/SDK
    // runtime phase as a separate, stable machine-readable field.
    let phase=dominion_agent_sdk::RunPhase::from_host_status(status)
        .map(dominion_agent_sdk::RunPhase::as_str)
        .unwrap_or("needs_review");
    let m=&job["nativeModelUsage"];
    let usage=if m["reportedCalls"].as_u64().unwrap_or(0)>0 {
        json!({"prompt_tokens":m["inputTokens"].as_u64().unwrap_or(0),
            "completion_tokens":m["outputTokens"].as_u64().unwrap_or(0),
            "cached_prompt_tokens":m["cacheReadTokens"].as_u64().unwrap_or(0)})
    }else {Value::Null};
    let approval=awaiting.map(|a|json!({"id":a["id"],
        "name":a["tool"],"arguments":a["args"]})).unwrap_or(Value::Null);
    // List and detail responses share this projection. A large historical
    // run must not clone thousands of complete events on every idle poll.
    // The host stores a bounded newest-first-window plus an exact dropped
    // count. Legacy records without that count remain compatible.
    let event_rows=job["events"].as_array();
    let events_dropped=job["eventsDropped"].as_u64()
        .and_then(|n|usize::try_from(n).ok()).unwrap_or(0);
    let retained_hidden=event_rows.map(|rows|rows.len().saturating_sub(60))
        .unwrap_or(0);
    let events_omitted=events_dropped.saturating_add(retained_hidden);
    let mut events=event_rows.map(|rows|rows.iter().skip(retained_hidden)
        .map(project_run_event).collect::<Vec<_>>()).unwrap_or_default();
    if events.is_empty() {
        // The kernel already persisted these receipts and in-flight intents
        // while running. Project their *real* progress, not synthetic timers.
        if let Some(receipts)=snapshot["receipts"].as_array(){
            for receipt in receipts.iter().rev().take(3).rev(){
                events.push(json!({"kind":if receipt["success"]==true {
                    "tool_completed"
                }else{"tool_failed"},
                    "detail":{"tool":receipt["tool"],"step":receipt["step"],
                        "operationId":receipt["id"]}
                }));
            }
        }
        if snapshot["modelInFlight"]==true {
            events.push(json!({"kind":"model_started","detail":{
                "phase":"in_flight","modelCall":snapshot["modelCalls"]
            }}));
        }
        if let Some(calls)=snapshot["inFlight"].as_array(){
            for call in calls.iter().take(3){
                events.push(json!({"kind":"tool_started",
                    "detail":{"tool":call["tool"],"operationId":call["id"]}
                }));
            }
        }
    }
    // This is an owner-visible, bounded projection of durable kernel receipts,
    // not the raw tool result or its potentially sensitive arguments. A tool
    // receipt is evidence of dispatch, NOT independent acceptance verification.
    let all_receipts=snapshot["receipts"].as_array();
    let tool_receipts=all_receipts.map(|receipts|receipts.iter().rev().take(40).rev()
        .map(project_tool_receipt).collect::<Vec<_>>()).unwrap_or_default();
    let omitted_receipts=all_receipts.map(|receipts|
        receipts.len().saturating_sub(tool_receipts.len())).unwrap_or(0);
    // Only the host-sealed owner acceptance witness is eligible here.
    // Do not use model-claimed files, re-read the live workspace, or expose
    // raw artifact bytes. A captured file state does NOT imply criteria pass.
    let (final_witness,evidence_origin)=settled_witness(job);
    // A resumed job can retain the previous attempt's final witness while
    // queued/running. Never display that historical snapshot as this run's
    // settled outcome until the current run reaches a terminal state.
    let terminal=matches!(job["status"].as_str(),
        Some("completed"|"failed"|"cancelled"|"needs_review"));
    let artifact_evidence=if terminal &&
        final_witness["scope"]=="acceptance_artifact_paths_only" {
        final_witness["entries"].as_object().filter(|entries|!entries.is_empty())
            .map(|entries|{
                let visible=entries.iter().take(30).map(|(path,entry)|json!({
                    "path":path,"state":entry["state"],
                    "bytes":entry["bytes"],"sha256":entry["sha256"]
                })).collect::<Vec<_>>();
                json!({"captureComplete":final_witness["complete"],
                    "origin":evidence_origin,"entries":visible,
                    "omitted":entries.len().saturating_sub(visible.len())})
            }).unwrap_or(Value::Null)
    }else {Value::Null};
    // A single uncertain call is actionable only when its identity is visible.
    // Never expose the stored raw arguments, secrets or shell command.
    let uncertain_action=if status=="in_doubt" {
        let action=&snapshot["inFlight"][0];
        let tool=action["tool"].as_str().unwrap_or("");
        let target=if matches!(tool,
            "workspace_write"|"workspace_replace"|"workspace_replace_range"
            |"workspace_read"|"workspace_read_range"
            |"file_write"|"file_replace"|"file_read") {
            action["arguments"]["path"].as_str()
                .filter(|path|!path.is_empty() && path.chars().count()<=300)
        }else{None};
        json!({"id":action["id"],"tool":tool,"targetPath":target})
    }else{Value::Null};
    // The native provider already journals bounded provisional text and
    // detected call identities while streaming. Surface only its current
    // receiving phase; an interrupted or settled generation must never look
    // like a confirmed result. Tool arguments are not part of this view.
    // Native SDK jobs persist their host execution under the SAME job ID.
    // Link the owner UI to that real journal, never invent an execution
    // reference for merely queued tasks or unrelated records.
    let execution_ref=job["id"].as_str().and_then(|id| {
        state.store.get("execution",id).filter(|execution|
            job["sessionId"].is_null() || execution["sessionId"]==job["sessionId"])
            .map(|_|json!({"version":1,"surface":"sdk","runId":id,
                "parentRunId":Value::Null,"executionId":id}))
    }).unwrap_or(Value::Null);
    let stream=&job["nativeStream"];
    let stream_progress=if job["status"]=="running" && stream["stage"]=="receiving" {
        let visible=stream["visibleTail"].as_str().unwrap_or("")
            .chars().rev().take(1600).collect::<Vec<_>>()
            .into_iter().rev().collect::<String>();
        let calls=stream["pendingCalls"].as_array()
            .map(|items|items.iter().take(12).filter_map(|call|{
                let id=call["id"].as_str().filter(|s|!s.is_empty())?;
                let name=call["name"].as_str().filter(|s|!s.is_empty())?;
                Some(json!({"id":id,"name":name}))
            }).collect::<Vec<_>>()).unwrap_or_default();
        if visible.is_empty() && calls.is_empty() {Value::Null}
        else {json!({"stage":"receiving","visibleTail":visible,"pendingCalls":calls})}
    }else{Value::Null};
    json!({
        "id":job["id"],"status":status,"phase":phase,
        "runRef":execution_ref,
        "instruction":job["input"]["prompt"],
        "algorithmId":job["nativeAlgorithm"]["id"].as_str()
            .or_else(||job["input"]["algorithmId"].as_str()).unwrap_or("pi-sdk-1.7.0-v1"),
        "algorithmRevision":job["nativeAlgorithm"]["revision"],
        "answer":result["answer"].as_str().or_else(||snapshot["answer"].as_str()),
        "error":job["error"].as_str()
            .or_else(||result["reason"].as_str())
            .or_else(||snapshot["error"].as_str()),
        "checkpoint":{
            "state":{"state":status},
            "rounds":snapshot["step"].as_u64().unwrap_or(0),
            "toolCalls":snapshot["receipts"].as_array().map(Vec::len)
                .or_else(||result["toolCalls"].as_u64().map(|n|n as usize)).unwrap_or(0),
            "toolBudget":job["input"]["limits"]["maxToolCalls"],
            "answer":snapshot["answer"],"usage":usage,
            "verificationChecks":snapshot["checks"],
            "toolReceipts":tool_receipts,"toolReceiptsOmitted":omitted_receipts,
            "artifactEvidence":artifact_evidence,
            "pendingCall":approval,"uncertainAction":uncertain_action,
            "nativeStream":stream_progress,"events":events,
            "eventsOmitted":events_omitted,
            "eventsDropped":events_dropped
        }
    })
}
#[derive(serde::Deserialize)]
pub struct EventPageQuery{
    before:Option<usize>,
    limit:Option<usize>,
}

/// A bounded, explicit history page for an owner-scoped Native panel run.
/// The existing /api/sdk/runs list and detail stay O(60) in event payload,
/// while old receipts are recoverable without re-running any model or tool.
pub async fn events(
    State(state):State<AppState>,Path(id):Path<String>,Query(page):Query<EventPageQuery>
)->Response{
    let Some(job)=prompt_job(&state,&id) else {
        return error(StatusCode::NOT_FOUND,"자동 작업 기록을 찾지 못했습니다.");
    };
    let rows=job["events"].as_array();
    let earliest=job["eventsDropped"].as_u64()
        .and_then(|n|usize::try_from(n).ok()).unwrap_or(0);
    let total=earliest.saturating_add(rows.map(Vec::len).unwrap_or(0));
    let end=page.before.unwrap_or(total);
    let limit=page.limit.unwrap_or(40);
    if end<earliest || end>total || limit==0 || limit>40 {
        return error(StatusCode::BAD_REQUEST,
            "이전 기록 페이지의 커서 또는 요청 개수가 유효하지 않습니다.");
    }
    let start=end.saturating_sub(limit).max(earliest);
    let events=rows.map(|items|items[start-earliest..end-earliest].iter()
        .map(project_run_event).collect::<Vec<_>>()).unwrap_or_default();
    Json(json!({"events":events,"total":total,"from":start,"to":end,
        "earliestAvailable":earliest,"eventsDropped":earliest,
        "nextBefore":if start==earliest {Value::Null}else{json!(start)}})).into_response()
}

/// Page verified kernel dispatch receipts without exposing arguments or
/// inventing external acceptance evidence. This is read-only and scoped to
/// the exact owner-visible Native panel run.
pub async fn receipts(
    State(state):State<AppState>,Path(id):Path<String>,Query(page):Query<EventPageQuery>
)->Response{
    let Some(job)=prompt_job(&state,&id) else {
        return error(StatusCode::NOT_FOUND,"자동 작업 기록을 찾지 못했습니다.");
    };
    let rows=job["nativeState"]["receipts"].as_array();
    let total=rows.map(Vec::len).unwrap_or(0);
    let end=page.before.unwrap_or(total);
    let limit=page.limit.unwrap_or(40);
    if end>total || limit==0 || limit>40 {
        return error(StatusCode::BAD_REQUEST,
            "도구 영수증 페이지의 커서 또는 요청 개수가 유효하지 않습니다.");
    }
    let start=end.saturating_sub(limit);
    let receipts=rows.map(|items|items[start..end].iter()
        .map(project_tool_receipt).collect::<Vec<_>>()).unwrap_or_default();
    Json(json!({"receipts":receipts,"total":total,"from":start,"to":end,
        "nextBefore":if start==0 {Value::Null}else{json!(start)}})).into_response()
}

/// Reopen only a settled, host-witnessed UTF-8 artifact. The sealed digest
/// ties the content to the run's original workspace and final file bytes.
/// No arbitrary workspace browse, stale-file view or tool output exposure.
pub async fn artifact_preview(
    State(state):State<AppState>,Path(id):Path<String>,Json(body):Json<Value>
)->Response {
    use sha2::Digest;
    let Some(job)=prompt_job(&state,&id) else {
        return error(StatusCode::NOT_FOUND,"SDK 작업을 찾지 못했습니다.");
    };
    if job["status"]!="completed" {
        return error(StatusCode::CONFLICT,"완료된 작업의 파일만 열 수 있습니다.");
    }
    let Some(path)=body["path"].as_str()
        .filter(|p|!p.is_empty()&&p.len()<=4096) else {
        return error(StatusCode::BAD_REQUEST,"산출물 경로를 지정하세요.");
    };
    let (witness,_)=settled_witness(&job);
    if witness["scope"]!="acceptance_artifact_paths_only"{
        return error(StatusCode::NOT_FOUND,"저장된 산출물 증거가 없습니다.");
    }
    let Some(file)=witness["entries"].get(path) else {
        return error(StatusCode::NOT_FOUND,"이 작업의 검증된 산출물이 아닙니다.");
    };
    if file["state"]!="file" {
        return error(StatusCode::CONFLICT,"해당 산출물은 읽을 수 있는 파일이 아닙니다.");
    }
    let Some(expected)=file["sha256"].as_str().filter(|s|
        s.len()==64 && s.bytes().all(|c|c.is_ascii_hexdigit())) else {
        return error(StatusCode::CONFLICT,"파일 검증 기록이 불완전합니다.");
    };
    const MAX_PREVIEW:u64=128*1024;
    if !file["bytes"].as_u64().is_some_and(|n|n<=MAX_PREVIEW){
        return error(StatusCode::PAYLOAD_TOO_LARGE,"미리보기는 128KiB 이하 파일만 지원합니다.");
    }
    let Ok(workspace)=crate::features::collaboration::worktree::for_job(&state,&job)
        else {return error(StatusCode::CONFLICT,"원래 작업공간을 찾지 못했습니다.");};
    let Ok(root)=std::fs::canonicalize(&workspace)
        else {return error(StatusCode::CONFLICT,"원래 작업공간이 존재하지 않습니다.");};
    let root_digest=crate::host::execution::native_evidence::digest(
        &json!(root.to_string_lossy().to_string()));
    if witness["workspaceRootDigest"]!=root_digest {
        return error(StatusCode::CONFLICT,"작업공간이 기록 당시와 달라졌습니다.");
    }
    let Ok(target)=crate::host::execution::native_evidence::resolve_canonical_workspace_path(
        &root,path) else {
        return error(StatusCode::BAD_REQUEST,"작업공간 밖 파일은 열 수 없습니다.");
    };
    let Ok(meta)=std::fs::symlink_metadata(&target) else {
        return error(StatusCode::CONFLICT,"저장된 산출물 파일이 없습니다.");
    };
    if !meta.file_type().is_file() || meta.len()>MAX_PREVIEW {
        return error(StatusCode::CONFLICT,"현재 산출물의 파일 유형 또는 크기가 변경됐습니다.");
    }
    // Bound actual read bytes as well as the metadata preflight. Another
    // process can grow a file after stat; it must not force an unbounded
    // allocation in the local UI's read-only preview route.
    use std::io::Read;
    let Ok(file_handle)=std::fs::File::open(&target) else {
        return error(StatusCode::CONFLICT,"산출물 파일을 열 수 없습니다.");
    };
    let mut bytes=Vec::with_capacity(meta.len() as usize);
    if file_handle.take(MAX_PREVIEW+1).read_to_end(&mut bytes).is_err() {
        return error(StatusCode::CONFLICT,"산출물 파일을 읽을 수 없습니다.");
    }
    if bytes.len() as u64>MAX_PREVIEW ||
        bytes.len() as u64!=file["bytes"].as_u64().unwrap_or(u64::MAX) ||
        format!("{:x}",sha2::Sha256::digest(&bytes))!=expected.to_ascii_lowercase() {
        return error(StatusCode::CONFLICT,"산출물이 저장된 검증 시점 이후 변경됐습니다.");
    }
    let Ok(content)=String::from_utf8(bytes) else {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "텍스트 파일만 미리보기할 수 있습니다.");
    };
    ([(axum::http::header::CACHE_CONTROL,"private, no-store"),
      (axum::http::header::X_CONTENT_TYPE_OPTIONS,"nosniff")],
      Json(json!({"path":path,"content":content,"sha256":expected,
        "bytes":meta.len(),"verifiedAgainst":"settled_host_witness"}))).into_response()
}

pub async fn list(State(state):State<AppState>)->Response{
    match state.store.recent_native_panel_jobs(30){
        Ok(rows)=>Json(json!(rows.iter().map(|job|project(&state,job))
            .collect::<Vec<_>>())).into_response(),
        Err(_)=>error(StatusCode::INTERNAL_SERVER_ERROR,
            "SDK 작업 이력을 조회하지 못했습니다."),
    }
}
pub async fn one(State(state):State<AppState>,Path(id):Path<String>)->Response{
    match prompt_job(&state,&id){
        Some(job)=>Json(project(&state,&job)).into_response(),
        None=>error(StatusCode::NOT_FOUND,"SDK 작업을 찾지 못했습니다.")
    }
}
pub async fn create(State(state):State<AppState>,Json(body):Json<Value>)->Response{
    let Some(instruction)=body["instruction"].as_str()
        .filter(|s|!s.trim().is_empty()&&s.len()<=64000)
    else{return error(StatusCode::BAD_REQUEST,"작업 지시를 입력하세요.");};
    let verify=body["verifyCommand"].as_str().map(str::trim).unwrap_or("");
    if verify.len()>2048 {
        return error(StatusCode::BAD_REQUEST,"검증 명령이 너무 깁니다.");
    }
    let id=match native_panel_provider(&state,body["providerId"].as_str()){
        Ok(id)=>id,
        Err(message)=>return error(StatusCode::BAD_REQUEST,&message),
    };
    let mut input=json!({"prompt":instruction,"toolsEnabled":true,
        "toolsExecutionEnabled":true,"providerId":id,
        "clientSurface":"native_agent_panel"});
    // Preserve the old /api/harness/runs authority footprint while moving
    // its new tasks into the native job kernel. The former API exposed only
    // workspace file operations and a shell; do not silently grant MCP,
    // browser, remote account, network or arbitrary filesystem capabilities.
    // The existing SDK adapter forwards optional algorithm selection to the
    // single validated job API, without introducing a new execution path.
    if let Some(id)=body.get("algorithmId") {
        input["algorithmId"]=id.clone();
    }
    if body["harnessCompat"]==true {
        input["harnessCompat"]=json!(true);
        input["allowedTools"]=json!([
            "workspace_list","workspace_read","workspace_read_range",
            "workspace_replace","workspace_replace_range",
            "workspace_write","shell_exec"
        ]);
        input["maxToolCalls"]=json!(160);
    }
    // Main's public run contract also accepts an explicit model and a
    // round budget. Apply both to the actual Rust job, never just echo them.
    if let Some(model)=body["model"].as_str().filter(|model|!model.trim().is_empty()){
        let route=match gateway::resolve(&state,&id,Some(model)){
            Ok(route)=>route,
            Err(message)=>return error(StatusCode::BAD_REQUEST,&message),
        };
        if route.kind=="cli" || route.tool_mode=="compat"{
            return error(StatusCode::BAD_REQUEST,
                "이 모델은 네이티브 작업 도구 실행을 지원하지 않습니다.");
        }
        // Provider defaults are not a capability grant for an owner-selected
        // different model. Reject exact model-level toolCalling=false BEFORE
        // persisting a job or making a billable model request.
        if let Err(reason)=route.capabilities.require_native_tools(){
            return error(StatusCode::BAD_REQUEST,&reason);
        }
        input["model"]=json!(route.model);
    }
    if let Some(rounds)=body["maxRounds"].as_u64(){
        let rounds=rounds.clamp(1,80);
        input["maxSteps"]=json!(rounds);
        input["maxModelCalls"]=json!(rounds);
    }
    if let Some(limit)=body["maxToolCalls"].as_u64(){
        input["maxToolCalls"]=json!(limit.clamp(1,4096));
    }
    if !verify.is_empty(){
        input["acceptanceChecks"]=json!([{"type":"command_succeeded",
            "command":verify}]);
        input["ownerInstructions"]=json!(format!(
            "사용자가 검증 명령을 지정했습니다: {verify}. 작업을 마친 뒤 실행하고 결과를 확인하세요."
        ));
    }
    // The same validated job creation endpoint used by the public TS SDK.
    let response=jobs::create(State(state.clone()),
        Json(json!({"kind":"prompt","input":input}))).await;
    let status=response.status();
    if !status.is_success(){return response;}
    let bytes=match to_bytes(response.into_body(),1024*1024).await {
        Ok(b)=>b,Err(_)=>return error(StatusCode::INTERNAL_SERVER_ERROR,
            "작업 응답을 읽지 못했습니다.")
    };
    match serde_json::from_slice::<Value>(&bytes){
        Ok(job)=>(status,Json(project(&state,&job))).into_response(),
        Err(_)=>error(StatusCode::INTERNAL_SERVER_ERROR,
            "작업 응답이 올바르지 않습니다.")
    }
}
/// The public SDK run route steers only its own native-panel jobs.
pub async fn steer(State(state):State<AppState>,Path(id):Path<String>,
    Json(body):Json<Value>)->Response {
    if prompt_job(&state,&id).is_none(){
        return error(StatusCode::NOT_FOUND,"SDK 작업을 찾지 못했습니다.");
    }
    let response=jobs::steer(State(state.clone()),Path(id.clone()),Json(body)).await;
    if !response.status().is_success(){return response;}
    one(State(state),Path(id)).await
}
pub async fn cancel(State(state):State<AppState>,Path(id):Path<String>)->Response{
    let Some(job)=prompt_job(&state,&id) else {
        return error(StatusCode::NOT_FOUND,"SDK 작업을 찾지 못했습니다.");
    };
    let session=job["sessionId"].as_str().map(str::to_string);
    let response=jobs::cancel(State(state.clone()),Path(id.clone())).await;
    if !response.status().is_success(){return response;}
    // A stopped native-panel job owns a dedicated session. Settle its
    // pending approval waiters AFTER the durable job cancellation, so the
    // generic approval inbox cannot later offer an orphaned Allow button.
    // An unsuccessful cancellation must not withdraw an active approval.
    if let Some(session)=session {
        crate::conversation::chat::close_session_approvals(&state,&session);
    }
    one(State(state),Path(id)).await
}
// Approval and refusal both bind the exact live call ID to the current
// owner-visible SDK run. Refusal cannot be redirected to another session.
async fn resolve_scoped_tool(state:AppState,id:String,body:Value,allow:bool)->Response{
    let Some(job)=prompt_job(&state,&id) else {
        return error(StatusCode::NOT_FOUND,"SDK 작업을 찾지 못했습니다.");
    };
    let Some(a)=pending(&state,&job) else {
        return error(StatusCode::CONFLICT,"승인 대기 중인 실제 도구 호출이 없습니다.");
    };
    if body["callId"]!=a["id"] {
        return error(StatusCode::CONFLICT,"승인 대상 도구 ID가 변경되었습니다.");
    }
    let response=approvals::resolve_approval(
        State(state.clone()),Json(json!({"id":a["id"],"allow":allow}))).await;
    if !response.status().is_success(){return response;}
    one(State(state),Path(id)).await
}
pub async fn approve(
    State(state):State<AppState>,Path(id):Path<String>,Json(body):Json<Value>
)->Response{
    resolve_scoped_tool(state,id,body,true).await
}
pub async fn deny(
    State(state):State<AppState>,Path(id):Path<String>,Json(body):Json<Value>
)->Response{
    resolve_scoped_tool(state,id,body,false).await
}
pub async fn resume(State(state):State<AppState>,Path(id):Path<String>)->Response{
    let Some(job)=prompt_job(&state,&id) else {
        return error(StatusCode::NOT_FOUND,"SDK 작업을 찾지 못했습니다.");
    };
    if !safe_native_resume(&state,&job) {
        return error(StatusCode::CONFLICT,
            "확정되지 않은 실행이 있거나 커널이 종료됐습니다. 상태를 확인하고 새 작업으로 시작하세요.");
    }
    let Some(updated)=state.store.patch_if("job",&id,"status",&job["status"],
        &json!({"status":"queued","availableAt":null,"error":null,
            "attempts":0,"recovered":true})) else {
        return error(StatusCode::CONFLICT,"재개 중 작업 상태가 바뀌었습니다.");
    };
    state.store.audit("sdk.main_ui_safe_resume",json!({"jobId":id}));
    state.bus.record("job",&updated);
    // Resume is an explicit user action. Wake the existing Rust worker
    // immediately, rather than waiting for the five-second idle poll.
    state.job_wakeup.notify_one();
    Json(project(&state,&updated)).into_response()
}
pub async fn reconcile(
    State(state):State<AppState>,Path(id):Path<String>,Json(body):Json<Value>
)->Response{
    let Some(job)=prompt_job(&state,&id) else{
        return error(StatusCode::NOT_FOUND,"SDK 작업을 찾지 못했습니다.");
    };
    if job["status"]!="needs_review" || job["cancelRequested"]==true {
        return error(StatusCode::CONFLICT,"수동 확인 대상이 아니거나 이미 취소된 작업입니다.");
    }
    let Some(details)=body["details"].as_str().map(str::trim)
        .filter(|text|!text.is_empty()&&text.len()<=8192)
    else{return error(StatusCode::BAD_REQUEST,"확인한 결과를 입력하세요.");};
    let Some(applied)=body["applied"].as_bool() else {
        return error(StatusCode::BAD_REQUEST,"적용 여부가 필요합니다.");
    };
    let Ok(mut snapshot)=serde_json::from_value::<dominion_sdk::harness::Snapshot>(
        job["nativeState"].clone()) else{
        return error(StatusCode::CONFLICT,"재개 가능한 Rust SDK 체크포인트가 없습니다.");
    };
    let action=match snapshot.reconcile_tool_observation(applied,details) {
        Ok(action)=>action,
        Err(message)=>return error(StatusCode::CONFLICT,&message),
    };
    let operation_id=format!("native-op-{id}-{}",action.id);
    let operation=state.store.get("execution_operation",&operation_id);
    if operation.as_ref().is_some_and(|o|
        o["runId"]!=id || o["tool"]!=action.tool
            || o["args"]!=action.arguments) {
        return error(StatusCode::CONFLICT,
            "원래의 도구 실행 기록과 수동 확인 대상이 일치하지 않습니다.");
    }
    let old_directive=job["nativeDirective"].as_str().unwrap_or("");
    let recovery_rule=if applied {
        "The effect may already exist. Never repeat the observed operation. Perform read-only inspection before any new mutation."
    }else{
        "The owner found no applied effect. Reinspect the current state before planning a safe retry."
    };
    let directive=format!(
        "{old_directive}\n\nOWNER MANUAL RECOVERY: The uncertain {} operation {} was observed {}. Operator note: {}. This observation is NOT independently verified and is NOT a successful tool receipt. {}",
        action.tool,action.id,if applied{"APPLIED"}else{"NOT APPLIED"},details,recovery_rule);
    if directive.len()>32000 {
        return error(StatusCode::CONFLICT,"복구 지시가 너무 깁니다.");
    }
    let observation=json!({
        "applied":applied,"details":details,
        "actionId":action.id,"tool":action.tool,"arguments":action.arguments,
        "recordedAt":chrono::Utc::now().to_rfc3339(),
        "kind":"owner_observation_not_execution_proof",
        "requiresInspection":applied
    });
    // A tool observation must settle its host operation and SDK checkpoint
    // atomically. The old two-CAS sequence could clear outcomeUnknown before
    // a concurrent owner cancellation made the job checkpoint fail.
    let mut conditions=vec![
        ("job",id.as_str(),"status",json!("needs_review")),
        ("job",id.as_str(),"nativeState",job["nativeState"].clone()),
        ("job",id.as_str(),"attempts",job["attempts"].clone()),
        ("job",id.as_str(),"cancelRequested",job["cancelRequested"].clone()),
        ("job",id.as_str(),"nativeDirective",job["nativeDirective"].clone()),
    ];
    let mut patches=vec![("job",id.as_str(),json!({
        "status":"interrupted","nativeState":snapshot,
        "nativeInFlight":false,"nativeOwnerObservation":observation,
        "nativeDirective":directive,"error":null
    }))];
    if let Some(ref operation)=operation {
        if operation["outcomeUnknown"]!=true {
            return error(StatusCode::CONFLICT,
                "도구 실행 결과가 이미 확정됐습니다. 기록을 다시 확인하세요.");
        }
        conditions.extend([
            ("execution_operation",operation_id.as_str(),"status",operation["status"].clone()),
            ("execution_operation",operation_id.as_str(),"outcomeUnknown",json!(true)),
            ("execution_operation",operation_id.as_str(),"runId",json!(id)),
            ("execution_operation",operation_id.as_str(),"tool",json!(action.tool)),
            ("execution_operation",operation_id.as_str(),"args",action.arguments.clone()),
        ]);
        patches.push(("execution_operation",operation_id.as_str(),json!({
            "status":"manually_reconciled","outcomeUnknown":false,
            "ownerObservation":observation,
            "reconciledAt":chrono::Utc::now().to_rfc3339()
        })));
    }
    let changed=match state.store.patch_records_if_fields(&conditions,&patches) {
        Ok(Some(records))=>records,
        Ok(None)=>return error(StatusCode::CONFLICT,
            "수동 확인 중 실행 소유권이나 영수증이 변경됐습니다. 다시 확인하세요."),
        Err(_)=>return error(StatusCode::INTERNAL_SERVER_ERROR,
            "수동 복구 기록을 원자적으로 저장하지 못했습니다."),
    };
    let updated=changed.into_iter().next().expect("job was patched");
    state.store.audit("sdk.main_ui_reconciled_observation",json!({
        "jobId":id,"actionId":action.id,"tool":action.tool,
        "applied":applied,"replayed":false,"independentlyVerified":false
    }));
    state.bus.record("job",&updated);
    Json(project(&state,&updated)).into_response()
}

#[cfg(test)]
mod tests{
    use super::*;
    fn temporary_state()->(AppState,std::path::PathBuf){
        let root=std::env::temp_dir().join(format!("sdk-main-route-{}",uuid::Uuid::new_v4()));
        let cfg=crate::config::Config{port:0,data_dir:root.join("data"),
            web_dir:root.join("web"),workspace:root.join("work")};
        let state=AppState::new(cfg.clone(),
            crate::db::Store::open(&cfg.db_path()).unwrap(),
            crate::vault::Vault::open(&cfg.key_path()));
        state.store.put("provider",&json!({
            "id":"native-main-default","name":"Mock native provider",
            "enabled":true,"kind":"openai","toolMode":"native",
            "local":true,"model":"test-native",
            "baseUrl":"http://127.0.0.1:9/v1"
        })).unwrap();
        (state,root)
    }
    #[test]
    fn native_ui_run_links_to_the_real_persisted_execution_journal_only(){
        let (state,root)=temporary_state();
        let job=state.store.put("job",&json!({
            "id":"run-one","kind":"prompt","status":"running",
            "sessionId":"owner","input":{"prompt":"Inspect code",
                "clientSurface":"native_agent_panel"}
        })).unwrap();
        let pending=project(&state,&job);
        assert!(pending["runRef"].is_null(),"queued work has no execution yet");
        state.store.put("execution",&json!({
            "id":"run-one","sessionId":"someone-else","status":"running"
        })).unwrap();
        assert!(project(&state,&job)["runRef"].is_null(),
            "an execution in a different session must never be exposed");
        state.store.put("execution",&json!({
            "id":"run-one","sessionId":"owner","status":"running"
        })).unwrap();
        let live=project(&state,&job);
        assert_eq!(live["runRef"]["executionId"],"run-one");
        assert_eq!(live["runRef"]["runId"],"run-one");
        assert_eq!(live["runRef"]["surface"],"sdk");
        assert!(live["runRef"]["parentRunId"].is_null());
        let _=std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn explicit_model_without_native_tools_is_rejected_before_enqueue(){
        let (state,root)=temporary_state();
        let mut provider=state.store.get("provider","native-main-default").unwrap();
        provider["modelCapabilities"]=json!({
            "test-native":{"toolCalling":true},
            "model-without-tools":{"toolCalling":false},
            "model-with-tools":{"toolCalling":true}
        });
        state.store.put("provider",&provider).unwrap();
        let denied=create(State(state.clone()),Json(json!({
            "instruction":"Write a file using authorized tools",
            "providerId":"native-main-default","model":"model-without-tools"
        }))).await;
        assert_eq!(denied.status(),StatusCode::BAD_REQUEST,
            "an exact model override must not inherit provider default tool access");
        let body:Value=serde_json::from_slice(&to_bytes(
            denied.into_body(),1024*1024).await.unwrap()).unwrap();
        assert!(body["error"].as_str().unwrap_or("").contains("네이티브 도구"));
        assert!(state.store.recent_native_panel_jobs(30).unwrap().is_empty(),
            "rejected unsupported models must not create queued jobs");

        let accepted=create(State(state.clone()),Json(json!({
            "instruction":"Inspect a file","providerId":"native-main-default",
            "model":"model-with-tools"
        }))).await;
        assert_eq!(accepted.status(),StatusCode::ACCEPTED);
        let output:Value=serde_json::from_slice(&to_bytes(
            accepted.into_body(),1024*1024).await.unwrap()).unwrap();
        let saved=state.store.get("job",output["id"].as_str().unwrap()).unwrap();
        assert_eq!(saved["input"]["model"],"model-with-tools");
        crate::test_support::cleanup_dir(root);
    }

    #[tokio::test]
    async fn native_run_api_forwards_algorithm_and_returns_pinned_revision(){
        let (state,root)=temporary_state();
        let response=create(State(state.clone()),Json(json!({
            "instruction":"Inspect code",
            "algorithmId":"focused-v1"
        }))).await;
        assert_eq!(response.status(),StatusCode::ACCEPTED);
        let body=to_bytes(response.into_body(),1024*1024).await.unwrap();
        let view:Value=serde_json::from_slice(&body).unwrap();
        assert_eq!(view["algorithmId"],"focused-v1");
        assert!(view["algorithmRevision"].is_null());
        let job=state.store.get("job",view["id"].as_str().unwrap()).unwrap();
        assert_eq!(job["input"]["algorithmId"],"focused-v1");
        let mut pinned=job.clone();
        pinned["nativeAlgorithm"]=json!({"id":"focused-v1","format":1,
            "revision":"focused-v1.2026-11-20-r1"});
        let projected=project(&state,&pinned);
        assert_eq!(projected["algorithmId"],"focused-v1");
        assert_eq!(projected["algorithmRevision"],"focused-v1.2026-11-20-r1");
        let rejected=create(State(state.clone()),Json(json!({
            "instruction":"Inspect code",
            "algorithmId":"unknown-v9"
        }))).await;
        assert_eq!(rejected.status(),StatusCode::BAD_REQUEST);
        let _=std::fs::remove_dir_all(root);
    }
    #[tokio::test]
    async fn pinned_main_ui_creates_a_real_validated_rust_job_and_can_cancel(){
        let (state,root)=temporary_state();
        let response=create(State(state.clone()),Json(json!({
            "instruction":"Inspect Rust code and verify the result",
            "verifyCommand":"cargo test --workspace"
        }))).await;
        assert_eq!(response.status(),StatusCode::ACCEPTED);
        let bytes=to_bytes(response.into_body(),1024*1024).await.unwrap();
        let shown:Value=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(shown["status"],"queued");
        assert_eq!(shown["instruction"],"Inspect Rust code and verify the result");
        let id=shown["id"].as_str().unwrap();
        let job=state.store.get("job",id).unwrap();
        assert_eq!(job["kind"],"prompt");
        assert_eq!(job["input"]["clientSurface"],"native_agent_panel");
        assert_eq!(job["input"]["providerId"],"native-main-default");
        assert_eq!(job["input"]["checks"][0]["type"],"tool_succeeded");
        assert_eq!(job["input"]["checks"][0]["tool"],"shell_exec");
        assert_eq!(job["input"]["checks"][0]["contains"],"cargo test --workspace");
        let listed=list(State(state.clone())).await;
        assert_eq!(listed.status(),StatusCode::OK);
        let listed:Value=serde_json::from_slice(&to_bytes(
            listed.into_body(),1024*1024).await.unwrap()).unwrap();
        assert_eq!(listed[0]["id"],id);
        assert_eq!(one(State(state.clone()),Path(id.into())).await.status(),StatusCode::OK);
        let stopped=cancel(State(state.clone()),Path(id.into())).await;
        assert_eq!(stopped.status(),StatusCode::OK);
        assert_eq!(state.store.get("job",id).unwrap()["status"],"cancelled");
        assert_eq!(cancel(State(state.clone()),Path("missing".into())).await.status(),
            StatusCode::NOT_FOUND);
        let _=std::fs::remove_dir_all(root);
    }
    #[tokio::test]
    async fn main_run_contract_applies_model_and_round_limit_to_the_real_job(){
        let (state,root)=temporary_state();
        let response=create(State(state.clone()),Json(json!({
            "instruction":"Inspect and edit a real file",
            "providerId":"native-main-default",
            "model":"test-native",
            "maxRounds":5
        }))).await;
        assert_eq!(response.status(),StatusCode::ACCEPTED);
        let bytes=to_bytes(response.into_body(),1024*1024).await.unwrap();
        let view:Value=serde_json::from_slice(&bytes).unwrap();
        let job=state.store.get("job",view["id"].as_str().unwrap()).unwrap();
        assert_eq!(job["input"]["model"],"test-native");
        assert_eq!(job["input"]["limits"]["maxSteps"],5);
        assert_eq!(job["input"]["limits"]["maxModelCalls"],5);
        let _=std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn automatic_model_selection_skips_legacy_incompatible_provider_before_queueing(){
        let (state,root)=temporary_state();
        state.store.put("provider",&json!({
            "id":"legacy-local","name":"Legacy",
            "kind":"ollama","model":"legacy-model","enabled":true,
            "toolMode":"compat","local":true,
            "baseUrl":"http://127.0.0.1:9"
        })).unwrap();
        let legacy=native_panel_provider(&state,Some("legacy-local"));
        assert!(legacy.is_err(),"explicit non-native route must be rejected");
        let automatic=native_panel_provider(&state,None).unwrap();
        assert_eq!(automatic,"native-main-default");
        let rejected=create(State(state.clone()),Json(json!({
            "instruction":"Modify README",
            "providerId":"legacy-local"
        }))).await;
        assert_eq!(rejected.status(),StatusCode::BAD_REQUEST);
        assert!(state.store.all("job").is_empty(),
            "unsupported model must never create a queued job");
        let _=std::fs::remove_dir_all(root);
    }
    #[tokio::test]
    async fn autonomous_panel_history_excludes_other_menus_prompt_jobs(){
        let (state,root)=temporary_state();
        state.store.put("job",&json!({"id":"from-chat-or-automation",
            "kind":"prompt","status":"completed",
            "queuedAt":"2099-01-01T00:00:00Z",
            "input":{"prompt":"private background task"}})).unwrap();
        let before=list(State(state.clone())).await;
        let before:Value=serde_json::from_slice(
            &to_bytes(before.into_body(),1024*1024).await.unwrap()).unwrap();
        assert_eq!(before.as_array().unwrap().len(),0);
        let created=create(State(state.clone()),Json(json!({
            "instruction":"Inspect a project"
        }))).await;
        assert_eq!(created.status(),StatusCode::ACCEPTED);
        let after=list(State(state.clone())).await;
        let after:Value=serde_json::from_slice(
            &to_bytes(after.into_body(),1024*1024).await.unwrap()).unwrap();
        assert_eq!(after.as_array().unwrap().len(),1);
        assert_eq!(after[0]["instruction"],"Inspect a project");
        assert_eq!(state.store.get("job","from-chat-or-automation").unwrap()
            ["status"],"completed","other menu's durable job must remain intact");
        assert_eq!(one(State(state.clone()),
            Path("from-chat-or-automation".into())).await.status(),
            StatusCode::NOT_FOUND,"one menu cannot resume or cancel another menu's job");
        assert_eq!(cancel(State(state.clone()),
            Path("from-chat-or-automation".into())).await.status(),
            StatusCode::NOT_FOUND);
        let _=std::fs::remove_dir_all(root);
    }
    #[tokio::test]
    async fn native_panel_history_keeps_latest_30_without_loading_other_jobs(){
        let (state,root)=temporary_state();
        for i in 0..70 {
            state.store.put("job",&json!({"id":format!("native-{i:03}"),
                "kind":"prompt","status":"completed",
                "queuedAt":format!("2026-11-21T12:{:02}:{:02}Z",i/60,i%60),
                "input":{"prompt":format!("step {i}"),
                    "clientSurface":"native_agent_panel"}})).unwrap();
            state.store.put("job",&json!({"id":format!("hidden-{i:03}"),
                "kind":"prompt","status":"completed",
                "queuedAt":"2099-01-01T00:00:00Z",
                "input":{"prompt":"unrelated"}})).unwrap();
        }
        state.store.put("job",&json!({"id":"compat-hidden",
            "kind":"prompt","status":"completed",
            "queuedAt":"2100-01-01T00:00:00Z",
            "input":{"clientSurface":"native_agent_panel","harnessCompat":true}})).unwrap();
        let rows=state.store.recent_native_panel_jobs(30).unwrap();
        assert_eq!(rows.len(),30);
        assert_eq!(rows[0]["id"],"native-069");
        assert_eq!(rows[29]["id"],"native-040");
        assert!(rows.iter().all(|j|j["input"]["harnessCompat"]!=true));
        let response=list(State(state.clone())).await;
        assert_eq!(response.status(),StatusCode::OK);
        let bytes=to_bytes(response.into_body(),4*1024*1024).await.unwrap();
        let listed:Value=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(listed.as_array().unwrap().len(),30);
        assert_eq!(listed[0]["id"],"native-069");
        crate::test_support::cleanup_dir(root);
    }
    #[tokio::test]
    async fn missing_approval_decision_is_rejected_without_denying_pending_work(){
        let (state,root)=temporary_state();
        state.store.put("approval",&json!({"id":"explicit-decision",
            "status":"pending","tool":"workspace_write"})).unwrap();
        for invalid in [json!({"id":"explicit-decision"}),
            json!({"id":"explicit-decision","allow":"false"}),
            json!({"id":"explicit-decision","allow":null})] {
            let response=approvals::resolve_approval(
                State(state.clone()),Json(invalid)).await;
            assert_eq!(response.status(),StatusCode::BAD_REQUEST);
            assert_eq!(state.store.get("approval","explicit-decision").unwrap()["status"],
                "pending","malformed input must not settle the owner decision");
        }
        let response=approvals::resolve_approval(
            State(state.clone()),Json(json!({"id":"explicit-decision","allow":false}))).await;
        assert_eq!(response.status(),StatusCode::OK);
        assert_eq!(state.store.get("approval","explicit-decision").unwrap()["status"],"denied");
        crate::test_support::cleanup_dir(root);
    }
    #[tokio::test]
    async fn main_ui_approval_is_bound_to_the_actual_pending_native_tool_call(){
        let (state,root)=temporary_state();
        state.store.put("job",&json!({"id":"sdk-job","kind":"prompt",
            "status":"running","sessionId":"native-session",
            "input":{"prompt":"Inspect before editing","clientSurface":"native_agent_panel"}})).unwrap();
        state.store.put("approval",&json!({"id":"approved-call",
            "status":"pending","sessionId":"native-session","runId":"sdk-job",
            "tool":"workspace_write","args":{"path":"src/lib.rs"}})).unwrap();
        let (sender,receiver)=tokio::sync::oneshot::channel();
        state.approvals.lock().unwrap().insert("approved-call".into(),sender);
        let denied=approve(State(state.clone()),Path("sdk-job".into()),
            Json(json!({"callId":"another-call"}))).await;
        assert_eq!(denied.status(),StatusCode::CONFLICT);
        assert_eq!(state.store.get("approval","approved-call").unwrap()["status"],"pending");
        let shown=one(State(state.clone()),Path("sdk-job".into())).await;
        let displayed:Value=serde_json::from_slice(
            &to_bytes(shown.into_body(),1024*1024).await.unwrap()).unwrap();
        assert_eq!(displayed["status"],"awaiting_approval");
        assert_eq!(displayed["checkpoint"]["pendingCall"]["id"],"approved-call");
        let allowed=approve(State(state.clone()),Path("sdk-job".into()),
            Json(json!({"callId":"approved-call"}))).await;
        assert_eq!(allowed.status(),StatusCode::OK);
        assert_eq!(state.store.get("approval","approved-call").unwrap()["status"],"approved");
        assert_eq!(receiver.await.unwrap(),true,
            "Main UI approval must deliver the decision to a genuine live Rust tool waiter");
        assert_eq!(approve(State(state.clone()),Path("sdk-job".into()),
            Json(json!({"callId":"approved-call"}))).await.status(),StatusCode::CONFLICT,
            "a decided tool must not be approved a second time");
        let _=std::fs::remove_dir_all(root);
    }
    #[tokio::test]
    async fn cancelling_an_approval_wait_cannot_authorize_its_stale_tool_call(){
        let (state,root)=temporary_state();
        state.store.put("job",&json!({"id":"cancel-pending","kind":"prompt",
            "status":"running","sessionId":"cancel-session",
            "input":{"prompt":"Write a file","clientSurface":"native_agent_panel"}})).unwrap();
        state.store.put("approval",&json!({"id":"pending-tool-1",
            "status":"pending","sessionId":"cancel-session","runId":"cancel-pending",
            "tool":"workspace_write","args":{"path":"never-run.txt"}})).unwrap();
        let (sender,_receiver)=tokio::sync::oneshot::channel();
        state.approvals.lock().unwrap().insert("pending-tool-1".into(),sender);
        state.store.put("approval",&json!({"id":"unrelated-tool-2",
            "status":"pending","sessionId":"other-session","runId":"other-run",
            "tool":"workspace_write","args":{"path":"other.txt"}})).unwrap();
        let (other_sender,_other_receiver)=tokio::sync::oneshot::channel();
        state.approvals.lock().unwrap().insert("unrelated-tool-2".into(),other_sender);
        let pre=project(&state,&state.store.get("job","cancel-pending").unwrap());
        assert_eq!(pre["status"],"awaiting_approval");
        let stopped=cancel(State(state.clone()),Path("cancel-pending".into())).await;
        assert_eq!(stopped.status(),StatusCode::OK);
        let body:Value=serde_json::from_slice(
            &to_bytes(stopped.into_body(),1024*1024).await.unwrap()).unwrap();
        assert_eq!(body["status"],"cancelled");
        assert!(body["checkpoint"]["pendingCall"].is_null());
        assert_eq!(state.store.get("job","cancel-pending").unwrap()["cancelRequested"],true);
        assert_eq!(state.store.get("approval","pending-tool-1").unwrap()["status"],
            "cancelled","cancelled native work must close its pending approval");
        assert!(!state.approvals.lock().unwrap().contains_key("pending-tool-1"));
        assert_eq!(state.store.get("approval","unrelated-tool-2").unwrap()["status"],
            "pending","cancel must not settle unrelated session approvals");
        assert!(state.approvals.lock().unwrap().contains_key("unrelated-tool-2"));
        assert_eq!(approve(State(state.clone()),Path("cancel-pending".into()),
            Json(json!({"callId":"pending-tool-1"}))).await.status(),
            StatusCode::CONFLICT,"cancelled run must never accept a late approval");
        assert_eq!(deny(State(state.clone()),Path("cancel-pending".into()),
            Json(json!({"callId":"pending-tool-1"}))).await.status(),StatusCode::CONFLICT);
        let _=std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn owner_can_refuse_one_exact_live_native_tool_without_approving_others(){
        let (state,root)=temporary_state();
        state.store.put("job",&json!({"id":"deny-job","kind":"prompt",
            "status":"running","sessionId":"deny-session",
            "input":{"prompt":"Inspect risky change","clientSurface":"native_agent_panel"}})).unwrap();
        state.store.put("approval",&json!({"id":"deny-call",
            "status":"pending","sessionId":"deny-session","runId":"deny-job",
            "tool":"workspace_write","args":{"path":"src/secret.rs"}})).unwrap();
        let (sender,receiver)=tokio::sync::oneshot::channel();
        state.approvals.lock().unwrap().insert("deny-call".into(),sender);
        let mismatched=deny(State(state.clone()),Path("deny-job".into()),
            Json(json!({"callId":"some-other-call"}))).await;
        assert_eq!(mismatched.status(),StatusCode::CONFLICT);
        assert_eq!(state.store.get("approval","deny-call").unwrap()["status"],"pending");
        let refused=deny(State(state.clone()),Path("deny-job".into()),
            Json(json!({"callId":"deny-call"}))).await;
        assert_eq!(refused.status(),StatusCode::OK);
        assert_eq!(receiver.await.unwrap(),false,"The host must reject the actual action");
        assert_eq!(state.store.get("approval","deny-call").unwrap()["status"],"denied");
        assert_eq!(state.store.get("approval","deny-call").unwrap()["decision"],"deny");
        assert_eq!(approve(State(state.clone()),Path("deny-job".into()),
            Json(json!({"callId":"deny-call"}))).await.status(),StatusCode::CONFLICT);
        crate::test_support::cleanup_dir(root);
    }
    #[tokio::test]
    async fn owner_can_page_native_run_events_without_cross_menu_access(){
        let (state,root)=temporary_state();
        let rows=(0..92).map(|i|json!({"kind":"test_step","seq":i}))
            .collect::<Vec<_>>();
        state.store.put("job",&json!({"id":"own-history","kind":"prompt",
            "status":"completed","input":{"prompt":"long task",
                "clientSurface":"native_agent_panel"},"events":rows})).unwrap();
        state.store.put("job",&json!({"id":"other-menu","kind":"prompt",
            "status":"completed","input":{"clientSurface":"chat"},
            "events":[{"kind":"private","seq":0}]})).unwrap();
        let page=events(State(state.clone()),Path("own-history".into()),
            Query(EventPageQuery{before:Some(52),limit:Some(40)})).await;
        assert_eq!(page.status(),StatusCode::OK);
        let json:Value=serde_json::from_slice(&to_bytes(page.into_body(),
            1024*1024).await.unwrap()).unwrap();
        assert_eq!(json["events"].as_array().unwrap().len(),40);
        assert_eq!(json["events"][0]["detail"]["seq"],12);
        assert_eq!(json["events"][39]["detail"]["seq"],51);
        assert_eq!(json["total"],92);
        assert_eq!(json["from"],12);
        assert_eq!(json["to"],52);
        assert_eq!(json["nextBefore"],12);
        assert_eq!(events(State(state.clone()),Path("own-history".into()),
            Query(EventPageQuery{before:Some(100),limit:Some(40)}))
            .await.status(),StatusCode::BAD_REQUEST);
        assert_eq!(events(State(state.clone()),Path("other-menu".into()),
            Query(EventPageQuery{before:None,limit:None}))
            .await.status(),StatusCode::NOT_FOUND);
        let _=std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn native_tool_receipt_history_pages_are_scoped_and_argument_free(){
        let (state,root)=temporary_state();
        let complete=(0..93).map(|i|json!({
            "id":format!("call-{i}"),"tool":if i%2==0{"workspace_read"}else{"shell_exec"},
            "success":i%2==0,"step":i,
            "arguments":{"apiKey":"DO_NOT_DISCLOSE"},"result":{"private":"SECRET_CONTENT"}
        })).collect::<Vec<_>>();
        state.store.put("job",&json!({"id":"receipts-run","kind":"prompt",
            "status":"completed","input":{"prompt":"inspect","clientSurface":"native_agent_panel"},
            "nativeState":{"receipts":complete}})).unwrap();
        let page=receipts(State(state.clone()),Path("receipts-run".into()),
            Query(EventPageQuery{before:None,limit:None})).await;
        assert_eq!(page.status(),StatusCode::OK);
        let value:Value=serde_json::from_slice(&to_bytes(page.into_body(),
            1024*1024).await.unwrap()).unwrap();
        assert_eq!(value["total"],93);
        assert_eq!(value["from"],53);
        assert_eq!(value["to"],93);
        assert_eq!(value["nextBefore"],53);
        assert_eq!(value["receipts"][0]["id"],"call-53");
        assert_eq!(value["receipts"][39]["id"],"call-92");
        assert!(!value.to_string().contains("DO_NOT_DISCLOSE"));
        assert!(!value.to_string().contains("SECRET_CONTENT"));
        let older=receipts(State(state.clone()),Path("receipts-run".into()),
            Query(EventPageQuery{before:Some(53),limit:Some(40)})).await;
        let older:Value=serde_json::from_slice(&to_bytes(older.into_body(),
            1024*1024).await.unwrap()).unwrap();
        assert_eq!(older["from"],13);
        assert_eq!(older["receipts"][0]["id"],"call-13");
        assert_eq!(receipts(State(state.clone()),Path("receipts-run".into()),
            Query(EventPageQuery{before:Some(94),limit:None}))
            .await.status(),StatusCode::BAD_REQUEST);
        assert_eq!(receipts(State(state.clone()),Path("missing".into()),
            Query(EventPageQuery{before:None,limit:None}))
            .await.status(),StatusCode::NOT_FOUND);
        let _=std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn native_history_cursor_is_absolute_after_bounded_ring_drops(){
        let (state,root)=temporary_state();
        let rows=(120..200).map(|i|json!({"type":"step","seq":i}))
            .collect::<Vec<_>>();
        let job=json!({"id":"ring-events","kind":"prompt","status":"completed",
            "input":{"prompt":"long run","clientSurface":"native_agent_panel"},
            "eventsDropped":120,"events":rows});
        state.store.put("job",&job).unwrap();
        let view=project(&state,&job);
        assert_eq!(view["checkpoint"]["eventsOmitted"],140);
        assert_eq!(view["checkpoint"]["eventsDropped"],120);
        assert_eq!(view["checkpoint"]["events"][0]["detail"]["seq"],140);
        let page=events(State(state.clone()),Path("ring-events".into()),
            Query(EventPageQuery{before:Some(185),limit:Some(40)})).await;
        assert_eq!(page.status(),StatusCode::OK);
        let result:Value=serde_json::from_slice(&to_bytes(page.into_body(),
            1024*1024).await.unwrap()).unwrap();
        assert_eq!(result["from"],145);
        assert_eq!(result["to"],185);
        assert_eq!(result["total"],200);
        assert_eq!(result["earliestAvailable"],120);
        assert_eq!(result["events"][0]["detail"]["seq"],145);
        assert_eq!(result["events"][39]["detail"]["seq"],184);
        let last=events(State(state.clone()),Path("ring-events".into()),
            Query(EventPageQuery{before:Some(145),limit:Some(40)})).await;
        let last:Value=serde_json::from_slice(&to_bytes(last.into_body(),
            1024*1024).await.unwrap()).unwrap();
        assert_eq!(last["from"],120);
        assert_eq!(last["to"],145);
        assert!(last["nextBefore"].is_null(),
            "An owner must not request irretrievably dropped event rows");
        assert_eq!(events(State(state.clone()),Path("ring-events".into()),
            Query(EventPageQuery{before:Some(119),limit:Some(40)}))
            .await.status(),StatusCode::BAD_REQUEST);
        let _=std::fs::remove_dir_all(root);
    }

    #[test]
    fn native_run_history_projects_only_latest_events_without_losing_counts(){
        let (state,root)=temporary_state();
        let original=(0..500).map(|i|json!({
            "kind":"tool_completed","seq":i
        })).collect::<Vec<_>>();
        let job=json!({"id":"many-events","kind":"prompt","status":"completed",
            "input":{"prompt":"long project task"},
            "events":original,"nativeState":{"status":"completed","receipts":[]}
        });
        let view=project(&state,&job);
        let events=view["checkpoint"]["events"].as_array().unwrap();
        assert_eq!(events.len(),60);
        assert_eq!(view["checkpoint"]["eventsOmitted"],440);
        assert_eq!(events[0]["detail"]["seq"],440);
        assert_eq!(events[59]["detail"]["seq"],499);
        assert_eq!(job["events"].as_array().unwrap().len(),500,
            "Owner progress projection must not mutate the durable event journal");
        let _=std::fs::remove_dir_all(root);
    }

    #[test]
    fn native_run_projects_only_current_bounded_model_preview_without_tool_arguments(){
        let (state,root)=temporary_state();
        let tail="🧠".repeat(1700);
        let mut job=json!({"id":"preview","kind":"prompt","status":"running",
            "input":{"prompt":"Inspect"},
            "nativeState":{"status":"running"},
            "nativeStream":{"stage":"receiving","visibleTail":tail,
                "pendingCalls":[{"id":"call-1","name":"workspace_read",
                    "arguments":{"secret":"DO_NOT_EXPOSE"}}]}
        });
        let visible=project(&state,&job);
        let preview=&visible["checkpoint"]["nativeStream"];
        assert_eq!(preview["stage"],"receiving");
        assert_eq!(preview["visibleTail"].as_str().unwrap().chars().count(),1600);
        assert_eq!(preview["pendingCalls"][0]["id"],"call-1");
        assert_eq!(preview["pendingCalls"][0]["name"],"workspace_read");
        assert!(preview["pendingCalls"][0].get("arguments").is_none());
        assert!(!preview.to_string().contains("DO_NOT_EXPOSE"));
        job["nativeStream"]["stage"]=json!("interrupted");
        assert!(project(&state,&job)["checkpoint"]["nativeStream"].is_null());
        job["nativeStream"]["stage"]=json!("receiving");
        job["status"]=json!("completed");
        assert!(project(&state,&job)["checkpoint"]["nativeStream"].is_null());
        let _=std::fs::remove_dir_all(root);
    }

    #[test]
    fn main_ui_projects_only_real_progress_and_recoverable_states(){
        let (state,root)=temporary_state();
        let mut working=json!({"id":"live","kind":"prompt",
            "status":"running","input":{"prompt":"Inspect"},
            "nativeState":{"status":"running","step":2,"modelCalls":2,
                "modelInFlight":false,"inFlight":[{"id":"call-2",
                    "tool":"workspace_read_range","arguments":{}}],
                "receipts":[{"id":"call-1","success":true,
                    "tool":"workspace_list","step":1}]}
        });
        let view=project(&state,&working);
        assert_eq!(view["status"],"running");
        assert_eq!(view["phase"],"running");
        assert_eq!(view["checkpoint"]["events"].as_array().unwrap().len(),2);
        assert_eq!(view["checkpoint"]["events"][0]["kind"],"tool_completed");
        assert_eq!(view["checkpoint"]["events"][1]["kind"],"tool_started");
        working["status"]=json!("needs_review");
        working["nativeState"]["status"]=json!("needs_review");
        let projected=project(&state,&working);
        assert_eq!(projected["status"],"in_doubt",
            "single uncertain tool can be reconciled in the main UI");
        assert_eq!(projected["checkpoint"]["uncertainAction"]["tool"],"workspace_read_range");
        assert_eq!(projected["checkpoint"]["uncertainAction"]["id"],"call-2");
        assert!(projected["checkpoint"]["uncertainAction"]["targetPath"].is_null());
        working["nativeState"]["modelInFlight"]=json!(true);
        assert_eq!(project(&state,&working)["status"],"needs_review",
            "a paid model uncertainty must never display tool reconciliation controls");
        working["nativeState"]["modelInFlight"]=json!(false);
        working["nativeState"]["inFlight"]=json!([]);
        working["nativeState"]["error"]=json!("Model token budget exhausted");
        // A budget-exhausted native run is terminal FAILED in the shared
        // execution phase reducer; the legacy display status stays exhausted.
        assert_eq!(project(&state,&working)["phase"],"failed");
        assert_eq!(project(&state,&working)["status"],"exhausted",
            "budget stop must not show a meaningless Applied button");
        working["status"]=json!("failed");
        working["nativeState"]["status"]=json!("running");
        working["nativeState"]["error"]=Value::Null;
        assert_eq!(project(&state,&working)["status"],"interrupted");
        working["nativeInFlight"]=json!(true);
        assert_eq!(project(&state,&working)["status"],"failed",
            "unsafe failed tasks must not display a non-working Resume button");
        working["nativeInFlight"]=json!(false);
        state.store.put("execution_operation",&json!({
            "id":"unresolved-host-effect","runId":"live","status":"interrupted",
            "tool":"shell_exec","outcomeUnknown":true
        })).unwrap();
        assert_eq!(project(&state,&working)["status"],"failed",
            "unresolved operation journal must outrank a clean-looking SDK snapshot");
        let _=std::fs::remove_dir_all(root);
    }
    #[tokio::test]
    async fn native_completed_run_exposes_bounded_durable_receipts_without_tool_secrets(){
        let (state,root)=temporary_state();
        let mut receipts=Vec::new();
        for n in 0..43 {
            receipts.push(json!({"id":format!("call-{n}"),"tool":"workspace_write",
                "arguments":{"path":"secret.txt","apiKey":"PRIVATE-CREDENTIAL"},
                "result":{"stdout":"PRIVATE-TOOL-OUTPUT"},"success":n!=42,
                "step":n+1}));
        }
        let job=json!({"id":"completed-review","kind":"prompt","status":"completed",
            "input":{"clientSurface":"native_agent_panel","prompt":"Inspect changes"},
            "nativeState":{"status":"completed","step":44,"receipts":receipts,
                "checks":[{"satisfied":true,"explanation":"file exists"}]},
            "nativeEvidenceFinal":{"scope":"acceptance_artifact_paths_only",
                "complete":true,"entries":{}},
            "nativeEvidenceKernelFinal":{"scope":"acceptance_artifact_paths_only",
                "complete":true,"entries":{"summary.md":{"state":"file",
                    "bytes":14,"sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}}});
        state.store.put("job",&job).unwrap();
        let body=project(&state,&job);
        let visible=body["checkpoint"]["toolReceipts"].as_array().unwrap();
        assert_eq!(body["checkpoint"]["toolCalls"],43);
        assert_eq!(body["checkpoint"]["toolReceiptsOmitted"],3);
        assert_eq!(visible.len(),40);
        assert_eq!(visible[0]["id"],"call-3");
        assert_eq!(visible[39]["id"],"call-42");
        assert_eq!(visible[39]["success"],false);
        assert!(body["checkpoint"]["uncertainAction"].is_null());
        assert_eq!(body["checkpoint"]["verificationChecks"][0]["satisfied"],true);
        let artifacts=&body["checkpoint"]["artifactEvidence"];
        assert_eq!(artifacts["captureComplete"],true);
        assert_eq!(artifacts["origin"],"kernel_checks");
        assert_eq!(artifacts["entries"][0]["path"],"summary.md");
        assert_eq!(artifacts["entries"][0]["state"],"file");
        assert_eq!(artifacts["entries"][0]["bytes"],14);
        assert_eq!(artifacts["entries"][0]["sha256"].as_str().unwrap().len(),64);
        assert_eq!(artifacts["omitted"],0);
        let mut old_owner_only=job.clone();
        old_owner_only["nativeEvidenceFinal"]["entries"]=json!({
            "summary.md":{"state":"file","bytes":14,
                "sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}
        });
        old_owner_only["nativeEvidenceKernelFinal"]=Value::Null;
        assert_eq!(project(&state,&old_owner_only)
            ["checkpoint"]["artifactEvidence"]["origin"],"owner_checks",
            "older owner-only snapshots must remain viewable");
        let mut resumed=job.clone();
        resumed["status"]=json!("running");
        assert!(project(&state,&resumed)["checkpoint"]["artifactEvidence"].is_null(),
            "a running rerun must not show an earlier final artifact snapshot");
        assert!(!body.to_string().contains("PRIVATE-CREDENTIAL"));
        assert!(!body.to_string().contains("PRIVATE-TOOL-OUTPUT"));
        // Test the same API handlers serving the actual Native frontend.
        let response=one(State(state.clone()),Path("completed-review".into())).await;
        assert_eq!(response.status(),StatusCode::OK);
        let bytes=to_bytes(response.into_body(),1024*1024).await.unwrap();
        let reopened:Value=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(reopened["checkpoint"]["toolReceipts"],body["checkpoint"]["toolReceipts"]);
        assert_eq!(reopened["checkpoint"]["artifactEvidence"],artifacts.clone());
        let history=list(State(state.clone())).await;
        let history:Value=serde_json::from_slice(
            &to_bytes(history.into_body(),1024*1024).await.unwrap()).unwrap();
        assert_eq!(history[0]["checkpoint"]["toolReceipts"],body["checkpoint"]["toolReceipts"]);
        assert_eq!(history[0]["checkpoint"]["artifactEvidence"],artifacts.clone());
        assert!(!bytes.windows(18).any(|part|part==b"PRIVATE-CREDENTIAL"));
        crate::test_support::cleanup_dir(root);
    }
    #[tokio::test]
    async fn sealed_native_artifact_can_be_reopened_without_a_new_tool_call(){
        use dominion_sdk::harness::{Criterion,CriterionKind};
        let (state,root)=temporary_state();
        std::fs::create_dir_all(&state.config.workspace).unwrap();
        let target=state.config.workspace.join("result.txt");
        std::fs::write(&target,"Verified output 🧠").unwrap();
        let witness=crate::host::execution::native_evidence::artifact_witness(
            &state.config.workspace,&[Criterion{
                kind:CriterionKind::FileExists,path:Some("result.txt".into()),
                contains:None,tool:None,
            }]);
        assert_eq!(witness["entries"]["result.txt"]["state"],"file");
        state.store.put("job",&json!({"id":"native-artifact-1",
            "kind":"prompt","status":"completed",
            "input":{"prompt":"Save result.txt","clientSurface":"native_agent_panel"},
            "nativeEvidenceKernelFinal":witness})).unwrap();

        let viewed=artifact_preview(State(state.clone()),
            Path("native-artifact-1".into()),
            Json(json!({"path":"result.txt"}))).await;
        assert_eq!(viewed.status(),StatusCode::OK);
        assert_eq!(viewed.headers().get(axum::http::header::CACHE_CONTROL)
            .and_then(|v|v.to_str().ok()),Some("private, no-store"));
        let body:Value=serde_json::from_slice(
            &to_bytes(viewed.into_body(),256*1024).await.unwrap()).unwrap();
        assert_eq!(body["content"],"Verified output 🧠");
        assert_eq!(body["verifiedAgainst"],"settled_host_witness");
        assert_eq!(body["sha256"],witness["entries"]["result.txt"]["sha256"]);

        // Even if a different file is on disk, the run's owner-witness cannot
        // be used as a generic workspace file reader.
        std::fs::write(state.config.workspace.join("private.txt"),"SECRET").unwrap();
        assert_eq!(artifact_preview(State(state.clone()),
            Path("native-artifact-1".into()),
            Json(json!({"path":"private.txt"}))).await.status(),StatusCode::NOT_FOUND);
        assert_eq!(artifact_preview(State(state.clone()),
            Path("some-other-run".into()),
            Json(json!({"path":"result.txt"}))).await.status(),StatusCode::NOT_FOUND);
        assert_eq!(artifact_preview(State(state.clone()),
            Path("native-artifact-1".into()),
            Json(json!({"path":"../private.txt"}))).await.status(),StatusCode::NOT_FOUND);

        // Reopened content is tied to the saved hash, not a newer edit.
        std::fs::write(&target,"Changed after completion").unwrap();
        assert_eq!(artifact_preview(State(state.clone()),
            Path("native-artifact-1".into()),
            Json(json!({"path":"result.txt"}))).await.status(),StatusCode::CONFLICT);
        state.store.patch_if("job","native-artifact-1","status",
            &json!("completed"),&json!({"status":"running"})).unwrap();
        assert_eq!(artifact_preview(State(state.clone()),
            Path("native-artifact-1".into()),
            Json(json!({"path":"result.txt"}))).await.status(),StatusCode::CONFLICT);
        crate::test_support::cleanup_dir(root);
    }

    #[tokio::test]
    async fn artifact_preview_rejects_large_binary_and_symlinked_outputs(){
        use dominion_sdk::harness::{Criterion,CriterionKind};
        let (state,root)=temporary_state();
        std::fs::create_dir_all(&state.config.workspace).unwrap();
        let witness=|name:&str|{
            crate::host::execution::native_evidence::artifact_witness(
                &state.config.workspace,&[Criterion{
                    kind:CriterionKind::FileExists,path:Some(name.into()),
                    contains:None,tool:None,
                }])
        };
        let target=state.config.workspace.join("binary.txt");
        std::fs::write(&target,[0xff,0xfe,0x00]).unwrap();
        state.store.put("job",&json!({"id":"binary-output","kind":"prompt",
            "status":"completed","input":{"clientSurface":"native_agent_panel"},
            "nativeEvidenceKernelFinal":witness("binary.txt")})).unwrap();
        assert_eq!(artifact_preview(State(state.clone()),Path("binary-output".into()),
            Json(json!({"path":"binary.txt"}))).await.status(),
            StatusCode::UNSUPPORTED_MEDIA_TYPE);

        let big=state.config.workspace.join("large.txt");
        std::fs::write(&big,vec![b'A';128*1024+1]).unwrap();
        state.store.put("job",&json!({"id":"large-output","kind":"prompt",
            "status":"completed","input":{"clientSurface":"native_agent_panel"},
            "nativeEvidenceKernelFinal":witness("large.txt")})).unwrap();
        assert_eq!(artifact_preview(State(state.clone()),Path("large-output".into()),
            Json(json!({"path":"large.txt"}))).await.status(),
            StatusCode::PAYLOAD_TOO_LARGE);

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let inner=state.config.workspace.join("linked.txt");
            std::fs::write(&inner,"Original").unwrap();
            state.store.put("job",&json!({"id":"linked-output","kind":"prompt",
                "status":"completed","input":{"clientSurface":"native_agent_panel"},
                "nativeEvidenceKernelFinal":witness("linked.txt")})).unwrap();
            std::fs::remove_file(&inner).unwrap();
            let outside=root.join("outside.txt");
            std::fs::write(&outside,"Original").unwrap();
            symlink(&outside,&inner).unwrap();
            assert_eq!(artifact_preview(State(state.clone()),
                Path("linked-output".into()),
                Json(json!({"path":"linked.txt"}))).await.status(),
                StatusCode::BAD_REQUEST,
                "an identical-hash file outside the workspace must remain inaccessible");
        }
        crate::test_support::cleanup_dir(root);
    }

    #[test]
    fn sdk_status_uses_scoped_approval_and_uncertain_receipt_queries(){
        let (state,root)=temporary_state();
        for i in 0..150{
            state.store.put("approval",&json!({"id":format!("history-{i}"),
                "runId":"other","sessionId":"other-session",
                "status":"approved"})).unwrap();
            state.store.put("execution_operation",&json!({"id":format!("receipt-{i}"),
                "runId":"other","status":"completed","outcomeUnknown":false})).unwrap();
        }
        let job=json!({"id":"my-job","kind":"prompt","status":"running",
            "sessionId":"my-session","input":{"clientSurface":"native_agent_panel"}});
        assert_eq!(state.store.pending_run_approvals("my-job","my-session")
            .unwrap().len(),0);
        assert_eq!(state.store.run_has_uncertain_operation("my-job").unwrap(),false);
        let mut interrupted=job.clone();
        interrupted["status"]=json!("failed");
        interrupted["nativeState"]=json!({"status":"running",
            "modelInFlight":false,"inFlight":[]});
        assert_eq!(project(&state,&interrupted)["status"],"interrupted");
        state.store.put("execution_operation",&json!({"id":"other-unknown",
            "runId":"other","status":"interrupted","outcomeUnknown":true})).unwrap();
        assert_eq!(project(&state,&interrupted)["status"],"interrupted",
            "unrelated tool uncertainty must not block this SDK run");
        state.store.put("execution_operation",&json!({"id":"my-unknown",
            "runId":"my-job","status":"interrupted","outcomeUnknown":true})).unwrap();
        // Uncertain host effects block resume. No owner denied this call,
        // so reporting a refusal would invent an approval decision.
        assert_eq!(project(&state,&interrupted)["status"],"failed");
        assert_eq!(project(&state,&interrupted)["phase"],"failed");
        state.store.put("approval",&json!({"id":"my-approval","runId":"my-job",
            "sessionId":"my-session","status":"pending"})).unwrap();
        let (sender,_receiver)=tokio::sync::oneshot::channel();
        state.approvals.lock().unwrap().insert("my-approval".into(),sender);
        assert_eq!(pending(&state,&job).unwrap()["id"],"my-approval");
        let _=std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn main_ui_does_not_offer_dead_orphaned_tool_approval(){
        let (state,root)=temporary_state();
        state.store.put("job",&json!({"id":"orphan-ui","kind":"prompt",
            "status":"running","sessionId":"s-1",
            "input":{"prompt":"Edit an old file","clientSurface":"native_agent_panel"}})).unwrap();
        state.store.put("approval",&json!({"id":"orphaned",
            "status":"pending","runId":"orphan-ui","sessionId":"s-1",
            "tool":"workspace_write","args":{"path":"f"}})).unwrap();
        assert_eq!(project(&state,&state.store.get("job","orphan-ui").unwrap())["status"],
            "running");
        assert_eq!(approve(State(state.clone()),Path("orphan-ui".into()),
            Json(json!({"callId":"orphaned"}))).await.status(),StatusCode::CONFLICT);
        assert_eq!(state.store.get("approval","orphaned").unwrap()["status"],"pending");
        let _=std::fs::remove_dir_all(root);
    }
    #[test]
    fn owner_reconciliation_cannot_partially_settle_a_cancelled_job(){
        let (state,root)=temporary_state();
        state.store.put("job",&json!({"id":"race-job","kind":"prompt",
            "status":"needs_review","attempts":2,"cancelRequested":false,
            "input":{"clientSurface":"native_agent_panel"},"nativeState":{"step":3},
            "unrelatedOwnerNote":"keep"})).unwrap();
        state.store.put("execution_operation",&json!({"id":"race-op",
            "runId":"race-job","status":"interrupted","outcomeUnknown":true,
            "tool":"workspace_write","args":{"path":"a.txt"}})).unwrap();
        let conditions=vec![
            ("job","race-job","status",json!("needs_review")),
            ("job","race-job","attempts",json!(2)),
            ("job","race-job","cancelRequested",json!(false)),
            ("execution_operation","race-op","status",json!("interrupted")),
            ("execution_operation","race-op","outcomeUnknown",json!(true)),
        ];
        let patches=vec![
            ("job","race-job",json!({"status":"interrupted",
                "nativeState":{"step":4},"nativeOwnerObservation":{"applied":false}})),
            ("execution_operation","race-op",json!({
                "status":"manually_reconciled","outcomeUnknown":false})),
        ];
        let second=crate::db::Store::open(&state.config.db_path()).unwrap();
        second.patch_if("job","race-job","status",&json!("needs_review"),
            &json!({"status":"cancelled","cancelRequested":true})).unwrap();
        assert!(state.store.patch_records_if_fields(&conditions,&patches)
            .unwrap().is_none(),"cancellation must roll back BOTH transitions");
        assert_eq!(state.store.get("execution_operation","race-op").unwrap()["outcomeUnknown"],true);
        assert_eq!(state.store.get("job","race-job").unwrap()["status"],"cancelled");
        second.patch_if("job","race-job","status",&json!("cancelled"),
            &json!({"status":"needs_review","cancelRequested":false})).unwrap();
        let settled=state.store.patch_records_if_fields(&conditions,&patches)
            .unwrap().unwrap();
        assert_eq!(settled[0]["unrelatedOwnerNote"],"keep");
        assert_eq!(state.store.get("job","race-job").unwrap()["nativeState"]["step"],4);
        assert_eq!(state.store.get("execution_operation","race-op").unwrap()["outcomeUnknown"],false);
        assert!(state.store.patch_records_if_fields(&conditions,&patches)
            .unwrap().is_none(),"a settled observation cannot be applied twice");
        crate::test_support::cleanup_dir(root);
    }

    #[tokio::test]
    async fn main_ui_reconcile_is_a_real_paused_sdk_checkpoint_not_fake_success(){
        let (state,root)=temporary_state();
        let id="reconcile-job";
        let original=json!({"id":id,"kind":"prompt","status":"needs_review",
            "sessionId":"s-reconcile","nativeInFlight":true,
            "input":{"prompt":"Write result.txt","clientSurface":"native_agent_panel"},
            "nativeState":{"id":id,"status":"needs_review",
                "instruction":"Write result.txt","plan":[],"step":2,
                "modelCalls":1,"chargedTokens":1200,"receipts":[],
                "checks":[],"answer":null,"error":"unconfirmed operation",
                "modelInFlight":false,
                "inFlight":[{"id":"tool-1","tool":"workspace_write",
                    "arguments":{"path":"result.txt","content":"hello"},
                    "dependsOn":[]}]
            }
        });
        state.store.put("job",&original).unwrap();
        let paused=project(&state,&original);
        assert_eq!(paused["status"],"in_doubt");
        assert_eq!(paused["checkpoint"]["uncertainAction"],json!({
            "id":"tool-1","tool":"workspace_write","targetPath":"result.txt"
        }));
        assert!(!paused.to_string().contains("hello"),
            "the uncertain action content must not appear in the UI projection");
        state.store.put("execution_operation",&json!({
            "id":"native-op-reconcile-job-tool-1","runId":id,
            "tool":"workspace_write",
            "args":{"path":"result.txt","content":"hello"},
            "status":"interrupted","outcomeUnknown":true
        })).unwrap();
        let result=reconcile(State(state.clone()),Path(id.into()),
            Json(json!({"applied":true,"details":"result.txt contains hello"}))).await;
        assert_eq!(result.status(),StatusCode::OK);
        let response:Value=serde_json::from_slice(
            &to_bytes(result.into_body(),1024*1024).await.unwrap()).unwrap();
        assert_eq!(response["status"],"interrupted",
            "main UI must render its real Resume control after reconciliation");
        assert!(response["checkpoint"]["uncertainAction"].is_null());
        let saved=state.store.get("job",id).unwrap();
        assert_eq!(saved["status"],"interrupted");
        assert_eq!(saved["nativeInFlight"],false);
        assert_eq!(saved["nativeState"]["status"],"running");
        assert_eq!(saved["nativeState"]["inFlight"],json!([]));
        assert_eq!(saved["nativeState"]["receipts"][0]["success"],false);
        assert_eq!(saved["nativeState"]["receipts"][0]["result"]["operatorObservedApplied"],true);
        assert_eq!(saved["nativeOwnerObservation"]["requiresInspection"],true);
        assert_eq!(state.store.get("execution_operation",
            "native-op-reconcile-job-tool-1").unwrap()["outcomeUnknown"],false);
        let resumed=resume(State(state.clone()),Path(id.into())).await;
        assert_eq!(resumed.status(),StatusCode::OK);
        assert_eq!(state.store.get("job",id).unwrap()["status"],"queued");
        let again=reconcile(State(state.clone()),Path(id.into()),
            Json(json!({"applied":true,"details":"again"}))).await;
        assert_eq!(again.status(),StatusCode::CONFLICT);
        let _=std::fs::remove_dir_all(root);
    }
    #[tokio::test]
    async fn main_ui_reconciliation_cannot_mask_uncertain_paid_model_delivery(){
        let (state,root)=temporary_state();
        let id="uncertain-paid";
        state.store.put("job",&json!({"id":id,"kind":"prompt",
            "status":"needs_review","nativeInFlight":true,
            "input":{"prompt":"Create a new project","clientSurface":"native_agent_panel"},
            "nativeState":{"id":id,"status":"needs_review",
                "instruction":"Create a new project","plan":[],"step":1,
                "modelCalls":0,"chargedTokens":0,"receipts":[],
                "checks":[],"answer":null,"error":"network disconnected",
                "modelInFlight":true,"inFlight":[]}
        })).unwrap();
        let attempted=reconcile(State(state.clone()),Path(id.into()),
            Json(json!({"applied":false,"details":"I saw no file"}))).await;
        assert_eq!(attempted.status(),StatusCode::CONFLICT);
        assert_eq!(state.store.get("job",id).unwrap()["nativeInFlight"],true);
        let _=std::fs::remove_dir_all(root);
    }
    #[tokio::test]
    async fn uncertain_native_effects_cannot_be_replayed_as_a_main_ui_resume(){
        let (state,root)=temporary_state();
        state.store.put("job",&json!({"id":"uncertain","kind":"prompt",
            "status":"failed","input":{"prompt":"Alter a project","clientSurface":"native_agent_panel"},
            "nativeInFlight":true,"nativeState":{"status":"running",
                "modelInFlight":true,"inFlight":[{"name":"workspace_write"}]}})).unwrap();
        let response=resume(State(state.clone()),Path("uncertain".into())).await;
        assert_eq!(response.status(),StatusCode::CONFLICT);
        assert_eq!(state.store.get("job","uncertain").unwrap()["status"],"failed");
        let _=std::fs::remove_dir_all(root);
    }
    #[test]
    fn main_frontend_projects_real_native_state_without_fake_tokens(){
        let root=std::env::temp_dir().join(format!("sdk-main-ui-{}",uuid::Uuid::new_v4()));
        let cfg=crate::config::Config{port:0,data_dir:root.join("data"),
            web_dir:root.join("web"),workspace:root.join("work")};
        let state=AppState::new(cfg.clone(),
            crate::db::Store::open(&cfg.db_path()).unwrap(),
            crate::vault::Vault::open(&cfg.key_path()));
        let job=json!({"id":"j","kind":"prompt","status":"running",
            "input":{"prompt":"Fix the code"},"nativeState":{
                "step":2,"receipts":[{"tool":"workspace_read_range"}]}});
        let shown=project(&state,&job);
        assert_eq!(shown["status"],"running");
        assert_eq!(shown["instruction"],"Fix the code");
        assert_eq!(shown["checkpoint"]["toolCalls"],1);
        assert!(shown["checkpoint"]["usage"].is_null());
        let mut needs=job;
        needs["status"]=json!("needs_review");
        assert_eq!(project(&state,&needs)["status"],"needs_review",
            "no uncertain tool receipt means no actionable manual confirmation");
        let _=std::fs::remove_dir_all(root);
    }
}
