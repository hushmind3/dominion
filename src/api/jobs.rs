use crate::{engine,state::AppState};
use axum::{extract::{Path,Query,State},http::StatusCode,response::{IntoResponse,Response},Json};
use std::collections::HashMap;
use serde_json::{json,Value};
use super::response::error;
pub async fn list(State(state):State<AppState>,Query(query):Query<HashMap<String,String>>)->Response{
    if let Some(session_id)=query.get("sessionId"){
        if session_id.is_empty()||session_id.len()>256{
            return error(StatusCode::BAD_REQUEST,"작업 세션 ID가 올바르지 않습니다.");
        }
        let limit=query.get("limit").and_then(|v|v.parse::<usize>().ok())
            .unwrap_or(128).clamp(1,256);
        return match state.store.session_job_overview(session_id,limit){
            Ok(rows)=>Json(json!(rows)).into_response(),
            Err(message)=>error(StatusCode::INTERNAL_SERVER_ERROR,&message),
        };
    }
    Json(json!(state.store.all("job"))).into_response()
}
/// Read the exact frozen Team graph, not only the most recent job overview.
/// No worker from another team/session may be presented as this Team's proof.
pub async fn team_steps(State(state):State<AppState>,Path(id):Path<String>)->Response{
    let Some(team)=state.store.get("job",&id)else{
        return error(StatusCode::NOT_FOUND,"Team 작업을 찾지 못했습니다.");
    };
    if team["kind"]!="team"{
        return error(StatusCode::BAD_REQUEST,"Team 작업이 아닙니다.");
    }
    let Some(owner)=team["input"]["sessionId"].as_str().filter(|s|!s.is_empty())else{
        return error(StatusCode::CONFLICT,"Team 소유 세션이 없습니다.");
    };
    let Some(plan)=team["input"]["plan"].as_array().filter(|steps|steps.len()<=8)else{
        return error(StatusCode::CONFLICT,"Team 작업 계획이 손상되었습니다.");
    };
    let mut jobs=Vec::with_capacity(plan.len());
    let mut missing=Vec::new();
    let mut seen=std::collections::HashSet::new();
    for step in plan{
        let Some(child_id)=step["jobId"].as_str()else{
            return error(StatusCode::CONFLICT,"Team Worker ID가 없습니다.");
        };
        if !seen.insert(child_id){
            return error(StatusCode::CONFLICT,"Team Worker ID가 중복되었습니다.");
        }
        let candidate=state.store.get("job",child_id).filter(|child|
            child["kind"]=="prompt"
            && child["input"]["teamJobId"]==id
            && child["input"]["parentSessionId"]==owner
            && child["input"]["teamStepId"]==step["id"]);
        if let Some(child)=candidate {jobs.push(child);}
        else{missing.push(child_id.to_string());}
    }
    Json(json!({"teamId":id,"jobs":jobs,"missing":missing})).into_response()
}
pub async fn one(State(state):State<AppState>,Path(id):Path<String>)->Response{match state.store.get("job",&id){Some(j)=>Json(j).into_response(),None=>error(StatusCode::NOT_FOUND,"작업을 찾을 수 없습니다.")}}
/// Client requests describe work, never mutable runtime status or evidence.
pub async fn create(State(state):State<AppState>,Json(body):Json<Value>)->Response{
    let kind=body["kind"].as_str().unwrap_or("prompt");let input=&body["input"];
    let clean=match kind{
        "prompt"=>{
            let Some(prompt)=input["prompt"].as_str().filter(|p|!p.trim().is_empty()&&p.len()<=64000)else{return error(StatusCode::BAD_REQUEST,"실행할 작업 지시가 필요합니다.")};
            let mut value=json!({"prompt":prompt,"toolsEnabled":input["toolsEnabled"].as_bool().unwrap_or(true)});
            for key in ["agentId","providerId","model","reasoningEffort"]{if let Some(v)=input[key].as_str().filter(|s|!s.is_empty()){value[key]=json!(v);}}
            let options=match engine::job_control::options(&state,input){Ok(v)=>v,Err(e)=>return error(StatusCode::BAD_REQUEST,&e)};
            for (key,item) in options.as_object().unwrap(){value[key]=item.clone();}
            if let Some(id)=input["sessionId"].as_str(){
                if state.store.get("session",id).is_none(){return error(StatusCode::BAD_REQUEST,"작업 세션을 찾을 수 없습니다.");}
                value["sessionId"]=json!(id);
            }
            if let Some(v)=input["thinking"].as_bool(){value["thinking"]=json!(v);}
            if let Some(id)=value["agentId"].as_str(){if state.store.get("agent",id).is_none(){return error(StatusCode::BAD_REQUEST,"실행 에이전트를 찾을 수 없습니다.");}}
            value
        },
        _=>return error(StatusCode::BAD_REQUEST,"해당 작업은 대화·회의의 실행 API에서 시작하세요."),
    };
    // An owner can retry an uncertain HTTP response without scheduling a
    // second, possibly billable agent execution. Match the SDK start API's
    // optional idempotencyKey contract; never persist raw client keys.
    if let Some(key)=body.get("idempotencyKey"){
        let Some(key)=key.as_str().filter(|value|!value.is_empty()&&value.len()<=128
            &&value.bytes().all(|byte|byte.is_ascii_alphanumeric()
                ||matches!(byte,b'_'|b'-'|b'.'|b':')))else{
            return error(StatusCode::BAD_REQUEST,
                "idempotencyKey는 1~128자의 영문·숫자·_-.:만 허용합니다.");
        };
        use sha2::{Digest,Sha256};
        let id=format!("job-request-{:x}",Sha256::digest(key.as_bytes()));
        if let Some(existing)=state.store.get("job",&id){
            if existing["kind"]!=kind||existing["input"]!=clean{
                return error(StatusCode::CONFLICT,"이미 다른 작업에 사용한 idempotencyKey입니다.");
            }
            return (StatusCode::ACCEPTED,Json(existing)).into_response();
        }
        return match engine::jobs::enqueue_once(&state,&id,kind,clean){
            Some(job)=>(StatusCode::ACCEPTED,Json(job)).into_response(),
            None=>error(StatusCode::CONFLICT,"동일한 요청 키의 작업 내용이 충돌했습니다."),
        };
    }
    match engine::jobs::enqueue(&state,kind,clean){
        Some(job)=>(StatusCode::ACCEPTED,Json(job)).into_response(),
        None=>error(StatusCode::INTERNAL_SERVER_ERROR,"작업을 대기열에 저장할 수 없습니다."),
    }
}
pub async fn cancel(State(state):State<AppState>,Path(id):Path<String>)->Response{
    let Some(job)=state.store.get("job",&id)else{return error(StatusCode::NOT_FOUND,"작업이 없습니다.")};
    if !matches!(job["status"].as_str(),Some("queued"|"running")){return error(StatusCode::CONFLICT,"진행 중인 작업만 중단할 수 있습니다.");}
    // Claim cancellation before signalling the owning session. A stale
    // request racing with completion must never cancel a finished turn or
    // unrelated work. Prompt jobs only gain a top-level sessionId when run.
    let Some(saved)=state.store.patch_if("job",&id,"status",&job["status"],
        &json!({"status":"cancelled","cancelRequested":true,"finishedAt":chrono::Utc::now().to_rfc3339()}))
    else{return error(StatusCode::CONFLICT,"작업 상태가 변경되어 중단할 수 없습니다.");};
    // Cancelling an unstarted queued job must not invalidate the whole
    // conversation's cancellation epoch or kill another running worker that
    // happens to share its session. The CAS above already removes it from the
    // dispatch queue; only a running turn needs native execution preemption.
    if job["status"]=="running" {
        if let Some(session)=saved["sessionId"].as_str()
            .or_else(||saved.pointer("/input/sessionId").and_then(Value::as_str)){
            state.cancel_session(session);
        }
    }
    state.bus.record("job",&saved);
    Json(saved).into_response()
}

