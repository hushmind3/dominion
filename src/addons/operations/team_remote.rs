//! Remote SDK research Worker for the native Lead/Worker DAG.
//! The coordinator cannot claim native verified tool receipts for remote work.
use crate::{addons::{jobs::JobContext,team_orchestrator},state::AppState};
use serde_json::{json,Value};
use chrono::{DateTime,NaiveDateTime,Utc};

fn expired_ticket(row:&Value)->bool{
    // Store::record_from_row projects SQLite created_at as a space-separated
    // UTC timestamp. The explicit enqueuedAt field is stable RFC3339.
    let started=row["enqueuedAt"].as_str()
        .and_then(|s|DateTime::parse_from_rfc3339(s).ok())
        .map(|dt|dt.with_timezone(&Utc))
        .or_else(||row["createdAt"].as_str()
            .and_then(|s|NaiveDateTime::parse_from_str(s,"%Y-%m-%d %H:%M:%S").ok())
            .map(|dt|dt.and_utc()));
    started.is_none_or(|when|Utc::now().signed_duration_since(when)
        >chrono::Duration::hours(1))
}
fn owns(state:&AppState,job:&Value)->Result<(),String>{
    let team_id=job["input"]["teamJobId"].as_str().ok_or("remote team missing")?;
    let id=job["id"].as_str().ok_or("remote child missing")?;
    let team=state.store.get(crate::kinds::job::JOB,team_id).ok_or("remote lead missing")?;
    if team["kind"]!="team"||job["kind"]!="prompt"
        ||job["input"]["delegation"]!=true||job["input"]["remoteWorker"]!=true
        ||team["input"][crate::fields::identity::SESSION_ID]!=job["input"]["parentSessionId"]
        ||!team["input"]["childJobIds"].as_array().is_some_and(|items|
            items.iter().any(|child|child.as_str()==Some(id)))
        ||!state.store.get(crate::kinds::session::SESSION,job["input"][crate::fields::identity::SESSION_ID].as_str().unwrap_or(""))
            .is_some_and(|s|s["teamChildJobId"]==id
                &&s["teamJobId"]==team_id
                &&s["delegationProfile"]=="general"){
        return Err("unowned or unsupported remote Team node".into());
    }
    Ok(())
}
fn eligible(row:&Value,job:&Value)->bool{
    row["status"]=="owner_accepted"&&row["sourceJobId"]==job["id"]
        &&row["teamJobId"]==job["input"]["teamJobId"]
        &&row[crate::fields::identity::SESSION_ID]==job["input"][crate::fields::identity::SESSION_ID]
        &&row["workerReport"]["outcome"]=="completed"
        &&row["workerReport"]["remoteNativeExecutionId"].as_str()
            .is_some_and(|s|!s.is_empty()&&s.len()<=256)
        &&row["workerReport"]["answer"].as_str()
            .is_some_and(|s|!s.trim().is_empty()&&s.len()<=12_000)
}
fn change(state:&AppState,id:&str,from:&str,status:&str,reason:&str){
    if let Some(saved)=state.store.patch_if(crate::kinds::job::REMOTE_JOB,id,"status",&json!(from),
        &json!({"status":status,"reviewReason":reason,"leaseId":null,
            "cancelRequested":status=="cancelled",
            "updatedAt":chrono::Utc::now().to_rfc3339()})){
        state.bus.record(crate::kinds::job::REMOTE_JOB,&saved);
    }
}
pub fn evidence(state:&AppState,job:&Value,id:&str)->Result<Value,String>{
    owns(state,job)?;
    let remote=state.store.get(crate::kinds::job::REMOTE_JOB,id).ok_or("remote evidence missing")?;
    if !eligible(&remote,job){return Err("remote evidence not owner accepted".into());}
    Ok(json!({"remoteJobId":id,
        "remoteExecutionId":remote["workerReport"]["remoteNativeExecutionId"],
        "nativeVerified":false,"evidenceLevel":"remote_owner_reviewed"}))
}
pub async fn run(ctx:&JobContext,job:&Value)->Result<Value,String>{
    owns(&ctx.state,job)?;
    let id=job["id"].as_str().ok_or("remote child missing")?;
    let team_id=job["input"]["teamJobId"].as_str().unwrap_or("");
    let session=job["input"][crate::fields::identity::SESSION_ID].as_str().ok_or("remote session missing")?;
    let parent=job["input"]["parentSessionId"].as_str().unwrap_or("");
    let generation=job["input"]["parentGeneration"].as_u64().ok_or("parent epoch missing")?;
    let prompt=job["input"]["prompt"].as_str().filter(|s|!s.is_empty()&&s.len()<=16_000)
        .ok_or("remote prompt is missing")?;
    let text=format!("{}{}",prompt,
        team_orchestrator::dependency_evidence(&ctx.state,job)?);
    let remote_id=format!("remote:{id}");
    // Record the replay fence BEFORE publishing the remote work ticket.
    ctx.checkpoint(json!({"sessionId":session,"remoteJobId":remote_id,
        "promptState":{"inFlight":true}}))?;
    let parent_execution=ctx.state.store.get(crate::kinds::job::JOB,team_id)
        .and_then(|team|team[crate::fields::identity::EXECUTION_ID].as_str().map(str::to_string))
        .filter(|id|ctx.state.store.get(crate::kinds::execution::EXECUTION,id)
            .is_some_and(|run|run[crate::fields::identity::SESSION_ID]==parent));
    let candidate=json!({"id":remote_id,"kind":"remote_sdk","status":"queued",
        "executionId":parent_execution,
        "sourceJobId":id,"teamJobId":team_id,"sessionId":session,
        "parentSessionId":parent,"instruction":text,"maxRounds":24,
        "attempts":0,"nativeVerified":false,
        "createdAt":chrono::Utc::now().to_rfc3339(),
        "enqueuedAt":chrono::Utc::now().to_rfc3339()});
    if let Some(created)=ctx.state.store.put_if_absent(crate::kinds::job::REMOTE_JOB,&candidate){
        ctx.state.bus.record(crate::kinds::job::REMOTE_JOB,&created);
    }
    // One scheduler tick observes the durable ticket, then yields the local
    // worker slot. No local worker waits an hour for a remote approval.
    let record=ctx.state.store.get(crate::kinds::job::REMOTE_JOB,&remote_id)
            .ok_or("remote job has no durable record")?;
        if record["sourceJobId"]!=id||record["teamJobId"]!=team_id
            ||record[crate::fields::identity::SESSION_ID]!=session||record["instruction"]!=text{
            return Err("remote job identity mismatch".into());
        }
        if ctx.state.is_cancelled(parent)||ctx.state.is_cancelled(session)
            ||ctx.state.cancellation_generation(parent)!=generation
            ||ctx.state.store.get(crate::kinds::job::JOB,id)
                .is_none_or(|j|j["status"]=="cancelled"||j["cancelRequested"]==true){
            for status in ["queued","leased","needs_review"]{
                change(&ctx.state,&remote_id,status,"cancelled","owner_cancelled");
            }
            return Ok(json!({"status":"cancelled","remoteJobId":remote_id}));
        }
        if eligible(&record,job){
            let answer=record["workerReport"]["answer"].as_str().unwrap_or("");
            let saved=ctx.state.store.write_message(&json!({
                "session_id":session,"role":"assistant",
                "agent_id":job["input"][crate::fields::identity::AGENT_ID],"content":answer,
                "metadata":{"authorKind":"agent","verification":"remote_owner_reviewed",
                    "remoteJobId":remote_id,"remoteWorkerId":record["workerId"],
                    "remoteNativeExecutionId":record["workerReport"]["remoteNativeExecutionId"],
                    "remoteRuntime":"dominion_sdk",
                    "remoteModelAccounting":record["workerReport"]["modelAccounting"],
                    "nativeToolReceipts":false}
            })).ok_or("remote report could not be journaled")?;
            ctx.state.bus.message(&saved);
            let result=json!({"sessionId":session,"messageId":saved["id"],
                "remoteJobId":remote_id,"remoteVerified":false});
            ctx.checkpoint(json!({"promptState":{"inFlight":false,"result":result}}))?;
            return Ok(result);
        }
        match record["status"].as_str(){
            Some("owner_accepted"|"owner_rejected"|"cancelled")=>
                return Ok(json!({"status":"needs_review","remoteJobId":remote_id,
                    "reason":"unusable or rejected remote evidence"})),
            Some("needs_review") if record["workerReport"].is_null()=>
                return Ok(json!({"status":"needs_review","remoteJobId":remote_id,
                    "reason":"remote execution outcome unknown"})),
            Some("leased") if record["leaseExpiresAt"].as_str()
                .and_then(|s|chrono::DateTime::parse_from_rfc3339(s).ok())
                .is_none_or(|t|t<=chrono::Utc::now())=>{
                    change(&ctx.state,&remote_id,"leased","needs_review","lease_expired");
                    return Ok(json!({"status":"needs_review","remoteJobId":remote_id,
                        "reason":"remote lease expired"}));
                },
            Some("queued"|"leased"|"needs_review")=>{},
            _=>return Err("invalid remote job state".into())
        }
        if expired_ticket(&record){
            for status in ["queued","leased"]{
                change(&ctx.state,&remote_id,status,"needs_review","deadline_unknown");
            }
            return Ok(json!({"status":"needs_review","remoteJobId":remote_id,
                "reason":"remote work or owner review timed out"}));
        }
        Err("deferred: remote result awaiting terminal evidence and owner review".into())
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::{config::Config,db::Store,vault::Vault};
    fn sample()->(AppState,Value){
        let root=std::env::temp_dir().join(format!("dominion-remote-team-{}",uuid::Uuid::new_v4()));
        let cfg=Config{port:0,data_dir:root,workspace:std::env::temp_dir(),
            web_dir:std::env::temp_dir()};
        let state=AppState::new(cfg.clone(),Store::open(&cfg.db_path()).unwrap(),
            Vault::open(&cfg.key_path()));
        state.store.put(crate::kinds::session::SESSION,&json!({"id":"lead"})).unwrap();
        state.store.put(crate::kinds::session::SESSION,&json!({"id":"child","teamJobId":"team",
            "teamChildJobId":"worker","delegationProfile":"general"})).unwrap();
        state.store.put(crate::kinds::job::JOB,&json!({"id":"team","kind":"team",
            "input":{"sessionId":"lead","childJobIds":["worker"]}})).unwrap();
        let job=state.store.put(crate::kinds::job::JOB,&json!({"id":"worker","kind":"prompt",
            "status":"running","input":{"remoteWorker":true,"delegation":true,
                "teamJobId":"team","sessionId":"child","parentSessionId":"lead",
                "parentGeneration":state.cancellation_generation("lead"),
                "prompt":"Research","agentId":"a"}})).unwrap();
        (state,job)
    }
    #[tokio::test]
    async fn remotely_accepted_research_commits_message_without_native_tool_receipt(){
        let (state,job)=sample();
        state.store.put(crate::kinds::job::REMOTE_JOB,&json!({"id":"remote:worker","status":"owner_accepted",
            "sourceJobId":"worker","teamJobId":"team","sessionId":"child",
            "instruction":"Research","workerId":"node-1",
            "workerReport":{"outcome":"completed","answer":"Remote evidence",
                "remoteNativeExecutionId":"remote-execution"}})).unwrap();
        let outcome=run(&JobContext::new(state.clone(),"worker".into()),&job).await.unwrap();
        assert_eq!(outcome["remoteVerified"],false);
        assert_eq!(evidence(&state,&job,"remote:worker").unwrap()["nativeVerified"],false);
        let msg=state.store.message(outcome[crate::fields::identity::MESSAGE_ID].as_str().unwrap()).unwrap();
        assert_eq!(msg["metadata"]["nativeToolReceipts"],false);
        let _=std::fs::remove_dir_all(&state.config.data_dir);
    }

    #[tokio::test]
    async fn awaiting_remote_review_yields_scheduler_slot_without_duplicate_dispatch(){
        let (state,job)=sample();
        let ctx=JobContext::new(state.clone(),"worker".into());
        let first=run(&ctx,&job).await.unwrap_err();
        assert!(first.starts_with("deferred:"));
        assert_eq!(state.store.all(crate::kinds::job::REMOTE_JOB).len(),1);
        let second=run(&ctx,&job).await.unwrap_err();
        assert!(second.starts_with("deferred:"));
        assert_eq!(state.store.all(crate::kinds::job::REMOTE_JOB).len(),1);
        let remote="remote:worker";
        state.store.patch_if(crate::kinds::job::REMOTE_JOB,remote,"status",&json!("queued"),
            &json!({"status":"owner_accepted","workerId":"other-machine",
                "workerReport":{"outcome":"completed","answer":"Owner reviewed",
                    "remoteNativeExecutionId":"real-remote-run"}})).unwrap();
        let result=run(&ctx,&job).await.unwrap();
        assert_eq!(result["remoteJobId"],remote);
        assert_eq!(state.store.all(crate::kinds::job::REMOTE_JOB).len(),1);
        let _=std::fs::remove_dir_all(&state.config.data_dir);
    }

    #[tokio::test]
    async fn remote_ticket_stream_is_correlated_only_to_the_real_lead_execution(){
        let (state,job)=sample();
        state.store.put(crate::kinds::execution::EXECUTION,&json!({"id":"lead-native","sessionId":"lead",
            "status":"running"})).unwrap();
        let mut team=state.store.get(crate::kinds::job::JOB,"team").unwrap();
        team[crate::fields::identity::EXECUTION_ID]=json!("lead-native");
        state.store.put(crate::kinds::job::JOB,&team).unwrap();
        let first=run(&JobContext::new(state.clone(),"worker".into()),&job)
            .await.unwrap_err();
        assert!(first.starts_with("deferred:"));
        let timeline=state.bus.replay_run("lead-native",0,100);
        assert!(timeline.iter().any(|event|
            event.event_type=="record"
            &&event.run_ref.execution_id=="lead-native"));
        let remote=state.store.get(crate::kinds::job::REMOTE_JOB,"remote:worker").unwrap();
        assert_eq!(remote[crate::fields::identity::EXECUTION_ID],"lead-native");
        assert!(state.bus.replay_run("remote:worker",0,100).is_empty());
        let _=std::fs::remove_dir_all(&state.config.data_dir);
    }
    #[test]
    fn sqlite_created_at_and_explicit_enqueued_at_both_preserve_deadline(){
        let row=json!({"createdAt":"2026-11-21 02:25:00",
            "enqueuedAt":Utc::now().to_rfc3339()});
        assert!(!expired_ticket(&row));
        let old=json!({"createdAt":(Utc::now()-chrono::Duration::minutes(2))
            .format("%Y-%m-%d %H:%M:%S").to_string()});
        assert!(!expired_ticket(&old));
        let expired=json!({"createdAt":"2026-01-01 00:00:00"});
        assert!(expired_ticket(&expired));
    }
    #[test]
    fn foreign_or_unreviewed_remote_results_are_rejected(){
        let (state,job)=sample();
        assert!(owns(&state,&job).is_ok());
        let value=json!({"status":"owner_accepted","sourceJobId":"wrong",
            "teamJobId":"team","sessionId":"child","workerReport":{
                "outcome":"completed","answer":"unsafe","remoteNativeExecutionId":"fake"}});
        assert!(!eligible(&value,&job));
        let mut value=value;value["sourceJobId"]=json!("worker");
        value["status"]=json!("needs_review");
        assert!(!eligible(&value,&job));
        let _=std::fs::remove_dir_all(&state.config.data_dir);
    }
}
