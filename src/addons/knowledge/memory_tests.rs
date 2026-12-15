use super::*;
fn store() -> Store {
    Store::open(std::path::Path::new(":memory:")).unwrap()
}
fn scope(store: &Store, session: &str, agent: &str) -> MemoryScope {
    MemoryScope::for_session(store, session, Some(agent))
}
#[test]
fn temporary_missing_embedding_engine_does_not_poison_long_lived_recall(){
    assert!(!cacheable_semantic_method("lexical-fallback"));
    assert!(cacheable_semantic_method("lexical-short-query"));
    assert!(cacheable_semantic_method("local-embedding+dense-lexical-calibrated"));
    assert!(cacheable_semantic_method("local-embedding+local-cross-encoder-adaptive"));
}

#[test]
fn semantic_cache_key_changes_on_correction_without_second_resolution_timestamp(){
    let db=store();
    let owner=scope(&db,"test-session","agent");
    let before=semantic_cache_key(&db,&owner,"Rust build");
    db.put(crate::kinds::memory::MEMORY,&json!({"id":"fact","text":"Rust build","partitionKey":"local","status":"active"}));
    let first=semantic_cache_key(&db,&owner,"Rust build");
    assert_ne!(before,first);
    db.put(crate::kinds::memory::MEMORY,&json!({"id":"fact","text":"Rust release","partitionKey":"local","status":"active"}));
    let corrected=semantic_cache_key(&db,&owner,"Rust build");
    assert_ne!(first,corrected);
    db.put(crate::kinds::job::JOB,&json!({"id":"unrelated","status":"completed"}));
    assert_eq!(semantic_cache_key(&db,&owner,"Rust build"),corrected);
    db.put(crate::kinds::memory::MEMORY_DOCUMENT_CHUNK,&json!({"id":"document","text":"source"}));
    assert_ne!(semantic_cache_key(&db,&owner,"Rust build"),corrected);
}

#[test]
fn historical_question_recalls_superseded_owner_memory_without_affecting_normal_recall() {
    let db = store();
    let scope = scope(&db, "s", "a");
    db.put(crate::kinds::memory::MEMORY, &json!({
        "id":"old-model","text":"예전에 Ollama 모델을 썼다","type":"preference",
        "key":"model","scope":"agent","agentId":"a","partitionKey":"local",
        "status":"superseded","supersededBy":"middle-model","importance":0.9,
        "createdAt":"2026-01-01T00:00:00Z"
    }));
    db.put(crate::kinds::memory::MEMORY, &json!({
        "id":"middle-model","text":"이전에는 Gemini 모델을 썼다","type":"preference",
        "key":"model","scope":"agent","agentId":"a","partitionKey":"local",
        "status":"superseded","supersededBy":"current-model","importance":0.9,
        "createdAt":"2026-01-15T00:00:00Z"
    }));
    db.put(crate::kinds::memory::MEMORY, &json!({
        "id":"private-old","text":"예전에 SecretSphinx를 썼다","type":"preference",
        "key":"private-model","scope":"agent","agentId":"other-agent","partitionKey":"local",
        "status":"superseded","supersededBy":"private-current","importance":0.9
    }));
    db.put(crate::kinds::memory::MEMORY, &json!({
        "id":"private-current","text":"현재 LocalFox를 쓴다","type":"preference",
        "key":"private-model","scope":"agent","agentId":"other-agent","partitionKey":"local",
        "status":"active","importance":0.9
    }));
    db.put(crate::kinds::memory::MEMORY, &json!({
        "id":"current-model","text":"지금은 LM Studio 모델을 쓴다","type":"preference",
        "key":"model","scope":"agent","agentId":"a","partitionKey":"local",
        "status":"active","importance":0.9,"createdAt":"2026-02-01T00:00:00Z"
    }));
    let ordinary = retrieve_ranked_with_rerank(&db, &scope, "Ollama 모델", 10,
        &Value::Null, &json!({"implementation":"evidence-lineage-2026"}));
    assert!(!ordinary.iter().any(|record| record["id"] == "old-model"));
    let historical = retrieve_ranked_with_rerank(&db, &scope, "예전에 Ollama 모델을 썼나", 10,
        &Value::Null, &json!({"implementation":"evidence-lineage-2026"}));
    let previous = historical.iter().find(|record| record["id"] == "old-model")
        .expect("historical recall should reopen the former value");
    assert_eq!(previous["retrievalSource"], "historical_revision");
    assert!(!historical.iter().any(|record| record["id"] == "private-old"),
        "historical recall must stay inside the current agent's memory scope");
    assert_eq!(db.get(crate::kinds::memory::MEMORY, "old-model").unwrap()["status"], "superseded");
}