/// Owner-initiated continuation uses the original native delegation tool.
/// The old CLI receipt, same owner/agent/runtime and safe read-only worktree
/// are all verified inside delegate_task before a new child is admitted.
pub async fn resume_external(
    State(state):State<AppState>,Path(id):Path<String>,Json(body):Json<Value>,
)->Response{
    let Some(prompt)=body["prompt"].as_str().filter(|s|
        !s.trim().is_empty()&&s.len()<=3000) else{
        return error(StatusCode::BAD_REQUEST,"후속 조사 지시(1~3000바이트)가 필요합니다.");
    };
    let Some(previous)=state.store.get("job",&id) else{
        return error(StatusCode::NOT_FOUND,"기존 외부 조사 작업이 없습니다.");
    };
    if previous["status"]!="completed"
        || previous["input"]["delegationProfile"]!="inspection"
        || previous["result"]["externalRunId"].as_str().is_none(){
        return error(StatusCode::CONFLICT,"성공적으로 완료된 외부 조사 작업만 이어갈 수 있습니다.");
    }
    let Some(external)=previous["input"]["externalRuntime"].as_str().filter(|s|
        matches!(*s,"codex"|"claude"|"qwen"|"codex-app-server"|"qwen-acp")) else{
        return error(StatusCode::CONFLICT,"이어갈 수 있는 외부 실행기가 없습니다.");
    };
    let Some(parent_id)=previous["input"]["parentSessionId"].as_str() else{
        return error(StatusCode::CONFLICT,"원본 부모 세션이 없습니다.");
    };
    let Some(agent_id)=previous["input"]["agentId"].as_str() else{
        return error(StatusCode::CONFLICT,"원본 조사 에이전트가 없습니다.");
    };
    let Some(parent)=state.store.get("session",parent_id) else{
        return error(StatusCode::CONFLICT,"이전 부모 세션을 찾을 수 없습니다.");
    };
    if previous["input"]["toolsEnabled"]!=true
        || previous["input"]["toolsExecutionEnabled"]==false
        || parent["readOnly"]==true
        || parent["toolsEnabled"]==false
        || parent["toolsExecutionEnabled"]==false
        || state.is_cancelled(parent_id)
        || state.store.get("agent",agent_id).is_none(){
        return error(StatusCode::CONFLICT,"현재 소유권·도구 권한에서 이어갈 수 없습니다.");
    }
    let workspace=parent["workspaceDir"].as_str()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(||state.config.workspace.clone());
    let tool_context=crate::engine::tools::ToolContext{
        workspace:&workspace,store:&state.store,state:&state,
        session_id:parent_id,agent_id:parent["agentId"].as_str(),
        tools_enabled:true,tools_execution_enabled:true,
    };
    let args=json!({
        "agentId":agent_id,"prompt":prompt,"wait":false,
        "profile":"inspection","readOnly":true,
        "isolatedWorktree":true,"externalRuntime":external,
        "resumeFromJobId":id
    });
    match crate::engine::tools::execute(
        &tool_context,"delegate_task",&args,"ui-external-inspection-resume"
    ).await{
        Ok(value)=>(StatusCode::ACCEPTED,Json(value)).into_response(),
        Err(message)=>error(StatusCode::CONFLICT,&message)
    }
}

