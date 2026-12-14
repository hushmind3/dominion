//! Room turn tests, split from rooms.rs (audit recovery) so the
//! production file carries execution only. Included from the
//! parent module; `super::*` is rooms.rs itself.

#[cfg(test)]
mod pool_tests {
    use super::super::*;
    use serde_json::json;

    #[test]
    fn participant_model_pool_is_deduplicated_and_generic() {
        let dir = std::env::temp_dir().join(format!("dominion-pool-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let state = crate::state::AppState::new(
            config,
            crate::db::Store::open(&dir.join("db.sqlite")).unwrap(),
            crate::vault::Vault::open(&dir.join("keys.json")),
        );
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"a","providerId":"p1","model":"m1"}));
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"b","providerId":"p1","model":"m1"}));
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"c","providerId":"p2","model":"m2"}));
        let pool = model_pool(&state, &json!({"agentIds":["a","b","c"]}));
        assert_eq!(pool, vec![("p1".into(),"m1".into(),None),("p2".into(),"m2".into(),None)]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn explicit_room_models_override_agent_defaults() {
        let dir = std::env::temp_dir().join(format!("dominion-pool-explicit-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let state = crate::state::AppState::new(
            config,
            crate::db::Store::open(&dir.join("db.sqlite")).unwrap(),
            crate::vault::Vault::open(&dir.join("keys.json")),
        );
        state.store.put(crate::kinds::provider::PROVIDER, &json!({"id":"cloud","kind":"openai","baseUrl":"https://api.example.com/v1"}));
        state.store.put(crate::kinds::provider::PROVIDER, &json!({"id":"local","kind":"ollama","baseUrl":"http://127.0.0.1:11434/v1"}));
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"a","providerId":"cloud","model":"agent-default"}));
        let room = json!({
            "agentIds":["a"],
            "models":[
                {"providerId":"cloud","model":"picked-fast","reasoningEffort":"low"},
                {"providerId":"cloud","model":"picked-fast"},
                {"providerId":"local","model":"picked-local"}
            ]
        });
        let pool = model_pool(&state, &room);
        assert_eq!(
            pool,
            vec![
                ("cloud".into(), "picked-fast".into(), Some("low".into())),
                ("local".into(), "picked-local".into(), None)
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_disabled_room_provider_falls_back_to_participant_models() {
        let dir = std::env::temp_dir().join(format!("dominion-pool-off-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let state = crate::state::AppState::new(
            config,
            crate::db::Store::open(&dir.join("db.sqlite")).unwrap(),
            crate::vault::Vault::open(&dir.join("keys.json")),
        );
        state.store.put(crate::kinds::provider::PROVIDER, &json!({"id":"cloud","kind":"openai","baseUrl":"https://api.example.com/v1"}));
        state.store.put(crate::kinds::provider::PROVIDER, &json!({"id":"off","kind":"openai","baseUrl":"https://off.example.com/v1","enabled":false}));
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"a","providerId":"cloud","model":"agent-model"}));
        let room = json!({
            "agentIds":["a"],
            "models":[
                {"providerId":"off","model":"dead-route"},
                {"providerId":"cloud","model":"picked"}
            ]
        });
        let pool = model_pool(&state, &room);
        assert_eq!(pool, vec![("cloud".into(), "picked".into(), None)]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn participant_model_pool_keeps_local_and_cloud_routes() {
        let dir = std::env::temp_dir().join(format!("dominion-pool-local-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let state = crate::state::AppState::new(
            config,
            crate::db::Store::open(&dir.join("db.sqlite")).unwrap(),
            crate::vault::Vault::open(&dir.join("keys.json")),
        );
        state.store.put(crate::kinds::provider::PROVIDER, &json!({"id":"local","kind":"mlx","local":true,"baseUrl":"http://127.0.0.1:1234/v1"}));
        state.store.put(crate::kinds::provider::PROVIDER, &json!({"id":"cloud","kind":"openai","baseUrl":"https://api.example.com/v1"}));
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"a","providerId":"local","model":"mlx-7b"}));
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"b","providerId":"cloud","model":"free-model"}));
        let pool = model_pool(&state, &json!({"agentIds":["a","b"]}));
        assert_eq!(
            pool,
            vec![
                ("local".into(), "mlx-7b".into(), None),
                ("cloud".into(), "free-model".into(), None)
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use std::{
        path::PathBuf,
        sync::{Arc, Mutex},
    };

    fn test_state() -> (AppState, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("dominion-shared-room-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let store = crate::db::Store::open(&config.db_path()).unwrap();
        let vault = crate::vault::Vault::open(&config.key_path());
        let state = AppState::new(config, store, vault);
        for (id, name) in [("a", "가람"), ("b", "나루"), ("c", "다온")] {
            state.store.put(crate::kinds::agent::AGENT,
                &json!({"id":id,"name":name,"providerId":"p","model":"test"}),
            );
        }
        state.store.put(crate::kinds::room::ROOM,&json!({"id":"r","name":"우리 대화방","agentIds":["a","b","c"],"routingMode":"discussion","rounds":1,"maxTurns":6,"toolsEnabled":false,"autoLearning":false}));
        (state, dir)
    }
    fn room(state: &AppState) -> Value {
        state.store.get(crate::kinds::room::ROOM, "r").unwrap()
    }

    #[test]
    fn natural_language_vocative_targets_only_the_named_agent() {
        let (state, dir) = test_state();
        for (id, name) in [("s", "샤르티아"), ("a", "아인즈"), ("b", "알베도")] {
            state
                .store
                .put(crate::kinds::agent::AGENT, &json!({"id":id,"name":name}));
        }
        let roster = vec!["s".to_string(), "a".to_string(), "b".to_string()];
        assert_eq!(
            mentioned_agents(&state, &roster, "샤르티아야 니가 결과를 가져와봐라").unwrap(),
            vec!["s".to_string()]
        );
        assert_eq!(
            mentioned_agents(&state, &roster, "샤르티아에게 시켜").unwrap(),
            vec!["s".to_string()]
        );
        assert_eq!(
            mentioned_agents(&state, &roster, "아인즈와 알베도가 확인해").unwrap(),
            vec!["a".to_string(), "b".to_string()]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn quoted_or_explanatory_names_never_route_an_entire_room_to_one_agent(){
        let (state,dir)=test_state();
        for (id,name) in [("s","샤르티아"),("a","아인즈"),("b","알베도")] {
            state.store.put(crate::kinds::agent::AGENT,&json!({"id":id,"name":name})).unwrap();
        }
        let roster=vec!["s".to_string(),"a".to_string(),"b".to_string()];
        for prompt in [
            "예시 문장에 '샤르티아'라고 썼습니다. 모두 자기 숫자를 말하세요.",
            "예시: \"샤르티아\"는 과거에 말한 숫자를 기억합니다.",
            "참고 자료에는 ‘샤르티아’라는 이름이 있습니다.",
            "예시 문장에 샤르티아 이름을 넣었습니다. 모두 답하세요.",
            "앞선 답변에서는 샤르티아가 이미 말했습니다. 다시 전원이 답하세요.",
        ] {
            assert!(mentioned_agents(&state,&roster,prompt).unwrap().is_empty(),
                "quoted/example participant name must not silence others: {prompt}");
        }
        assert_eq!(mentioned_agents(&state,&roster,"샤르티아야 숫자 말해봐").unwrap(),
            vec!["s"]);
        assert_eq!(mentioned_agents(&state,&roster,"아인즈와 알베도가 검토해").unwrap(),
            vec!["a","b"]);
        assert_eq!(mentioned_agents(&state,&roster,"예시 이름은 '@샤르티아'이고 @아인즈 답해").unwrap(),
            vec!["a"]);
        drop(state);let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn room_evidence_count_includes_completed_tool_operations() {
        let (state, dir) = test_state();
        state
            .store
            .put(crate::kinds::execution::EXECUTION, &json!({"id":"run-1","sessionId":"s","agentId":"a"}));
        state.store.put(crate::kinds::execution::EXECUTION_OPERATION,
            &json!({"id":"op-ok","runId":"run-1","tool":"workspace_list","status":"completed"}),
        );
        state.store.put(crate::kinds::execution::EXECUTION_OPERATION,
            &json!({"id":"op-fail","runId":"run-1","tool":"workspace_write","status":"failed"}),
        );
        assert_eq!(
            message_evidence_count(&state, &json!({"metadata":{"executionId":"run-1"}})),
            1
        );
        assert_eq!(
            message_evidence_count(
                &state,
                &json!({"metadata":{"evidence":[{"id":"e1"},{"id":"e2"}]}})
            ),
            2
        );
        assert_eq!(
            message_evidence_count(
                &state,
                &json!({"metadata":{"executionId":"run-1","evidence":[{"id":"e1"}]}})
            ),
            2
        );
        let _ = std::fs::remove_dir_all(dir);
    }
    fn save_owner_job(state: &AppState, id: &str, text: &str) -> Value {
        let session = ensure_room_session(state, "r").unwrap();
        let sid = session["id"].as_str().unwrap();
        let message=state.store.write_message(&json!({"id":format!("{id}:owner"),"session_id":sid,"role":"user","content":text,"metadata":{"authorKind":"owner","roomId":"r"}})).unwrap();
        state.store.put(crate::kinds::job::JOB,&json!({"id":id,"kind":"room","status":"running","input":{"roomId":"r","sessionId":sid,"messageId":message["id"],"sourceMessageId":message["id"],"input":text,"generation":state.cancellation_generation(sid),"roomSnapshot":room(state),"explicitAgentIds":false}})).unwrap()
    }
    type Callback = Arc<dyn Fn(usize, &Value) + Send + Sync>;
    async fn provider(
        state: &AppState,
        deltas: Vec<Value>,
        callback: Option<Callback>,
    ) -> (tokio::task::JoinHandle<()>, Arc<Mutex<Vec<Value>>>) {
        use axum::{extract::State, routing::post, Json, Router};
        #[derive(Clone)]
        struct Mock {
            deltas: Arc<Vec<Value>>,
            bodies: Arc<Mutex<Vec<Value>>>,
            callback: Option<Callback>,
        }
        async fn handle(
            State(mock): State<Mock>,
            Json(body): Json<Value>,
        ) -> ([(&'static str, &'static str); 1], String) {
            let index = {
                let mut bodies = mock.bodies.lock().unwrap();
                let index = bodies.len();
                bodies.push(body.clone());
                index
            };
            if let Some(callback) = &mock.callback {
                callback(index, &body);
            }
            let delta = mock
                .deltas
                .get(index)
                .cloned()
                .unwrap_or(json!({"content":"좋아, 주인 이야기를 기다릴게."}));
            let stream = format!(
                "data: {}\n\ndata: [DONE]\n\n",
                json!({"choices":[{"delta":delta}]})
            );
            ([("content-type", "text/event-stream")], stream)
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        state.store.put(crate::kinds::provider::PROVIDER,&json!({"id":"p","name":"mock","baseUrl":format!("http://127.0.0.1:{port}/v1"),"model":"test","enabled":true,"toolMode":"native"}));
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let router = Router::new()
            .route("/v1/chat/completions", post(handle))
            .with_state(Mock {
                deltas: Arc::new(deltas),
                bodies: bodies.clone(),
                callback,
            });
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        (server, bodies)
    }
    fn text_delta(text: &str) -> Value {
        json!({"content":text})
    }
    fn run_context(state: &AppState, id: &str) -> JobContext {
        JobContext::new(state.clone(), id.to_string())
    }

    #[test]
    fn room_session_is_stable_and_cannot_adopt_private_or_other_room_chat() {
        let (state, dir) = test_state();
        let first = ensure_room_session(&state, "r").unwrap();
        let second = ensure_room_session(&state, "r").unwrap();
        assert_eq!(first["id"], second["id"]);
        assert_eq!(state.store.count(crate::kinds::session::SESSION), 1);
        state
            .store
            .put(crate::kinds::session::SESSION, &json!({"id":"private","title":"private"}));
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"sessionId":"private"}),
        );
        assert!(ensure_room_session(&state, "r").is_err());
        state
            .store
            .put(crate::kinds::session::SESSION, &json!({"id":"other-room","roomId":"other"}));
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"sessionId":"other-room"}),
        );
        assert!(ensure_room_session(&state, "r").is_err());
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn short_casual_requests_use_a_small_speaker_window() {
        let (state, dir) = test_state();
        for (id, name) in [("d", "라온"), ("e", "마루")] {
            state.store.put(crate::kinds::agent::AGENT,
                &json!({"id":id,"name":name,"providerId":"p","model":"test"}),
            );
        }
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"agentIds":["a","b","c","d","e"],"maxTurns":0}),
        );
        let config = room(&state);
        let casual = plan_speakers(&state, &config, "안녕", None).unwrap();
        assert_eq!(casual.len(), 2);
        assert!(casual.contains(&"a".to_string()));
        let everyone = plan_speakers(&state, &config, "다 같이 얘기하자", None).unwrap();
        assert_eq!(everyone, vec!["a", "b", "c", "d", "e"]);
        let mentioned = plan_speakers(&state, &config, "@나루 답해", None).unwrap();
        assert_eq!(mentioned, vec!["b"]);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn disconnected_participant_sits_silent_without_poisoning_the_room() {
        let (state, dir) = test_state();
        // Summoned external assistant, not connected yet.
        state.store.put(crate::kinds::agent::AGENT,
            &json!({"id":"ext","name":"피클","enabled":false,
                    "externalAssistant":{"id":"pickle","status":"needs_login"}}));
        state.store.patch_if(crate::kinds::room::ROOM, "r", "id",
            &json!("r"), &json!({"agentIds":["a","ext"]}));
        let config = room(&state);
        // The connected speaker still talks; the disconnected one
        // is never selected, even when mentioned or explicit.
        assert_eq!(plan_speakers(&state, &config, "안녕", None).unwrap(),
            vec!["a"]);
        assert!(plan_speakers(&state, &config, "@피클 답해", None)
            .map(|v| !v.contains(&"ext".to_string())).unwrap_or(true));
        assert!(plan_speakers(&state, &config, "안녕",
            Some(&json!(["ext"]))).is_err());
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pool_slots_are_stable_and_distinct_for_participants() {
        let roster = vec!["a".to_string(), "b".to_string()];
        assert_eq!(pool_slot(&roster, "a", 2), 0);
        assert_eq!(pool_slot(&roster, "b", 2), 1);
        assert_eq!(pool_slot(&roster, "a", 2), pool_slot(&roster, "a", 2));
    }

    #[test]
    fn routing_modes_respect_owner_selection_ids_and_real_mentions() {
        let (state, dir) = test_state();
        let mut config = room(&state);
        assert_eq!(
            plan_speakers(&state, &config, "@나루 너부터", None).unwrap(),
            vec!["b"]
        );
        config["routingMode"] = json!("round_robin");
        config["nextSpeakerIndex"] = json!(2);
        assert_eq!(
            plan_speakers(&state, &config, "안녕", None).unwrap(),
            vec!["c"]
        );
        config["routingMode"] = json!("mentioned");
        assert!(plan_speakers(&state, &config, "안녕", None)
            .unwrap()
            .is_empty());
        assert_eq!(
            plan_speakers(&state, &config, "@b 그리고 @가람", None).unwrap(),
            vec!["b", "a"]
        );
        assert_eq!(
            plan_speakers(&state, &config, "안녕", Some(&json!(["c", "c", "a"]))).unwrap(),
            vec!["c", "a"]
        );
        assert!(plan_speakers(&state, &config, "안녕", Some(&json!(["outsider"]))).is_err());
        assert!(plan_speakers(
            &state,
            &config,
            "예시 `@가람`\n> @나루\n```text\n@다온\n```\nmail@b @가람이야",
            None
        )
        .unwrap()
        .is_empty());
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn shared_conversation_stores_owner_once_and_every_agent_sees_previous_peers() {
        let (state, dir) = test_state();
        let (server, bodies) = provider(
            &state,
            vec![
                text_delta("첫 번째 관점"),
                text_delta("첫 번째 의견에 답할게"),
                text_delta("둘의 의견을 보고 내 생각"),
            ],
            None,
        )
        .await;
        let job = save_owner_job(&state, "j", "다 같이 오늘 편하게 얘기하자");
        let context = run_context(&state, "j");
        let result = run(&context, &job).await.unwrap();
        assert_eq!(result["status"], "completed");
        assert_eq!(result["turns"], 3);
        let messages = state.store.messages("room:r");
        assert_eq!(
            messages
                .iter()
                .filter(|message| message["role"] == "user")
                .count(),
            1
        );
        let speakers = messages
            .iter()
            .filter(|message| message["role"] == "assistant")
            .map(|message| message["agent_id"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(speakers, vec!["a", "b", "c"]);
        let requests = bodies.lock().unwrap();
        assert_eq!(requests.len(), 3);
        for body in requests.iter() {
            assert_eq!(
                body["messages"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|message| message["role"] == "user"
                        && message["content"]
                            .as_str()
                            .is_some_and(|content| content.ends_with("오늘 편하게 얘기하자")))
                    .count(),
                1
            );
        }
        assert!(requests[1]["messages"].to_string().contains("첫 번째 관점"));
        assert!(requests[2]["messages"].to_string().contains("첫 번째 관점"));
        assert!(requests[2]["messages"]
            .to_string()
            .contains("첫 번째 의견에 답할게"));
        assert_eq!(
            state.store.get(crate::kinds::job::JOB, "j").unwrap()["roomState"]["inFlight"],
            false
        );
        drop(requests);
        server.abort();
        drop(context);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn mentioned_agents_can_reply_to_each_other_without_fabricated_owner_turns() {
        let (state, dir) = test_state();
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"routingMode":"mentioned","maxTurns":5}),
        );
        let (server, _) = provider(
            &state,
            vec![
                text_delta("@나루 너는 어때?"),
                text_delta("@다온 같이 얘기해보자"),
                text_delta("내 생각은 이래"),
            ],
            None,
        )
        .await;
        let job = save_owner_job(&state, "j", "@가람 오늘 어땠어?");
        let result = run(&run_context(&state, "j"), &job).await.unwrap();
        assert_eq!(result["turns"], 3);
        // Each participant receives an independent durable source cursor.
        for id in ["a","b","c"] {
            let cursor=state.store.room_agent_read("r","room:r",id)
                .unwrap().expect("completed speaker must advance its cursor");
            assert_eq!(cursor["sourceMessageId"],"j:owner");
            let reply=state.store.message(cursor["replyMessageId"].as_str().unwrap())
                .expect("cursor reply must exist in committed transcript");
            assert_eq!(reply["agent_id"],id);
            assert_eq!(reply["metadata"]["replyToMessageId"],"j:owner");
        }
        assert_eq!(
            result["outputs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|output| output[crate::fields::identity::AGENT_ID].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["a", "b", "c"]
        );
        assert_eq!(
            state
                .store
                .messages("room:r")
                .iter()
                .filter(|message| message["role"] == "user")
                .count(),
            1
        );
        server.abort();
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn an_explicit_turn_cap_keeps_all_room_speakers() {
        let (state, dir) = test_state();
        let mut ids = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        for index in 4..=9 {
            let id = format!("a{index}");
            state.store.put(crate::kinds::agent::AGENT,
                &json!({"id":id,"name":format!("참가자{index}"),"providerId":"p","model":"test"}),
            );
            ids.push(id);
        }
        let mut room = json!({
            "id":"r","agentIds":ids,"routingMode":"discussion","rounds":1,"maxTurns":9
        });
        assert_eq!(speaker_window(&state, &room, "다시 인사해봐", &ids).len(), 9);
        assert_eq!(speaker_window(&state, &room, "나머지도 말해라", &ids).len(), 9);
        room["maxTurns"] = json!(0);
        assert_eq!(speaker_window(&state, &room, "짧게 말해", &ids).len(), 2);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn discussion_follows_mentions_and_leaves_others_silent() {
        let (state, dir) = test_state();
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"routingMode":"discussion","rounds":1,"maxTurns":3}),
        );
        let (server, bodies) = provider(&state, vec![text_delta("내 생각은 이래")], None).await;
        let job = save_owner_job(&state, "mention-cohort", "@나루 오늘 어땠어?");
        let result = run(&run_context(&state, "mention-cohort"), &job).await.unwrap();
        assert_eq!(result["turns"], 1);
        assert_eq!(result["outputs"][0][crate::fields::identity::AGENT_ID], "b");
        assert_eq!(bodies.lock().unwrap().len(), 1);
        server.abort();
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn pass_marker_is_silence_and_does_not_store_a_message() {
        let (state, dir) = test_state();
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"routingMode":"discussion","rounds":1,"maxTurns":2}),
        );
        let (server, bodies) = provider(
            &state,
            vec![text_delta("(pass)"), text_delta("나는 말할게")],
            None,
        )
        .await;
        let job = save_owner_job(&state, "pass-silence", "둘이 얘기해봐");
        let result = run(&run_context(&state, "pass-silence"), &job).await.unwrap();
        assert_eq!(result["turns"], 1);
        let speakers = result["outputs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|output| output[crate::fields::identity::AGENT_ID].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(speakers, vec!["b"]);
        assert_eq!(bodies.lock().unwrap().len(), 2);
        server.abort();
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn utterance_cap_silences_the_capped_agent_without_a_model_call() {
        let (state, dir) = test_state();
        state.store
            .put(crate::kinds::agent::AGENT,
                &json!({"id":"a","name":"가람","providerId":"p","model":"test","maxUtterances":1}),
            )
            .unwrap();
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"routingMode":"discussion","rounds":2,"maxTurns":6}),
        );
        let (server, bodies) = provider(
            &state,
            vec![
                text_delta("첫 발언"),
                text_delta("둘째"),
                text_delta("셋째"),
                text_delta("넷째"),
                text_delta("다섯째"),
            ],
            None,
        )
        .await;
        let job = save_owner_job(&state, "utterance-cap", "다들 얘기해봐");
        let result = run(&run_context(&state, "utterance-cap"), &job).await.unwrap();
        // a speaks once (cap), then the second round's a-slot is a silent skip:
        // no model call is spent on a capped speaker.
        let speakers = result["outputs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|output| output[crate::fields::identity::AGENT_ID].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(speakers, vec!["a", "b", "c", "b", "c"]);
        assert_eq!(result["turns"], 5);
        assert_eq!(bodies.lock().unwrap().len(), 5);
        server.abort();
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn peer_loops_are_bounded_and_owner_interjection_yields_at_boundary() {
        let (state, dir) = test_state();
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"routingMode":"mentioned","maxTurns":3}),
        );
        let (server, _) = provider(
            &state,
            vec![
                text_delta("@나루 말해줘"),
                text_delta("@가람 너도"),
                text_delta("@나루 다시"),
            ],
            None,
        )
        .await;
        let job = save_owner_job(&state, "loop", "@가람 얘기해봐");
        let result = run(&run_context(&state, "loop"), &job).await.unwrap();
        assert_eq!(result["turns"], 3);
        assert_eq!(result["pauseReason"], "turn_limit");
        server.abort();
        // The one-shot owner interjection must release its DB clone after
        // firing, even if Axum keeps the HTTP connection task alive.
        let state_clone = Arc::new(Mutex::new(Some(state.clone())));
        let callback: Callback = Arc::new(move |index, _| {
            if index == 0 {
                let state_clone = state_clone.lock().unwrap().take().unwrap();
                state_clone.store.write_message(&json!({"id":"new-owner","session_id":"room:r","role":"user","content":"잠깐, 새 주제로 바꿔","metadata":{"authorKind":"owner","roomId":"r"}}));
            }
        });
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"routingMode":"discussion","maxTurns":6}),
        );
        let (server, _) = provider(&state, vec![text_delta("알겠어")], Some(callback)).await;
        let job = save_owner_job(&state, "interject", "이번 주제에 대해 얘기하자");
        let result = run(&run_context(&state, "interject"), &job).await.unwrap();
        assert_eq!(result["turns"], 1);
        assert_eq!(result["yieldedToMessageId"], "new-owner");
        server.abort();
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn stopped_generation_and_uncertain_turns_never_replay() {
        let (state, dir) = test_state();
        let job = save_owner_job(&state, "j", "얘기하자");
        state.cancel_session("room:r");
        let result = run(&run_context(&state, "j"), &job).await.unwrap();
        assert_eq!(result["status"], "cancelled");
        assert_eq!(state.store.count(crate::kinds::execution::EXECUTION), 0);
        let job=state.store.put(crate::kinds::job::JOB,&json!({"id":"uncertain","status":"running","input":{"roomId":"r"},"roomState":{"sessionId":"room:r","inFlight":true}})).unwrap();
        let result = run(&run_context(&state, "uncertain"), &job).await.unwrap();
        assert_eq!(result["status"], "needs_review");
        assert_eq!(state.store.count(crate::kinds::execution::EXECUTION), 0);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn opted_in_owner_command_executes_real_tools_with_frozen_policy_and_evidence() {
        let (state, dir) = test_state();
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"agentIds":["a"],"maxTurns":1,"toolsEnabled":true,"contextBudgetTokens":1}),
        );
        state
            .store
            .put(crate::kinds::policy::POLICY, &json!({"id":"default","autoApproveAll":true}));
        let tool = json!({"tool_calls":[{"index":0,"id":"write-proof","type":"function","function":{"name":"workspace_write","arguments":json!({"path":"owner-proof.txt","content":"executed by Rust"}).to_string()}}]});
        let (server, bodies) = provider(
            &state,
            vec![tool, text_delta("파일을 실제로 저장했어")],
            None,
        )
        .await;
        let job = save_owner_job(
            &state,
            "tools",
            "내 컴퓨터에 owner-proof.txt 파일을 만들어줘",
        );
        // A queued message keeps the permission snapshot granted by its owner;
        // later UI changes cannot silently widen this particular job's policy.
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"toolsEnabled":false}),
        );
        let result = run(&run_context(&state, "tools"), &job).await.unwrap();
        assert_eq!(result["status"], "completed");
        assert_eq!(
            std::fs::read_to_string(dir.join("owner-proof.txt")).unwrap(),
            "executed by Rust"
        );
        assert!(bodies.lock().unwrap()[0]["tools"]
            .as_array()
            .is_some_and(|tools| !tools.is_empty()));
        let operations = state.store.all(crate::kinds::execution::EXECUTION_OPERATION);
        assert_eq!(state.store.all(crate::kinds::execution::EXECUTION)[0]["contextPolicy"],"native-work-context");
        assert_eq!(operations.len(), 1);
        assert_eq!(operations[0]["status"], "completed");
        assert_eq!(operations[0]["tool"], "workspace_write");
        assert_eq!(operations[0]["arguments"]["path"], "owner-proof.txt");
        assert_eq!(
            state
                .store
                .messages("room:r")
                .iter()
                .filter(|message| message["role"] == "user")
                .count(),
            1
        );
        server.abort();
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn completed_checkpoints_and_compatibility_runs_do_not_repeat_owner_or_speakers() {
        let (state, dir) = test_state();
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"agentIds":["a"],"maxTurns":1}),
        );
        let (server, bodies) = provider(&state, vec![text_delta("안녕")], None).await;
        let job=state.store.put(crate::kinds::job::JOB,&json!({"id":"legacy","status":"running","input":{"roomId":"r","goal":"안녕","generation":0}})).unwrap();
        let context = run_context(&state, "legacy");
        let first = run(&context, &job).await.unwrap();
        assert_eq!(first["turns"], 1);
        let checkpoint = state.store.get(crate::kinds::job::JOB, "legacy").unwrap();
        let second = run(&context, &checkpoint).await.unwrap();
        assert_eq!(second["turns"], 1);
        assert_eq!(bodies.lock().unwrap().len(), 1);
        assert_eq!(
            state
                .store
                .messages("room:r")
                .iter()
                .filter(|message| message["role"] == "user")
                .count(),
            1
        );
        server.abort();
        drop(context);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn nine_participants_share_one_owner_message_and_all_speak() {
        let (state, dir) = test_state();
        let ids = (1..=9)
            .map(|index| format!("agent-{index}"))
            .collect::<Vec<_>>();
        for id in &ids {
            state.store.put(crate::kinds::agent::AGENT,
                &json!({"id":id,"name":id,"providerId":"p","model":"test"}),
            );
        }
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"agentIds":ids,"maxTurns":9}),
        );
        let deltas = (1..=9)
            .map(|index| text_delta(&format!("{index}번 참가자의 의견")))
            .collect();
        let (server, bodies) = provider(&state, deltas, None).await;
        let job = save_owner_job(&state, "nine", "다 같이 편하게 얘기해보자");
        let result = run(&run_context(&state, "nine"), &job).await.unwrap();
        assert_eq!(result["turns"], 9);
        assert!(result["outputs"].as_array().unwrap().iter().all(|output|
            output["elapsedMs"].as_u64().is_some()),
            "each persisted speaker output should contain measured latency");
        let messages = state.store.messages("room:r");
        assert_eq!(
            messages
                .iter()
                .filter(|message| message["role"] == "user")
                .count(),
            1
        );
        assert_eq!(
            messages
                .iter()
                .filter(|message| message["role"] == "assistant")
                .map(|message| message["agent_id"].as_str().unwrap().to_string())
                .collect::<Vec<_>>(),
            ids
        );
        assert_eq!(bodies.lock().unwrap().len(), 9);
        server.abort();
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn nine_participants_three_owner_turns_complete_thirty_messages_with_selective_work_context() {
        let (state, dir) = test_state();
        let ids=(1..=9).map(|index|format!("agent-{index}")).collect::<Vec<_>>();
        for id in &ids {
            state.store.put(crate::kinds::agent::AGENT,&json!({
                "id":id,"name":id,"providerId":"p","model":"test",
            })).unwrap();
        }
        state.store.patch_if(crate::kinds::room::ROOM,"r","id",&json!("r"),&json!({
            "agentIds":ids,"rounds":1,"maxTurns":9,
            "toolsEnabled":true,"autoLearning":false,
            "contextBudgetTokens":1,
        })).unwrap();
        let deltas=(0..27).map(|index|
            text_delta(&format!("SPEAKER_RESPONSE_{index:02}")))
            .collect::<Vec<_>>();
        let (server,bodies)=provider(&state,deltas,None).await;
        for turn in 0..3 {
            let id=format!("three-owner-{turn}");
            let job=save_owner_job(&state,&id,
                &format!("파일 결과에 대해 각자 의견을 말해주세요. 라운드 {turn}"));
            let result=run(&run_context(&state,&id),&job).await.unwrap();
            assert_eq!(result["status"],"completed","round {turn}: {result}");
            assert_eq!(result["turns"],9,"round {turn}: {result}");
            let unique=result["outputs"].as_array().unwrap().iter()
                .filter_map(|item|item[crate::fields::identity::AGENT_ID].as_str())
                .collect::<HashSet<_>>();
            assert_eq!(unique.len(),9,"round {turn}: every agent must speak");
        }
        let transcript=state.store.messages("room:r");
        assert_eq!(transcript.len(),30,"3 owner + 27 distinct agent messages");
        assert_eq!(transcript.iter().filter(|m|m["role"]=="user").count(),3);
        assert_eq!(transcript.iter().filter(|m|m["role"]=="assistant").count(),27);
        assert_eq!(bodies.lock().unwrap().len(),27);
        let all=state.store.all(crate::kinds::execution::EXECUTION);
        assert_eq!(all.len(),27);
        assert!(all.iter().all(|run|
            run["contextPolicy"]=="native-work-context"
            && run["inputContext"]["conversationSelection"]=="room-selective-v1"
            && run["inputContext"]["selectedMessageIds"].is_array()
        ),"work tools must retain selected room history on all 27 executions");
        let bodies=bodies.lock().unwrap();
        let third_round_first=&bodies[18];
        let encoded=third_round_first.to_string();
        assert!(!encoded.contains("SPEAKER_RESPONSE_00"),
            "third owner turn must not resend unrelated first-turn peer replies");
        assert!(encoded.contains("SPEAKER_RESPONSE_09"),
            "last committed peer conversation must remain available to next owner turn");
        drop(bodies);
        server.abort();
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn discussion_mentions_cannot_starve_the_remaining_first_speakers() {
        let mut pending = VecDeque::from(vec!["c".to_string()]);
        let spoken = HashSet::from(["a".to_string(), "b".to_string()]);
        route_peers(&mut pending, &["a".to_string()], "b", 2, 6, Some(&spoken));
        assert_eq!(pending, VecDeque::from(vec!["c".to_string()]));
        route_peers(&mut pending, &["a".to_string()], "b", 2, 6, None);
        assert_eq!(
            pending,
            VecDeque::from(vec!["a".to_string(), "c".to_string()])
        );
    }
    #[test]
    fn stable_room_session_reads_do_not_publish_record_refresh_events() {
        let (state, dir) = test_state();
        let mut events = state.bus.subscribe();
        let first = ensure_room_session(&state, "r").unwrap();
        let initial = events.try_recv().unwrap();
        assert_eq!(initial["type"], "record");
        assert_eq!(initial["kind"], "room");
        let record = room(&state);
        for _ in 0..10 {
            assert_eq!(ensure_room_session(&state, "r").unwrap()["id"], first["id"]);
        }
        assert!(matches!(
            events.try_recv(),
            Err(tokio::sync::broadcast::error::TryRecvError::Empty)
        ));
        assert_eq!(room(&state), record);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn speaker_accounting_joins_only_the_owning_execution_and_marks_estimates() {
        let (state,dir)=test_state();
        state.store.put(crate::kinds::execution::EXECUTION,&json!({
            "id":"speaker-a-run","sessionId":"room:r","agentId":"a",
            "status":"completed","taskOutcome":"answered_unverified",
            "modelCalls":2,"toolCalls":1,
            "inputContext":{"personaTokens":36,"systemTokens":150,
                "sharedStateTokens":120,"memoryTokens":null,
                "historyTokens":250,"toolSchemaTokens":0,
                "totalInputTokens":556,"projectedInputTokensEstimate":540,
                "modelCallUsage":[{"completedCallIndex":1,"promptTokens":400,
                    "cachedPromptTokens":null,"newPromptTokens":null,
                    "usageExact":true},{"completedCallIndex":2,
                    "promptTokens":210,"cachedPromptTokens":80,"newPromptTokens":130,
                    "usageExact":true}],
                "providerUsageExact":true}
        })).unwrap();
        state.store.put(crate::kinds::execution::EXECUTION,&json!({
            "id":"speaker-b-run","sessionId":"room:r","agentId":"b",
            "modelCalls":9,"inputContext":{"totalInputTokens":9000}
        })).unwrap();
        let msg=json!({"id":"response-a","metadata":{
            "executionId":"speaker-a-run","usage":{
                "promptTokens":610,"completionTokens":42,
                "totalTokens":652,"cachedPromptTokens":null,
                "estimated":false,"providerId":"p","model":"m"
            }
        }});
        let accounting=speaker_model_accounting(&state,&msg);
        assert_eq!(accounting[crate::fields::identity::EXECUTION_ID],"speaker-a-run");
        assert_eq!(accounting["modelCalls"],2);
        assert_eq!(accounting["provider"]["promptTokens"],610);
        assert_eq!(accounting["estimatedInputComponents"]["total"],556);
        assert_eq!(accounting["estimatedInputComponents"]["memory"],Value::Null);
        assert_eq!(accounting["provider"]["cachedPromptTokens"],Value::Null);
        assert_eq!(accounting["modelCallUsage"][0]["newPromptTokens"],Value::Null,
            "unknown cache reads must never be converted to zero");
        assert_eq!(accounting["modelCallUsage"][1]["newPromptTokens"],130);
        assert_eq!(accounting["modelCallUsage"].as_array().unwrap().len(),2);
        assert_eq!(accounting["providerExact"],true);
        assert_eq!(speaker_model_accounting(&state,&json!({}))["available"],false);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn default_room_routing_uses_the_multiagent_roles_algorithm() {
        let (state, dir) = test_state();
        crate::engine::algorithms::seed(&state);
        for mut algorithm in state.store.all(crate::kinds::improvement::ALGORITHM) {
            if algorithm["kind"].as_str() != Some("multiagent.roles") {
                continue;
            }
            algorithm["status"] = json!(if algorithm["implementation"].as_str()
                == Some("mentioned") { "active" } else { "disabled" });
            state.store.put(crate::kinds::improvement::ALGORITHM, &algorithm);
        }
        let room = json!({"agentIds":["a","b","c"]});
        assert_eq!(routing_mode(&state, &room).unwrap(), "mentioned");
        let explicit = json!({"agentIds":["a","b","c"],"routingMode":"round_robin"});
        assert_eq!(routing_mode(&state, &explicit).unwrap(), "round_robin");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod explicit_cohort_tests {
    #[test]fn room_defaults_cap_the_speaker_round_multiplier(){
        // 9 speakers, everyone called: old default 9x3=27 model calls per
        // owner message, new default 9x1=9. That is a 67% call reduction
        // before any caching, and the token/output ceilings bound the rest.
        let speakers=9usize;
        let old_calls=speakers*3;
        let new_calls=speakers*(super::super::DEFAULT_ROUNDS as usize);
        assert_eq!((old_calls,new_calls),(27,9));
        assert_eq!(super::super::DEFAULT_TOKEN_BUDGET,50_000);
        assert_eq!(super::super::DEFAULT_MAX_OUTPUT_TOKENS,1_024);
        assert!(super::super::DEFAULT_MAX_OUTPUT_TOKENS*8<=8_192);
    }
    #[test]fn selected_roster_survives_peer_mentions(){
        let initial=vec!["a".to_string(),"b".to_string()];
        assert_eq!(super::super::selected_discussion_cohort(true,&initial,vec!["b".into()]),initial);
        assert_eq!(super::super::selected_discussion_cohort(false,&initial,vec!["b".into()]),vec!["b".to_string()]);
    }
}

#[cfg(test)]
mod room_budget_tests {
    use super::super::RoomTurnBudget;

    fn available(budget: &RoomTurnBudget) -> u64 {
        budget.ledger.available(budget.account).unwrap()
    }
    fn settled(budget: &RoomTurnBudget) -> u64 {
        budget.ledger.settled(budget.account).unwrap()
    }

    #[test]
    fn reserve_caps_at_remaining_and_settle_releases_the_rest() {
        let mut budget = RoomTurnBudget::open(1_000).unwrap();
        // Estimate 1024 + 500 exceeds the whole budget: the hold caps at
        // what remains instead of refusing the only speaker outright.
        let hold = budget.reserve("room:r", "a", 1, 1_024, 500).unwrap();
        assert_eq!(available(&budget), 0);
        budget.settle(hold, 300).unwrap();
        assert_eq!(settled(&budget), 300);
        assert_eq!(available(&budget), 700);
        // Next speaker reserves only its estimate, not the whole remainder.
        let hold = budget.reserve("room:r", "b", 2, 400, 100).unwrap();
        assert_eq!(available(&budget), 200);
        budget.settle(hold, 500).unwrap();
        assert_eq!(available(&budget), 200);
    }

    #[test]
    fn exhausted_budget_refuses_the_next_speaker() {
        let mut budget = RoomTurnBudget::open(100).unwrap();
        let hold = budget.reserve("room:r", "a", 1, 60, 10).unwrap();
        budget.settle(hold, 100).unwrap();
        assert_eq!(available(&budget), 0);
        // This Err is what ends the turn on the token_budget path.
        assert!(budget.reserve("room:r", "b", 2, 60, 10).is_err());
    }

    #[test]
    fn settle_overrun_truncates_at_the_budget_ceiling() {
        let mut budget = RoomTurnBudget::open(100).unwrap();
        let hold = budget.reserve("room:r", "a", 1, 40, 10).unwrap();
        // Actual spend blows past the whole budget: the ledger records the
        // ceiling, nothing remains, and no further speaker is admitted.
        budget.settle(hold, 150).unwrap();
        assert_eq!(settled(&budget), 100);
        assert_eq!(available(&budget), 0);
        assert!(budget.reserve("room:r", "b", 2, 40, 10).is_err());
    }

    #[test]
    fn reserve_retry_with_same_step_is_idempotent() {
        let mut budget = RoomTurnBudget::open(1_000).unwrap();
        let hold = budget.reserve("room:r", "a", 1, 1_024, 0).unwrap();
        let retry = budget.reserve("room:r", "a", 1, 1_024, 0).unwrap();
        assert_eq!(hold, retry);
        assert_eq!(available(&budget), 0); // capped hold, not double-reserved
    }
}
