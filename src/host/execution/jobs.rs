use crate::engine::chat::TurnRequest;
use crate::engine::run_quiet;
use crate::state::AppState;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex, OnceLock};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const MAX_EVENTS: usize = 200;

fn retired_legacy_kind(kind: &str) -> bool {
    matches!(kind, "video" | "video_plan" | "youtube_upload"
        | "rsi_evolve" | "rsi_compare" | "rsi_generation")
}

/// Shared handle a running job uses to report progress and persist its state.
#[derive(Clone)]
pub struct JobContext {
    pub state: AppState,
    pub job_id: String,
    /// Captured when the host worker claims this job; checkpoint validity is
    /// tied to this attempt even if another worker requeues it later.
    attempt: u64,
    events: Arc<Mutex<Vec<Value>>>,
    events_dropped: Arc<AtomicUsize>,
}

impl JobContext {
    pub fn new(state: AppState, job_id: String) -> Self {
        let previous=state.store.get("job",&job_id);
        let attempt=previous.as_ref()
            .and_then(|j|j["attempts"].as_u64()).unwrap_or(0);
        // Preserve the previous attempt's progress on resume. A bounded
        // ring keeps recent diagnostics instead of freezing at first 200.
        let mut prior=previous.as_ref().and_then(|j|j["events"].as_array())
            .cloned().unwrap_or_default();
        let trimmed=prior.len().saturating_sub(MAX_EVENTS);
        if trimmed>0 {prior.drain(..trimmed);}
        let dropped=previous.as_ref().and_then(|j|j["eventsDropped"].as_u64())
            .and_then(|n|usize::try_from(n).ok()).unwrap_or(0)
            .saturating_add(trimmed);
        Self {
            state,
            job_id,
            attempt,
            events: Arc::new(Mutex::new(prior)),
            events_dropped: Arc::new(AtomicUsize::new(dropped)),
        }
    }

    pub fn emit(&self, event: Value) {
        let mut payload = event.clone();
        payload["jobId"] = json!(self.job_id);
        self.state.bus.emit(json!({
            "type": "job_event",
            "jobId": self.job_id,
            "event": payload,
        }));
        let (recent,dropped)={
            let mut events=self.events.lock().unwrap();
            if events.len()>=MAX_EVENTS {
                events.remove(0);
                self.events_dropped.fetch_add(1,Ordering::Relaxed);
            }
            events.push(json!({
                "type": event.get("type").cloned().unwrap_or(json!("event")),
                "at": chrono::Utc::now().to_rfc3339(),
            }));
            (events.clone(),self.events_dropped.load(Ordering::Relaxed))
        };
        // Progress must survive a host restart, not only a normal terminal
        // commit. The existing attempt-fenced checkpoint blocks late writes
        // after cancellation or a new worker claim.
        self.patch(json!({"events":recent,"eventsDropped":dropped}));
    }

    /// Merge a patch into the persisted job record and notify listeners.
    pub fn patch(&self, patch: Value) {
        if let Err(error) = self.checkpoint(patch) {
            self.state.store.audit(
                "job.checkpoint_failed",
                json!({"jobId":self.job_id,"error":error}),
            );
        }
    }

    /// Bind native assistant output to the same claimed attempt as job
    /// checkpoints; a post-cancel response must not appear as a final answer.
    pub(crate) fn save_native_answer(&self,message:&Value)->Result<Value,String>{
        self.state.store.write_native_answer_if_running(
            &self.job_id,self.attempt,message)
    }

    pub fn checkpoint(&self, patch: Value) -> Result<(), String> {
        // A parent may be cancelled between two child checkpoints. Terminal
        // failure/cancellation updates remain permitted so workers can settle,
        // but success and ordinary progress require a live Team Lead.
        if !matches!(patch["status"].as_str(),
            Some("queued"|"cancelled"|"failed"|"interrupted"|"needs_review")) {
            if let Some(job)=self.state.store.get("job",&self.job_id) {
                if job["input"]["parentRunId"].is_string()
                    || job["id"].as_str().is_some_and(|id|id.starts_with("team-child:")) {
                    self.ensure_running()?;
                }
            }
        }
        // Do not perform a separate read/check/write: owner cancellation,
        // terminal completion and retry may race the in-flight model call.
        let saved=self.state.store.checkpoint_running_job(
            &self.job_id,self.attempt,&patch)
            .ok_or("작업이 종료·중단되었거나 다른 실행 시도로 교체되어 체크포인트를 거부했습니다.")?;
        self.state.bus.record("job",&saved);
        Ok(())
    }

    /// A cheap, read-only cancellation/attempt fence before potentially slow
    /// public-data fetches. This avoids unnecessary network calls when the
    /// owner has stopped work or a recovered worker has replaced this attempt.
    /// It is not a write transaction: terminal writes still need their own
    /// atomic ownership check.
    pub fn ensure_running(&self) -> Result<(), String> {
        let active=self.state.store.get("job",&self.job_id).is_some_and(|job|
            job["status"]=="running"
                && job["cancelRequested"]!=true
                && job["attempts"].as_u64().unwrap_or(0)==self.attempt);
        if !active {
            return Err("cancelled: job is stopped or owned by a newer attempt".into());
        }
        let Some(job)=self.state.store.get("job",&self.job_id) else{
            return Err("cancelled: job vanished after ownership check".into());
        };
        match team_child_gate(&self.state,&job) {
            TeamChildGate::Ready=>Ok(()),
            TeamChildGate::WaitingForLead=>Err("deferred: Task Team lead has not resumed".into()),
            TeamChildGate::Halt{status,reason}=>Err(format!("{status}: {reason}")),
        }
    }
}



/// The normal job pool is bounded, but Task Team's deadlock-avoidance path
/// may start children directly. Both paths must share one per-process cap,
/// otherwise many concurrent teams can bypass the worker limit.
const DEFAULT_TEAM_WORKER_LIMIT:usize=6;
static TEAM_WORKER_SLOTS:OnceLock<Arc<tokio::sync::Semaphore>>=OnceLock::new();
fn team_worker_slots()->Arc<tokio::sync::Semaphore>{
    TEAM_WORKER_SLOTS.get_or_init(||{
        let limit=std::env::var("DOMINION_TEAM_WORKER_LIMIT").ok()
            .and_then(|v|v.parse::<usize>().ok())
            .unwrap_or(DEFAULT_TEAM_WORKER_LIMIT).clamp(1,16);
        Arc::new(tokio::sync::Semaphore::new(limit))
    }).clone()
}
fn reserve_team_slot(pool:&Arc<tokio::sync::Semaphore>,job:&Value)
    ->Result<Option<tokio::sync::OwnedSemaphorePermit>,&'static str>{
    if !job["id"].as_str().is_some_and(|id|id.starts_with("team-child:"))
        && job["input"]["teamTaskId"].is_null(){
        return Ok(None);
    }
    pool.clone().try_acquire_owned().map(Some)
        .map_err(|_|"deferred: Task Team worker concurrency budget exhausted")
}