#[test]
fn archived_owner_source_keeps_memory_provenance_after_chat_clear() {
    let db = store();
    db.put(crate::kinds::session::SESSION, &json!({"id":"s"}));
    let source = db.write_message(&json!({
        "id":"owner-source", "session_id":"s", "role":"user",
        "content":"저는 한국어 답변을 선호합니다.",
        "metadata":{"authorKind":"owner"}
    })).unwrap();
    db.put(crate::kinds::memory::MEMORY, &json!({
        "id":"language-pref", "text":"저는 한국어 답변을 선호합니다.",
        "type":"preference", "scope":"agent", "agentId":"a",
        "partitionKey":"local", "sessionId":"s", "source":"user",
        "sourceMessageIds":[source["id"]], "status":"active", "importance":0.9
    }));
    db.clear_messages("s");
    let selected = retrieve_ranked_with_rerank(&db, &scope(&db,"s","a"),
        "한국어 답변", 6, &Value::Null,
        &json!({"implementation":"evidence-lineage-2026"}));
    assert_eq!(selected[0]["id"], "language-pref");
    assert_eq!(selected[0]["retrievalEvidence"]["tier"], 2);
    assert_eq!(db.source_message("owner-source").unwrap()["content"],
        "저는 한국어 답변을 선호합니다.");
}

#[test]
fn memory_revision_tracks_content_not_timestamps() {
    let first = json!({"id":"m1","text":"Rust 빌드 절차","type":"procedure","scope":"agent","status":"active","updatedAt":"2026-11-05T10:00:00Z"});
    let later = json!({"id":"m1","text":"Rust 빌드 절차","type":"procedure","scope":"agent","status":"active","updatedAt":"2026-11-06T10:00:00Z"});
    assert_eq!(content_revision(&first), content_revision(&later));
    let corrected = json!({"id":"m1","text":"Rust 릴리스 절차","type":"procedure","scope":"agent","status":"active"});
    assert_ne!(content_revision(&first), content_revision(&corrected));
    let superseded = json!({"id":"m1","text":"Rust 빌드 절차","type":"procedure","scope":"agent","status":"superseded"});
    assert_ne!(content_revision(&first), content_revision(&superseded));
}

#[test]
fn retrieval_isolates_agents_and_discord_channels() {
    let db = store();
    for (session, channel) in [("a", "one"), ("b", "two")] {
        db.put(crate::kinds::session::SESSION,&json!({"id":session,"channelContext":{"transport":"discord","connectionId":"bot","guildId":"guild","channelId":channel}}));
    }
    let first = scope(&db, "a", "bot1");
    db.put(crate::kinds::memory::MEMORY,&json!({"id":"private","text":"Rust 빌드 절차","partitionKey":first.partition_key,"scope":"agent","agentId":"bot1"}));
    db.put(crate::kinds::memory::MEMORY,
        &json!({"id":"shared","text":"Rust 빌드 선호","scope":"shared"}),
    );
    assert_eq!(retrieve(&db, &first, "Rust", 10).len(), 1);
    assert!(retrieve(&db, &scope(&db, "b", "bot1"), "Rust", 10).is_empty());
    assert!(retrieve(&db, &scope(&db, "a", "bot2"), "Rust", 10).is_empty());
    assert_eq!(
        retrieve(&db, &scope(&db, "local", "bot2"), "Rust", 10).len(),
        1
    );
}

