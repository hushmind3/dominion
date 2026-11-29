use crate::config::Config;
use crate::db::Store;
use crate::events::Bus;
use crate::vault::Vault;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use tokio::sync::{oneshot, Notify, Semaphore, OwnedSemaphorePermit};

type FileMutations = Arc<Mutex<HashMap<PathBuf, Weak<tokio::sync::Mutex<()>>>>>;

#[derive(Clone)]
pub struct AppState {
    pub config: Config,
    pub store: Store,
    pub bus: Bus,
    pub vault: Arc<Vault>,
    /// Pending tool approvals: approval id -> waiter.
    pub approvals: Arc<Mutex<HashMap<String, oneshot::Sender<bool>>>>,
    /// Sessions the user asked to stop. The engine checks between rounds/tools.
    pub cancelled: Arc<Mutex<HashSet<String>>>,
    /// Local cancellation wakeup. Persisted generations still govern cross-process safety.
    pub cancel_notify: Arc<Notify>,
    /// Shared process-local backpressure per model route. Clone keeps one gate.
    provider_gates: Arc<Mutex<HashMap<String, Arc<Semaphore>>>>,
    /// Sessions currently executing. Prevents two turns racing on one history.
    pub active: Arc<Mutex<HashSet<String>>>,
    /// Coordinates checked and unchecked writes to the same canonical path.
    pub file_mutations: FileMutations,
    /// Per-package lifecycle gates; unrelated extensions never block each other.
    pub(crate) extension_gates: Arc<Mutex<HashMap<String,Weak<tokio::sync::Mutex<()>>>>>,
    pub plugin_host: Arc<tokio::sync::Mutex<crate::plugin_host::Host>>,
    pub plugin_host_operation: Arc<tokio::sync::Mutex<()>>,
    /// Child processes managed for registered SDK extensions.
    pub managed_apps: Arc<tokio::sync::Mutex<HashMap<String, tokio::process::Child>>>,
    pub principle_learning: Arc<Mutex<()>>,
    pub policy_settlement: Arc<Mutex<()>>,
    /// Identity of this engine process, used to own durable run leases.
    pub instance_id: String,
    /// Explicit maintenance flag. While true, non-GET writes are rejected.
    pub maintenance: Arc<std::sync::atomic::AtomicBool>,
    /// Serializes restore transactions against maintenance-mode changes.
    pub restore_in_progress: Arc<std::sync::atomic::AtomicBool>,
    pub restore_guard: Arc<tokio::sync::Mutex<()>>,
    /// Atomically admits ordinary API writes before maintenance is enabled.
    maintenance_gate: Arc<Mutex<()>>,
    active_api_writes: Arc<std::sync::atomic::AtomicUsize>,
}

impl AppState {
    pub fn new(config: Config, store: Store, vault: Vault) -> Self {
        let bus = Bus::new(store.clone());
        let instance_id = std::env::var("DOMINION_ENGINE_INSTANCE")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        Self {
            config,
            store,
            bus,
            vault: Arc::new(vault),
            approvals: Arc::new(Mutex::new(HashMap::new())),
            cancelled: Arc::new(Mutex::new(HashSet::new())),
            cancel_notify: Arc::new(Notify::new()),
            provider_gates: Arc::new(Mutex::new(HashMap::new())),
            active: Arc::new(Mutex::new(HashSet::new())),
            file_mutations: Arc::new(Mutex::new(HashMap::new())),
            extension_gates: Arc::new(Mutex::new(HashMap::new())),
            plugin_host: Arc::new(tokio::sync::Mutex::new(crate::plugin_host::Host::default())),
            plugin_host_operation: Arc::new(tokio::sync::Mutex::new(())),
            managed_apps: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
            principle_learning: Arc::new(Mutex::new(())),
            policy_settlement: Arc::new(Mutex::new(())),
            instance_id,
            maintenance: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            restore_in_progress: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            restore_guard: Arc::new(tokio::sync::Mutex::new(())),
            maintenance_gate: Arc::new(Mutex::new(())),
            active_api_writes: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        }
    }

    /// Acquire a live streaming provider slot. This is not an authorization
    /// substitute: route credentials and tool consent are checked elsewhere.
    /// When a local model is shared by several room workers, it must not
    /// receive overlapping requests that would thrash limited GPU memory.
    pub async fn provider_slot(
        &self,provider_id:&str,model:&str,capacity:usize,
    )->Result<OwnedSemaphorePermit,String>{
        let key=format!("{provider_id}:{model}:{}",capacity.clamp(1,16));
        let gate={
            let mut slots=self.provider_gates.lock()
                .map_err(|_|"제공자 동시성 잠금 오류")?;
            slots.entry(key).or_insert_with(||Arc::new(
                Semaphore::new(capacity.clamp(1,16))
            )).clone()
        };
        gate.acquire_owned().await
            .map_err(|_|"제공자 동시성 게이트가 종료되었습니다.".into())
    }