/// Parent-child admission is checked at scheduler claim, worker execution,
/// checkpoint and recovery. A stale queued child can never escape when its
/// Team Lead was cancelled just before a process crash.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
enum TeamChildGate {
    Ready,
    WaitingForLead,
    Halt {status:&'static str,reason:&'static str},
}
fn team_child_gate(state:&AppState,job:&Value)->TeamChildGate{
    use crate::features::collaboration::task_team::{self,Team};
    let id=job["id"].as_str().unwrap_or("");
    let parent=job["input"]["parentRunId"].as_str();
    if !id.starts_with("team-child:")
        && job["input"]["teamTaskId"].as_str().is_none(){
        // Other product job families may use parentRunId for provenance;
        // only Task Team workers are controlled by this DAG contract.
        return TeamChildGate::Ready;
    }
    let Some(parent)=parent.filter(|value|!value.is_empty()) else{
        return TeamChildGate::Halt{status:"needs_review",reason:"Team child lacks a parent reference"};
    };
    let Some(lead)=state.store.get("job",parent) else {
        return TeamChildGate::Halt{status:"needs_review",reason:"Team child parent is missing"};
    };
    if lead["kind"]!="team" {
        return TeamChildGate::Halt{status:"needs_review",reason:"Team child parent is not a Task Team"};
    }
    let Ok(team)=Team::parse(&lead["input"]) else {
        return TeamChildGate::Halt{status:"needs_review",reason:"Task Team contract cannot be recovered"};
    };
    let task_id=job["input"]["teamTaskId"].as_str().unwrap_or("");
    if !team.tasks.iter().any(|task|task.id==task_id
        && task_team::belongs_to_team(parent,task,job)){
        return TeamChildGate::Halt{status:"needs_review",reason:"Team child is not bound to its declared DAG node"};
    }
    match lead["status"].as_str() {
        Some("running") if lead["cancelRequested"]!=true=>TeamChildGate::Ready,
        Some("queued") if lead["cancelRequested"]!=true=>TeamChildGate::WaitingForLead,
        Some("cancelled")=>TeamChildGate::Halt{status:"cancelled",
            reason:"Team lead was cancelled: child cannot execute"},
        _=>TeamChildGate::Halt{status:"needs_review",
            reason:"Team lead is no longer active: child cannot execute"},
    }
}
/// Repair unfinished parent-to-child cancellation even if the process crashed
/// after committing the parent cancellation but before cascading the children.
/// CAS prevents overwriting a newer attempt's completed result.
fn reconcile_team_children(state:&AppState,jobs:&[Value]){
    for child in jobs.iter().filter(|j|matches!(j["status"].as_str(),
        Some("queued"|"running"))){
        let TeamChildGate::Halt{status,reason}=team_child_gate(state,child)
        else{continue};
        let Some(id)=child["id"].as_str() else{continue};
        if let Some(saved)=state.store.patch_if("job",id,"status",&child["status"],&json!({
            "status":status,"cancelRequested":true,"recoveredFromParent":true,
            "error":reason,"finishedAt":chrono::Utc::now().to_rfc3339()
        })){
            state.store.audit("team.child_parent_fence",json!({
                "childJobId":id,"parentRunId":child["input"]["parentRunId"],
                "status":status,"reason":reason
            }));
            state.bus.record("job",&saved);
        }
    }
}

pub fn enqueue(state: &AppState, kind: &str, input: Value) -> Option<Value> {
    if retired_legacy_kind(kind){return None;}

    let job = state.store.put(
        "job",
        &json!({
            "kind": kind,
            "status": "queued",
            "queuedAt": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, true),
            "input": input,
            "attempts": 0,
            "stepIndex": 0,
            "stepTotal": 0,
            "events": [],
        }),
    );
    if let Some(job) = &job {
        state.bus.record("job", job);
        state.store.audit(
            "job.queued",
            json!({ "kind": kind, "jobId": job.get("id") }),
        );
        state.job_wakeup.notify_one();
    }
    job
}

/// Atomically deduplicate an immutable operation across HTTP requests and
/// workers. The supplied ID belongs to the engine, never a client record.
pub fn enqueue_once(state: &AppState, id: &str, kind: &str, input: Value) -> Option<Value> {
    if retired_legacy_kind(kind){return None;}

    let candidate = json!({"id":id,"kind":kind,"input":input,"status":"queued",
        "queuedAt":chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros,true),
        "attempts":0,"stepIndex":0,"stepTotal":0,"events":[]});
    if let Some(saved) = state.store.put_if_absent("job", &candidate) {
        state.bus.record("job", &saved);
        state
            .store
            .audit("job.queued", json!({"kind":kind,"jobId":id}));
        state.job_wakeup.notify_one();
        return Some(saved);
    }
    state
        .store
        .get("job", id)
        .filter(|existing| existing["kind"] == kind && existing["input"] == candidate["input"])
}

/// Recovers work left behind by a crash: running jobs are re-queued (unless
/// they already exhausted retries) and running executions become interrupted.
pub fn recover(state: &AppState) {
    // Recovery is a bounded *active-state* transition, not history replay.
    // A corrupted/unavailable lookup is never treated as a clean empty set.
    let jobs=match state.store.active_jobs(){
        Ok(jobs)=>jobs,
        Err(error)=>{
            state.store.audit("job.recovery_query_failed",json!({"error":error}));
            Vec::new()
        }
    };
    let unresolved_sessions=match state.store.unknown_effect_sessions(){
        Ok(sessions)=>Some(sessions),
        Err(error)=>{
            state.store.audit("job.recovery_effect_query_failed",json!({"error":error}));
            None
        }
    };
    for job in jobs {
        let Some(id)=job["id"].as_str() else{continue};
        let old_status=&job["status"];
        if retired_legacy_kind(job["kind"].as_str().unwrap_or("")){
            let uncertain=old_status=="running";
            if let Some(saved)=state.store.patch_if("job",id,"status",old_status,&json!({
                "status":if uncertain {"needs_review"} else {"cancelled"},
                "legacyRetired":true,"cancelRequested":true,
                "error":"Retired built-in task: execution disabled; historical data retained",
                "finishedAt":chrono::Utc::now().to_rfc3339()
            })){state.bus.record("job",&saved);}
            continue;
        }
        if old_status!="running"{continue;}
        let attempts=job["attempts"].as_u64().unwrap_or(0);
        let flagged=[
            "/inFlight","/promptState/inFlight","/nativeInFlight",
            "/roomState/inFlight","/workflowState/inFlight","/discordState/inFlight",
            "/bridgeState/inFlight"
        ].iter().any(|path|{
            if *path=="/workflowState/inFlight"
                && job.pointer(path)==Some(&json!(true)){
                return job.pointer("/workflowState/activeChildJobId")
                    .and_then(Value::as_str)
                    .is_none_or(|child_id|state.store.get("job",child_id).is_none());
            }
            job.pointer(path).is_some_and(|value|
                !value.is_null()&&value!=&json!(false))
        });
        let job_session=job["sessionId"].as_str()
            .or_else(||job.pointer("/input/sessionId").and_then(Value::as_str));
        // If the uncertain-effect lookup fails, never silently replay a job
        // with a session; the earlier external effect could have occurred.
        let unknown=unresolved_sessions.as_ref().is_none_or(|sessions|
            job_session.is_some_and(|session|sessions.contains(session)));
        let cancelled=job["cancelRequested"]==true;
        // Pi, not the old Rust snapshot, resumes a clean durable prompt.
        // Never auto-recover a chat/room turn, unknown paid call or effect,
        // nor an older job without the pinned Durable request contract.
        let pi_resume=job["kind"]=="prompt"&&job["input"]["piChat"]!=true
            &&job["nativePi"]["resumeVersion"]==1
            &&job["nativePi"]["startFingerprint"].is_string()
            &&job["nativePi"]["runtime"]=="pi-durable-1.7.0"
            &&job["nativeInFlight"]==true&&!unknown
            &&state.store.get("execution",id).is_some_and(|e|
                e["status"]=="running"&&e["piModelInFlight"]==false)
            &&state.store.run_has_uncertain_operation(id)==Ok(false);
        let uncertain=(flagged&&!pi_resume)||unknown;
        let status=if cancelled{"cancelled"}
            else if attempts>=3||uncertain{"needs_review"}
            else{"queued"};
        let mut patch=json!({"status":status,"recovered":true});
        if status=="queued"&&pi_resume{
            patch["nativePiRecovery"]=json!(true);
        }
        if cancelled {
            patch["finishedAt"]=json!(chrono::Utc::now().to_rfc3339());
            patch["error"]=json!("Owner cancellation preserved across restart");
        }else if uncertain{
            patch["error"]=json!("재시작 전 작업 결과를 확정할 수 없습니다. 실행 기록을 확인하세요.");
        }
        // CAS protects a concurrently cancelled or completed job even when
        // another process is still serving an API during recovery.
        let Some(updated)=state.store.recover_running_job(
            id,attempts,cancelled,&patch)else{continue};
        state.bus.record("job",&updated);
        if matches!(job["kind"].as_str(),Some("room"|"meeting")){
            if let Some(room_id)=job.pointer("/input/roomId").and_then(Value::as_str){
                if let Some(saved)=state.store.patch_if("room",room_id,"id",&json!(room_id),&json!({
                    "status":status,"activeAgentId":null,
                    "pauseReason":if status=="needs_review"{
                        "재시작 전 발언이나 도구 결과를 확인해야 합니다."
                    }else{""}
                })){state.bus.record("room",&saved);}
            }
        }
        state.store.audit("job.recovered",json!({
            "jobId":id,"attempts":attempts,"status":status,
            "uncertainExternalEffect":unknown,"cancelRequested":cancelled
        }));
    }
    // A crash between parent cancellation and child cancellation used to
    // leave queued children executable after restart. Repair this state
    // independently of the Team Lead's recovery status.
    match state.store.active_jobs(){
        Ok(active)=>reconcile_team_children(state,&active),
        Err(error)=>state.store.audit("team.child_recovery_query_failed",
            json!({"error":error}))
    }
    // Keep all older completed/cancelled executions and tool receipts intact.
    match state.store.active_executions_indexed(){
        Ok(executions)=>for execution in executions{
            if let Some(id)=execution["id"].as_str(){
                // The queued worker will reopen Pi's same SQLite submission.
                if state.store.get("job",id).is_some_and(|job|
                    job["status"]=="queued"&&job["nativePiRecovery"]==true
                    &&job["cancelRequested"]!=true){continue;}
                let _=state.store.patch_if("execution",id,"status",&json!("running"),&json!({
                    "status":"interrupted","phase":"interrupted",
                    "phaseUpdatedAt":chrono::Utc::now().to_rfc3339(),
                    "taskOutcome":"cancelled",
                    "reason":"백엔드가 재시작되어 실행이 중단되었습니다.",
                    "finishedAt":chrono::Utc::now().to_rfc3339()
                }));
            }
        },
        Err(error)=>state.store.audit("job.recovery_executions_failed",json!({"error":error}))
    }
    match state.store.running_execution_operations(){
        Ok(operations)=>for operation in operations{
            if let Some(id)=operation["id"].as_str(){
                let _=state.store.patch_if("execution_operation",id,"status",&json!("running"),&json!({
                    "status":"interrupted","outcomeUnknown":true,
                    "phase":"interrupted",
                    "reason":"백엔드가 재시작되어 도구 결과를 확정할 수 없습니다.",
                    "finishedAt":chrono::Utc::now().to_rfc3339()
                }));
            }
        },
        Err(error)=>state.store.audit("job.recovery_operations_failed",json!({"error":error}))
    }
    crate::engine::chat::expire_stale_approvals(state);
}

