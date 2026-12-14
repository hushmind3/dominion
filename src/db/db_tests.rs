use super::*;

fn temp_store() -> (Store, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("dominion-db-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Store::open(&dir.join("dominion.sqlite")).unwrap();
    (store, dir)
}

#[test]
fn transactional_memory_revision_counts_insert_update_and_delete_even_with_same_timestamp(){
    let db=Store::open(Path::new(":memory:")).unwrap();
    let start=db.memory_corpus_revision().unwrap();
    assert_eq!((start.0,start.1),(0,0));
    db.put(crate::kinds::memory::MEMORY,&json!({"id":"fact","text":"old"})).unwrap();
    let inserted=db.memory_corpus_revision().unwrap();
    assert_eq!((inserted.0,inserted.1),(1,0));
    assert_eq!(inserted.2,start.2);
    db.put(crate::kinds::job::JOB,&json!({"id":"irrelevant","status":"completed"})).unwrap();
    assert_eq!(db.memory_corpus_revision().unwrap(),inserted);
    db.put(crate::kinds::memory::MEMORY,&json!({"id":"fact","text":"corrected"})).unwrap();
    let corrected=db.memory_corpus_revision().unwrap();
    assert_eq!((corrected.0,corrected.1),(2,0),
        "same-second owner corrections must invalidate recall");
    db.put(crate::kinds::memory::MEMORY_DOCUMENT_CHUNK,&json!({"id":"chunk","text":"document"})).unwrap();
    let docs=db.memory_corpus_revision().unwrap();
    assert_eq!((docs.0,docs.1),(2,1));
    assert!(db.remove(crate::kinds::memory::MEMORY,"fact"));
    let deleted=db.memory_corpus_revision().unwrap();
    assert_eq!((deleted.0,deleted.1),(3,1));
    assert_eq!(deleted.2,start.2);
}

#[test]
fn experience_revision_changes_on_corrections_but_not_usage_count_updates(){
    let db=Store::open(Path::new(":memory:")).unwrap();
    let start=db.experience_corpus_revision().unwrap();
    db.put(crate::kinds::memory::EXPERIENCE,&json!({"id":"case","request":"old request",
        "lesson":"old lesson","status":"active","scope":"agent"})).unwrap();
    let created=db.experience_corpus_revision().unwrap();
    assert_eq!(created.0,start.0);
    assert_eq!(created.1,start.1+1);
    let mut used=db.get(crate::kinds::memory::EXPERIENCE,"case").unwrap();
    used["uses"]=json!(1);
    used["lastUsedAt"]=json!("2026-11-30T01:00:00Z");
    db.put(crate::kinds::memory::EXPERIENCE,&used).unwrap();
    assert_eq!(db.experience_corpus_revision().unwrap(),created,
        "cache revisions should ignore ordinary use counters");
    used["lesson"]=json!("corrected, verified response");
    db.put(crate::kinds::memory::EXPERIENCE,&used).unwrap();
    let corrected=db.experience_corpus_revision().unwrap();
    assert_eq!(corrected.1,created.1+1);
    used["status"]=json!("superseded");
    db.put(crate::kinds::memory::EXPERIENCE,&used).unwrap();
    assert_eq!(db.experience_corpus_revision().unwrap().1,corrected.1+1);
    assert!(db.remove(crate::kinds::memory::EXPERIENCE,"case"));
    assert_eq!(db.experience_corpus_revision().unwrap().1,corrected.1+2);
}

#[test]
fn memory_cache_epochs_are_unique_across_stores_and_database_restore(){
    let (db,dir)=temp_store();
    db.put(crate::kinds::memory::MEMORY,&json!({"id":"fact","text":"original"})).unwrap();
    let old=db.memory_corpus_revision().unwrap();
    let copy=db.clone();
    assert_eq!(copy.memory_corpus_revision().unwrap(),old,
        "all live clones share one incarnation");
    let other=Store::open(Path::new(":memory:")).unwrap();
    assert_ne!(other.memory_corpus_revision().unwrap().2,old.2,
        "independent stores cannot share cached private evidence");
    let backup=dir.join("snapshot.sqlite");
    db.backup_to(&backup).unwrap();
    db.put(crate::kinds::memory::MEMORY,&json!({"id":"fact","text":"changed"})).unwrap();
    let changed=db.memory_corpus_revision().unwrap();
    assert_eq!(changed.0,old.0+1);
    db.replace_database(&std::fs::read(&backup).unwrap()).unwrap();
    let restored=db.memory_corpus_revision().unwrap();
    assert_eq!((restored.0,restored.1),(old.0,old.1));
    assert_ne!(restored.2,old.2,
        "restoring old memory revisions must not reuse the former cache key");
    assert_eq!(copy.memory_corpus_revision().unwrap(),restored);
    let _=std::fs::remove_dir_all(&dir);
}

#[test]
fn approval_queue_filters_expensive_history_and_preserves_interrupted_decisions(){
    let store=Store::open(Path::new(":memory:")).unwrap();
    for (id,status) in [
        ("old-approved","approved"),("pending-1","pending"),
        ("old-denied","denied"),("interrupted-1","interrupted")
    ] {
        store.put(crate::kinds::approval::APPROVAL,&json!({"id":id,"status":status,
            "sessionId":"chat"})).unwrap();
    }
    let queue=store.outstanding_approvals().unwrap();
    assert_eq!(queue.len(),2);
    let statuses=queue.iter().map(|row|row["status"].as_str().unwrap())
        .collect::<std::collections::HashSet<_>>();
    assert!(statuses.contains("pending"));
    assert!(statuses.contains("interrupted"));
    assert!(!statuses.contains("approved"));
    assert!(!statuses.contains("denied"));
    store.put(crate::kinds::approval::APPROVAL,&json!({"id":"pending-1","status":"approved"})).unwrap();
    assert_eq!(store.outstanding_approvals().unwrap().len(),1);
    assert_eq!(store.pending_approvals().unwrap().len(),0);
}

#[test]
fn dashboard_jobs_prioritize_active_work_without_scanning_all_history(){
    let store=Store::open(Path::new(":memory:")).unwrap();
    for (id,status) in [("running","running"),("completed","completed"),("queued","queued")] {
        store.put(crate::kinds::job::JOB,&json!({"id":id,"status":status})).unwrap();
    }
    let sorted=store.job_dashboard_overview(2).unwrap();
    assert_eq!(sorted.len(),2);
    assert!(sorted.iter().all(|job|matches!(job["status"].as_str(),Some("running"|"queued"))));
    let full=store.job_dashboard_overview(5).unwrap();
    assert_eq!(full.len(),3);
    assert_eq!(full[2]["id"],"completed");
    let conn=store.conn.lock().unwrap();
    let plan=conn.prepare(
        "EXPLAIN QUERY PLAN SELECT data,id,created_at,updated_at
         FROM records INDEXED BY idx_job_dashboard_priority_v2
         WHERE kind='job'
         ORDER BY CASE WHEN json_extract(data,'$.status')='failed' THEN 0
                     WHEN json_extract(data,'$.status')
                     IN ('needs_review','interrupted','in_doubt',
                         'awaiting_approval') THEN 1
                     WHEN json_extract(data,'$.status')
                     IN ('queued','running','planning','reviewing',
                         'repairing') THEN 2
                     ELSE 3 END ASC,
             updated_at DESC,id DESC LIMIT ?1"
    ).unwrap().query_map(params![2i64],|row|row.get::<_,String>(3))
        .unwrap().collect::<Result<Vec<_>,_>>().unwrap();
    assert!(plan.iter().any(|entry|entry.contains("idx_job_dashboard_priority_v2")),
        "dashboard must use a bounded, active-priority index: {plan:?}");
}

#[test]
fn execution_overview_is_bounded_indexed_and_stably_paginated() {
    let store=Store::open(Path::new(":memory:")).unwrap();
    for (id,started) in [
        ("old","2026-11-01T00:00:00Z"),
        ("latest","2026-11-29T00:00:00Z"),
        ("mid","2026-11-20T00:00:00Z"),
    ] {
        store.put(crate::kinds::execution::EXECUTION,&json!({"id":id,"startedAt":started})).unwrap();
    }
    let latest=store.execution_overview(2,0).unwrap();
    let older=store.execution_overview(2,2).unwrap();
    assert_eq!(latest.len(),2);
    assert_eq!(latest[0]["id"],"latest");
    assert_eq!(latest[1]["id"],"mid");
    assert_eq!(older.len(),1);
    assert_eq!(older[0]["id"],"old");
    assert!(store.execution_overview(2,3).unwrap().is_empty());
    let conn=store.conn.lock().unwrap();
    let plan=conn.prepare(
        "EXPLAIN QUERY PLAN SELECT data,id,created_at,updated_at FROM records INDEXED BY idx_execution_overview
         WHERE kind='execution'
         ORDER BY COALESCE(json_extract(data,'$.startedAt'),
                           json_extract(data,'$.createdAt'),'') DESC,
                  updated_at DESC, id DESC LIMIT ?1 OFFSET ?2"
    ).unwrap().query_map(params![2i64,0i64],|row|row.get::<_,String>(3))
        .unwrap().collect::<Result<Vec<_>,_>>().unwrap();
    assert!(plan.iter().any(|step|step.contains("idx_execution_overview")),
        "execution page must use an index: {plan:?}");
}

#[test]
fn per_execution_event_replay_uses_indexed_cursor_and_never_leaks_other_runs() {
    let store=Store::open(Path::new(":memory:")).unwrap();
    for (seq,run_id) in [(1,"alpha"),(2,"beta"),(3,"alpha"),(4,"beta"),(5,"alpha")] {
        let event=json!({"type":"record","kind":"execution","seq":seq,
            "runRef":{"schemaVersion":1,"executionId":run_id},"record":{"id":run_id}});
        store.append_event(seq,&event).unwrap();
    }
    let page=store.events_for_execution("alpha",1,2);
    assert_eq!(page.len(),2);
    assert_eq!(page[0]["seq"],3);
    assert_eq!(page[1]["seq"],5);
    assert!(page.iter().all(|event|event["runRef"][crate::fields::identity::EXECUTION_ID]=="alpha"));
    assert!(store.events_for_execution("missing",0,50).is_empty());

    let conn=store.conn.lock().unwrap();
    let mut plan=conn.prepare(
        "EXPLAIN QUERY PLAN SELECT seq,data FROM event_log
         WHERE seq > ?1 AND json_extract(data, '$.runRef.executionId') = ?2
         ORDER BY seq ASC LIMIT ?3"
    ).unwrap();
    let steps=plan.query_map(params![1i64,"alpha",2i64],|row|row.get::<_,String>(3))
        .unwrap().collect::<Result<Vec<_>,_>>().unwrap();
    assert!(steps.iter().any(|step|step.contains("idx_run_event_cursor")),
        "run replay must use the scoped index: {steps:?}");
}

#[test]
fn memory_transition_ledger_is_immutable_and_atomic() {
    let store = Store::open(Path::new(":memory:")).unwrap();
    let saved = json!({"id":"next","text":"new"});
    let invalid = json!({"id":"broken"});
    assert!(store.transition_memory(&saved, &[], &[invalid]).is_err());
    assert!(store.get(crate::kinds::memory::MEMORY, "next").is_none(), "failed ledger insert must roll back memory write");

    let event = json!({"id":"t1","partitionKey":"local","agentId":"a","key":"k",
        "fromMemoryId":"old","toMemoryId":"next","occurredAt":"2026-11-29T00:00:00Z",
        "kind":"superseded","sourceMessageIds":["source"],"evidenceQuote":"changed",
        "before":{"id":"old"},"after":saved});
    store.transition_memory(&saved, &[], &[event]).unwrap();
    let conn = store.conn.lock().unwrap();
    assert!(conn.execute("UPDATE memory_transitions SET evidence_quote='tampered' WHERE id='t1'", []).is_err());
    assert!(conn.execute("DELETE FROM memory_transitions WHERE id='t1'", []).is_err());
}

#[test]
fn room_work_board_is_immutable_scoped_indexed_and_bounded() {
    let store=Store::open(std::path::Path::new(":memory:")).unwrap();
    for i in 0..22 {
        let entry=json!({"roomId":"r","sessionId":"room:r",
            "sourceMessageId":"owner","messageId":format!("m{i:02}"),
            "agentId":"a","executionId":format!("exec{i}"),
            "summary":{"receipts":[{"id":format!("op{i}"),"tool":"workspace_read"}]}});
        assert!(store.publish_room_work_receipt(&entry).unwrap());
        assert!(!store.publish_room_work_receipt(&entry).unwrap());
    }
    let foreign=json!({"roomId":"other","sessionId":"room:other",
        "sourceMessageId":"owner","messageId":"foreign","agentId":"z",
        "executionId":"other-run","summary":{"receipts":[{"id":"secret"}]}});
    store.publish_room_work_receipt(&foreign).unwrap();
    let newer=json!({"roomId":"r","sessionId":"room:r",
        "sourceMessageId":"new-owner","messageId":"later","agentId":"a",
        "executionId":"later-run","summary":{"receipts":[{"id":"later-op"}]}});
    store.publish_room_work_receipt(&newer).unwrap();
    let rows=store.room_work_receipts("r","room:r","owner",7).unwrap();
    assert_eq!(rows.len(),7);
    assert!(rows.iter().all(|v|v[crate::fields::identity::MESSAGE_ID]!="foreign"&&v[crate::fields::identity::MESSAGE_ID]!="later"));
    assert!(store.room_work_receipts("other","room:r","owner",10).unwrap().is_empty());
    assert!(store.room_work_receipts("r","room:r","owner",0).unwrap().is_empty());
    let plan:String=store.conn.lock().unwrap().query_row(
        "EXPLAIN QUERY PLAN SELECT message_id,agent_id,execution_id,summary
         FROM room_work_receipts
         WHERE room_id='r' AND session_id='room:r' AND source_message_id='owner'
         ORDER BY created_at DESC,message_id DESC LIMIT 6",
        [],|row|row.get(3)
    ).unwrap();
    assert!(plan.contains("idx_room_work_source"),"{plan}");
    let invalid=json!({"roomId":"r","sessionId":"room:r","sourceMessageId":"owner",
        "messageId":"bad","agentId":"a","executionId":"x","summary":{"receipts":[]}});
    assert!(store.publish_room_work_receipt(&invalid).is_err());
}

#[test]
fn recent_room_tool_lookup_is_indexed_bounded_and_session_scoped() {
    let store = Store::open(std::path::Path::new(":memory:")).unwrap();
    for index in 0..42 {
        let calls = match index {
            0 => json!([{"function":{"name":"OLD_TOOL"}}]),
            40 => json!([{"function":{"name":"SHELL_EXEC"}}]),
            _ => Value::Null,
        };
        store.write_message(&json!({
            "id": format!("room-{index:03}"),
            "session_id": "room-a",
            "role": "assistant",
            "content": "old transcript content should not be loaded",
            "tool_calls": calls
        })).unwrap();
    }
    store.write_message(&json!({
        "id":"foreign","session_id":"room-b","role":"assistant",
        "tool_calls":[{"function":{"name":"FOREIGN_TOOL"}}]
    })).unwrap();
    let names = store.recent_message_tool_names("room-a", 30).unwrap();
    assert!(names.contains("shell_exec"));
    assert!(!names.contains("old_tool"));
    assert!(!names.contains("foreign_tool"));
    assert!(store.recent_message_tool_names("room-a", 0).unwrap().is_empty());
    let plan: String = store.conn.lock().unwrap().query_row(
        "EXPLAIN QUERY PLAN SELECT tool_calls FROM messages
         WHERE session_id='room-a' ORDER BY created_at DESC,rowid DESC LIMIT 30",
        [], |row| row.get(3)
    ).unwrap();
    assert!(plan.contains("idx_messages_session"), "{plan}");
}

#[test]
fn delegated_child_session_lookup_uses_parent_index() {
    let store = Store::open(std::path::Path::new(":memory:")).unwrap();
    for (id, parent, delegated) in [
        ("owned", "root", true),
        ("other", "foreign", true),
        ("manual", "root", false),
    ] {
        store.put(crate::kinds::session::SESSION, &json!({
            "id":id, "parentSessionId":parent, "delegated":delegated
        })).unwrap();
    }
    let children = store.delegated_child_sessions("root").unwrap();
    assert_eq!(children.len(), 1);
    assert_eq!(children[0]["id"], "owned");
    let plan: String = store.conn.lock().unwrap().query_row(
        "EXPLAIN QUERY PLAN SELECT data FROM records
         WHERE kind='session' AND json_extract(data,'$.delegated')=1
           AND json_extract(data,'$.parentSessionId')='root'",
        [], |row| row.get(3)
    ).unwrap();
    assert!(plan.contains("idx_delegated_session_parent"), "{plan}");
}

#[test]
fn dispatch_reads_indexed_current_jobs_without_touching_history() {
    let store=Store::open(std::path::Path::new(":memory:")).unwrap();
    for i in 0..500 {
        store.put(crate::kinds::job::JOB,&json!({"id":format!("j{i:03}"),"status":if i==10||i==20 {"queued"}else if i==30 {"running"}else{"completed"},"queuedAt":format!("{i:04}")})).unwrap();
    }
    // A historical, unrelated record may not be JSON; the partial index
    // must never evaluate its payload or break migration/dispatch.
    store.conn.lock().unwrap().execute("INSERT INTO records(kind,id,data) VALUES('legacy','opaque','not json')",[]).unwrap();
    let active=store.active_jobs().unwrap();
    assert_eq!(active.iter().map(|v|v["id"].as_str().unwrap()).collect::<Vec<_>>(),["j010","j020","j030"]);
    assert_eq!(store.active_job_count().unwrap(),3,
        "status polling must exclude historical completed jobs");
    store.put(crate::kinds::job::JOB,&json!({"id":"j-plan","status":"planning"})).unwrap();
    store.put(crate::kinds::job::JOB,&json!({"id":"j-review","status":"needs_review"})).unwrap();
    assert_eq!(store.active_job_count().unwrap(),4,
        "planning work is still work in progress, not idle");
    assert_eq!(store.needs_you_job_count().unwrap(),1,
        "halted-for-a-person work stays counted until resolved");
    let (count,oldest)=store.needs_you_job_summary().unwrap();
    assert_eq!(count,1);
    assert!(oldest.is_some_and(|m| (0..=1).contains(&m)),
        "oldest halted age rides with the count: {oldest:?}");
    // Recent completions stay in the glance for an hour; older
    // ones are history. Age one completion past the window.
    assert_eq!(store.recent_completed_job_count().unwrap(),497,
        "fresh completions are a handback, not a silent done");
    store.conn.lock().unwrap().execute(
        "UPDATE records SET updated_at=datetime('now','-2 hours') WHERE kind='job' AND id='j000'",[]).unwrap();
    assert_eq!(store.recent_completed_job_count().unwrap(),496,
        "completions older than an hour leave the glance");
    let conn=store.conn.lock().unwrap();
    let plan:String=conn.query_row("EXPLAIN QUERY PLAN SELECT data FROM records WHERE kind='job' AND json_extract(data,'$.status') IN ('queued','running')",[],|r|r.get(3)).unwrap();
    assert!(plan.contains("idx_job_active_status"),"{plan}");
    assert_eq!(conn.query_row("SELECT COUNT(*) FROM records WHERE kind='job'",[],|r|r.get::<_,u64>(0)).unwrap(),502);
}

#[test]
fn run_leases_are_exclusive_and_recover_after_crash() {
    let store = Store::open(std::path::Path::new(":memory:")).unwrap();
    assert!(store.acquire_lease("session:s", "owner-a", 60_000).is_some());
    assert!(
        store.acquire_lease("session:s", "owner-b", 60_000).is_none(),
        "a live lease must refuse a second owner"
    );
    assert!(store
        .acquire_lease("session:s", "owner-a", 60_000)
        .is_some());
    assert!(store.renew_lease("session:s", "owner-b", 60_000).is_none());
    assert!(store.renew_lease("session:s", "owner-a", 60_000).is_some());

    // A crashed owner stops renewing; a new process releases foreign and
    // expired leases before it resumes work.
    assert!(store.acquire_lease("session:t", "dead", -1).is_some());
    let released = store.release_stale_leases("new-instance");
    assert!(released >= 2, "released {released}");
    assert!(store.active_lease("session:s").is_none());
    assert!(store.acquire_lease("session:s", "owner-c", 60_000).is_some());
}

#[test]
fn session_cache_ledger_never_turns_unknown_hits_into_zero() {
    let store=Store::open(std::path::Path::new(":memory:")).unwrap();
    store.audit("model.usage",json!({
        "sessionId":"cache-session","providerId":"p","model":"m","purpose":"chat",
        "promptTokens":1000,"completionTokens":50,"totalTokens":1050,
        "cachedPromptTokens":600,"cacheCreationTokens":300,"estimated":false
    }));
    let known=store.session_usage("cache-session");
    assert_eq!(known["calls"],1);
    assert_eq!(known["cachedPromptTokens"],600);
    assert_eq!(known["uncachedPromptTokens"],400);
    assert_eq!(known["cacheCreationTokens"],300);
    assert_eq!(known["cacheReportedCalls"],1);
    assert_eq!(known["cacheUnknownCalls"],0);
    store.audit("model.usage",json!({
        "sessionId":"cache-session","providerId":"p","model":"m","purpose":"chat",
        "promptTokens":500,"completionTokens":20,"totalTokens":520,
        "estimated":false
    }));
    let partial=store.session_usage("cache-session");
    assert_eq!(partial["calls"],2);
    assert_eq!(partial["promptTokens"],1500);
    assert_eq!(partial["cacheUnknownCalls"],1);
    assert_eq!(partial["cachedPromptTokens"],Value::Null,
        "missing provider cache telemetry must never appear as zero");
    let empty=store.session_usage("other-session");
    assert_eq!(empty["cachedPromptTokens"],Value::Null);
}

#[test]
fn usage_summary_aggregates_calls_and_estimates() {
    let store = Store::open(std::path::Path::new(":memory:")).unwrap();
    store.audit(
        "model.usage",
        json!({"providerId":"p1","model":"m","purpose":"chat","totalTokens":100,"estimated":true}),
    );
    store.audit(
        "model.usage",
        json!({"providerId":"p1","model":"m","purpose":"chat","totalTokens":50,"estimated":true}),
    );
    store.audit(
        "model.usage",
        json!({"providerId":"p2","model":"n","purpose":"helper","promptTokens":10,"completionTokens":5,"totalTokens":15}),
    );
    store.audit("tool.call", json!({"tool":"x"}));
    let summary = store.usage_summary();
    assert_eq!(summary["calls"], 3);
    assert_eq!(summary["totalTokens"], 165);
    assert_eq!(summary["promptTokens"], 10);
    assert_eq!(summary["completionTokens"], 5);
    assert_eq!(summary["estimatedCalls"], 2);
    let groups = summary["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0][crate::fields::identity::PROVIDER_ID], "p1");
    assert_eq!(groups[0]["calls"], 2);
    assert_eq!(groups[1]["estimatedCalls"], 0);
}

#[test]
fn attempt_creation_is_atomic_and_idempotent() {
    let store = Store::open(std::path::Path::new(":memory:")).unwrap();
    let root = json!({
        "id":"root-1","contract":{"revision":"r1"},
        "attempts":[],"rootOutcome":"running"
    });
    let execution = json!({"id":"exec-1","taskId":"root-1"});
    let attempt = json!({"executionId":"exec-1","status":"running"});
    assert_eq!(
        store.create_attempt(&root, &execution, &attempt).unwrap()["id"],
        "exec-1"
    );
    let episode = store.get(crate::kinds::task::TASK_EPISODE, "root-1").unwrap();
    assert_eq!(episode["attempts"].as_array().unwrap().len(), 1);
    store.create_attempt(&root, &execution, &attempt).unwrap();
    assert_eq!(
        store.get(crate::kinds::task::TASK_EPISODE, "root-1").unwrap()["attempts"]
            .as_array()
            .unwrap()
            .len(),
        1,
        "re-linking the same attempt must be idempotent"
    );
    store
        .create_attempt(
            &root,
            &json!({"id":"exec-2","taskId":"root-1"}),
            &json!({"executionId":"exec-2","status":"running"}),
        )
        .unwrap();
    assert_eq!(
        store.get(crate::kinds::task::TASK_EPISODE, "root-1").unwrap()["attempts"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn attempt_creation_rolls_back_when_the_episode_is_corrupt() {
    let store = Store::open(std::path::Path::new(":memory:")).unwrap();
    store.put(crate::kinds::task::TASK_EPISODE,
        &json!({"id":"root-2","attempts":"broken"}),
    );
    assert!(store
        .create_attempt(
            &json!({"id":"root-2"}),
            &json!({"id":"exec-3","taskId":"root-2"}),
            &json!({"executionId":"exec-3"}),
        )
        .is_none());
    assert!(
        store.get(crate::kinds::execution::EXECUTION, "exec-3").is_none(),
        "a failed attempt link must not leave a detached execution"
    );
}

#[test]
fn records_round_trip_with_client_fields() {
    let (store, dir) = temp_store();
    let saved = store
        .put(crate::kinds::provider::PROVIDER,
            &json!({ "name": "Local", "baseUrl": "http://127.0.0.1:4199/v1" }),
        )
        .expect("saved");
    let id = saved["id"].as_str().unwrap().to_string();
    assert_eq!(saved["name"], "Local");
    assert!(saved.get("createdAt").is_some());

    let fetched = store.get(crate::kinds::provider::PROVIDER, &id).unwrap();
    assert_eq!(fetched["baseUrl"], "http://127.0.0.1:4199/v1");

    let updated = store
        .put(crate::kinds::provider::PROVIDER,
            &json!({ "id": id, "name": "Renamed", "baseUrl": "http://x" }),
        )
        .unwrap();
    assert_eq!(updated["name"], "Renamed");
    assert_eq!(store.all(crate::kinds::provider::PROVIDER).len(), 1);

    store.remove(crate::kinds::provider::PROVIDER, &id);
    assert!(store.get(crate::kinds::provider::PROVIDER, &id).is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn messages_preserve_reasoning_and_order() {
    let (store, dir) = temp_store();
    store.write_message(&json!({
        "session_id": "s1", "role": "user", "content": "hello"
    }));
    store.write_message(&json!({
        "session_id": "s1", "role": "assistant", "content": "hi",
        "reasoning": "thought", "tool_calls": [{ "id": "c1" }]
    }));
    let messages = store.messages("s1");
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0]["role"], "user");
    assert_eq!(messages[1]["reasoning"], "thought");
    assert_eq!(messages[1]["tool_calls"][0]["id"], "c1");
    store.clear_messages("s1");
    assert!(store.messages("s1").is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn source_archive_keeps_exact_message_and_integrity_after_transcript_clear() {
    let (store, dir) = temp_store();
    let saved = store.write_message(&json!({
        "id":"source-user-1", "session_id":"s1", "role":"user",
        "content":"원문 그대로 보존", "metadata":{"attachments":[{"id":"file-1"}]}
    })).unwrap();
    assert_eq!(store.archived_message_count(), 1);
    assert_eq!(store.source_message("source-user-1").unwrap(), saved);
    store.clear_messages("s1");
    assert!(store.messages("s1").is_empty());
    let restored_source = store.source_message("source-user-1").unwrap();
    assert_eq!(restored_source["content"], "원문 그대로 보존");
    assert_eq!(restored_source["metadata"]["attachments"][0]["id"], "file-1");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn source_archive_migration_backfills_legacy_messages_once() {
    let (store, dir) = temp_store();
    store.conn.lock().unwrap().execute(
        "INSERT INTO messages(id,session_id,role,content,metadata) VALUES('legacy-1','s1','user','before migration','{}')", [],
    ).unwrap();
    store.conn.lock().unwrap().execute(
        "DELETE FROM adaptation_schema WHERE version=2", [],
    ).unwrap();
    drop(store);
    let path = dir.join("dominion.sqlite");
    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.source_message("legacy-1").unwrap()["content"], "before migration");
    assert_eq!(reopened.archived_message_count(), 1);
    drop(reopened);
    let reopened_again = Store::open(&path).unwrap();
    assert_eq!(reopened_again.archived_message_count(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn attachment_blob_digest_detects_corrupt_database_bytes() {
    let (store, dir) = temp_store();
    let bytes = b"exact file bytes";
    let digest = format!("{:x}", Sha256::digest(bytes));
    store.put_attachment_source(&json!({
        "id":"file-source", "name":"source.txt", "size":bytes.len(),
        "sourceSha256":format!("sha256:{digest}")
    }), bytes).unwrap();
    assert_eq!(store.attachment_source("file-source").unwrap(), bytes);
    store.conn.lock().unwrap().execute(
        "UPDATE attachment_blobs SET bytes=?1 WHERE id='file-source'", [b"tampered file!!"],
    ).unwrap();
    assert!(store.attachment_source("file-source").is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn schema_version_is_stamped_and_newer_database_is_refused() {
    let (store, dir) = temp_store();
    let path = dir.join("dominion.sqlite");
    let version: i64 = store.conn.lock().unwrap()
        .query_row("PRAGMA user_version", [], |row| row.get(0)).unwrap();
    assert_eq!(version, 1);
    store.conn.lock().unwrap()
        .pragma_update(None, "user_version", 99).unwrap();
    drop(store);
    assert!(Store::open(&path).is_err());
    let _ = std::fs::remove_dir_all(dir);
}
