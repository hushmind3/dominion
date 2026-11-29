//! Public embeddable Rust SDK over the same AppState, workers and SQLite as the GUI.
/// Independent host-driven agent SDK: same runtime and algorithm types as the app.
pub use dominion_agent_sdk as portable;
pub use dominion_agent_sdk::plugin_protocol::Manifest as ExtensionManifest;
use crate::extension_manager;
use crate::{config::Config,db::Store,engine,migrations,state::AppState,vault::Vault};
use serde_json::{json,Value};
use std::{path::PathBuf,sync::{atomic::{AtomicBool,Ordering},Arc},time::Duration};
use tokio::sync::broadcast;

#[derive(Clone,Debug)]
pub struct EngineOptions {
    pub workspace:PathBuf,pub data_dir:PathBuf,pub web_dir:PathBuf,pub port:u16,
}
impl EngineOptions {
    pub fn new(workspace:impl Into<PathBuf>,data_dir:impl Into<PathBuf>)->Self{
        let workspace=workspace.into();
        // Embedded sub2 SDK must not silently point its default to main:4317.
        Self{web_dir:workspace.join("web/dist"),workspace,data_dir:data_dir.into(),port:4321}
    }
}
impl From<Config> for EngineOptions {
    fn from(c:Config)->Self{Self{workspace:c.workspace,data_dir:c.data_dir,web_dir:c.web_dir,port:c.port}}
}
#[derive(Clone,Debug)]
pub struct Prompt {
    pub instruction:String,pub agent_id:Option<String>,
    pub provider_id:Option<String>,pub model:Option<String>,
    pub reasoning_effort:Option<String>,pub verify_command:Option<String>,pub tools_enabled:bool,
    pub autonomous:bool,pub max_autonomous_attempts:u8,
    pub execution_strategy:ExecutionStrategy,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum ExecutionStrategy { Focused, Conservative }
impl ExecutionStrategy {
    fn as_str(self)->&'static str{match self{
        Self::Focused=>"focused",Self::Conservative=>"conservative"
    }}
}
impl Prompt {
    pub fn new(instruction:impl Into<String>)->Self{
        Self{instruction:instruction.into(),agent_id:None,provider_id:None,model:None,
            reasoning_effort:None,verify_command:None,tools_enabled:true,autonomous:true,
            max_autonomous_attempts:3,execution_strategy:ExecutionStrategy::Focused}
    }
}

/// Rust is the engine. HTTP and TypeScript clients are presentation adapters.
#[derive(Clone)]
pub struct Dominion {
    state:AppState,
    started:Arc<AtomicBool>,
}
// Use the same maintenance admission as HTTP writes and release it on
// cancellation as well as on successful completion.
struct ExtensionWriteLease(AppState);
impl Drop for ExtensionWriteLease{
    fn drop(&mut self){self.0.end_api_write();}
}
impl Dominion {
    pub fn open(options:EngineOptions)->Result<Self,String>{
        if !options.workspace.is_dir() {
            return Err(format!("workspace is not a directory: {}",options.workspace.display()));
        }
        std::fs::create_dir_all(&options.data_dir)
            .map_err(|error|format!("cannot create data directory: {error}"))?;
        let config=Config{port:options.port,data_dir:options.data_dir,
            web_dir:options.web_dir,workspace:options.workspace};
        // A restore interrupted by process death must be rolled back before
        // SQLite or the key vault can expose a mismatched DB/key pair.
        engine::restore_transaction::recover_pending(&config)?;
        let store=Store::open(&config.db_path()).map_err(|error|error.to_string())?;
        let vault=Vault::open(&config.key_path());
        let state=AppState::new(config,store,vault);
        migrations::run(&state)?;
        // CLI OAuth device waiters are process-local. The native SDK must
        // preserve the desktop's interrupted-login recovery behavior.
        if let Some(mut login)=state.store.get("codex_login","codex"){
            if matches!(login["status"].as_str(),Some("pending"|"device_pending")){
                login["status"]=json!("error");
                login["message"]=json!("서버가 재시작되어 로그인을 다시 시작해야 합니다.");
                state.store.put("codex_login",&login);
            }
        }
        Ok(Self{state,started:Arc::new(AtomicBool::new(false))})
    }
    pub(crate) fn from_config(config:Config)->Result<Self,String>{Self::open(config.into())}
    pub(crate) fn shared_state(&self)->AppState{self.state.clone()}

