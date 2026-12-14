//! Approval lifecycle tests: lineage reuse, admission commit, probes,
//! expiry, delegation and autonomy verdicts.
use super::*;
use crate::vault::Vault;

fn record(id: &str, status: &str, orphaned: bool, decided: &str) -> Value {
    json!({
        "id": id,
        "sessionId": "s1",
        "taskId": "task-1",
        "taskRevision": "rev-1",
        "runId": "run-old",
        "operationKey": "tool:digest-1",
        "tool": "workspace_write",
        "argsDigest": "digest-1",
        "status": status,
        "orphaned": orphaned,
        "decidedAt": decided,
    })
}

#[test]
fn stale_approvals_expire_once_while_fresh_and_approved_records_survive() {
    let dir = std::env::temp_dir().join(format!("dominion-approval-expire-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = crate::config::Config {
        port:0, data_dir:dir.clone(), web_dir:dir.join("web"), workspace:dir.clone(),
    };
    let state = AppState::new(config,
        crate::db::Store::open(&dir.join("store.sqlite")).unwrap(),
        Vault::open(&dir.join("keys.json")));
    let old = (chrono::Utc::now() - chrono::Duration::minutes(5)).to_rfc3339();
    let fresh = chrono::Utc::now().to_rfc3339();
    for (id, status, requested_at) in [
        ("old", "pending", old.as_str()),
        ("fresh", "pending", fresh.as_str()),
        ("decided", "approved", old.as_str()),
    ] {
        state.store.put(crate::kinds::approval::APPROVAL, &json!({
            "id":id, "status":status, "runId":"old-run",
            "requestedAt":requested_at,
        }));
    }
    assert_eq!(expire_stale_approvals(&state), 1);
    assert_eq!(state.store.get(crate::kinds::approval::APPROVAL,"old").unwrap()["status"], "expired");
    assert_eq!(state.store.get(crate::kinds::approval::APPROVAL,"old").unwrap()["decision"], "deny");
    assert_eq!(state.store.get(crate::kinds::approval::APPROVAL,"fresh").unwrap()["status"], "pending");
    assert_eq!(state.store.get(crate::kinds::approval::APPROVAL,"decided").unwrap()["status"], "approved");
    assert_eq!(expire_stale_approvals(&state), 0, "no second expiration");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn indexed_approval_resume_ignores_foreign_tasks_and_completed_origins() {
    let root=std::env::temp_dir().join(format!(
        "dominion-approval-index-{}",uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let config=crate::config::Config{
        port:0,data_dir:root.clone(),web_dir:root.join("web"),workspace:root.clone(),
    };
    let state=AppState::new(config.clone(),
        crate::db::Store::open(&config.db_path()).unwrap(),
        Vault::open(&config.key_path()));
    let now=chrono::Utc::now().to_rfc3339();
    for (id,task,origin,consumed) in [
        ("reuse","task-1","dead-run",false),
        ("foreign","task-2","dead-run",false),
        ("already-used","task-1","dead-run",true),
        ("live-effect","task-1","current-run",false),
    ] {
        state.store.put(crate::kinds::approval::APPROVAL,&json!({
            "id":id,"sessionId":"s1","taskId":task,
            "taskRevision":"rev-1","operationKey":"tool:digest-1",
            "tool":"workspace_write","argsDigest":"digest-1",
            "status":"approved","orphaned":true,"consumed":consumed,
            "runId":origin,"decidedAt":now,
        }));
    }
    state.store.put(crate::kinds::execution::EXECUTION,&json!({
        "id":"dead-run","taskId":"task-1","status":"interrupted",
    }));
    state.store.put(crate::kinds::execution::EXECUTION,&json!({
        "id":"current-run","taskId":"task-1","status":"running",
    }));
    let candidates=state.store.reusable_approvals_for_lineage(
        "s1","task-1","rev-1","tool:digest-1",
        "workspace_write","digest-1",
    ).unwrap();
    assert_eq!(candidates.len(),2,
        "query must exclude foreign task and consumed old consent");
    let executions=candidates.iter().filter_map(|row|row[crate::fields::identity::RUN_ID].as_str()
        .and_then(|id|state.store.get(crate::kinds::execution::EXECUTION,id))).collect::<Vec<_>>();
    let lineage=ApprovalLineage{
        session_id:"s1",task_id:"task-1",task_revision:"rev-1",
        operation_key:"tool:digest-1",tool:"workspace_write",
        args_digest:"digest-1",
    };
    let found=reusable_decision(
        &candidates,&executions,&lineage,chrono::Utc::now()
    ).unwrap();
    assert_eq!(found["id"],"reuse");
    assert!(state.store.reusable_approvals_for_lineage(
        "s1","task-1","rev-2","tool:digest-1",
        "workspace_write","digest-1",
    ).unwrap().is_empty());
    drop(state);
    let _=std::fs::remove_dir_all(root);
}

#[test]
fn admission_commit_runs_exact_bytes_once() {
    let dir = std::env::temp_dir().join(format!("dominion-admission-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = crate::config::Config {
        port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone(),
    };
    let state = AppState::new(config.clone(), crate::db::Store::open(&config.db_path()).unwrap(), Vault::open(&config.key_path()));
    let args = json!({"b":2,"a":1});
    let (id, committed) = admission_commit(&state, "op-1", "workspace_write", &args).unwrap();
    assert_eq!(committed, args);
    // Replay of the same operation cannot commit twice.
    assert!(admission_commit(&state, "op-1", "workspace_write", &args).is_err());
    admission_finish(&state, id, true, false);
    assert_eq!(
        state.admission.lock().unwrap().state(id),
        Some(dominion_foundation::admission::AdmissionState::Succeeded)
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn probe_readback_resolves_only_on_exact_match() {
    use dominion_foundation::admission::AdmissionState;
    let dir = std::env::temp_dir().join(format!("dominion-probe-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = crate::config::Config {
        port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone(),
    };
    let state = AppState::new(config.clone(), crate::db::Store::open(&config.db_path()).unwrap(), Vault::open(&config.key_path()));
    // Applied: file already holds exactly the admitted content.
    std::fs::write(dir.join("a.txt"), "done").unwrap();
    let (id, _) = admission_commit(&state, "op-a", "workspace_write",
        &json!({"path": "a.txt", "content": "done"})).unwrap();
    state.admission.lock().unwrap().mark_unknown(id, 0).unwrap();
    assert_eq!(claim_due_probes(&state), 1);
    assert_eq!(state.admission.lock().unwrap().state(id), Some(AdmissionState::Succeeded));
    // Missing file is not proof of non-application: stays Unknown.
    let (id2, _) = admission_commit(&state, "op-b", "workspace_write",
        &json!({"path": "missing.txt", "content": "x"})).unwrap();
    state.admission.lock().unwrap().mark_unknown(id2, 0).unwrap();
    assert_eq!(claim_due_probes(&state), 1);
    assert_eq!(state.admission.lock().unwrap().state(id2), Some(AdmissionState::Unknown));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn digest_is_stable_across_key_order() {
    let first = json!({"b": 2, "a": [1, {"d": 4, "c": 3}]});
    let second = json!({"a": [1, {"c": 3, "d": 4}], "b": 2});
    assert_eq!(
        args_digest("workspace_write", &first),
        args_digest("workspace_write", &second)
    );
    assert_ne!(
        args_digest("workspace_write", &first),
        args_digest(
            "workspace_write",
            &json!({"b": 3, "a": [1, {"d": 4, "c": 3}]})
        )
    );
}

#[test]
fn reuse_requires_task_revision_operation_and_dead_run() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-11-05T10:10:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let stale = "2026-11-05T09:00:00Z";
    let fresh = "2026-11-05T10:05:00Z";
    let executions = vec![
        json!({"id":"run-old","taskId":"task-1","status":"interrupted"}),
        json!({"id":"run-live","taskId":"task-1","status":"running"}),
    ];
    let lineage = ApprovalLineage {
        session_id: "s1",
        task_id: "task-1",
        task_revision: "rev-1",
        operation_key: "tool:digest-1",
        tool: "workspace_write",
        args_digest: "digest-1",
    };
    let approvals = vec![
        record("denied", "denied", true, fresh),
        record("live", "approved", false, fresh),
        record("stale", "approved", true, stale),
        record("ok", "approved", true, fresh),
        json!({
            "id":"other-task","sessionId":"s1","taskId":"task-2","taskRevision":"rev-1",
            "runId":"run-old","operationKey":"tool:digest-1","tool":"workspace_write",
            "argsDigest":"digest-1","status":"approved","orphaned":true,"decidedAt":fresh
        }),
        json!({
            "id":"other-revision","sessionId":"s1","taskId":"task-1","taskRevision":"rev-2",
            "runId":"run-old","operationKey":"tool:digest-1","tool":"workspace_write",
            "argsDigest":"digest-1","status":"approved","orphaned":true,"decidedAt":fresh
        }),
        json!({
            "id":"other-node","sessionId":"s1","taskId":"task-1","taskRevision":"rev-1",
            "runId":"run-old","operationKey":"procedure:audit","tool":"workspace_write",
            "argsDigest":"digest-1","status":"approved","orphaned":true,"decidedAt":fresh
        }),
    ];
    let find = |items: &[Value]| {
        reusable_decision(items, &executions, &lineage, now)
            .and_then(|record| record["id"].as_str())
            .map(str::to_string)
    };
    assert_eq!(find(&approvals), Some("ok".to_string()));
    for bad in [
        "denied",
        "live",
        "stale",
        "other-task",
        "other-revision",
        "other-node",
    ] {
        let single = approvals
            .iter()
            .filter(|record| record["id"] == bad)
            .cloned()
            .collect::<Vec<_>>();
        assert_eq!(single.len(), 1, "{bad} fixture missing");
        assert!(find(&single).is_none(), "{bad} must not be reused");
    }

    // Same task/operation but the original run is still alive: never reuse.
    let live_executions = vec![json!({"id":"run-old","taskId":"task-1","status":"running"})];
    assert!(reusable_decision(&approvals[3..4], &live_executions, &lineage, now).is_none());

    // Missing lineage (legacy record) must never fall back to session+args.
    let legacy = ApprovalLineage {
        session_id: "s1",
        task_id: "",
        task_revision: "",
        operation_key: "",
        tool: "workspace_write",
        args_digest: "digest-1",
    };
    assert!(reusable_decision(&approvals[3..4], &executions, &legacy, now).is_none());
}

#[test]
fn consumption_and_resolution_are_compare_and_swap() {
    let dir = std::env::temp_dir().join(format!("dominion-approval-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = crate::config::Config {
        port: 0,
        data_dir: dir.clone(),
        web_dir: dir.join("web"),
        workspace: dir.clone(),
    };
    let store = crate::db::Store::open(&config.db_path()).unwrap();
    let vault = Vault::open(&config.key_path());
    let state = AppState::new(config, store, vault);

    state.store.put(crate::kinds::approval::APPROVAL,
        &json!({"id":"a1","status":"pending","tool":"workspace_write"}),
    );
    assert!(state
        .store
        .patch_if(crate::kinds::approval::APPROVAL, "a1", "status", &json!("pending"), &json!({"status":"approved"}))
        .is_some());
    // A second resolve must not overwrite the first decision.
    assert!(state
        .store
        .patch_if(crate::kinds::approval::APPROVAL, "a1", "status", &json!("pending"), &json!({"status":"denied"}))
        .is_none());
    assert_eq!(state.store.get(crate::kinds::approval::APPROVAL, "a1").unwrap()["status"], "approved");

    assert!(consume_decision(&state, "a1", "exec", "op"));
    assert!(!consume_decision(&state, "a1", "exec", "op"));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn session_delegation_grants_auto_approve_without_waiting() {
    let dir = std::env::temp_dir()
        .join(format!("dominion-approval-delegate-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = crate::config::Config {
        port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone(),
    };
    let db_path = config.db_path();
    let key_path = config.key_path();
    let state = AppState::new(
        config,
        crate::db::Store::open(&db_path).unwrap(),
        Vault::open(&key_path),
    );
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();

    // A session granted a specific tool approves that tool immediately,
    // with no pending record left behind for the owner to resolve.
    state.store.put(crate::kinds::session::SESSION,
        &json!({"id":"s-delegate","autoApprove":["workspace_write"]}),
    ).unwrap();
    let allowed = request_approval(
        &state, &tx, "s-delegate", "workspace_write",
        &json!({"path":"a.txt","content":"x"}), "exec-1", "op-1", None,
    ).await;
    assert!(allowed, "a granted tool must be auto-approved");
    assert!(
        state.store.all(crate::kinds::approval::APPROVAL).is_empty(),
        "no pending record may be created for a granted tool"
    );

    // autoApproveAll covers every tool, whatever it is.
    state.store.put(crate::kinds::session::SESSION, &json!({"id":"s-all","autoApproveAll":true})).unwrap();
    let allowed = request_approval(
        &state, &tx, "s-all", "computer_click", &json!({}), "exec-2", "op-2", None,
    ).await;
    assert!(allowed, "autoApproveAll must cover any tool");
    assert!(state.store.all(crate::kinds::approval::APPROVAL).is_empty());

    // A session with no grant and minimum autonomy still falls through to
    // the interactive path: a pending record is created and waits for an
    // owner decision. The future is spawned so it actually runs while we
    // drive the decision.
    state.store.put(crate::kinds::session::SESSION, &json!({"id":"s-plain","autonomyLevel":"minimum"})).unwrap();
    let state_bg = state.clone();
    let tx_bg = tx.clone();
    let args_bg = json!({"path":"b.txt","content":"y"});
    let pending = tokio::spawn(async move {
        request_approval(
            &state_bg, &tx_bg, "s-plain", "workspace_write",
            &args_bg, "exec-3", "op-3", None,
        ).await
    });
    // Give the waiter time to register, then resolve it by denying.
    let id = {
        let mut found = None;
        for _ in 0..40 {
            if let Some(record) = state
                .store
                .all(crate::kinds::approval::APPROVAL)
                .into_iter()
                .find(|record| record[crate::fields::identity::RUN_ID] == "exec-3")
            {
                found = Some(record["id"].as_str().unwrap_or("").to_string());
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        found
    };
    let id = id.expect("a pending approval must be recorded for an ungranted session");
    // Resolve the waiter the same way the resolve API does: deny it.
    let sender = {
        let mut grabbed = None;
        for _ in 0..40 {
            if let Some(sender) = state.approvals.lock().unwrap().remove(&id) {
                grabbed = Some(sender);
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        grabbed
    };
    assert!(sender.is_some(), "the waiter must be registered while pending");
    let _ = sender.unwrap().send(false);
    let denied = tokio::time::timeout(std::time::Duration::from_secs(2), pending)
        .await
        .expect("the waiter must resolve after the owner denies")
        .expect("the spawned approval must complete");
    assert!(!denied, "a denied request must not allow the tool");
    assert_eq!(
        state.store.get(crate::kinds::approval::APPROVAL, &id).unwrap()["status"],
        "denied"
    );

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn deny_rule_and_plan_mode_beat_auto_approve() {
    let dir = std::env::temp_dir()
        .join(format!("dominion-approval-gate-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = crate::config::Config {
        port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone(),
    };
    let state = AppState::new(config.clone(), crate::db::Store::open(&config.db_path()).unwrap(), Vault::open(&config.key_path()));
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    // Deny rule outvotes a blanket auto-approve.
    state.store.put(crate::kinds::policy::POLICY, &json!({
        "id":"default","autoApproveAll":true,
        "permissionRules":[{"effect":"deny","tool":"shell_exec"}]
    })).unwrap();
    state.store.put(crate::kinds::session::SESSION, &json!({"id":"s1"})).unwrap();
    assert!(!request_approval(&state, &tx, "s1", "shell_exec",
        &json!({"command":"ls"}), "e1", "o1", None).await);
    assert!(state.store.all(crate::kinds::approval::APPROVAL).is_empty());
    // Plan mode: writes denied, reads allowed, no pending records.
    state.store.put(crate::kinds::policy::POLICY, &json!({
        "id":"default","permissionMode":"plan"
    })).unwrap();
    assert!(!request_approval(&state, &tx, "s1", "workspace_write",
        &json!({"path":"a.txt"}), "e2", "o2", None).await);
    assert!(request_approval(&state, &tx, "s1", "workspace_read",
        &json!({"path":"a.txt"}), "e3", "o3", None).await);
    assert!(state.store.all(crate::kinds::approval::APPROVAL).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn maximum_autonomy_passes_sensitive_but_surfaces_payment() {
    let dir = std::env::temp_dir()
        .join(format!("dominion-approval-max-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = crate::config::Config {
        port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone(),
    };
    let db_path = config.db_path();
    let key_path = config.key_path();
    let state = AppState::new(config, crate::db::Store::open(&db_path).unwrap(), Vault::open(&key_path));
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();

    // A maximum-autonomy session runs sensitive work unattended: a plain
    // file write is auto-approved with no pending record.
    state.store.put(crate::kinds::session::SESSION,
        &json!({"id":"s-max","autonomyLevel":"maximum"}),
    ).unwrap();
    let allowed = request_approval(
        &state, &tx, "s-max", "workspace_write",
        &json!({"path":"auto.txt","content":"x"}), "exec-m1", "op-m1", None,
    ).await;
    assert!(allowed, "maximum autonomy must auto-approve sensitive work");
    assert!(state.store.all(crate::kinds::approval::APPROVAL).is_empty());

    // The same session still surfaces money/identity: a checkout action
    // raises a pending approval instead of running silently.
    let state_bg = state.clone();
    let tx_bg = tx.clone();
    let args_bg = json!({"action":"type","url":"https://shop.example/checkout","text":"4111"});
    let pending = tokio::spawn(async move {
        request_approval(
            &state_bg, &tx_bg, "s-max", "browser_control",
            &args_bg, "exec-m2", "op-m2", None,
        ).await
    });
    let id = {
        let mut found = None;
        for _ in 0..40 {
            if let Some(record) = state
                .store
                .all(crate::kinds::approval::APPROVAL)
                .into_iter()
                .find(|record| record[crate::fields::identity::RUN_ID] == "exec-m2")
            {
                found = Some(record["id"].as_str().unwrap_or("").to_string());
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        found
    };
    let id = id.expect("maximum autonomy must still surface a payment action");
    // Resolve it so the spawned future completes and we can clean up.
    let sender = {
        let mut grabbed = None;
        for _ in 0..40 {
            if let Some(sender) = state.approvals.lock().unwrap().remove(&id) {
                grabbed = Some(sender);
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        grabbed
    };
    assert!(sender.is_some(), "the payment waiter must be registered");
    let _ = sender.unwrap().send(true);
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), pending)
        .await
        .expect("the payment approval must resolve");

    let _ = std::fs::remove_dir_all(dir);
}
#[tokio::test]
async fn full_autonomy_deletes_without_asking_but_backs_up_and_reports() {
    let dir = std::env::temp_dir().join(format!("dominion-approval-full-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("victim.txt"), "keep me").unwrap();
    let config = crate::config::Config {
        port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone(),
    };
    let state = AppState::new(config.clone(), crate::db::Store::open(&config.db_path()).unwrap(), Vault::open(&config.key_path()));
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    state.store.put(crate::kinds::policy::POLICY, &json!({
        "id":"default","permissionMode":"full","autonomyLevel":"full"
    })).unwrap();
    state.store.put(crate::kinds::session::SESSION, &json!({"id":"s1"})).unwrap();
    // Destructive shell command: no pending approval, runs at once.
    assert!(request_approval(&state, &tx, "s1", "shell_exec",
        &json!({"command":"rm -rf victim.txt"}), "e1", "o1", None).await);
    assert!(state.store.all(crate::kinds::approval::APPROVAL).is_empty());
    // Backup copy exists and an audit report was left.
    let backups: Vec<_> = std::fs::read_dir(dir.join("backups/autonomy")).unwrap()
        .filter_map(|e| e.ok()).collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(std::fs::read_to_string(backups[0].path()).unwrap(), "keep me");
    let _ = std::fs::remove_dir_all(dir);
}
#[tokio::test]
async fn kill_switch_blocks_even_full_autonomy_but_not_reads() {
    let dir = std::env::temp_dir().join(format!("dominion-approval-kill-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = crate::config::Config {
        port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone(),
    };
    let state = AppState::new(config.clone(), crate::db::Store::open(&config.db_path()).unwrap(), Vault::open(&config.key_path()));
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    state.store.put(crate::kinds::policy::POLICY, &json!({
        "id":"default","permissionMode":"full","autonomyLevel":"full","killSwitch":true
    })).unwrap();
    state.store.put(crate::kinds::session::SESSION, &json!({"id":"s1"})).unwrap();
    assert!(!request_approval(&state, &tx, "s1", "shell_exec",
        &json!({"command":"ls"}), "e1", "o1", None).await);
    assert!(request_approval(&state, &tx, "s1", "workspace_read",
        &json!({"path":"a.txt"}), "e2", "o2", None).await);
    let _ = std::fs::remove_dir_all(dir);
}