#[test]
fn simultaneous_fact_keys_choose_latest_evidence_within_one_second() {
    let db = store();
    let scope = scope(&db, "s", "a");
    for (id, text, learned_at) in [
        ("z-old", "색상은 빨강", "2026-01-01T00:00:00.000001Z"),
        ("a-new", "색상은 파랑", "2026-01-01T00:00:00.000002Z"),
    ] {
        db.put(crate::kinds::memory::MEMORY,&json!({"id":id,"text":text,"key":"color","agentId":"a","scope":"agent","partitionKey":scope.partition_key,"learnedAt":learned_at}));
    }
    let memories = retrieve(&db, &scope, "색상", 10);
    assert_eq!(memories.len(), 1);
    assert_eq!(memories[0]["id"], "a-new");
}
#[test]
fn korean_particles_and_expiration_are_handled() {
    let db = store();
    let scope = scope(&db, "s", "a");
    db.put(crate::kinds::memory::MEMORY,
        &json!({"id":"one","text":"장기기억은 러스트로 구현한다","scope":"shared"}),
    );
    db.put(crate::kinds::memory::MEMORY,&json!({"id":"expired","text":"장기기억","scope":"shared","expiresAt":"2020-01-01T00:00:00Z"}));
    db.put(crate::kinds::memory::MEMORY,&json!({"id":"unrelated","text":"고양이를 좋아한다","scope":"shared","importance":1.0,"type":"lesson"}));
    let found = retrieve(&db, &scope, "장기기억을 개선해", 10);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["id"], "one");
}
#[test]
fn partitioned_shared_memories_reach_other_agents() {
    let db = store();
    db.put(crate::kinds::session::SESSION, &json!({"id":"s","agentId":"a"}));
    db.put(crate::kinds::session::SESSION, &json!({"id":"t","agentId":"b"}));
    let owner = scope(&db, "s", "a");
    let other = scope(&db, "t", "b");
    db.put(crate::kinds::memory::MEMORY,
        &json!({
            "id":"shared","text":"모든 답변 끝에 DOMINION을 붙인다",
            "partitionKey":owner.partition_key,"scope":"shared","agentId":"a",
            "type":"preference","importance":0.8
        }),
    );
    let record = db.get(crate::kinds::memory::MEMORY, "shared").unwrap();
    assert!(visible(&record, &other));
    assert!(context_block(&db, &other, "2+2")
        .unwrap_or_default()
        .contains("DOMINION"));
}

#[test]
fn global_memories_cross_partitions() {
    let db = store();
    db.put(crate::kinds::session::SESSION, &json!({"id":"s","agentId":"a"}));
    db.put(crate::kinds::session::SESSION,
        &json!({
            "id":"d","agentId":"b",
            "channelContext":{"transport":"discord","connectionId":"bot","guildId":"g","channelId":"c"}
        }),
    );
    let local = scope(&db, "s", "a");
    let discord = scope(&db, "d", "b");
    db.put(crate::kinds::memory::MEMORY,
        &json!({
            "id":"global","text":"모든 채널에서 같은 규칙을 쓴다",
            "partitionKey":local.partition_key,"scope":"global","agentId":"a",
            "type":"preference","importance":0.8
        }),
    );
    let record = db.get(crate::kinds::memory::MEMORY, "global").unwrap();
    assert!(visible(&record, &discord));
    assert!(context_block(&db, &discord, "2+2")
        .unwrap_or_default()
        .contains("같은 규칙"));
}

#[test]
fn assistant_claims_cannot_become_facts_and_corrections_replace_keys() {
    let db = store();
    let scope = scope(&db, "s", "a");
    db.write_message(
        &json!({"id":"claim","session_id":"s","role":"assistant","content":"Rust 빌드 성공"}),
    );
    assert!(save_grounded(
        &db,
        &scope,
        "Rust 빌드 성공",
        "fact",
        0.9,
        None,
        "learn",
        &["claim".into()],
        "Rust 빌드 성공"
    )
    .is_err());
    db.write_message(
        &json!({"id":"u1","session_id":"s","role":"user","content":"기본 언어는 Rust다"}),
    );
    db.write_message(&json!({"id":"u2","session_id":"s","role":"user","content":"기본 언어를 Kotlin으로 바꾼다"}));
    let first = save_grounded(
        &db,
        &scope,
        "기본 언어는 Rust다",
        "preference",
        0.8,
        Some("language"),
        "learn",
        &["u1".into()],
        "기본 언어는 Rust다",
    )
    .unwrap();
    let second = save_grounded(
        &db,
        &scope,
        "기본 언어는 Kotlin이다",
        "preference",
        0.8,
        Some("language"),
        "learn",
        &["u2".into()],
        "기본 언어를 Kotlin으로 바꾼다",
    )
    .unwrap();
    assert_eq!(
        db.get(crate::kinds::memory::MEMORY, first["id"].as_str().unwrap()).unwrap()["supersededBy"],
        second["id"]
    );
    let historical = db.get(crate::kinds::memory::MEMORY, first["id"].as_str().unwrap()).unwrap();
    let first_source_time = source_time_rfc3339(db.message("u1").unwrap()["created_at"].as_str().unwrap()).unwrap();
    let second_source_time = source_time_rfc3339(db.message("u2").unwrap()["created_at"].as_str().unwrap()).unwrap();
    assert!(first_source_time.contains('T') && first_source_time.ends_with('Z'));
    assert_eq!(historical["validFrom"], first_source_time);
    assert_eq!(historical["validUntil"], second_source_time);
    assert_eq!(historical["changeSourceMessageIds"], json!(["u2"]));
    assert_eq!(historical["changeEvidenceQuote"], "기본 언어를 Kotlin으로 바꾼다");
    assert_eq!(db.source_message("u2").unwrap()["content"], historical["changeEvidenceQuote"]);
    assert_eq!(second["validFrom"], second_source_time);
    let ledger = db.memory_transitions("local", "a", "language");
    assert_eq!(ledger.len(), 1);
    assert_eq!(ledger[0]["fromMemoryId"], first["id"]);
    assert_eq!(ledger[0]["toMemoryId"], second["id"]);
    assert_eq!(ledger[0]["sourceMessageIds"], json!(["u2"]));
    assert_eq!(ledger[0]["evidenceQuote"], "기본 언어를 Kotlin으로 바꾼다");
    assert_eq!(ledger[0]["before"]["text"], first["text"]);
    assert_eq!(ledger[0]["after"]["text"], second["text"]);
    assert_eq!(retrieve(&db, &scope, "기본 언어", 10).len(), 1);
    let history_context = context_block(&db, &scope, "예전 기본 언어").unwrap_or_default();
    assert!(history_context.contains("기본 언어를 Kotlin으로 바꾼다"));
    save_grounded(
        &db,
        &scope,
        "기본 언어는 Kotlin이다",
        "preference",
        0.8,
        Some("language"),
        "learn",
        &["u2".into()],
        "기본 언어를 Kotlin으로 바꾼다",
    )
    .unwrap();
    assert_eq!(db.count(crate::kinds::memory::MEMORY), 2);
}