/// Starts the durable job worker plus the automation scheduler.
/// Requeues learning jobs that failed because the learning model was
/// unavailable. The work is kept, not lost, and a later worker picks it up.
pub fn retry_failed_learning(state: &AppState) -> usize {
    let mut retried = 0;
    for job in state.store.failed_learning_jobs().unwrap_or_default() {
        let attempts = job["attempts"].as_u64().unwrap_or(0);
        if attempts >= 3 {
            continue;
        }
        let Some(id) = job["id"].as_str() else {
            continue;
        };
        let delay = 300i64.saturating_mul(attempts.max(1) as i64);
        let available = chrono::Utc::now() + chrono::Duration::seconds(delay);
        if let Some(saved) = state.store.patch_if(
            "job",
            id,
            "status",
            &json!("failed"),
            &json!({
                "status": "queued",
                "availableAt": available.to_rfc3339(),
                "retriedAt": chrono::Utc::now().to_rfc3339(),
                "lastError": crate::plain::error(job["error"].as_str().unwrap_or_default()),
                "error": Value::Null,
            }),
        ) {
            state.bus.record("job", &saved);
            state.store.audit("job.learning_retry", json!({"jobId": id, "attempts": attempts}));
            retried += 1;
        }
    }
    retried
}

pub fn start(state: AppState) {
    let workers = std::env::var("DOMINION_JOB_WORKERS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(4)
        .clamp(1, 16);
    for _ in 0..workers {
        let worker_state = state.clone();
        tokio::spawn(async move {
            loop {
                match next_queued(&worker_state) {
                    Some(job) => run_job(worker_state.clone(), job).await,
                    None => {
                        // Wake instantly when the same-process API enqueues,
                        // and run a bounded reconciliation sweep every 5s
                        // for crash recovery, deferred retries, and other
                        // writers. This avoids ~10 whole-job reads per second
                        // on a four-worker idle deployment.
                        tokio::select! {
                            _ = worker_state.job_wakeup.notified() => {},
                            _ = tokio::time::sleep(Duration::from_secs(5)) => {},
                        }
                    },
                }
            }
        });
    }

    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            // Persisted approval deadlines continue to expire across restarts.
            crate::engine::chat::expire_stale_approvals(&state);
        }
    });

    // No periodic RSI/strategy growth/distillation or automatic learning.
    // Explicit user-requested edits, tests and verification still use the
    // durable native Rust job loop. Saved memory/history is untouched.
}

fn next_queued(state: &AppState) -> Option<Value> {
    let jobs = match state.store.active_jobs() {
        Ok(jobs)=>jobs,
        Err(error)=>{
            state.store.audit("job.scheduler_query_failed",json!({"error":error}));
            return None;
        }
    };
    reconcile_team_children(state,&jobs);
    let learning_running = jobs
        .iter()
        .any(|job| job["status"] == "running" && job["kind"] == "learn");
    let mut queued = jobs
        .iter()
        .cloned()
        .filter(|job| job.get("status").and_then(|value| value.as_str()) == Some("queued"))
        .filter(|job| !retired_legacy_kind(job["kind"].as_str().unwrap_or("")))
        // A queued child is not admitted while its lead is queued after
        // recovery, or if its parent was cancelled/malformed/missing.
        .filter(|job|team_child_gate(state,job)==TeamChildGate::Ready)
        // Learning is background work: at most one at a time, so it can never
        // occupy every worker while a prompt/room/workflow job waits.
        .filter(|job| !(job["kind"] == "learn" && learning_running))
        .filter(|job| {
            if !matches!(job["kind"].as_str(), Some("room" | "meeting")) {
                return true;
            }
            let Some(room_id) = job.pointer("/input/roomId").and_then(Value::as_str) else {
                return true;
            };
            !state
                .active
                .lock()
                .unwrap()
                .contains(&format!("room-run:{room_id}"))
                && !jobs.iter().any(|other| {
                    other["status"] == "running"
                        && matches!(other["kind"].as_str(), Some("room" | "meeting"))
                        && other.pointer("/input/roomId").and_then(Value::as_str) == Some(room_id)
                })
        })
        .filter(|job| {
            job.get("availableAt")
                .and_then(Value::as_str)
                .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
                .is_none_or(|at| at <= chrono::Utc::now())
        })
        .collect::<Vec<_>>();
    queued.sort_by(|a, b| {
        let priority = |job: &Value| u8::from(matches!(job["kind"].as_str(),Some("learn")));
        let by_priority = priority(a).cmp(&priority(b));
        if by_priority != std::cmp::Ordering::Equal {
            return by_priority;
        }
        let left = a
            .get("queuedAt")
            .or_else(|| a.get("createdAt"))
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let right = b
            .get("queuedAt")
            .or_else(|| b.get("createdAt"))
            .and_then(|value| value.as_str())
            .unwrap_or("");
        left.cmp(right)
    });
    queued.into_iter().find_map(|job| {
        let id = job.get("id")?.as_str()?;
        state.store.patch_if(
            "job",
            id,
            "status",
            &json!("queued"),
            &json!({
                "status": "running", "startedAt": chrono::Utc::now().to_rfc3339(),
                "attempts": job["attempts"].as_u64().unwrap_or(0) + 1,
            }),
        )
    })
}