pub async fn steer(State(state):State<AppState>,Path(id):Path<String>,Json(body):Json<Value>)->Response{
    steering_response(engine::job_control::steer(&state,"job",&id,body["instruction"].as_str().unwrap_or(""),body["mode"].as_str().unwrap_or("append")))
}
pub(crate) fn steering_response(result:Result<Value,engine::job_control::SteeringError>)->Response{
    use engine::job_control::SteeringError;
    match result{Ok(value)=>Json(value).into_response(),Err(e)=>{
        let code=match &e{SteeringError::BadInput(_)=>StatusCode::BAD_REQUEST,SteeringError::NotFound=>StatusCode::NOT_FOUND,SteeringError::Conflict(_)=>StatusCode::CONFLICT};
        error(code,&e.to_string())
    }}
}

#[cfg(test)]
mod external_resume_ui_tests {
    use super::*;
    use crate::{config::Config,db::Store,vault::Vault};
    fn fixture()->AppState {
        let root=std::env::temp_dir().join(format!("dominion-resume-ui-{}",uuid::Uuid::new_v4()));
        let config=Config{port:0,data_dir:root.clone(),web_dir:root.join("web"),workspace:root};
        AppState::new(config.clone(),Store::open(&config.db_path()).unwrap(),Vault::open(&config.key_path()))
    }
    #[tokio::test]
    async fn endpoint_rejects_missing_evidence_before_creating_child_job() {
        let state=fixture();
        state.store.put("job",&json!({"id":"prior","status":"completed",
            "input":{"parentSessionId":"parent","agentId":"reviewer",
                "delegationProfile":"inspection","externalRuntime":"qwen-acp",
                "toolsEnabled":true},"result":{}})).unwrap();
        let response=resume_external(State(state.clone()),Path("prior".into()),
            Json(json!({"prompt":"continue inspection"}))).await;
        assert_eq!(response.status(),StatusCode::CONFLICT);
        assert_eq!(state.store.all("job").len(),1);
        let invalid=resume_external(State(state.clone()),Path("prior".into()),
            Json(json!({"prompt":"   "}))).await;
        assert_eq!(invalid.status(),StatusCode::BAD_REQUEST);
    }
    #[tokio::test]
    async fn endpoint_rejects_readonly_parent_without_reusing_cli_session() {
        let state=fixture();
        state.store.put("agent",&json!({"id":"reviewer"})).unwrap();
        state.store.put("session",&json!({"id":"parent","readOnly":true})).unwrap();
        state.store.put("job",&json!({"id":"prior","status":"completed",
            "input":{"parentSessionId":"parent","agentId":"reviewer",
                "delegationProfile":"inspection","externalRuntime":"qwen-acp",
                "toolsEnabled":true,"toolsExecutionEnabled":true},
            "result":{"externalRunId":"external-1"}})).unwrap();
        let response=resume_external(State(state.clone()),Path("prior".into()),
            Json(json!({"prompt":"inspect another file"}))).await;
        assert_eq!(response.status(),StatusCode::CONFLICT);
        assert_eq!(state.store.all("job").len(),1);
    }
}