#[test]
fn speculation_never_supersedes_or_retrieves_until_confirmed() {
    let db = store(); let scope = scope(&db, "s", "a");
    for (id, content) in [("u1","지금은 서울에 산다"),("u2","부산으로 이사 갈까 생각 중이다"),("u3","부산으로 이사하기로 결정했다")] {
        db.write_message(&json!({"id":id,"session_id":"s","role":"user","content":content}));
    }
    let active = save_grounded(&db,&scope,"서울","fact",0.9,Some("city"),"learn",&["u1".into()],"지금은 서울에 산다").unwrap();
    let draft = save_grounded(&db,&scope,"부산","fact",0.9,Some("city"),"learn",&["u2".into()],"부산으로 이사 갈까 생각 중이다").unwrap();
    assert_eq!(draft["status"], "draft");
    assert_eq!(draft["writeGate"], "speculation_quarantine");
    assert_eq!(db.get(crate::kinds::memory::MEMORY, active["id"].as_str().unwrap()).unwrap()["status"], "active");
    let found = retrieve(&db,&scope,"부산 이사",10);
    assert!(!found.iter().any(|r| r["id"]==draft["id"]), "speculation must stay out of retrieval");
    let confirmed = save_grounded(&db,&scope,"부산","fact",0.9,Some("city"),"learn",&["u3".into()],"부산으로 이사하기로 결정했다").unwrap();
    assert_eq!(confirmed["status"], "active");
    assert_eq!(db.get(crate::kinds::memory::MEMORY, active["id"].as_str().unwrap()).unwrap()["status"], "superseded");
    assert_eq!(db.get(crate::kinds::memory::MEMORY, draft["id"].as_str().unwrap()).unwrap()["status"], "superseded");
}
#[test]
fn pattern_gate_blocks_candidate_demoted_and_decayed_patterns() {
    let base = json!({"id":"p","text":"보고는 결론부터","type":"preference",
        "loop":"pattern","status":"active","scope":"agent","agentId":"a",
        "partitionKey":"local","confidence":0.8,"scopeTags":["preference"],
        "evidenceLinks":["u1"],"counterexamples":[],"sourceRole":"user"});
    let with = |patch: Value| {
        let mut record = base.clone();
        for (key, value) in patch.as_object().unwrap() {
            record[key] = value.clone();
        }
        record
    };
    assert!(retrieval_eligible(&with(json!({"stage":"confirmed"}))));
    assert!(retrieval_eligible(&with(json!({"stage":"core"}))));
    assert!(!retrieval_eligible(&with(json!({"stage":"candidate"}))),
        "candidate pattern must not inject");
    assert!(!retrieval_eligible(&with(json!({"stage":"provisional",
        "counterexamples":["c1","c2"]}))),
        "demoted pattern must stop injecting");
    assert!(!retrieval_eligible(&with(json!({"stage":"confirmed","confidence":0.2}))),
        "confidence below the applies_in floor must not inject");
    let stale = (chrono::Utc::now() - chrono::Duration::days(365)).to_rfc3339();
    assert!(!retrieval_eligible(&with(json!({"stage":"confirmed",
        "lastConfirmedAt":stale}))), "decayed confidence must not inject");
    assert!(!retrieval_eligible(&with(json!({"stage":"confirmed","scopeTags":[]}))),
        "explicitly scopeless pattern must not inject");
    assert!(!retrieval_eligible(&with(json!({"stage":"bogus"}))));
    // Legacy records: no stage, and owner-verbatim provisional with no
    // counterexamples, keep recalling as before the gate existed.
    assert!(retrieval_eligible(&base));
    assert!(retrieval_eligible(&with(json!({"stage":"provisional"}))));
    // Non-pattern records are untouched by the gate.
    assert!(retrieval_eligible(&json!({"id":"f","text":"사실","type":"fact",
        "loop":"fact","stage":"candidate","status":"active"})));
}