/// Runs a delegated job immediately instead of waiting for a worker slot, so a
/// parent waiting on a child can never deadlock the worker pool.
pub fn start_now(state: AppState, job_id: String) {
    tokio::spawn(async move {
        let Some(job) = state.store.get("job", &job_id) else {
            return;
        };
        if job["status"] != "queued" {
            return;
        }
        let Some(running) = state.store.patch_if(
            "job",
            &job_id,
            "status",
            &json!("queued"),
            &json!({"status":"running","startedAt":chrono::Utc::now().to_rfc3339(),"attempts":job["attempts"].as_u64().unwrap_or(0)+1}),
        ) else {
            return;
        };
        run_job(state, running).await;
    });
}

/// Never report a completed/failed result unless its terminal checkpoint
/// actually reached durable storage. Cancellation or concurrent replacement
/// can make a post-execution checkpoint invalid; the existing job record
/// remains authoritative and is left untouched in that case.
fn commit_terminal_job(
    context:&JobContext, kind:&str, status:&str, patch:Value, audit_detail:Value,
) -> bool {
    match context.checkpoint(patch) {
        Ok(()) => {
            context.state.store.audit(&format!("job.{status}"),audit_detail);
            true
        }
        Err(error) => {
            context.state.store.audit("job.final_checkpoint_refused",
                json!({"jobId":context.job_id,"kind":kind,
                    "attemptedStatus":status,"error":error,
                    "storedStatus":context.state.store.get("job",&context.job_id)
                        .map(|job|job["status"].clone())}));
            false
        }
    }
}

async fn run_job(state: AppState, job: Value) {
    let job_id = job
        .get("id")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    if job_id.is_empty() {
        return;
    }
    let context = JobContext::new(state.clone(), job_id.clone());

    state.bus.record("job", &job);

    let kind = job
        .get("kind")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();

    if retired_legacy_kind(&kind) {
        context.patch(json!({"status":"needs_review","legacyRetired":true,
            "cancelRequested":true,"error":"Retired feature cannot execute",
            "finishedAt":chrono::Utc::now().to_rfc3339()}));
        return;
    }
    // Shared across the directly spawned child path and the ordinary worker
    // pool. Dropping this owned permit releases capacity after settlement.
    let team_slot=reserve_team_slot(&team_worker_slots(),&job);
    let team_at_capacity=team_slot.is_err();
    // The ACTUAL worker owns the durable workspace access lease. All Task
    // Team readers coexist; every writer excludes readers/writers across all
    // teams and SQLite connections, including after a supervisor restart.
    let is_team_worker=job["id"].as_str()
        .is_some_and(|id|id.starts_with("team-child:"))
        ||job["input"]["teamTaskId"].is_string();
    let child_gate=team_child_gate(&state,&job);
    let worker_workspace=if is_team_worker&&child_gate==TeamChildGate::Ready {
        Some(crate::features::collaboration::worktree::for_job(&state,&job))
    }else{None};
    let workspace_lease=if is_team_worker&&!team_at_capacity
        &&child_gate==TeamChildGate::Ready {
        worker_workspace.as_ref().and_then(|root|root.as_ref().ok())
            .and_then(|root|crate::host::execution::lease::LeaseGuard::acquire_workspace_for(
                &state,root,job["input"]["teamMode"].as_str().unwrap_or("")))
    }else{None};
    // Only the language-to-action executor runs in the core job worker.
    // Optional job families attach through the host composition boundary.
    let result=match child_gate{
        TeamChildGate::Ready if team_at_capacity=>
            Err("deferred: Task Team worker concurrency budget exhausted".into()),
        TeamChildGate::WaitingForLead=>Err("deferred: Task Team lead has not resumed".into()),
        TeamChildGate::Halt{status,reason}=>Err(format!("{status}: {reason}")),
        TeamChildGate::Ready if is_team_worker&&worker_workspace.as_ref()
            .is_some_and(|path|path.is_err())=>
            Err(format!("needs_review: {}",
                worker_workspace.as_ref().and_then(|value|value.as_ref().err())
                    .cloned().unwrap_or_default())),
        TeamChildGate::Ready if is_team_worker&&!state.config.workspace.is_dir()=>
            Err("needs_review: Task Team workspace does not exist".into()),
        TeamChildGate::Ready if is_team_worker&&workspace_lease.is_none()=>
            Err("deferred: Task Team workspace access held by other workers".into()),
        TeamChildGate::Ready=>match kind.as_str() {
        "prompt" => run_prompt(&context, &job).await,
        "resume" => run_resume(&context, &job).await,
        other => match crate::features::dispatch_job(&context,&job,other).await {
            Some(result) => result,
            None => match crate::integrations::registry::dispatch_job(&context,&job,other).await {
                Some(result) => result,
                None => Err(format!("지원하지 않는 작업 종류입니다: {other}")),
            }
        },
    }};

    match result {
        Ok(result) => {
            let status = result
                .get("status")
                .and_then(Value::as_str)
                .filter(|status| matches!(*status, "needs_review" | "cancelled" | "failed"))
                .unwrap_or("completed");
            commit_terminal_job(&context,&kind,status,json!({
                "status": status,
                "result": result,
                "finishedAt": chrono::Utc::now().to_rfc3339(),
                "events": context.events.lock().unwrap().clone(),
                "eventsDropped": context.events_dropped.load(Ordering::Relaxed),
            }),json!({ "jobId": job_id, "kind": kind }));
        }
        Err(error) => {
            if error.starts_with("deferred:") {
                context.patch(json!({"status":"queued","availableAt":(chrono::Utc::now()+chrono::Duration::seconds(1)).to_rfc3339(),
                    "attempts":job["attempts"].as_u64().unwrap_or(1).saturating_sub(1),"error":error}));
                return;
            }
            let status = if error.starts_with("needs_review:") {
                "needs_review"
            } else if error.contains("중단") || error.contains("cancelled") {
                "cancelled"
            } else {
                "failed"
            };
            commit_terminal_job(&context,&kind,status,json!({
                "status": status,
                "error": error,
                "finishedAt": chrono::Utc::now().to_rfc3339(),
                "events": context.events.lock().unwrap().clone(),
                "eventsDropped": context.events_dropped.load(Ordering::Relaxed),
            }),json!({ "jobId": job_id, "kind": kind, "error": error }));
        }
    }
}

/// Every user-requested prompt runs on the same durable Rust SDK kernel.
pub(crate) async fn run_prompt(context:&JobContext,job:&Value)->Result<Value,String>{
    crate::engine::native_agent::run(context,job).await
}