    /// Run the authoritative native engine background lifecycle once per process.
    pub fn start(&self)->Result<(),String>{
        tokio::runtime::Handle::try_current()
            .map_err(|_|"Dominion::start requires a Tokio runtime".to_string())?;
        if self.started.swap(true,Ordering::AcqRel){return Ok(());}
        engine::jobs::recover(&self.state);
        engine::wake::recover(&self.state);
        // Restore persisted completion evidence, not retired self-improvement
        // campaigns or autonomous policy/experiment generation.
        engine::improve::recover_finalizations(&self.state);
        engine::algorithms::seed(&self.state);
        engine::jobs::start(self.state.clone());
        engine::maintenance::start(self.state.clone());
        // Reclaim abandoned unpublished file copies on startup. Periodic
        // cleanup reuses the existing backup maintenance loop instead of
        // introducing another timer or background daemon.
        if !self.state.maintenance_mode(){
            crate::api::sessions::recover_stale_pending_forks_at(
                &self.state,chrono::Utc::now());
        }
        engine::discord::start(self.state.clone());
        engine::telegram::start(self.state.clone());
        let refresh_state=self.state.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(45)).await;
            loop {
                let _=crate::api::providers::refresh_free_catalog(&refresh_state).await;
                tokio::time::sleep(Duration::from_secs(6*60*60)).await;
            }
        });
        Ok(())
    }
    /// Write a native engine job without starting an external agent or API wrapper.
    pub fn submit(&self,prompt:Prompt)->Result<Value,String>{
        self.submit_with_options(prompt,None,None)
    }
    /// Run one task in a chosen existing repository without changing the
    /// global default for other jobs. A separate method retains source
    /// compatibility with callers constructing the existing Prompt struct.
    pub fn submit_in_workspace(&self,prompt:Prompt,workspace:impl Into<PathBuf>)
        ->Result<Value,String>{
        self.submit_with_options(prompt,Some(workspace.into()),None)
    }
    /// Per-job native execution options without introducing a second agent
    /// runtime or changing the public Prompt struct's fields.
    pub fn submit_with_options(
        &self,prompt:Prompt,workspace_dir:Option<PathBuf>,token_budget:Option<u64>
    )->Result<Value,String>{
        let instruction=prompt.instruction.trim();
        if instruction.is_empty()||instruction.len()>64_000 {
            return Err("instruction must contain 1..64000 bytes".into());
        }
        if token_budget.is_some_and(|amount|!(1024..=2_000_000).contains(&amount)){
            return Err("token_budget must be 1024..2000000".into());
        }
        let workspace=workspace_dir.as_ref()
            .map(|path|crate::engine::workspace_scope::resolve(&self.state,
                path.to_str().ok_or("workspace_dir must be Unicode")?))
            .transpose()?;
        if let Some(agent)=prompt.agent_id.as_deref(){
            if self.state.store.get("agent",agent).is_none(){
                return Err("unknown agent".into());
            }
        }
        if let Some(effort)=prompt.reasoning_effort.as_deref(){
            if !engine::reasoning::valid_effort(effort){return Err("invalid reasoning effort".into());}
        }
        if prompt.verify_command.as_deref().is_some_and(|s|s.len()>2048){
            return Err("verify_command must be at most 2048 bytes".into());
        }
        if !(1..=6).contains(&prompt.max_autonomous_attempts){
            return Err("max_autonomous_attempts must be 1..6".into());
        }
        let mut input=json!({
            "prompt":instruction,"toolsEnabled":prompt.tools_enabled,
            "autonomous":prompt.autonomous,
            "maxAutonomousAttempts":prompt.max_autonomous_attempts,
            "executionStrategy":prompt.execution_strategy.as_str(),
        });
        if let Some(path)=workspace{
            input["workspaceDir"]=json!(path.to_string_lossy().to_string());
        }
        if let Some(budget)=token_budget{
            input["tokenBudget"]=json!(budget);
        }
        for (name,value) in [
            ("agentId",prompt.agent_id),("providerId",prompt.provider_id),
            ("model",prompt.model),("reasoningEffort",prompt.reasoning_effort),
            ("verifyCommand",prompt.verify_command),
        ]{
            if let Some(value)=value.filter(|s|!s.trim().is_empty()){input[name]=json!(value);}
        }
        engine::jobs::enqueue(&self.state,"prompt",input)
            .ok_or_else(|| "cannot persist job".to_string())
    }
    /// Claim a queued job through the same worker path, never a duplicate runner.
    pub fn schedule_now(&self,id:&str)->Result<(),String>{
        if self.state.store.get("job",id).is_none(){return Err("unknown job".into());}
        tokio::runtime::Handle::try_current()
            .map_err(|_|"schedule_now requires Tokio".to_string())?;
        engine::jobs::start_now(self.state.clone(),id.to_string());
        Ok(())
    }
    /// Persist a high-priority owner instruction for the next model turn.
    pub fn steer(&self,id:&str,instruction:&str)->Result<Value,String>{
        engine::jobs::steer(&self.state,id,instruction).map_err(|error|error.to_string())
    }
    // Embedded hosts and HTTP/GUI clients share one installed package store,
    // lifecycle manager and execution authority. No direct invocation method.
    fn extension_write_lease(&self)->Result<ExtensionWriteLease,String>{
        if !self.state.begin_api_write(){return Err("engine is in maintenance".into());}
        Ok(ExtensionWriteLease(self.state.clone()))
    }
    pub fn extensions(&self)->Vec<Value>{extension_manager::list(&self.state)}
    pub fn extension_registries(&self)->Value{extension_manager::settings(&self.state)}
    pub async fn search_extensions(&self,query:&str)->Result<Value,String>{
        if query.chars().count()>256{return Err("search query too long".into());}
        Ok(extension_manager::search(&self.state,query).await)
    }
    pub async fn set_extension_registries(&self,urls:Vec<String>,github_discovery:bool)->Result<Value,String>{
        let _lease=self.extension_write_lease()?;
        extension_manager::save_sources(&self.state,urls,Some(github_discovery)).await
    }
    pub async fn install_extension(&self,source:&str,manifest:ExtensionManifest,confirmed:bool)->Result<Value,String>{
        if !confirmed{return Err("explicit owner confirmation required".into());}
        let _lease=self.extension_write_lease()?;
        extension_manager::install(&self.state,source,manifest).await
    }
    pub async fn import_extension(&self,manifest:ExtensionManifest,bytes:&[u8],confirmed:bool)->Result<Value,String>{
        if !confirmed{return Err("explicit owner confirmation required".into());}
        let _lease=self.extension_write_lease()?;
        extension_manager::install_local(&self.state,manifest,bytes).await
    }
    pub async fn set_extension_enabled(&self,id:&str,enabled:bool,confirmed:bool)->Result<Value,String>{
        if enabled&&!confirmed{return Err("explicit code execution consent required".into());}
        let _lease=self.extension_write_lease()?;
        extension_manager::enable(&self.state,id,enabled).await
    }
    /// Activate only the revision explicitly reviewed by the embedding host.
    pub async fn enable_reviewed_extension(&self,id:&str,revision:&str,confirmed:bool)->Result<Value,String>{
        if !confirmed||revision.is_empty(){return Err("explicit revision-bound code execution consent required".into());}
        let _lease=self.extension_write_lease()?;
        extension_manager::enable_reviewed(&self.state,id,true,Some(revision)).await
    }
    pub async fn extension_versions(&self,id:&str)->Result<Value,String>{
        extension_manager::versions(&self.state,id).await
    }
    pub async fn extension_status(&self,id:&str)->Result<Value,String>{
        extension_manager::diagnose(&self.state,id).await
    }
    pub async fn remove_extension(&self,id:&str)->Result<Value,String>{
        let _lease=self.extension_write_lease()?;
        extension_manager::remove(&self.state,id).await
    }
    pub fn job(&self,id:&str)->Option<Value>{self.state.store.get("job",id)}
    pub fn jobs(&self)->Vec<Value>{self.state.store.all("job")}
    pub fn session(&self,id:&str)->Option<Value>{self.state.store.get("session",id)}
    pub fn approvals(&self)->Vec<Value>{
        self.state.store.all("approval").into_iter()
            .filter(|r|matches!(r["status"].as_str(),Some("pending"|"interrupted")))
            .collect()
    }
    pub fn events_after(&self,seq:u64,limit:usize)->Vec<Value>{
        self.state.bus.replay(seq,limit.clamp(1,1000))
    }
    /// Identical versioned run_state observations consumed by the
    /// TypeScript SDK's runEvents. The cursor remains the global journal seq;
    /// clients should retain the last scanned seq, not renumber this subset.
    pub fn run_events_after(&self,seq:u64,limit:usize)->Vec<Value>{
        self.events_after(seq,limit).into_iter()
            .filter(|event|event["type"]=="run_state"
                && event["schemaVersion"]==1
                && event["eventSeq"]==event["seq"])
            .collect()
    }
    pub fn subscribe(&self)->broadcast::Receiver<Value>{self.state.bus.subscribe()}
    pub fn cancel_session(&self,id:&str){self.state.cancel_session(id)}
    pub fn preview_decomposition(&self,instruction:&str)->Value{
        engine::decompose::decompose(instruction,&json!({"implementation":"acceptance-lineage-dag-2026"}))
    }
    pub fn acceptance_checks(&self,instruction:&str)->Value{
        engine::verification::prepare_acceptance_checks(&self.state,instruction)
    }
    pub fn verify(&self,instruction:&str,checks:&Value,evidence:&[Value])->Vec<String>{
        engine::verification::check_acceptance(&self.state,instruction,checks,evidence)
    }
    /// Observe durable job completion without polling SQLite every 150ms.
    /// Subscribe before the initial read to avoid missing the write that
    /// races subscription. A bounded fallback handles restart/lagged events
    /// and external writers which mutate SQLite without this process's Bus.
    pub async fn wait(&self,id:&str,timeout:Duration)->Result<Value,String>{
        let began=tokio::time::Instant::now();
        let mut events=self.state.bus.subscribe();
        loop{
            let job=self.job(id).ok_or("unknown job")?;
            if matches!(job["status"].as_str(),
                Some("completed"|"failed"|"cancelled"|"needs_review")){
                return Ok(job);
            }
            if timeout!=Duration::ZERO&&began.elapsed()>=timeout{
                return Err("job wait timed out; job remains persisted".into());
            }
            let interval=Duration::from_secs(2);
            let interval=if timeout==Duration::ZERO {interval}
                else{interval.min(timeout.saturating_sub(began.elapsed()))};
            // Ignore events for other jobs instead of reading SQLite after
            // every unrelated chat/token/progress event on this shared bus.
            let changed=async{
                loop{
                    match events.recv().await{
                        Ok(event) if event["kind"]=="job"
                            && event["record"]["id"].as_str()==Some(id)=>break,
                        Ok(_)=>continue,
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_))=>break,
                        Err(tokio::sync::broadcast::error::RecvError::Closed)=>{
                            tokio::time::sleep(Duration::from_secs(2)).await;
                            break;
                        }
                    }
                }
            };
            let _=tokio::time::timeout(interval,changed).await;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sdk()->(Dominion,PathBuf){
        let dir=std::env::temp_dir().join(format!("dominion-sdk-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let sdk=Dominion::open(EngineOptions::new(&dir,dir.join("data"))).unwrap();
        (sdk,dir)
    }
    #[test]
    fn embedded_sdk_defaults_to_sub2_port_without_stealing_main() {
        let options=EngineOptions::new(".",std::env::temp_dir().join("sub2-sdk-port"));
        assert_eq!(options.port,4321);
        let config=Config{port:5279,data_dir:options.data_dir.clone(),
            web_dir:options.web_dir.clone(),workspace:options.workspace.clone()};
        assert_eq!(EngineOptions::from(config).port,5279,
            "explicit Config override must remain respected");
    }
    #[test]
    fn native_client_persists_real_engine_jobs_and_events(){
        let (sdk,dir)=sdk();
        let job=sdk.submit(Prompt::new("Inspect the repository and prepare a patch")).unwrap();
        let id=job["id"].as_str().unwrap();
        assert_eq!(job["status"],"queued");
        assert_eq!(sdk.job(id).unwrap()["input"]["prompt"],"Inspect the repository and prepare a patch");
        let steering=sdk.steer(id,"Prioritize the real tests before reporting").unwrap();
        assert_eq!(steering["steeringRevision"],1);
        assert_eq!(sdk.job(id).unwrap()["steering"][0]["revision"],1);
        assert!(sdk.events_after(0,100).iter().any(|event|
            event["kind"]=="job"&&event["record"]["id"]==id));
        assert_eq!(sdk.clone().job(id).unwrap()["id"],id);
        drop(sdk);
        let reopened=Dominion::open(EngineOptions::new(&dir,dir.join("data"))).unwrap();
        assert_eq!(reopened.job(id).unwrap()["status"],"queued");
        drop(reopened);let _=std::fs::remove_dir_all(dir);
    }
    #[test]
    fn native_sdk_consumes_the_same_typed_journal_as_typescript(){
        let (sdk,dir)=sdk();
        let job=sdk.submit(Prompt::new("Inspect the repository")).unwrap();
        let id=job["id"].as_str().unwrap();
        let typed=sdk.run_events_after(0,50);
        assert!(typed.iter().any(|event|event["runId"]==id
            &&event["runKind"]=="job"&&event["state"]=="queued"
            &&event["eventSeq"]==event["seq"]));
        assert!(typed.iter().all(|event|event["type"]=="run_state"));
        let last=typed.last().unwrap()["seq"].as_u64().unwrap();
        assert!(sdk.run_events_after(last,50).is_empty());
        drop(sdk);let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn native_sdk_exposes_same_frozen_verification_command_as_gui(){
        let (sdk,dir)=sdk();
        let mut prompt=Prompt::new("Fix the failing module");
        prompt.verify_command=Some("cargo test".into());
        let job=sdk.submit(prompt).unwrap();
        assert_eq!(job["input"]["verifyCommand"],"cargo test");
        drop(sdk);let _=std::fs::remove_dir_all(dir);
    }
    #[test]
    fn invalid_owner_contract_cannot_enqueue_work(){
        let (sdk,dir)=sdk();
        assert!(sdk.submit(Prompt::new(" ")).is_err());
        let mut prompt=Prompt::new("Make a change");
        prompt.agent_id=Some("unknown-agent".into());
        assert!(sdk.submit(prompt).is_err());
        assert!(sdk.jobs().is_empty());
        drop(sdk);let _=std::fs::remove_dir_all(dir);
    }
    #[tokio::test]
    async fn native_wait_wakes_on_matching_durable_event_and_stops_polling_idle_jobs(){
        let (sdk,dir)=sdk();
        let job=sdk.submit(Prompt::new("Wait event driven")).unwrap();
        let id=job["id"].as_str().unwrap().to_string();
        let reader=sdk.clone();
        let job_id=id.clone();
        let pending=tokio::spawn(async move{
            reader.wait(&job_id,Duration::from_secs(3)).await.unwrap()
        });
        tokio::task::yield_now().await;
        let saved=sdk.state.store.patch_if("job",&id,"status",&json!("queued"),
            &json!({"status":"completed","result":{"source":"native-test"}})).unwrap();
        sdk.state.bus.record("job",&saved);
        let finished=tokio::time::timeout(Duration::from_secs(1),pending)
            .await.expect("job event should wake wait without polling")
            .unwrap();
        assert_eq!(finished["status"],"completed");
        assert_eq!(finished["result"]["source"],"native-test");
        drop(sdk);let _=std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn embedded_extension_lifecycle_reuses_host_store_and_maintenance_gate(){
        use sha2::{Digest,Sha256};
        let (sdk,dir)=sdk();
        let bytes=b"export default 1;";
        let m:ExtensionManifest=serde_json::from_value(json!({
            "sdkVersion":1,"id":"sdk_fixture","name":"SDK fixture","version":"1.0.0","description":"fixture","runtime":"node",
            "artifact":{"url":"https://example.invalid/entry.mjs","sha256":format!("{:x}",Sha256::digest(bytes))},
            "tools":[{"name":"echo","description":"Echo","parameters":{"type":"object"}}]
        })).unwrap();
        assert!(sdk.import_extension(m.clone(),bytes,false).await.is_err());
        assert!(sdk.extensions().is_empty());
        sdk.set_extension_registries(vec![],false).await.unwrap();
        assert_eq!(sdk.extension_registries()["githubDiscovery"],false);
        assert!(sdk.state.set_maintenance(true));
        assert!(sdk.import_extension(m.clone(),bytes,true).await.is_err());
        assert!(sdk.state.set_maintenance(false));
        let saved=sdk.import_extension(m.clone(),bytes,true).await.unwrap();
        assert_eq!(saved["enabled"],false);
        assert_eq!(extension_manager::list(&sdk.state).len(),1);
        assert!(sdk.set_extension_enabled(&m.id,true,false).await.is_err());
        assert_eq!(sdk.extension_status(&m.id).await.unwrap()["integrityOk"],true);
        let versions=sdk.extension_versions(&m.id).await.unwrap();
        assert_eq!(versions["reason"],"local");
        assert_eq!(versions["items"],json!([]));
        drop(sdk);
        let reopened=Dominion::open(EngineOptions::new(&dir,dir.join("data"))).unwrap();
        assert_eq!(reopened.extensions()[0]["id"],m.id);
        reopened.remove_extension(&m.id).await.unwrap();
        assert!(reopened.extensions().is_empty());
        drop(reopened);let _=std::fs::remove_dir_all(dir);
    }
    #[tokio::test]
    async fn direct_native_preview_and_event_subscription(){
        let (sdk,dir)=sdk();
        let mut receiver=sdk.subscribe();
        let preview=sdk.preview_decomposition("1. Inspect source\n2. Edit Rust\n3. Run tests");
        assert_eq!(preview["kernel"],"acceptance-lineage-dag-2026");
        assert_eq!(preview["subtasks"].as_array().unwrap().len(),1,
            "without frozen verification checks, the owner request stays one unverified obligation");
        assert_eq!(preview["subtasks"][0]["status"],"unverified_owner_request");
        let job=sdk.submit(Prompt::new("Review the code")).unwrap();
        let event=receiver.recv().await.unwrap();
        assert_eq!(event["record"]["id"],job["id"]);
        let waited=sdk.wait(job["id"].as_str().unwrap(),Duration::from_millis(1)).await;
        assert!(waited.is_err());
        drop(sdk);let _=std::fs::remove_dir_all(dir);
    }
}