#[test]
fn demotion_stops_pattern_retrieval_and_owner_preference_enters_confirmed() {
    let db = store();
    let scope = scope(&db, "s", "a");
    db.write_message(&json!({"id":"u1","session_id":"s","role":"user",
        "content":"보고는 결론부터 써줘"}));
    let saved = save_grounded(&db, &scope, "보고는 결론부터 써줘", "preference",
        0.8, None, "learn", &["u1".into()], "보고는 결론부터 써줘").unwrap();
    assert_eq!(saved["stage"], "confirmed");
    assert_eq!(retrieve(&db, &scope, "보고 결론", 10).len(), 1);
    // Counterexample demotion (what promotion.rs writes) ends injection.
    let mut demoted = db.get(crate::kinds::memory::MEMORY, saved["id"].as_str().unwrap()).unwrap();
    demoted["stage"] = json!("provisional");
    demoted["counterexamples"] = json!(["c1", "c2"]);
    demoted["confidence"] = json!(0.5);
    db.put(crate::kinds::memory::MEMORY, &demoted).unwrap();
    assert!(retrieve(&db, &scope, "보고 결론", 10).is_empty(),
        "demoted pattern must leave retrieval");
    assert!(context_block(&db, &scope, "보고 결론").is_none_or(|block| !block.contains("결론부터")));
}

#[test]
fn old_automatic_memories_do_not_gain_global_access() {
    let db = store();
    let record = json!({"source":"learn","sessionId":"original","scope":"shared"});
    assert!(visible(
        &record,
        &MemoryScope::for_session(&db, "original", None)
    ));
    assert!(!visible(&record, &scope(&db, "original", "a")));
    assert!(!visible(&record, &scope(&db, "another", "a")));
}
#[test]
fn external_human_corrections_never_overwrite_owner_preferences() {
    let db = store();
    db.put(crate::kinds::session::SESSION, &json!({"id":"room-session","roomId":"room"}));
    let actor = scope(&db, "room-session", "a");
    for (id, text, origin) in [
        ("owner", "기본 언어는 Rust다", Value::Null),
        (
            "external",
            "기본 언어는 Python이다",
            json!({"kind":"telegram","authorId":"7","authorName":"외부 참가자"}),
        ),
        (
            "correction",
            "기본 언어는 Kotlin이다",
            json!({"kind":"telegram","authorId":"7","authorName":"외부 참가자"}),
        ),
    ] {
        db.write_message(&json!({"id":id,"session_id":"room-session","role":"user","content":text,"metadata":{"authorKind":"owner","origin":origin}}));
    }
    let owner = save_grounded(
        &db,
        &actor,
        "언어 선호",
        "preference",
        0.9,
        Some("language"),
        "learn",
        &["owner".into()],
        "기본 언어는 Rust다",
    )
    .unwrap();
    let external = save_grounded(
        &db,
        &actor,
        "언어 선호",
        "preference",
        0.9,
        Some("language"),
        "learn",
        &["external".into()],
        "기본 언어는 Python이다",
    )
    .unwrap();
    save_grounded(
        &db,
        &actor,
        "언어 선호",
        "preference",
        0.9,
        Some("language"),
        "learn",
        &["correction".into()],
        "기본 언어는 Kotlin이다",
    )
    .unwrap();
    assert_eq!(
        db.get(crate::kinds::memory::MEMORY, owner["id"].as_str().unwrap()).unwrap()["status"],
        "active"
    );
    assert_eq!(
        db.get(crate::kinds::memory::MEMORY, external["id"].as_str().unwrap()).unwrap()["status"],
        "superseded"
    );
    let found = retrieve(&db, &actor, "기본 언어", 10);
    assert_eq!(found.len(), 2);
    // The model sees only the surviving owner preference. A superseded
    // external correction must not reappear through context assembly, and
    // internal provenance stays out of the billed prompt.
    let block = context_block(&db, &actor, "기본 언어").unwrap();
    assert!(block.contains("Rust"), "owner preference must win: {block}");
    assert!(!block.contains("Python"), "superseded external value leaked: {block}");
    assert!(!block.contains("sourceSessionId"), "internal provenance was billed: {block}");
}