/// Resumes a cleanly interrupted run after a crash. The owner message already
/// exists, so this path uses the no-record-input turn instead of run_prompt.
async fn run_resume(context: &JobContext, job: &Value) -> Result<Value, String> {
    let input = job.get("input").cloned().unwrap_or_else(|| json!({}));
    if let Some(result) = job.pointer("/promptState/result") {
        return Ok(result.clone());
    }
    if job
        .pointer("/promptState/inFlight")
        .and_then(Value::as_bool)
        == Some(true)
    {
        return Ok(json!({
            "status":"needs_review",
            "reason":"재개 작업의 이전 시도 결과를 확인해야 합니다."
        }));
    }
    let prompt = input["prompt"].as_str().unwrap_or("").to_string();
    let session_id = input["sessionId"]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or("재개 작업에 sessionId가 필요합니다.")?
        .to_string();
    if prompt.trim().is_empty() {
        return Err("재개 작업의 원래 요청이 비어 있습니다.".into());
    }
    if context.state.store.get("session", &session_id).is_none() {
        return Err("재개 작업의 세션을 찾을 수 없습니다.".into());
    }
    context.checkpoint(json!({"sessionId":session_id,"promptState":{"inFlight":true}}))?;
    let request = TurnRequest {
        session_id: Some(session_id.clone()),
        input: prompt,
        attachment_ids: Vec::new(),
        agent_id: input["agentId"].as_str().map(str::to_string),
        provider_id: input["providerId"].as_str().map(str::to_string),
        model: input["model"].as_str().map(str::to_string),
        tools_enabled: input["toolsEnabled"].as_bool().unwrap_or(true),
        tools_execution_enabled: input["toolsExecutionEnabled"].as_bool().unwrap_or(true),
        thinking: None,
        auto_learning: false,
        reasoning_effort: None,
        reasoning_language: None,
        system_override: None,
        task_id: input["taskId"].as_str().map(str::to_string),
        parent_task_id: None,
        task_revision: input["taskRevision"].as_str().map(str::to_string),
        verification_owner: None,
    };
    let message = crate::engine::run_quiet_resume(&context.state, &request).await?;
    let result = json!({
        "sessionId": session_id,
        "messageId": message.as_ref().and_then(|item| item.get("id")),
        "resumedExecutionId": input["resumedExecutionId"],
    });
    context.checkpoint(json!({"promptState":{"inFlight":false,"result":result}}))?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;

    fn temp_state() -> AppState {
        let dir = std::env::temp_dir().join(format!("dominion-jobs-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let store = Store::open(&config.db_path()).unwrap();
        let vault = Vault::open(&config.key_path());
        AppState::new(config, store, vault)
    }


    #[test]
    fn resumed_job_keeps_newest_events_and_reports_dropped_earlier_entries(){
        let state=temp_state();
        let existing=(0..205).map(|i|json!({"type":"old_step","seq":i}))
            .collect::<Vec<_>>();
        state.store.put("job",&json!({
            "id":"bounded-history","kind":"prompt","status":"running",
            "attempts":2,"eventsDropped":3,"events":existing
        })).unwrap();
        let context=JobContext::new(state.clone(),"bounded-history".into());
        assert_eq!(context.events.lock().unwrap().len(),MAX_EVENTS);
        assert_eq!(context.events.lock().unwrap()[0]["seq"],5);
        assert_eq!(context.events_dropped.load(Ordering::Relaxed),8);
        context.emit(json!({"type":"new_step"}));
        let retained=context.events.lock().unwrap();
        assert_eq!(retained.len(),MAX_EVENTS);
        assert_eq!(retained[0]["seq"],6,
            "An old attempt's first event must not hide the latest one");
        assert_eq!(retained.last().unwrap()["type"],"new_step");
        assert_eq!(context.events_dropped.load(Ordering::Relaxed),9);
        let durable=state.store.get("job","bounded-history").unwrap();
        assert_eq!(durable["eventsDropped"],9);
        assert_eq!(durable["events"].as_array().unwrap().len(),MAX_EVENTS);
        assert_eq!(durable["events"][0]["seq"],6);
        let restarted=JobContext::new(state,"bounded-history".into());
        assert_eq!(restarted.events_dropped.load(Ordering::Relaxed),9,
            "Crash recovery must not reset the dropped-event cursor");
        assert_eq!(restarted.events.lock().unwrap().last().unwrap()["type"],
            "new_step","Persisted progress remains available after restart");
    }

    fn team_fixture(state:&AppState,lead_status:&str,child_status:&str) {
        state.store.put("job",&json!({
            "id":"lead","kind":"team","status":lead_status,
            "queuedAt":"2026-11-20T10:00:00Z","attempts":1,
            "input":{"goal":"Inspect repository","maxParallel":1,
                "tasks":[{"id":"inspect","prompt":"Read the Rust source",
                    "mode":"read","runtime":"native"}]}
        })).unwrap();
        state.store.put("job",&json!({
            "id":"team-child:lead:inspect","kind":"prompt",
            "status":child_status,"queuedAt":"2026-11-20T10:01:00Z",
            "attempts":1,"input":{"parentRunId":"lead",
                "teamTaskId":"inspect","teamMode":"read",
                "bridgeRuntime":"native","prompt":"Read the Rust source"}
        })).unwrap();
    }
    #[test]
    fn restart_reconciles_child_after_parent_cancel_without_replaying_it(){
        let state=temp_state();
        team_fixture(&state,"cancelled","queued");
        recover(&state);
        let child=state.store.get("job","team-child:lead:inspect").unwrap();
        assert_eq!(child["status"],"cancelled");
        assert_eq!(child["cancelRequested"],true);
        assert_eq!(child["recoveredFromParent"],true);
        assert!(next_queued(&state).is_none());
    }
    #[test]
    fn queue_claim_waits_for_recovered_team_lead_and_then_admits_valid_child(){
        let state=temp_state();
        team_fixture(&state,"queued","queued");
        assert_eq!(team_child_gate(&state,
            &state.store.get("job","team-child:lead:inspect").unwrap()),
            TeamChildGate::WaitingForLead);
        let lead=next_queued(&state).expect("queued Team Lead is runnable");
        assert_eq!(lead["id"],"lead");
        assert_eq!(lead["status"],"running");
        let child=next_queued(&state).expect("child admitted after parent claim");
        assert_eq!(child["id"],"team-child:lead:inspect");
        let context=JobContext::new(state.clone(),"team-child:lead:inspect".into());
        assert!(context.ensure_running().is_ok());
        state.store.patch_if("job","lead","status",&json!("running"),
            &json!({"status":"cancelled","cancelRequested":true})).unwrap();
        assert!(context.ensure_running().is_err(),
            "a child detects parent cancellation without waiting for API cascade");
        assert!(context.checkpoint(json!({"status":"completed"})).is_err());
        reconcile_team_children(&state,&state.store.active_jobs().unwrap());
        assert_eq!(state.store.get("job","team-child:lead:inspect").unwrap()["status"],
            "cancelled");
    }
    #[test]
    fn forged_team_child_binding_fails_closed_even_if_parent_running(){
        let state=temp_state();
        team_fixture(&state,"running","queued");
        let rogue=json!({"id":"team-child:lead:wrong","kind":"prompt",
            "status":"queued","input":{"parentRunId":"lead",
                "teamTaskId":"inspect","teamMode":"read",
                "bridgeRuntime":"native"}});
        state.store.put("job",&rogue).unwrap();
        assert!(matches!(team_child_gate(&state,&rogue),
            TeamChildGate::Halt{status:"needs_review",..}));
        reconcile_team_children(&state,&state.store.active_jobs().unwrap());
        assert_eq!(state.store.get("job","team-child:lead:wrong").unwrap()["status"],
            "needs_review");
    }
    #[test]
    fn non_team_child_with_a_provenance_parent_is_unaffected(){
        let state=temp_state();
        let unrelated=json!({"id":"workflow-generated","kind":"prompt",
            "status":"queued","input":{"parentRunId":"workflow-parent"}});
        assert_eq!(team_child_gate(&state,&unrelated),TeamChildGate::Ready);
    }

    #[test]
    fn all_task_team_worker_paths_share_a_bounded_slot_budget(){
        let pool=Arc::new(tokio::sync::Semaphore::new(1));
        let worker=json!({"id":"team-child:lead:inspect",
            "input":{"teamTaskId":"inspect"}});
        let first=reserve_team_slot(&pool,&worker).unwrap().unwrap();
        assert_eq!(pool.available_permits(),0);
        assert!(reserve_team_slot(&pool,&worker).is_err(),
            "a directly spawned worker cannot evade a busy global team slot");
        let unrelated=json!({"id":"normal","input":{"prompt":"hello"}});
        assert!(reserve_team_slot(&pool,&unrelated).unwrap().is_none(),
            "ordinary chat work must not spend the Task Team budget");
        drop(first);
        assert!(reserve_team_slot(&pool,&worker).unwrap().is_some());
    }
    #[test]
    fn enqueue_creates_a_queued_job() {
        let state = temp_state();
        let job = enqueue(
            &state,
            "prompt",
            json!({ "prompt": "hi" }),
        )
        .expect("job");
        assert_eq!(job["status"], "queued");
        assert_eq!(job["kind"], "prompt");
        assert_eq!(job["stepTotal"], 0);

        let queued = next_queued(&state).expect("worker sees it");
        assert_eq!(queued["id"], job["id"]);

        let mut running = queued.clone();
        running["status"] = json!("running");
        state.store.put("job", &running);
        assert!(next_queued(&state).is_none());
    }

    #[test]
    fn learning_jobs_are_priority_last_and_serialized() {
        let state = temp_state();
        let learn1 = enqueue(&state, "learn", json!({"sessionId":"s"})).unwrap();
        let learn2 = enqueue(&state, "learn", json!({"sessionId":"t"})).unwrap();
        let prompt = enqueue(&state, "prompt", json!({"prompt":"interactive"})).unwrap();

        let first = next_queued(&state).expect("prompt is picked first");
        assert_eq!(first["id"], prompt["id"]);
        state.store.patch_if(
            "job",
            prompt["id"].as_str().unwrap(),
            "status",
            &json!("queued"),
            &json!({"status":"running"}),
        );

        let second = next_queued(&state).expect("one learning job runs");
        assert!(second["id"] == learn1["id"] || second["id"] == learn2["id"]);
        state.store.patch_if(
            "job",
            second["id"].as_str().unwrap(),
            "status",
            &json!("queued"),
            &json!({"status":"running"}),
        );

        assert!(
            next_queued(&state).is_none(),
            "a second learning job must wait while one is running"
        );
        let _ = std::fs::remove_dir_all(&state.config.data_dir);
    }

    #[test]
    fn retired_media_and_rsi_work_is_never_requeued_and_history_survives(){
        let state=temp_state();
        for (kind,id,status) in [
            ("rsi_evolve","old-campaign","queued"),
            ("rsi_generation","old-child","running"),
            ("video","old-media","queued"),
            ("youtube_upload","old-upload","running")] {
            state.store.put("job",&json!({"id":id,"kind":kind,"status":status,
                "attempts":1,"input":{"brief":"kept"}})).unwrap();
        }
        state.store.put("job",&json!({"id":"historical","kind":"video",
            "status":"completed","result":{"output":"preserved"}})).unwrap();
        recover(&state);
        assert!(next_queued(&state).is_none());
        assert_eq!(state.store.get("job","old-campaign").unwrap()["status"],"cancelled");
        assert_eq!(state.store.get("job","old-child").unwrap()["status"],"needs_review");
        assert_eq!(state.store.get("job","old-media").unwrap()["legacyRetired"],true);
        assert_eq!(state.store.get("job","old-upload").unwrap()["cancelRequested"],true);
        assert_eq!(state.store.get("job","historical").unwrap()["result"]["output"],"preserved");
        assert!(enqueue(&state,"rsi_evolve",json!({})).is_none());
        assert!(enqueue_once(&state,"new-retired","video",json!({})).is_none());
    }

    #[test]
    fn clean_durable_prompt_reopens_same_job_but_unknown_model_does_not(){
        let state=temp_state();
        for (id,unknown) in [("pi-clean",false),("pi-unknown",true)]{
            state.store.put("job",&json!({"id":id,"kind":"prompt","status":"running","attempts":1,
                "sessionId":id,"input":{"prompt":"continue"}, "nativeInFlight":true,
                "nativePi":{"runtime":"pi-durable-1.7.0","resumeVersion":1,"startFingerprint":"p"}})).unwrap();
            state.store.put("execution",&json!({"id":id,"status":"running","sessionId":id,
                "piModelInFlight":unknown})).unwrap();
        }
        recover(&state);
        assert_eq!(state.store.get("job","pi-clean").unwrap()["status"],"queued");
        assert_eq!(state.store.get("job","pi-clean").unwrap()["nativePiRecovery"],true);
        assert_eq!(state.store.get("execution","pi-clean").unwrap()["status"],"running");
        assert_eq!(state.store.get("job","pi-unknown").unwrap()["status"],"needs_review");
    }

    #[test]
    fn recover_requeues_running_jobs() {
        let state = temp_state();
        let job = enqueue(
            &state,
            "prompt",
            json!({ "prompt": "w" }),
        )
        .unwrap();
        let mut running = job.clone();
        running["status"] = json!("running");
        running["attempts"] = json!(1);
        state.store.put("job", &running);
        recover(&state);
        let stored = state.store.get("job", job["id"].as_str().unwrap()).unwrap();
        assert_eq!(stored["status"], "queued");
        assert_eq!(stored["recovered"], true);

        running["attempts"] = json!(3);
        running["status"] = json!("running");
        state.store.put("job", &running);
        recover(&state);
        let stored = state.store.get("job", job["id"].as_str().unwrap()).unwrap();
        assert_eq!(stored["status"], "needs_review");
    }

    #[test]
    fn recover_new_workflow_reuses_durable_rust_sdk_child() {
        let state=temp_state();
        state.store.put("job",&json!({
            "id":"native-child","kind":"prompt","status":"completed",
            "input":{"prompt":"Analyze source"},"result":{"answer":"Done"}
        }));
        state.store.put("job",&json!({
            "id":"workflow-parent","kind":"workflow","status":"running",
            "attempts":1,"workflowState":{"inFlight":true,
                "activeChildJobId":"native-child","activeStepIndex":0}
        }));
        recover(&state);
        assert_eq!(state.store.get("job","workflow-parent").unwrap()["status"],"queued");
        assert_eq!(state.store.get("job","native-child").unwrap()["status"],"completed");
    }
    #[test]
    fn recover_legacy_workflow_still_requires_review() {
        let state=temp_state();
        state.store.put("job",&json!({
            "id":"legacy-workflow","kind":"workflow","status":"running",
            "attempts":1,"workflowState":{"inFlight":true,"activeStepIndex":0}
        }));
        recover(&state);
        assert_eq!(state.store.get("job","legacy-workflow").unwrap()["status"],"needs_review");
    }

    #[test]
    fn recovery_lease_rejects_a_new_worker_claim_or_owner_cancellation(){
        let state=temp_state();
        state.store.put("job",&json!({"id":"lease-1","kind":"prompt",
            "status":"running","attempts":1,"cancelRequested":false})).unwrap();
        state.store.patch_if("job","lease-1","status",&json!("running"),
            &json!({"status":"queued"})).unwrap();
        state.store.patch_if("job","lease-1","status",&json!("queued"),
            &json!({"status":"running","attempts":2})).unwrap();
        let stale=json!({"status":"needs_review","recovered":true});
        assert!(state.store.recover_running_job("lease-1",1,false,&stale).is_none());
        let fresh=state.store.get("job","lease-1").unwrap();
        assert_eq!(fresh["status"],"running");
        assert_eq!(fresh["attempts"],2);
        state.store.patch_if("job","lease-1","status",&json!("running"),
            &json!({"cancelRequested":true})).unwrap();
        assert!(state.store.recover_running_job("lease-1",2,false,&stale).is_none());
        assert_eq!(state.store.get("job","lease-1").unwrap()["cancelRequested"],true);
        assert!(state.store.recover_running_job("lease-1",2,true,
            &json!({"status":"cancelled","recovered":true})).is_some());
        assert_eq!(state.store.get("job","lease-1").unwrap()["status"],"cancelled");
    }

    #[test]
    fn recover_preserves_owner_cancellation_even_if_job_is_still_running(){
        let state=temp_state();
        state.store.put("job",&json!({"id":"cancelled-before-restart",
            "kind":"prompt","status":"running","attempts":1,
            "cancelRequested":true,"input":{"prompt":"Do not replay"}})).unwrap();
        recover(&state);
        let saved=state.store.get("job","cancelled-before-restart").unwrap();
        assert_eq!(saved["status"],"cancelled");
        assert_eq!(saved["cancelRequested"],true);
        assert!(next_queued(&state).is_none());
    }

    #[test]
    fn recover_scopes_to_active_records_preserving_past_receipts(){
        let state=temp_state();
        for i in 0..200{
            state.store.put("job",&json!({"id":format!("finished-{i}"),
                "kind":"prompt","status":"completed","result":"keep"})).unwrap();
            state.store.put("execution",&json!({"id":format!("done-run-{i}"),
                "status":"completed","answer":"keep"})).unwrap();
            state.store.put("execution_operation",&json!({"id":format!("done-op-{i}"),
                "status":"completed","outcomeUnknown":false,"result":"keep"})).unwrap();
        }
        state.store.put("execution",&json!({"id":"live-run","status":"running"})).unwrap();
        state.store.put("execution_operation",&json!({"id":"live-op",
            "status":"running","outcomeUnknown":true,"sessionId":"session-2"})).unwrap();
        state.store.put("job",&json!({"id":"live-job","kind":"prompt",
            "status":"running","attempts":1,
            "input":{"sessionId":"session-2"}})).unwrap();
        recover(&state);
        assert_eq!(state.store.get("job","live-job").unwrap()["status"],"needs_review");
        assert_eq!(state.store.get("execution","live-run").unwrap()["status"],"interrupted");
        assert_eq!(state.store.get("execution_operation","live-op").unwrap()["outcomeUnknown"],true);
        for i in [0,199]{
            assert_eq!(state.store.get("job",&format!("finished-{i}")).unwrap()["result"],"keep");
            assert_eq!(state.store.get("execution",&format!("done-run-{i}")).unwrap()["status"],"completed");
            assert_eq!(state.store.get("execution_operation",&format!("done-op-{i}")).unwrap()["status"],"completed");
        }
    }

    #[test]
    fn recover_resolves_old_operation_session_through_execution(){
        let state=temp_state();
        state.store.put("execution",&json!({"id":"historical-run",
            "sessionId":"old-session","status":"interrupted"})).unwrap();
        state.store.put("execution_operation",&json!({"id":"old-unknown",
            "runId":"historical-run","status":"interrupted",
            "outcomeUnknown":true})).unwrap();
        state.store.put("job",&json!({"id":"old-session-job","kind":"prompt",
            "status":"running","attempts":1,
            "input":{"sessionId":"old-session"}})).unwrap();
        recover(&state);
        assert_eq!(state.store.get("job","old-session-job").unwrap()["status"],"needs_review");
    }

    #[test]
    fn recover_does_not_replay_an_execution_with_unknown_external_effects() {
        let state = temp_state();
        let job = enqueue(
            &state,
            "prompt",
            json!({ "prompt": "w", "sessionId": "session-1" }),
        )
        .unwrap();
        let mut running = job.clone();
        running["status"] = json!("running");
        running["attempts"] = json!(1);
        // No inFlight flag: the evidence must come from the operation record.
        state.store.put("job", &running);
        state.store.put(
            "execution",
            &json!({"id":"run-1","sessionId":"session-1","status":"interrupted"}),
        );
        state.store.put(
            "execution_operation",
            &json!({
                "id":"run-1:0:0:call","runId":"run-1","sessionId":"session-1",
                "tool":"shell_exec","status":"interrupted","outcomeUnknown":true
            }),
        );
        recover(&state);
        let stored = state.store.get("job", job["id"].as_str().unwrap()).unwrap();
        assert_eq!(
            stored["status"], "needs_review",
            "an unknown external result must not be replayed: {stored}"
        );
        assert!(stored["error"].as_str().is_some_and(|text| text.contains("확정")));
    }

    #[test]
    fn independent_sqlite_connections_cannot_both_claim_one_job() {
        let state=temp_state();
        let second=crate::db::Store::open(&state.config.db_path()).unwrap();
        state.store.put("job",&json!({"id":"one-owner","kind":"prompt",
            "status":"queued","attempts":0})).unwrap();
        let barrier=Arc::new(std::sync::Barrier::new(3));
        let handles=[state.store.clone(),second].into_iter().map(|store|{
            let ready=barrier.clone();
            std::thread::spawn(move||{
                ready.wait();
                store.patch_if("job","one-owner","status",&json!("queued"),
                    &json!({"status":"running","attempts":1})).is_some()
            })
        }).collect::<Vec<_>>();
        barrier.wait();
        let wins=handles.into_iter().map(|h|h.join().unwrap())
            .filter(|won|*won).count();
        assert_eq!(wins,1);
        assert_eq!(state.store.get("job","one-owner").unwrap()["status"],"running");
    }
    #[test]
    fn second_sqlite_connection_cancellation_blocks_old_answer() {
        let state=temp_state();
        state.store.put("job",&json!({"id":"two-connections",
            "kind":"prompt","status":"running","attempts":1})).unwrap();
        let claimed=JobContext::new(state.clone(),"two-connections".into());
        let second=crate::db::Store::open(&state.config.db_path()).unwrap();
        second.patch_if("job","two-connections","status",&json!("running"),
            &json!({"status":"cancelled","cancelRequested":true})).unwrap();
        let message=json!({"id":"late-native-answer","session_id":"s",
            "role":"assistant","content":"late",
            "metadata":{"jobId":"two-connections"}});
        assert!(claimed.save_native_answer(&message).is_err());
        assert!(state.store.message("late-native-answer").is_none());
        assert!(claimed.checkpoint(json!({"status":"completed"})).is_err());
    }
    #[test]
    fn checkpoint_rejects_late_stale_attempt_after_requeue() {
        let state=temp_state();
        state.store.put("job",&json!({"id":"attempt-fence",
            "kind":"prompt","status":"running","attempts":1})).unwrap();
        let old=JobContext::new(state.clone(),"attempt-fence".into());
        old.checkpoint(json!({"stepIndex":1})).unwrap();
        let _=state.store.patch_if("job","attempt-fence","status",&json!("running"),
            &json!({"status":"queued"})).unwrap();
        let _=state.store.patch_if("job","attempt-fence","status",&json!("queued"),
            &json!({"status":"running","attempts":2})).unwrap();
        assert!(old.checkpoint(json!({"stepIndex":999,"status":"completed"})).is_err());
        let saved=state.store.get("job","attempt-fence").unwrap();
        assert_eq!(saved["status"],"running");
        assert_eq!(saved["attempts"],2);
        assert_eq!(saved["stepIndex"],1);
        let fresh=JobContext::new(state.clone(),"attempt-fence".into());
        fresh.checkpoint(json!({"stepIndex":2})).unwrap();
        assert_eq!(state.store.get("job","attempt-fence").unwrap()["stepIndex"],2);
    }
    #[test]
    fn checkpoint_refuses_late_write_after_owner_cancel_or_terminal_state() {
        let state=temp_state();
        state.store.put("job",&json!({"id":"cancel-fence",
            "kind":"prompt","status":"running","attempts":1})).unwrap();
        let owner=JobContext::new(state.clone(),"cancel-fence".into());
        state.store.patch_if("job","cancel-fence","status",&json!("running"),
            &json!({"status":"cancelled","cancelRequested":true})).unwrap();
        assert!(owner.checkpoint(json!({"status":"completed","result":"late"})).is_err());
        let cancelled=state.store.get("job","cancel-fence").unwrap();
        assert_eq!(cancelled["status"],"cancelled");
        assert!(cancelled["result"].is_null());
        state.store.put("job",&json!({"id":"terminal-fence",
            "kind":"prompt","status":"running","attempts":1})).unwrap();
        let previous=JobContext::new(state.clone(),"terminal-fence".into());
        previous.checkpoint(json!({"status":"completed","result":"finished"})).unwrap();
        assert!(previous.checkpoint(json!({"result":"overwritten"})).is_err());
        assert_eq!(state.store.get("job","terminal-fence").unwrap()["result"],"finished");
    }
    #[test]
    fn native_answer_writes_are_fenced_by_job_ownership() {
        let state=temp_state();
        state.store.put("job",&json!({"id":"answer-owner","kind":"prompt",
            "status":"running","attempts":1})).unwrap();
        let original=JobContext::new(state.clone(),"answer-owner".into());
        let answer=json!({"id":"native-answer-answer-owner",
            "session_id":"s","role":"assistant","content":"Verified output",
            "metadata":{"jobId":"answer-owner"}});
        assert_eq!(original.save_native_answer(&answer).unwrap()["content"],"Verified output");
        assert_eq!(original.save_native_answer(&answer).unwrap()["content"],"Verified output");
        assert_eq!(state.store.messages("s").len(),1);
        state.store.patch_if("job","answer-owner","status",&json!("running"),
            &json!({"status":"cancelled","cancelRequested":true})).unwrap();
        assert!(original.save_native_answer(&answer).is_err());
        assert_eq!(state.store.messages("s").len(),1);
        state.store.put("job",&json!({"id":"new-owner","kind":"prompt",
            "status":"running","attempts":1})).unwrap();
        let stale=JobContext::new(state.clone(),"new-owner".into());
        state.store.patch_if("job","new-owner","status",&json!("running"),
            &json!({"status":"queued"})).unwrap();
        state.store.patch_if("job","new-owner","status",&json!("queued"),
            &json!({"status":"running","attempts":2})).unwrap();
        let late=json!({"id":"native-answer-new-owner","session_id":"s",
            "role":"assistant","content":"stale",
            "metadata":{"jobId":"new-owner"}});
        assert!(stale.save_native_answer(&late).is_err());
        assert!(state.store.message("native-answer-new-owner").is_none());
        let latest=JobContext::new(state.clone(),"new-owner".into());
        assert!(latest.save_native_answer(&late).is_ok());
        assert_eq!(state.store.messages("s").len(),2);
    }
    #[test]
    fn durable_job_read_fence_rejects_cancellation_and_reclaimed_attempt() {
        let state=temp_state();
        state.store.put("job",&json!({"id":"acquisition-fence","kind":"prompt",
            "status":"running","cancelRequested":false,"attempts":2})).unwrap();
        let old=JobContext::new(state.clone(),"acquisition-fence".into());
        assert!(old.ensure_running().is_ok());
        state.store.put("job",&json!({"id":"acquisition-fence","kind":"prompt",
            "status":"running","cancelRequested":true,"attempts":2})).unwrap();
        assert!(old.ensure_running().is_err());
        state.store.put("job",&json!({"id":"acquisition-fence","kind":"prompt",
            "status":"running","cancelRequested":false,"attempts":3})).unwrap();
        assert!(old.ensure_running().is_err());
        let current=JobContext::new(state.clone(),"acquisition-fence".into());
        assert!(current.ensure_running().is_ok());
        state.store.put("job",&json!({"id":"acquisition-fence","kind":"prompt",
            "status":"cancelled","cancelRequested":true,"attempts":3})).unwrap();
        assert!(current.ensure_running().is_err());
    }

    #[test]
    fn checkpoint_cannot_forge_cancellation_or_job_identity() {
        let state=temp_state();
        state.store.put("job",&json!({"id":"job-identity","status":"running",
            "kind":"prompt","attempts":1})).unwrap();
        let context=JobContext::new(state.clone(),"job-identity".into());
        assert!(context.checkpoint(json!({"cancelRequested":false})).is_err());
        assert!(context.checkpoint(json!({"id":"other"})).is_err());
        let stored=state.store.get("job","job-identity").unwrap();
        assert_eq!(stored["id"],"job-identity");
        assert!(stored["cancelRequested"].is_null());
    }

    #[test]
    fn terminal_checkpoint_cannot_turn_cancelled_work_into_a_completed_job() {
        let state=temp_state();
        state.store.put("job",&json!({"id":"terminal-race",
            "kind":"prompt","status":"running","cancelRequested":false}));
        let context=JobContext::new(state.clone(),"terminal-race".into());
        assert!(commit_terminal_job(&context,"prompt","completed",
            json!({"status":"completed","result":{"answer":"done"}}),
            json!({"jobId":"terminal-race"})));
        assert_eq!(state.store.get("job","terminal-race").unwrap()["status"],"completed");
        state.store.put("job",&json!({"id":"terminal-race",
            "kind":"prompt","status":"cancelled","cancelRequested":true}));
        assert!(!commit_terminal_job(&context,"prompt","completed",
            json!({"status":"completed","result":{"answer":"stale"}}),
            json!({"jobId":"terminal-race"})));
        let persisted=state.store.get("job","terminal-race").unwrap();
        assert_eq!(persisted["status"],"cancelled");
        assert!(persisted["result"].is_null(),
            "a stale worker cannot publish a success after cancellation");
    }

    #[test]
    fn job_errors_are_recorded_as_failed() {
        let state = temp_state();
        let job = enqueue(&state, "room", json!({ "roomId": "missing", "goal": "x" })).unwrap();
        let id = job["id"].as_str().unwrap().to_string();
        // Production workers claim the queued job before executing it.
        // The test must exercise that same ownership transition.
        let running=next_queued(&state).expect("worker claims queued job");
        let _ = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(run_job(state.clone(), running));
        let stored = state.store.get("job", &id).unwrap();
        assert_eq!(stored["status"], "failed");
        assert!(stored["error"].as_str().unwrap().contains("대화방"));
    }

    #[test]
    fn failed_learning_jobs_are_requeued_with_backoff() {
        use crate::config::Config;
        use crate::db::Store;
        use crate::vault::Vault;
        let dir = std::env::temp_dir().join(format!("dominion-retry-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let store = Store::open(&config.db_path()).unwrap();
        let vault = Vault::open(&config.key_path());
        let state = crate::state::AppState::new(config, store, vault);
        state.store.put(
            "job",
            &json!({"id":"learn-failed","kind":"learn","status":"failed","attempts":1,"input":{},"error":"model unavailable"}),
        );
        assert_eq!(retry_failed_learning(&state), 1);
        let job = state.store.get("job", "learn-failed").unwrap();
        assert_eq!(job["status"], "queued");
        assert!(job["availableAt"].is_string());
        // User-visible stored errors are normalized before the retry is queued.
        assert_eq!(job["lastError"], crate::plain::error("model unavailable"));
        assert_ne!(job["lastError"], "model unavailable");
        let _ = std::fs::remove_dir_all(dir);
    }
}
