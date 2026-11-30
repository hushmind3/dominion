
    use super::*;
    #[test]
    fn semantic_cache_isolates_store_instances_and_same_text_visibility_edits() {
        let a=Store::open(std::path::Path::new(":memory:")).unwrap();
        let b=Store::open(std::path::Path::new(":memory:")).unwrap();
        let scope=MemoryScope::for_session(&a,"session",Some("agent-a"));
        let record=json!({"id":"shared-id","text":"same text","scope":"agent","agentId":"agent-a",
            "partitionKey":"local","status":"active"});
        a.put("memory",&record); b.put("memory",&record);
        let original=semantic_cache_key(&a,&scope,"query");
        assert_eq!(original,semantic_cache_key(&a.clone(),&scope,"query"));
        assert_ne!(original,semantic_cache_key(&b,&scope,"query"));
        let mut changed=record;
        changed["enabled"]=json!(false);
        a.put("memory",&changed);
        assert_ne!(original,semantic_cache_key(&a,&scope,"query"));
    }

    #[test]
    fn primed_semantic_scores_reach_synchronous_memory_context_and_invalidate_on_edit() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let scope = MemoryScope::for_session(&store, "session", Some("agent-a"));
        let record = json!({"id":"cached-semantic","text":"매주 금요일 오전 회의를 선호한다",
            "type":"lesson","importance":0.5,"scope":"agent","agentId":"agent-a",
            "partitionKey":scope.partition_key,"status":"active"});
        store.put("memory", &record);
        let key = semantic_cache_key(&store, &scope, "weekly sync time");
        semantic_cache().lock().unwrap().insert(key, HashMap::from([
            ("cached-semantic".to_string(), (0.84, "test-local-embedding"))
        ]));
        let selected = retrieve(&store, &scope, "weekly sync time", 5);
        assert_eq!(selected.first().and_then(|item|item["id"].as_str()), Some("cached-semantic"));
        assert_eq!(selected[0]["retrievalEvidence"]["relevanceMethod"], "test-local-embedding");
        let mut edited = record;
        edited["text"] = json!("상관없는 내용을 저장한다");
        store.put("memory", &edited);
        assert!(cached_semantic_scores(&store, &scope, "weekly sync time").is_none(),
            "changed memory text must invalidate the primed semantic ranking");
    }

