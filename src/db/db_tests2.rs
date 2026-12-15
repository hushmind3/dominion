use super::*;

fn temp_store() -> (Store, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("dominion-db-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Store::open(&dir.join("dominion.sqlite")).unwrap();
    (store, dir)
}


#[test]
fn try_messages_reads_the_same_rows_with_error_preservation() {
    let (store, dir) = temp_store();
    store.write_message(&json!({
        "session_id": "s1", "role": "user", "content": "hello"
    }));
    store.write_message(&json!({
        "session_id": "s1", "role": "assistant", "content": "hi"
    }));
    let strict = store.try_messages("s1").unwrap();
    assert_eq!(strict, store.messages("s1"));
    assert_eq!(strict.len(), 2);
    assert!(store.try_messages("missing").unwrap().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn remote_queue_uses_indexed_fifo_and_skips_closed_remote_history(){
    let root=std::env::temp_dir().join(format!("dominion-remote-index-{}",
        uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let store=Store::open(&root.join("state.sqlite")).unwrap();
    store.put(crate::kinds::job::REMOTE_JOB,&json!({"id":"finished","status":"owner_accepted"})).unwrap();
    store.put(crate::kinds::job::REMOTE_JOB,&json!({"id":"ready","status":"queued"})).unwrap();
    assert!(store.leased_remote_jobs().unwrap().is_empty());
    let rows=store.queued_remote_jobs().unwrap();
    assert_eq!(rows.len(),1);
    assert_eq!(rows[0]["id"],"ready");
    let conn=store.conn.lock().unwrap();
    let plan:String=conn.query_row(
        "EXPLAIN QUERY PLAN SELECT data,id,created_at,updated_at FROM records
         WHERE kind='remote_job' AND json_extract(data,'$.status')='queued'
         ORDER BY created_at ASC,id ASC",[],|row|row.get(3)).unwrap();
    assert!(plan.contains("idx_remote_job_fifo_v2"),"{plan}");
    drop(conn);drop(store);
    let _=std::fs::remove_dir_all(root);
}
#[test]
fn concurrent_workers_claim_a_job_only_once() {
    let (store, dir) = temp_store();
    store
        .put_if_absent(crate::kinds::job::JOB, &json!({"id":"one","status":"queued"}))
        .unwrap();
    assert!(store
        .put_if_absent(crate::kinds::job::JOB, &json!({"id":"one","status":"overwritten"}))
        .is_none());
    let workers: Vec<_> = (0..12)
        .map(|_| {
            let store = store.clone();
            std::thread::spawn(move || {
                store
                    .patch_if(crate::kinds::job::JOB,
                        "one",
                        "status",
                        &json!("queued"),
                        &json!({"status":"running"}),
                    )
                    .is_some()
            })
        })
        .collect();
    assert_eq!(
        workers
            .into_iter()
            .filter_map(|worker| worker.join().ok())
            .filter(|claimed| *claimed)
            .count(),
        1
    );
    assert_eq!(store.get(crate::kinds::job::JOB, "one").unwrap()["status"], "running");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn concurrent_finalizations_merge_improvement_counters() {
    let store = Store::open(std::path::Path::new(":memory:")).unwrap();
    store.put(crate::kinds::improvement::IMPROVEMENT,
        &json!({
            "id":"imp-1","status":"adopted",
            "uses":5,"successes":5,"failures":0,"appliedExecutionIds":[]
        }),
    );
    for (execution_id, status) in [("exec-a", "validated"), ("exec-b", "adopted")] {
        let execution = json!({"id":execution_id});
        let marker = json!({
            "id": format!("execution:{execution_id}"),
            "payloadHash": format!("hash-{execution_id}"),
        });
        let improvement = json!({
            "id":"imp-1","uses":6,"successes":6,"failures":0,"status":status,
            "appliedExecutionIds":[execution_id],
            "__counterDelta":{"uses":1,"successes":1,"failures":0},
        });
        assert_eq!(
            store
                .finalize_once(&execution, &marker, &[improvement], &[])
                .unwrap(),
            FinalizeOutcome::Applied
        );
    }
    let merged = store.get(crate::kinds::improvement::IMPROVEMENT, "imp-1").unwrap();
    assert_eq!(merged["uses"], 7, "one observation was lost: {merged}");
    assert_eq!(merged["successes"], 7);
    assert_eq!(merged["appliedExecutionIds"].as_array().unwrap().len(), 2);
    assert_eq!(merged["status"], "validated");
    assert!(merged.get("__counterDelta").is_none());
}

#[test]
fn scoped_owner_turn_keys_ignore_other_sessions_and_legacy_messages() {
    let (store,dir)=temp_store();
    let key="00000000-0000-4000-8000-000000000042";
    assert!(!store.has_owner_turn_key("a",key).unwrap());
    store.write_message(&json!({"session_id":"b","role":"user","content":"elsewhere",
        "metadata":{"authorKind":"owner","clientTurnId":key}})).unwrap();
    store.write_message(&json!({"session_id":"a","role":"assistant","content":"different role",
        "metadata":{"clientTurnId":key}})).unwrap();
    store.write_message(&json!({"session_id":"a","role":"user","content":"other sender",
        "metadata":{"authorKind":"other","clientTurnId":key}})).unwrap();
    store.write_message(&json!({"session_id":"a","role":"user","content":"old",
        "metadata":{"authorKind":"owner"}})).unwrap();
    assert!(!store.has_owner_turn_key("a",key).unwrap());
    assert!(store.has_owner_turn_key("b",key).unwrap());
    store.write_message(&json!({"session_id":"a","role":"user","content":"new",
        "metadata":{"authorKind":"owner","clientTurnId":key}})).unwrap();
    assert!(store.has_owner_turn_key("a",key).unwrap());
    assert!(!store.has_owner_turn_key("a","other").unwrap());
    drop(store);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn owner_dispatch_is_atomic_and_metadata_is_preserved() {
    let (store, dir) = temp_store();
    let message = json!({"id":"m1","session_id":"room:r","role":"user","content":"내 지시","metadata":{"authorKind":"owner","roomId":"r"}});
    let job = json!({"id":"j1","kind":"room","status":"queued"});
    let (saved, _) = store
        .write_message_with_record(&message, crate::kinds::job::JOB, &job)
        .unwrap();
    assert_eq!(saved["metadata"]["authorKind"], "owner");
    assert_eq!(store.message("m1").unwrap()["content"], "내 지시");
    let mut conflicting = message.clone();
    conflicting["id"] = json!("m2");
    assert!(store
        .write_message_with_record(&conflicting, crate::kinds::job::JOB, &job)
        .is_none());
    assert!(
        store.message("m2").is_none(),
        "queue failure must roll back owner insertion"
    );
    assert_eq!(store.messages("room:r").len(), 1);
    store.put(crate::kinds::agent::AGENT, &json!({"id":"a","model":"old"}));
    assert!(store
        .patch_records(crate::kinds::agent::AGENT,
            &["a".into(), "missing".into()],
            &json!({"model":"new"})
        )
        .is_none());
    assert_eq!(store.get(crate::kinds::agent::AGENT, "a").unwrap()["model"], "old");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn finalization_never_revives_owner_cancelled_or_already_terminal_executions(){
    let db=Store::open(Path::new(":memory:")).unwrap();
    for (index,status) in [
        "cancelled","failed","completed","interrupted","budget_exceeded"
    ].iter().enumerate(){
        let id=format!("terminal-{index}");
        let winner=json!({"id":id,"status":status,
            "reason":"owner decision wins","verified":false});
        db.put(crate::kinds::execution::EXECUTION,&winner).unwrap();
        let candidate=json!({"id":id,"status":"completed",
            "verified":true,"taskOutcome":"succeeded"});
        let marker=json!({"id":format!("execution:{id}"),"payloadHash":"stale-worker"});
        let improvement=json!({"id":format!("stale-improvement-{index}"),
            "uses":1,"status":"validated"});
        let observation=json!({"id":format!("stale-observation-{index}"),
            "outcome":"succeeded"});
        assert_eq!(db.finalize_once(&candidate,&marker,&[improvement],&[observation]).unwrap(),
            FinalizeOutcome::Conflict);
        assert_eq!(db.get(crate::kinds::execution::EXECUTION,&id).unwrap()["status"],*status);
        assert_eq!(db.get(crate::kinds::execution::EXECUTION,&id).unwrap()["reason"],"owner decision wins");
        assert_eq!(db.get(crate::kinds::execution::EXECUTION,&id).unwrap()["verified"],false);
        assert!(db.get(crate::kinds::execution::EXECUTION_FINALIZATION,&format!("execution:{id}")).is_none());
        assert!(db.get(crate::kinds::improvement::IMPROVEMENT,&format!("stale-improvement-{index}")).is_none());
        assert!(db.get(crate::kinds::improvement::STRATEGY_OBSERVATION,&format!("stale-observation-{index}")).is_none());
    }
}

#[test]
fn finalization_is_idempotent_and_conflict_aware() {
    let store = Store::open(std::path::Path::new(":memory:")).unwrap();
    let execution = json!({"id":"exec-1","status":"completed"});
    let marker = json!({"id":"execution:exec-1","payloadHash":"hash-1"});
    let improvement = json!({"id":"imp-1","uses":0,"status":"adopted"});
    let observation = json!({"id":"obs-1"});
    assert_eq!(
        store
            .finalize_once(&execution, &marker, &[improvement.clone()], &[observation.clone()])
            .unwrap(),
        FinalizeOutcome::Applied
    );
    assert_eq!(
        store
            .finalize_once(&execution, &marker, &[improvement.clone()], &[observation.clone()])
            .unwrap(),
        FinalizeOutcome::AlreadyApplied
    );
    let conflicting = json!({"id":"execution:exec-1","payloadHash":"hash-2"});
    assert_eq!(
        store
            .finalize_once(&execution, &conflicting, &[], &[])
            .unwrap(),
        FinalizeOutcome::Conflict
    );
    assert_eq!(store.get(crate::kinds::improvement::IMPROVEMENT, "imp-1").unwrap()["uses"], 0);
    assert_eq!(store.try_all(crate::kinds::improvement::IMPROVEMENT).unwrap().len(), 1);
}

#[test]
fn concurrent_finalizations_apply_once() {
    let store = Store::open(std::path::Path::new(":memory:")).unwrap();
    let execution = json!({"id":"exec-2","status":"completed"});
    let marker = json!({"id":"execution:exec-2","payloadHash":"hash-2"});
    let improvement = json!({"id":"imp-2","uses":0});
    let mut handles = Vec::new();
    for _ in 0..2 {
        let store = store.clone();
        let execution = execution.clone();
        let marker = marker.clone();
        let improvement = improvement.clone();
        handles.push(std::thread::spawn(move || {
            store
                .finalize_once(&execution, &marker, &[improvement], &[])
                .unwrap()
        }));
    }
    let outcomes = handles
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .collect::<Vec<_>>();
    assert!(outcomes.contains(&FinalizeOutcome::Applied));
    assert!(outcomes.contains(&FinalizeOutcome::AlreadyApplied));
    assert_eq!(store.try_all(crate::kinds::execution::EXECUTION_FINALIZATION).unwrap().len(), 1);
}

#[test]
fn try_all_preserves_records_and_returns_them() {
    let store = Store::open(std::path::Path::new(":memory:")).unwrap();
    store.put(crate::kinds::memory::MEMORY, &json!({"id":"m1","text":"a"}));
    store.put(crate::kinds::memory::MEMORY, &json!({"id":"m2","text":"b"}));
    let records = store.try_all(crate::kinds::memory::MEMORY).unwrap();
    assert_eq!(records.len(), 2);
}

#[test]
fn broken_finalization_marker_is_an_error() {
    let store = Store::open(std::path::Path::new(":memory:")).unwrap();
    {
        let conn = store.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO records(kind,id,data) VALUES('execution_finalization','execution:broken','{bad')",
            [],
        )
        .unwrap();
    }
    let execution = json!({"id":"broken","status":"completed"});
    let marker = json!({"id":"execution:broken","payloadHash":"hash"});
    assert!(store.finalize_once(&execution, &marker, &[], &[]).is_err());
}


#[test]
fn external_effect_reconciliation_is_single_claim_and_does_not_reopen_owner(){
    let store=Store::open(std::path::Path::new(":memory:")).unwrap();
    store.put(crate::kinds::execution::SDK_RUN,&json!({"id":"sdk","status":"interrupted"}));
    store.put(crate::kinds::execution::EXECUTION_OPERATION,&json!({
        "id":"op","runId":"run","outcomeUnknown":true
    }));
    let records=[
        ("execution_operation".to_string(),json!({
            "id":"op","runId":"run","outcomeUnknown":false,
            "effectState":"applied"
        })),
        ("sdk_run".to_string(),json!({
            "id":"sdk","status":"interrupted","reconciledAt":"now"
        }))
    ];
    assert!(store.reconcile_sdk_effect_once("sdk","interrupted",
        "op","run",&records).unwrap());
    assert!(!store.reconcile_sdk_effect_once("sdk","interrupted",
        "op","run",&records).unwrap(),
        "a second operator cannot overwrite an already observed effect");
    assert_eq!(store.get(crate::kinds::execution::EXECUTION_OPERATION,"op").unwrap()["effectState"],"applied");
    assert!(!store.reconcile_sdk_effect_once("sdk","interrupted",
        "op","wrong-run",&records).unwrap());
}

#[test]
fn indexed_effect_reads_and_sdk_budget_are_isolated(){
    let store=Store::open(std::path::Path::new(":memory:")).unwrap();
    for (id,session,resource) in [("op-a","s-a","file:a"),("op-b","s-b","file:b"),
        ("op-c","s-a","file:b")] {
        store.put(crate::kinds::execution::EXECUTION_OPERATION,&json!({"id":id,
            "sessionId":session,"resourceKey":resource,"runId":id}));
    }
    assert_eq!(store.session_execution_operations("s-a").unwrap().len(),2);
    assert_eq!(store.session_execution_operations("s-b").unwrap().len(),1);
    assert_eq!(store.resource_execution_operations("file:b").unwrap().len(),2);
    assert!(store.resource_execution_operations("file:x").unwrap().is_empty());
    for (id,session,calls) in [("e1","s-a",3),("e2","s-a",5),("e3","s-b",90)] {
        store.put(crate::kinds::execution::EXECUTION,&json!({"id":id,"sessionId":session,"modelCalls":calls}));
    }
    assert_eq!(store.sdk_used_model_calls("s-a","e2").unwrap(),3);
    assert_eq!(store.sdk_used_model_calls("s-a","missing").unwrap(),8);
    assert_eq!(store.sdk_used_model_calls("s-b","missing").unwrap(),90);
}

#[test]
fn session_running_probe_avoids_global_history_and_uses_session_index() {
    let store=Store::open(std::path::Path::new(":memory:")).unwrap();
    for i in 0..100 {
        store.put(crate::kinds::execution::EXECUTION,&json!({"id":format!("old-{i}"),
            "sessionId":"other","status":"completed"})).unwrap();
    }
    store.put(crate::kinds::execution::EXECUTION,&json!({"id":"active",
        "sessionId":"target","status":"running"})).unwrap();
    assert!(store.has_running_execution_for_session("target").unwrap());
    assert!(!store.has_running_execution_for_session("other").unwrap());
    assert!(!store.has_running_execution_for_session("unknown").unwrap());
    let conn=store.conn.lock().unwrap();
    let plans=conn.prepare(
        "EXPLAIN QUERY PLAN SELECT EXISTS(SELECT 1 FROM records
         WHERE kind='execution'
           AND json_extract(data,'$.sessionId')=?1
           AND json_extract(data,'$.status')='running'
         LIMIT 1)",
    ).unwrap().query_map(["target"],|row|row.get::<_,String>(3))
        .unwrap().collect::<Result<Vec<_>,_>>().unwrap();
    assert!(plans.iter().any(|line|line.contains("idx_active_execution_session")),
        "session cancellation must use its running-session partial index: {plans:?}");
}

#[test]
fn delegated_results_use_recent_index_without_loading_unrelated_history() {
    let store=Store::open(std::path::Path::new(":memory:")).unwrap();
    for n in 0..45 {
        store.put(crate::kinds::execution::EXECUTION_OPERATION,&json!({
            "id":format!("child-{n:03}"),"runId":"child-run",
            "sessionId":"child","status":"completed","opSeq":n,
            "tool":"workspace_read","result":{"content":format!("output {n}")}
        })).unwrap();
        store.put(crate::kinds::execution::EXECUTION_OPERATION,&json!({
            "id":format!("other-{n:03}"),"runId":"other-run",
            "sessionId":"stranger","status":"completed","opSeq":n,
            "tool":"workspace_read","result":{"content":"not visible"}
        })).unwrap();
    }
    store.put(crate::kinds::execution::EXECUTION_OPERATION,&json!({
        "id":"failed-999","sessionId":"child","status":"failed",
        "result":{"content":"not successful"}
    })).unwrap();
    let recent=store.recent_completed_session_operations("child",20).unwrap();
    assert_eq!(recent.len(),20);
    assert_eq!(recent[0]["id"],"child-044");
    assert_eq!(recent[19]["id"],"child-025");
    assert!(recent.iter().all(|row|row[crate::fields::identity::SESSION_ID]=="child"&&row["status"]=="completed"));
    assert!(store.recent_completed_session_operations("child",0).unwrap().is_empty());
    let conn=store.conn.lock().unwrap();
    let plan=conn.prepare(
        "EXPLAIN QUERY PLAN SELECT data,id,created_at,updated_at FROM records
         WHERE kind='execution_operation'
           AND json_extract(data,'$.status')='completed'
           AND json_extract(data,'$.sessionId')=?1
         ORDER BY updated_at DESC,id DESC LIMIT ?2"
    ).unwrap().query_map(params!["child",20i64],
        |row|row.get::<_,String>(3)
    ).unwrap().collect::<Result<Vec<_>,_>>().unwrap();
    assert!(plan.iter().any(|step|step.contains("idx_completed_operation_session_recent")),
        "recent child results must use partial indexed reads: {plan:?}");
}

#[test]
fn indexed_unknown_effect_probe_is_run_scoped(){
    let store=Store::open(std::path::Path::new(":memory:")).unwrap();
    store.put(crate::kinds::execution::EXECUTION_OPERATION,&json!({"id":"old",
        "runId":"unrelated","outcomeUnknown":true}));
    store.put(crate::kinds::execution::EXECUTION_OPERATION,&json!({"id":"checked",
        "runId":"target","outcomeUnknown":false}));
    assert!(!store.has_unknown_execution_effect("target").unwrap());
    assert!(store.has_unknown_execution_effect("unrelated").unwrap());
    store.put(crate::kinds::execution::EXECUTION_OPERATION,&json!({"id":"current",
        "runId":"target","outcomeUnknown":true}));
    assert!(store.has_unknown_execution_effect("target").unwrap());
    store.put(crate::kinds::execution::EXECUTION_OPERATION,&json!({"id":"current",
        "runId":"target","outcomeUnknown":false}));
    assert!(!store.has_unknown_execution_effect("target").unwrap());
}

#[test]
fn sdk_single_run_projection_reads_only_its_session(){
    let store=Store::open(std::path::Path::new(":memory:")).unwrap();
    for session in ["a","b"]{
        for (id,at) in [("first","2026-01-01"),("last","2026-11-17")]{
            store.put(crate::kinds::execution::EXECUTION,&json!({
                "id":format!("{session}-{id}"),"sessionId":session,"startedAt":at
            }));
        }
        store.put(crate::kinds::approval::APPROVAL,&json!({"id":format!("{session}-pending"),
            "sessionId":session,"status":"pending"}));
        store.put(crate::kinds::approval::APPROVAL,&json!({"id":format!("{session}-closed"),
            "sessionId":session,"status":"approved"}));
        store.put(crate::kinds::execution::EXECUTION_OPERATION,&json!({
            "id":format!("{session}-unknown"),"runId":format!("{session}-last"),
            "outcomeUnknown":true
        }));
    }
    let (runs,pending,unknown)=store.sdk_evidence_for_session("a").unwrap();
    assert_eq!(runs.len(),1);
    assert_eq!(runs[0]["id"],"a-last");
    assert_eq!(pending.len(),1);
    assert_eq!(pending[0]["id"],"a-pending");
    assert_eq!(unknown.len(),1);
    assert_eq!(unknown[0]["id"],"a-unknown");
    let (missing,pending,unknown)=store.sdk_evidence_for_session("none").unwrap();
    assert!(missing.is_empty()&&pending.is_empty()&&unknown.is_empty());
    assert_eq!(store.all(crate::kinds::execution::EXECUTION).len(),4);
}

#[test]
fn sdk_session_and_limits_roll_back_together_when_run_persistence_fails() {
    let store=Store::open(std::path::Path::new(":memory:")).unwrap();
    let session=json!({"id":"sdk-session","tokenBudget":4096,
        "budgetOwnerId":"sdk:run","nativeSdkRunId":"run"});
    assert!(store.transaction(&[
        ("session".to_string(),session.clone()),
        ("sdk_run".to_string(),json!({"status":"queued"}))
    ]).is_err());
    assert!(store.get(crate::kinds::session::SESSION,"sdk-session").is_none(),
        "a failed run insert must not leave an orphaned or unbounded session");
    store.transaction(&[
        ("session".to_string(),session),
        ("sdk_run".to_string(),json!({"id":"run","sessionId":"sdk-session","status":"queued"}))
    ]).unwrap();
    assert_eq!(store.get(crate::kinds::session::SESSION,"sdk-session").unwrap()["tokenBudget"],4096);
    assert_eq!(store.get(crate::kinds::execution::SDK_RUN,"run").unwrap()[crate::fields::identity::SESSION_ID],"sdk-session");
}

#[test]
fn sdk_projection_only_loads_related_latest_executions_and_unknown_effects() {
    let store=Store::open(std::path::Path::new(":memory:")).unwrap();
    store.put(crate::kinds::execution::SDK_RUN,&json!({"id":"sdk","sessionId":"owned"}));
    for (id,session,started) in [
        ("first","owned","2026-01-01"),("latest","owned","2026-11-17"),
        ("unrelated","other","2026-11-18")
    ] {
        store.put(crate::kinds::execution::EXECUTION,&json!({"id":id,"sessionId":session,"startedAt":started}));
    }
    store.put(crate::kinds::execution::EXECUTION_OPERATION,&json!({
        "id":"owned-effect","runId":"latest","outcomeUnknown":true
    }));
    store.put(crate::kinds::execution::EXECUTION_OPERATION,&json!({
        "id":"foreign-effect","runId":"unrelated","outcomeUnknown":true
    }));
    store.put(crate::kinds::execution::EXECUTION_OPERATION,&json!({
        "id":"known-effect","runId":"latest","outcomeUnknown":false
    }));
    let (runs,effects)=store.sdk_evidence_rows().unwrap();
    assert_eq!(runs.len(),1,"only one latest SDK execution is needed");
    assert_eq!(runs[0]["id"],"latest");
    assert_eq!(effects.len(),1);
    assert_eq!(effects[0]["id"],"owned-effect");
    assert_eq!(store.all(crate::kinds::execution::EXECUTION).len(),3);
}

#[test]
fn recovery_queries_only_decode_running_records_and_uncertain_sessions() {
    let store = Store::open(std::path::Path::new(":memory:")).unwrap();
    for (kind, id, status) in [
        ("execution", "run-live", "running"),
        ("execution", "run-old", "completed"),
        ("execution_operation", "op-live", "running"),
        ("execution_operation", "op-old", "completed"),
    ] {
        let mut record = json!({"id":id,"status":status});
        if kind == "execution" && id == "run-live" {
            record[crate::fields::identity::SESSION_ID] = json!("session-1");
        }
        if kind == "execution_operation" {
            record[crate::fields::identity::RUN_ID] = json!(if id == "op-live" {"run-live"} else {"run-old"});
        }
        store.put(kind, &record);
    }
    assert_eq!(store.running_recovery_records(crate::kinds::execution::EXECUTION).unwrap().len(), 1);
    assert_eq!(store.running_recovery_records(crate::kinds::execution::EXECUTION_OPERATION).unwrap().len(), 1);
    let sessions = store.uncertain_effect_sessions().unwrap();
    assert!(sessions.contains("session-1"));
    assert_eq!(sessions.len(), 1);
    assert!(store.running_recovery_records(crate::kinds::job::JOB).is_err());
}

#[test]
fn active_improvement_lookup_uses_partial_index_in_query_plan() {
    let store = Store::open(std::path::Path::new(":memory:")).unwrap();
    store.put(crate::kinds::improvement::IMPROVEMENT, &json!({"id":"active","kind":"strategy",
        "scope":"shared","partitionKey":"p","status":"adopted"})).unwrap();
    store.put(crate::kinds::improvement::IMPROVEMENT, &json!({"id":"archived","kind":"strategy",
        "scope":"shared","partitionKey":"p","status":"rejected"})).unwrap();
    let selected=store.active_improvements_for_scope("p",Some("a")).unwrap();
    assert_eq!(selected.len(),1);
    assert_eq!(selected[0]["id"],"active");
    let conn=store.conn.lock().unwrap();
    let mut stmt=conn.prepare(
        "EXPLAIN QUERY PLAN
         SELECT data,id,created_at,updated_at FROM records
         WHERE kind='improvement'
           AND json_extract(data,'$.status') IN ('adopted','validated')
           AND json_extract(data,'$.kind') IN ('strategy','tool_policy')
           AND (json_extract(data,'$.scope')='global'
                OR (json_extract(data,'$.partitionKey')=?1
                    AND (json_extract(data,'$.scope')='shared'
                         OR json_extract(data,'$.agentId') IS ?2)))
         ORDER BY updated_at DESC,rowid DESC",
    ).unwrap();
    let plans=stmt.query_map(params!["p",Some("a")],
        |row|row.get::<_,String>(3)
    ).unwrap().collect::<Result<Vec<_>,_>>().unwrap();
    assert!(plans.iter().any(|p|p.contains("idx_improvement_active_v2")),
        "active strategy search must use its partial index: {plans:?}");
}

#[test]
fn auxiliary_model_receipts_are_scoped_to_one_execution() {
    let store=Store::open(std::path::Path::new(":memory:")).unwrap();
    for (id,execution,phase) in [
        ("a-0","run-a","planning"),("a-1","run-a","planning"),
        ("b-0","run-b","acceptance_review"),
    ] {
        store.put(crate::kinds::execution::AUX_MODEL_CALL,&json!({
            "id":id,"executionId":execution,"logicalId":"plan-1",
            "phase":phase,"status":"completed","totalTokens":100
        })).unwrap();
    }
    let rows=store.auxiliary_model_calls("run-a").unwrap();
    assert_eq!(rows.len(),2);
    assert!(rows.iter().all(|row|row[crate::fields::identity::EXECUTION_ID]=="run-a"));
    assert!(store.auxiliary_model_calls("missing").unwrap().is_empty());
}

#[test]
fn periodic_queries_skip_historical_approvals() {
    let store = Store::open(std::path::Path::new(":memory:")).unwrap();
    for (id, status) in [
        ("waiting", "pending"),
        ("approved", "approved"),
        ("expired", "expired"),
    ] {
        store.put(crate::kinds::approval::APPROVAL, &json!({"id":id,"status":status}));
    }
    let pending = store.pending_approvals().unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0]["id"], "waiting");

}