    pub fn set_maintenance(&self, enabled: bool)->bool {
        let _gate=match self.maintenance_gate.lock(){
            Ok(gate)=>gate,
            Err(_)=>return false,
        };
        if !enabled&&(self.restore_is_in_progress()
            ||self.active_api_writes.load(std::sync::atomic::Ordering::SeqCst)>0){
            return false;
        }
        self.maintenance
            .store(enabled, std::sync::atomic::Ordering::SeqCst);
        self.store.audit(
            "system.maintenance",
            serde_json::json!({"enabled": enabled}),
        );
        true
    }

    pub fn maintenance_mode(&self) -> bool {
        self.maintenance.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub fn begin_restore(&self)->bool{
        let Ok(_gate)=self.maintenance_gate.lock() else{return false};
        self.maintenance_mode()
            && self.active_api_writes.load(std::sync::atomic::Ordering::SeqCst)==0
            && self.restore_in_progress.compare_exchange(false,true,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst).is_ok()
    }

    pub fn restore_is_in_progress(&self)->bool{
        self.restore_in_progress.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Admit one HTTP mutation only while the engine is out of maintenance.
    /// The shared gate closes the check/increment race with maintenance start.
    pub fn begin_api_write(&self)->bool{
        let Ok(_gate)=self.maintenance_gate.lock() else{return false};
        if self.maintenance_mode()||self.restore_is_in_progress(){return false;}
        self.active_api_writes.fetch_add(1,std::sync::atomic::Ordering::SeqCst);
        true
    }

    /// Admit key rotation only after maintenance starts, while serializing it
    /// against restore and maintenance-mode shutdown.
    pub fn begin_maintenance_write(&self)->bool{
        let Ok(_gate)=self.maintenance_gate.lock() else{return false};
        if !self.maintenance_mode()||self.restore_is_in_progress()
            ||self.active_api_writes.load(std::sync::atomic::Ordering::SeqCst)>0{
            return false;
        }
        self.active_api_writes.fetch_add(1,std::sync::atomic::Ordering::SeqCst);
        true
    }

    pub fn end_api_write(&self){
        self.active_api_writes.fetch_sub(1,std::sync::atomic::Ordering::SeqCst);
    }

    pub fn save_secret(&self, name: &str, plaintext: &str) {
        let sealed = self.vault.seal(plaintext);
        self.store.set_secret(name, &sealed);
    }

    pub fn read_secret(&self, name: &str) -> Option<String> {
        let sealed = self.store.get_secret(name)?;
        self.vault.open_secret(&sealed)
    }

    pub fn cancel_session(&self, session_id: &str) {
        self.cancelled
            .lock()
            .unwrap()
            .insert(session_id.to_string());
        // Wake local in-flight model/tool waiters immediately. This avoids a
        // 50ms SQLite polling loop per active turn. Durable state below remains
        // authoritative for crash recovery and multi-process cancellation.
        self.cancel_notify.notify_waiters();
        if self.store.cancel_session_epoch(session_id).is_none() {
            self.store.audit(
                "session.cancel_persistence_failed",
                serde_json::json!({"sessionId":session_id}),
            );
        }
        // Cancellation survives a restart and cannot be cleared for old queued
        // work merely because the user starts a fresh foreground turn.
        for job in self.store.all("job") {
            let matches = [
                "/sessionId",
                "/input/sessionId",
                "/input/parentSessionId",
                "/goalState/sessionId",
                "/roomState/sessionId",
                "/workflowState/sessionId",
            ]
            .iter()
            .any(|path| job.pointer(path).and_then(serde_json::Value::as_str) == Some(session_id));
            if matches && matches!(job["status"].as_str(), Some("queued" | "running")) {
                if let Some(id) = job["id"].as_str() {
                    if let Some(saved) = self.store.patch_if("job",id,"status",&job["status"],&serde_json::json!({
                        "status":"cancelled","cancelRequested":true,"finishedAt":chrono::Utc::now().to_rfc3339(),"error":"사용자 요청으로 실행이 중단되었습니다."
                    })) { self.bus.record("job",&saved); }
                }
            }
        }
        // Cancel native P3 worker tasks through the same owner-session
        // tombstone. Queued work is cancelled; active work receives a
        // heartbeat-delivered stop request, never a replay to another node.
        for team in self.store.all("managed_team") {
            if team["leadSessionId"]==session_id {
                if let Some(team_id)=team["id"].as_str() {
                    crate::remote::cancel_team(self,team_id);
                }
            }
        }
        for mut goal in self.store.all("goal") {
            if goal["sessionId"].as_str() == Some(session_id)
                && matches!(goal["status"].as_str(), Some("queued" | "running"))
            {
                goal["status"] = serde_json::json!("cancelled");
                goal["phase"] = serde_json::json!("cancelled");
                goal["finishedAt"] = serde_json::json!(chrono::Utc::now().to_rfc3339());
                if let Some(saved) = self.store.put("goal", &goal) {
                    self.bus.record("goal", &saved);
                }
            }
        }
    }

    pub fn clear_cancel(&self, session_id: &str) {
        self.resume_session_if_generation(session_id, self.cancellation_generation(session_id));
    }

    pub fn cancellation_generation(&self, session_id: &str) -> u64 {
        self.store
            .get("session_cancel", session_id)
            .and_then(|record| record["generation"].as_u64())
            .unwrap_or(0)
    }

    pub fn resume_session_if_generation(&self, session_id: &str, generation: u64) -> bool {
        if !self.store.resume_session_epoch(session_id, generation) {
            return false;
        }
        self.cancelled.lock().unwrap().remove(session_id);
        self.cancel_notify.notify_waiters();
        true
    }

    pub fn is_cancelled(&self, session_id: &str) -> bool {
        self.cancelled.lock().unwrap().contains(session_id)
            || self
                .store
                .get("session_cancel", session_id)
                .is_some_and(|record| record["cancelled"].as_bool().unwrap_or(true))
    }

    /// Returns false when the session already has a running turn.
    pub fn begin_session(&self, session_id: &str) -> bool {
        self.active.lock().unwrap().insert(session_id.to_string())
    }

    pub fn end_session(&self, session_id: &str) {
        self.active.lock().unwrap().remove(session_id);
    }

    pub fn session_guard(&self, session_id: &str) -> SessionGuard {
        SessionGuard {
            state: self.clone(),
            id: session_id.to_string(),
        }
    }
}

/// Releases the session lock even when the turn returns early via `?`.
pub struct SessionGuard {
    state: AppState,
    id: String,
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        self.state.end_session(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;

    fn temp_state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-state-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let store = Store::open(&cfg.db_path()).unwrap();
        let vault = Vault::open(&cfg.key_path());
        (AppState::new(cfg, store, vault), dir)
    }

    #[test]
    fn session_lock_rejects_a_second_turn() {
        let (state, dir) = temp_state();
        assert!(state.begin_session("s1"));
        assert!(!state.begin_session("s1"));
        state.end_session("s1");
        assert!(state.begin_session("s1"));
        {
            let _guard = state.session_guard("s1");
            assert!(!state.begin_session("s1"));
        }
        assert!(state.begin_session("s1"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cancellation_survives_restart_and_old_jobs_stay_cancelled() {
        let (state, dir) = temp_state();
        state.store.put("job",&serde_json::json!({"id":"old","kind":"prompt","status":"queued","input":{"sessionId":"s"}}));
        state.store.put(
            "job",
            &serde_json::json!({"id":"running","kind":"room","status":"running","sessionId":"s"}),
        );
        state.cancel_session("s");
        let restarted = AppState::new(
            state.config.clone(),
            state.store.clone(),
            Vault::open(&state.config.key_path()),
        );
        assert!(restarted.is_cancelled("s"));
        restarted.clear_cancel("s");
        assert!(!restarted.is_cancelled("s"));
        assert_eq!(
            restarted.store.get("job", "old").unwrap()["status"],
            "cancelled"
        );
        assert!(
            crate::engine::jobs::JobContext::new(restarted.clone(), "running".into())
                .checkpoint(serde_json::json!({"status":"completed"}))
                .is_err()
        );
        assert_eq!(
            restarted.store.get("job", "running").unwrap()["status"],
            "cancelled"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn resuming_a_new_epoch_cannot_revive_an_old_worker() {
        let (state, dir) = temp_state();
        let initial = state.cancellation_generation("room:r");
        assert!(state.resume_session_if_generation("room:r", initial));
        state.cancel_session("room:r");
        let stopped = state.cancellation_generation("room:r");
        assert!(stopped > initial);
        assert!(!state.resume_session_if_generation("room:r", initial));
        assert!(state.is_cancelled("room:r"));
        assert!(state.resume_session_if_generation("room:r", stopped));
        assert!(!state.is_cancelled("room:r"));
        assert_ne!(state.cancellation_generation("room:r"), initial);
        let _ = std::fs::remove_dir_all(dir);
    }
    #[tokio::test]
    async fn shared_provider_gate_prevents_local_gpu_overlap(){
        let (state,dir)=temp_state();
        let held=state.provider_slot("local","qwen",1).await.unwrap();
        let clone=state.clone();
        let queued=tokio::spawn(async move{clone.provider_slot("local","qwen",1).await.unwrap()});
        assert!(tokio::time::timeout(std::time::Duration::from_millis(30),async{
            while !queued.is_finished(){tokio::task::yield_now().await;}
        }).await.is_err());
        drop(held);
        let next=tokio::time::timeout(std::time::Duration::from_secs(2),queued)
            .await.unwrap().unwrap();
        drop(next);
        // A separate provider is not blocked by another model's capacity.
        let other=state.provider_slot("cloud","opus",4).await.unwrap();
        drop(other);
        let _=std::fs::remove_dir_all(dir);
    }
}