#[cfg(test)]
mod scoped_listing_tests {
    use super::*;

    #[tokio::test]
    async fn team_details_restores_older_steps_and_rejects_cross_team_records(){
        let root=std::env::temp_dir().join(format!("dominion-team-details-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config=crate::config::Config{port:0,data_dir:root.clone(),
            web_dir:root.join("web"),workspace:root.clone()};
        let state=AppState::new(config.clone(),crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()));
        state.store.put("job",&json!({"id":"team","kind":"team","status":"needs_review",
            "input":{"sessionId":"owner","plan":[
                {"id":"read","jobId":"child"},
                {"id":"write","jobId":"foreign-child"},
                {"id":"inspect","jobId":"missing-child"}]}})).unwrap();
        state.store.put("job",&json!({"id":"child","kind":"prompt","status":"completed",
            "input":{"teamJobId":"team","parentSessionId":"owner","teamStepId":"read"},
            "result":{"messageId":"old-answer"}})).unwrap();
        state.store.put("job",&json!({"id":"foreign-child","kind":"prompt","status":"completed",
            "input":{"teamJobId":"foreign","parentSessionId":"other","teamStepId":"write"},
            "result":{"messageId":"secret"}})).unwrap();
        let result=team_steps(State(state.clone()),Path("team".into())).await;
        assert_eq!(result.status(),StatusCode::OK);
        let bytes=axum::body::to_bytes(result.into_body(),1024*1024).await.unwrap();
        let data:Value=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(data["jobs"].as_array().unwrap().len(),1);
        assert_eq!(data["jobs"][0]["id"],"child");
        assert_eq!(data["jobs"][0]["result"]["messageId"],"old-answer");
        assert_eq!(data["missing"],json!(["foreign-child","missing-child"]));
        assert!(!data.to_string().contains("secret"));
        let wrong=team_steps(State(state.clone()),Path("child".into())).await;
        assert_eq!(wrong.status(),StatusCode::BAD_REQUEST);
        let missing=team_steps(State(state.clone()),Path("not-here".into())).await;
        assert_eq!(missing.status(),StatusCode::NOT_FOUND);
        drop(state);
        let _=std::fs::remove_dir_all(root);
    }
    #[tokio::test]
    async fn scoped_listing_retains_team_roots_children_and_legacy_unfiltered_api(){
        let root=std::env::temp_dir().join(format!("dominion-jobs-scoped-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config=crate::config::Config{port:0,data_dir:root.clone(),
            web_dir:root.join("web"),workspace:root.clone()};
        let state=AppState::new(config.clone(),crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()));
        for (id,session,parent) in [("team","owner",None),("child","worker",Some("owner")),
            ("foreign","other",None)] {
            state.store.put("job",&json!({"id":id,"kind":"team",
                "input":{"sessionId":session,"parentSessionId":parent}})).unwrap();
        }
        let scoped=list(State(state.clone()),Query(HashMap::from([
            ("sessionId".into(),"owner".into())
        ]))).await;
        assert_eq!(scoped.status(),StatusCode::OK);
        let body=axum::body::to_bytes(scoped.into_body(),1024*1024).await.unwrap();
        let rows:Value=serde_json::from_slice(&body).unwrap();
        assert_eq!(rows.as_array().unwrap().len(),2);
        assert!(!rows.as_array().unwrap().iter().any(|j|j["id"]=="foreign"));
        let all=list(State(state.clone()),Query(HashMap::new())).await;
        let body=axum::body::to_bytes(all.into_body(),1024*1024).await.unwrap();
        let rows:Value=serde_json::from_slice(&body).unwrap();
        assert_eq!(rows.as_array().unwrap().len(),3);
        drop(state);
        let _=std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod job_idempotency_tests {
    use super::*;

    fn fixture() -> AppState {
        let root=std::env::temp_dir().join(format!(
            "dominion-job-idem-{}",uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let cfg=crate::config::Config{port:0,data_dir:root.clone(),
            web_dir:root.join("web"),workspace:root};
        AppState::new(cfg.clone(),crate::db::Store::open(&cfg.db_path()).unwrap(),
            crate::vault::Vault::open(&cfg.key_path()))
    }
    async fn body(response:Response)->Value{
        let data=axum::body::to_bytes(response.into_body(),1024*1024).await.unwrap();
        serde_json::from_slice(&data).unwrap()
    }

    #[tokio::test]
    async fn retries_create_only_one_durable_job() {
        let state=fixture();
        let request=json!({"kind":"prompt","idempotencyKey":"client-turn-uuid-1234",
            "input":{"prompt":"Write a proof file","toolsEnabled":true}});
        let first=create(State(state.clone()),Json(request.clone())).await;
        assert_eq!(first.status(),StatusCode::ACCEPTED);
        let saved=body(first).await;
        let repeated=create(State(state.clone()),Json(request)).await;
        assert_eq!(repeated.status(),StatusCode::ACCEPTED);
        assert_eq!(body(repeated).await["id"],saved["id"]);
        assert_eq!(state.store.all("job").len(),1);
        let root=state.config.data_dir.clone();
        drop(state);let _=std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn a_reused_key_cannot_mutate_the_original_job() {
        let state=fixture();
        let first=json!({"idempotencyKey":"same-key",
            "input":{"prompt":"Do first thing"}});
        assert_eq!(create(State(state.clone()),Json(first)).await.status(),StatusCode::ACCEPTED);
        let other=json!({"idempotencyKey":"same-key",
            "input":{"prompt":"Do second thing"}});
        assert_eq!(create(State(state.clone()),Json(other)).await.status(),StatusCode::CONFLICT);
        assert_eq!(state.store.all("job").len(),1);
        assert_eq!(state.store.all("job")[0]["input"]["prompt"],"Do first thing");
        let bad=json!({"idempotencyKey":"invalid key with spaces",
            "input":{"prompt":"Do first thing"}});
        assert_eq!(create(State(state.clone()),Json(bad)).await.status(),StatusCode::BAD_REQUEST);
        let root=state.config.data_dir.clone();
        drop(state);let _=std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod owner_cancel_tests {
    use super::*;

    fn fixture() -> AppState {
        let root=std::env::temp_dir().join(format!(
            "dominion-job-cancel-{}",uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let config=crate::config::Config{
            port:0,data_dir:root.clone(),web_dir:root.join("web"),workspace:root
        };
        AppState::new(config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()))
    }

    #[tokio::test]
    async fn queued_job_with_input_session_is_actually_cancelled() {
        let state=fixture();
        state.store.put("session",&json!({"id":"owned"})).unwrap();
        state.store.put("session",&json!({"id":"foreign"})).unwrap();
        for (id,session,status) in [
            ("target","owned","queued"),
            ("sibling","owned","running"),
            ("unrelated","foreign","running"),
            ("done","owned","completed")
        ]{
            state.store.put("job",&json!({"id":id,"kind":"prompt",
                "status":status,"input":{"sessionId":session,"prompt":"work"}})).unwrap();
        }
        let response=cancel(State(state.clone()),Path("target".into())).await;
        assert_eq!(response.status(),StatusCode::OK);
        let target=state.store.get("job","target").unwrap();
        assert_eq!(target["status"],"cancelled");
        assert_eq!(target["cancelRequested"],true);
        assert!(!state.is_cancelled("owned"),"queued cancellation must not poison the session");
        assert!(!state.is_cancelled("foreign"));
        assert_eq!(state.store.get("job","sibling").unwrap()["status"],"running");
        assert_eq!(state.store.get("job","unrelated").unwrap()["status"],"running");
        assert_eq!(state.store.get("job","done").unwrap()["status"],"completed");
        let root=state.config.data_dir.clone();
        drop(state);
        let _=std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn running_job_cancellation_preempts_its_native_session() {
        let state=fixture();
        state.store.put("session",&json!({"id":"running-owner"})).unwrap();
        state.store.put("job",&json!({"id":"active","kind":"prompt",
            "status":"running","input":{"sessionId":"running-owner"}})).unwrap();
        let response=cancel(State(state.clone()),Path("active".into())).await;
        assert_eq!(response.status(),StatusCode::OK);
        assert!(state.is_cancelled("running-owner"));
        assert_eq!(state.store.get("job","active").unwrap()["status"],"cancelled");
        let root=state.config.data_dir.clone();
        drop(state);
        let _=std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn cancelling_a_completed_job_must_not_cancel_its_session() {
        let state=fixture();
        state.store.put("session",&json!({"id":"safe"})).unwrap();
        state.store.put("job",&json!({"id":"finished","kind":"prompt",
            "status":"completed","input":{"sessionId":"safe"}})).unwrap();
        let response=cancel(State(state.clone()),Path("finished".into())).await;
        assert_eq!(response.status(),StatusCode::CONFLICT);
        assert!(!state.is_cancelled("safe"));
        assert_eq!(state.store.get("job","finished").unwrap()["status"],"completed");
        let root=state.config.data_dir.clone();
        drop(state);
        let _=std::fs::remove_dir_all(root);
    }
}