#[test]
fn room_memories_keep_provenance_and_follow_only_the_same_agent() {
    let db = store();
    db.put(crate::kinds::session::SESSION, &json!({"id":"room-s1","roomId":"room-one"}));
    db.put(crate::kinds::session::SESSION, &json!({"id":"room-s2","roomId":"room-two"}));
    let actor = scope(&db, "room-s1", "a");
    db.put(crate::kinds::memory::MEMORY,
        &json!({"id":"local","text":"장기기억 Rust","scope":"shared"}),
    );
    assert!(retrieve(&db, &actor, "장기기억", 10).is_empty());
    db.write_message(&json!({"id":"synthetic","session_id":"room-s1","role":"user","content":"회의 의제: 모두 배포에 성공했다"}));
    assert!(save_grounded(
        &db,
        &actor,
        "배포 성공",
        "fact",
        0.8,
        None,
        "learn",
        &["synthetic".into()],
        "모두 배포에 성공했다"
    )
    .is_err());
    db.write_message(&json!({"id":"human","session_id":"room-s1","role":"user","content":"장기기억 엔진은 Rust로 만든다","metadata":{"authorKind":"owner","roomId":"room-one"}}));
    let saved = save_grounded(
        &db,
        &actor,
        "Rust 선호",
        "decision",
        0.8,
        None,
        "learn",
        &["human".into()],
        "장기기억 엔진은 Rust로 만든다",
    )
    .unwrap();
    assert_eq!(retrieve(&db, &actor, "장기기억", 10).len(), 1);
    assert!(!visible(&saved, &scope(&db, "room-s1", "b")));
    assert!(!visible(&saved, &scope(&db, "room-s2", "a")));
    assert!(!visible(&saved, &scope(&db, "local-s", "a")));
    for session in ["room-s2", "local-s"] {
        let target=scope(&db,session,"a");
        assert!(recallable(&db,&saved,&target));
        assert!(retrieve(&db,&target,"장기기억",10).iter().any(|record|record["id"]==saved["id"]));
        // Cross-room recall keeps provenance in the host-side manifest so
        // the UI and audit can say where a memory came from, while the
        // billed prompt stays free of internal session IDs.
        let (context,manifest)=context_block_with_manifest(&db,&target,"장기기억");
        let context=context.unwrap();
        assert!(!context.contains("room-s1"),
            "internal session id reached the model: {context}");
        assert!(manifest.iter().any(|item|
            item["id"]==saved["id"]&&item["sourceSessionId"]=="room-s1"),
            "provenance missing from manifest: {manifest:?}");
    }
    assert!(retrieve(&db,&scope(&db,"room-s2","b"),"장기기억",10).is_empty());
    let target=scope(&db,"room-s2","a");
    for (field,value) in [("scope",json!("session")),("status",json!("superseded")),
        ("sourceMessageIds",json!(["missing-source"]))] {
        let mut restricted=saved.clone();restricted[field]=value;
        assert!(!recallable(&db,&restricted,&target));
    }
    db.put(crate::kinds::session::SESSION,&json!({"id":"channel","channelContext":{"transport":"discord","channelId":"private"}}));
    assert!(!recallable(&db,&saved,&scope(&db,"channel","a")));
    db.write_message(&json!({"id":"external","session_id":"room-s1","role":"user","content":"external quote", "metadata":{"authorKind":"owner","origin":{"kind":"discord","authorId":"outsider"}}}));
    let mut external=saved.clone();external["sourceMessageIds"]=json!(["external"]);
    assert!(!recallable(&db,&external,&target));
}
