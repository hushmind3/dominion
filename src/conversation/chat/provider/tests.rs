
    use super::*;

    #[test]
    fn local_kv_cache_is_vendor_scoped_never_general_openai_compat() {
        let dir=std::env::temp_dir().join(format!("dominion-local-kv-{}",uuid::Uuid::new_v4()));
        let config=crate::config::Config {port:0,data_dir:dir.clone(),
            web_dir:dir.join("web"),workspace:dir.clone()};
        let state=AppState::new(config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()));
        let mut provider=ProviderRef{id:"local-a".into(),name:"local".into(),
            base_url:"http://127.0.0.1:8080/v1".into(),api_key:String::new(),
            model:"model".into(),tool_mode:"native".into(),
            reasoning_protocol:"openai".into(),local:true,context_tokens:None,
            max_output_tokens:None,requests_per_minute:None,kind:"openai".into(),
            account_id:None};
        let mut body=json!({"model":"model","messages":[
            {"role":"system","content":"immutable 4000-token charter"},
            {"role":"user","content":"new owner turn"}]});
        state.store.put("provider",&json!({"id":"local-a","baseUrl":provider.base_url,
            "model":"model","local":true})).unwrap();
        assert_eq!(local_cache_backend(&state,&provider),None);
        assert!(!apply_local_prefix_cache(&mut body,None,"room:r",Some("speaker-0"),true,&provider));
        assert!(body.get("cache_prompt").is_none());
        assert!(body.get("cache_salt").is_none());

        state.store.put("provider",&json!({"id":"local-a",
            "baseUrl":provider.base_url,"model":"model","local":true,
            "cacheBackend":"llama.cpp","kvCacheEnabled":true})).unwrap();
        assert_eq!(local_cache_backend(&state,&provider),Some("llama.cpp"));
        assert!(apply_local_prefix_cache(&mut body,Some("llama.cpp"),
            "room:r",Some("speaker-0"),true,&provider));
        assert_eq!(body["cache_prompt"],true);
        assert_eq!(body["messages"][0]["content"],"immutable 4000-token charter");
        provider.local=false;
        assert_eq!(local_cache_backend(&state,&provider),None,
            "do not leak nonstandard fields to public API providers");

        provider.local=true;
        state.store.put("provider",&json!({"id":"local-a",
            "baseUrl":provider.base_url,"model":"model","local":true,
            "cacheBackend":"vllm","kvCacheEnabled":true})).unwrap();
        assert_eq!(local_cache_backend(&state,&provider),Some("vllm"));
        let mut one=json!({});
        let mut two=json!({});
        let mut another_room=json!({});
        assert!(apply_local_prefix_cache(&mut one,Some("vllm"),
            "room:r",Some("speaker-0"),true,&provider));
        assert!(apply_local_prefix_cache(&mut two,Some("vllm"),
            "room:r",Some("speaker-1"),true,&provider));
        apply_local_prefix_cache(&mut another_room,Some("vllm"),
            "room:s",Some("speaker-0"),true,&provider);
        assert_eq!(one["cache_salt"],two["cache_salt"],
            "the same room can reuse its identical public 4k charter across nine speakers");
        assert_ne!(one["cache_salt"],another_room["cache_salt"],
            "never reuse another room's private prefix blocks");
        let mut private_a=json!({});
        let mut private_b=json!({});
        apply_local_prefix_cache(&mut private_a,Some("vllm"),
            "private:one",Some("speaker-0"),false,&provider);
        apply_local_prefix_cache(&mut private_b,Some("vllm"),
            "private:one",Some("speaker-1"),false,&provider);
        assert_ne!(private_a["cache_salt"],private_b["cache_salt"]);
        assert!(one["cache_salt"].is_string());
        crate::test_support::cleanup_dir(dir);
    }

    #[tokio::test]
    async fn managed_llama_server_uses_real_chat_wire_prefix_kv_cache() {
        use axum::{extract::State,response::IntoResponse,routing::post,Json,Router};
        use std::sync::{Arc,Mutex};
        type Requests=Arc<Mutex<Vec<Value>>>;
        async fn completion(State(requests):State<Requests>,Json(body):Json<Value>)
            ->axum::response::Response {
            requests.lock().unwrap().push(body);
            let wire=format!("data: {}\n\ndata: [DONE]\n\n",
                json!({"choices":[{"delta":{"content":"confirmed"},"finish_reason":"stop"}],
                    "usage":{"prompt_tokens":4096,"completion_tokens":5},
                    "timings":{"cache_n":4000,"prompt_n":96,"predicted_n":5}}));
            ([(axum::http::header::CONTENT_TYPE,"text/event-stream")],wire).into_response()
        }
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address=listener.local_addr().unwrap();
        let requests=Arc::new(Mutex::new(Vec::new()));
        let requests_for_server=requests.clone();
        let server=tokio::spawn(async move{
            axum::serve(listener,Router::new().route("/chat/completions",post(completion))
                .with_state(requests_for_server)).await.unwrap();
        });
        // A fresh Rust AppState stores the actual user/provider record. The
        // native llama.cpp description is emitted by DOMINION's model loader.
        let root=std::env::temp_dir().join(format!("dominion-llama-wire-{}",uuid::Uuid::new_v4()));
        let config=crate::config::Config{port:0,data_dir:root.clone(),
            web_dir:root.join("web"),workspace:root.clone()};
        let state=AppState::new(config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()));
        let base_url=format!("http://{address}");
        state.store.put("provider",&json!({"id":"dominion-native",
            "name":"DOMINION Native","baseUrl":base_url,"model":"mock-llama",
            "kind":"openai","local":true,"enabled":true,
            "description":"llama.cpp runtime managed by the Rust engine"})).unwrap();
        state.store.put("session",&json!({"id":"room:cache","roomId":"cache"})).unwrap();
        state.store.put("room",&json!({"id":"cache","agentIds":["a"]})).unwrap();
        state.store.put("agent",&json!({"id":"a","name":"speaker-a"})).unwrap();
        let route=ProviderRef{id:"dominion-native".into(),name:"DOMINION Native".into(),
            base_url:base_url.clone(),api_key:String::new(),model:"mock-llama".into(),
            tool_mode:"native".into(),reasoning_protocol:"openai".into(),local:true,
            context_tokens:Some(16000),max_output_tokens:Some(512),
            requests_per_minute:None,kind:"openai".into(),account_id:None};
        assert_eq!(local_cache_backend(&state,&route),Some("llama.cpp"));
        let request=TurnRequest::from_value(&json!({"input":"continue",
            "agentId":"a","sessionId":"room:cache","autoLearning":false})).unwrap();
        let first=json!({"role":"system","content":"FOUR_THOUSAND_TOKEN_CHARTER",
            "_dominion_source":"owner-1","_dominion_dependencies":[]});
        let messages=vec![first,json!({"role":"user","content":"increment 1",
            "_dominion_frame":"owner-1"})];
        let (tx,_)=tokio::sync::mpsc::unbounded_channel();
        let completion=stream_completion_once(&state,&reqwest::Client::new(),
            &route,&messages,&[],&request,"room:cache",&tx,false).await.unwrap();
        assert_eq!(completion.cached_prompt_tokens,Some(4000),
            "llama.cpp timings.cache_n must survive streaming usage settlement");
        assert_eq!(completion.prompt_tokens,4096);
        assert!(completion.usage_exact);
        assert!(completion.continuity.as_ref().is_some_and(|row|
            row["localPrefixCacheBackend"]=="llama.cpp"));
        // Inspect what the mock server received rather than testing only
        // our helper's input object.
        let sent=requests.lock().unwrap();
        assert_eq!(sent.len(),1);
        assert_eq!(sent[0]["cache_prompt"],true);
        assert!(sent[0].get("prompt_cache_key").is_none(),
            "server-native KV reuse does not accept the unrelated OpenAI cache hint");
        assert_eq!(sent[0]["messages"][0]["content"],"FOUR_THOUSAND_TOKEN_CHARTER");
        assert_eq!(sent[0]["messages"].as_array().unwrap().last().unwrap()["content"],"increment 1");
        drop(sent);
        server.abort();
        crate::test_support::cleanup_dir(root);
    }

    #[test]
    fn codex_input_preserves_attachment_text_and_images() {
        let image = "data:image/png;base64,aW1hZ2U=";
        let (instructions, input) = codex_input(&[
            json!({"role":"system","content":"identity"}),
            json!({"role":"user","content":[
                {"type":"text","text":"첨부를 분석해"},
                {"type":"text","text":"quoted file contents"},
                {"type":"image_url","image_url":{"url":image,"detail":"high"}}
            ]}),
            json!({"role":"user","content":[{"type":"image_url","image_url":{"url":image}}]}),
        ]);
        assert_eq!(instructions, "identity");
        assert_eq!(input.len(), 2, "attachment messages must not disappear");
        assert_eq!(input[0]["content"], json!([
            {"type":"input_text","text":"첨부를 분석해"},
            {"type":"input_text","text":"quoted file contents"},
            {"type":"input_image","image_url":image,"detail":"high"}
        ]));
        assert_eq!(input[1]["content"][0]["image_url"], image);
    }

    #[test]
    fn codex_input_keeps_tool_calls_and_results_structured() {
        let messages = vec![
            json!({"role":"system","content":"identity"}),
            json!({"role":"user","content":"write a file"}),
            json!({
                "role":"assistant","content":"",
                "tool_calls":[{
                    "id":"call-1","type":"function",
                    "function":{"name":"workspace_write","arguments":"{\"path\":\"a.txt\"}"}
                }]
            }),
            json!({"role":"tool","tool_call_id":"call-1","content":"ok"}),
        ];
        let (instructions, input) = codex_input(&messages);
        assert_eq!(instructions, "identity");
        assert_eq!(input.len(), 3, "{input:?}");
        assert_eq!(input[1]["type"], "function_call");
        assert_eq!(input[1]["call_id"], "call-1");
        assert_eq!(input[1]["name"], "workspace_write");
        assert_eq!(input[1]["arguments"], "{\"path\":\"a.txt\"}");
        assert_eq!(input[2]["type"], "function_call_output");
        assert_eq!(input[2]["call_id"], "call-1");
        assert_eq!(input[2]["output"], "ok");
    }

    #[test]
    fn codex_function_calls_become_harness_tool_calls_without_duplicates() {
        let output = vec![
            json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":"preamble"}]}),
            json!({"type":"function_call","id":"fc_1","call_id":"call_1","name":"workspace_write","arguments":"{\"path\":\"a.txt\"}"}),
            json!({"type":"function_call","id":"fc_1d","call_id":"call_1","name":"workspace_write","arguments":"{\"path\":\"a.txt\"}"}),
        ];
        let calls = codex_tool_calls(&output);
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert_eq!(calls[0].id, "call_1");
        assert_eq!(calls[0].name, "workspace_write");
        assert_eq!(calls[0].arguments, "{\"path\":\"a.txt\"}");
    }

    #[test]
    fn codex_tool_schema_moves_function_fields_to_the_top_level() {
        let tools = vec![json!({
            "type":"function",
            "function":{
                "name":"workspace_write",
                "description":"write",
                "parameters":{"type":"object"}
            }
        })];
        let codex = codex_tools(&tools);
        assert_eq!(codex.len(), 1, "{codex:?}");
        assert_eq!(codex[0]["type"], "function");
        assert_eq!(codex[0]["name"], "workspace_write");
        assert_eq!(codex[0]["description"], "write");
        assert_eq!(codex[0]["parameters"]["type"], "object");
        assert!(codex[0].get("function").is_none(), "{codex:?}");
    }

    #[test]
    fn reflection_quotes_missing_reasoning_without_dropping_old_context() {
        let messages = vec![
            json!({"role":"system","content":"s"}),
            json!({"role":"user","content":"original owner request"}),
            json!({"role":"assistant","content":"old assistant answer","reasoning_content":""}),
            json!({"role":"user","content":"followup"}),
            json!({"role":"assistant","content":"native beam","reasoning_content":"original thinking"}),
            json!({"role":"user","content":"current"}),
        ];
        let (preserved, quoted) = preserve_reflection_history(messages);
        assert!(quoted);
        assert_eq!(preserved.len(), 6);
        assert!(preserved[2]["content"].as_str().unwrap().contains("old assistant answer"));
        assert_eq!(preserved[4]["role"], "assistant");
        assert_eq!(preserved[4]["reasoning_content"], "original thinking");
        assert_eq!(preserved[5]["content"], "current");
    }

    #[test]
    fn runtime_hints_never_split_an_assistant_tool_call_from_its_result() {
        let messages = vec![
            json!({"role":"system","content":"s"}),
            json!({"role":"user","content":"write a file"}),
            json!({"role":"assistant","content":"","tool_calls":[{"id":"call-1","type":"function","function":{"name":"workspace_write","arguments":"{}"}}]}),
            json!({"role":"system","content":"read-before-write hint"}),
            json!({"role":"tool","tool_call_id":"call-1","content":"ok"}),
            json!({"role":"user","content":"continue"}),
        ];
        let ordered = order_tool_exchanges(messages);
        let roles = ordered.iter().map(|message| message["role"].as_str().unwrap()).collect::<Vec<_>>();
        assert_eq!(roles, vec!["system","user","assistant","tool","system","user"], "{ordered:?}");
        assert_eq!(ordered[3]["tool_call_id"], "call-1");
        assert_eq!(ordered[4]["content"], "read-before-write hint");
    }

    #[test]
    fn cache_usage_distinguishes_hit_from_missing_telemetry() {
        assert_eq!(cached_prompt_tokens(&json!({"prompt_tokens_details":{"cached_tokens":4032}})),Some(4032));
        assert_eq!(cached_prompt_tokens(&json!({"prompt_cache_hit_tokens":1280})),Some(1280));
        assert_eq!(cached_prompt_tokens(&json!({"input_tokens_details":{"cached_tokens":512}})),Some(512));
        assert_eq!(cached_prompt_tokens(&json!({"prompt_tokens":4049})),None);
        assert_eq!(cached_prompt_tokens(&json!({"prompt_tokens_details":{"cached_tokens":0}})),Some(0));
    }

    #[test]
    fn reflection_requires_reasoning_content_on_assistant_history() {
        let mut messages = vec![
            json!({"role":"system","content":"s"}),
            json!({"role":"assistant","content":"a"}),
            json!({"role":"assistant","content":"b","reasoning_content":"kept"}),
            json!({"role":"user","content":"u"}),
        ];
        normalize_assistant_reasoning(&mut messages, true);
        assert_eq!(messages[1]["reasoning_content"], "", "{messages:?}");
        assert_eq!(messages[2]["reasoning_content"], "kept", "{messages:?}");
        assert!(messages[0].get("reasoning_content").is_none());
        normalize_assistant_reasoning(&mut messages, false);
        assert!(messages[1].get("reasoning_content").is_none(), "{messages:?}");
    }

    #[test]
    fn local_chat_template_never_receives_openai_reasoning_effort() {
        let mut body = json!({"model":"llama3.2:3b"});
        apply_reasoning_options(
            &mut body,
            "chat_template",
            Some(false),
            Some("low"),
        );
        assert!(
            body.get("reasoning_effort").is_none(),
            "Ollama rejects reasoning_effort on non-thinking models: {body}"
        );
        assert_eq!(
            body["chat_template_kwargs"]["enable_thinking"],
            false,
            "{body}"
        );

        let mut qwen = json!({"model":"qwen3:4b"});
        apply_reasoning_options(&mut qwen, "qwen", Some(true), Some("high"));
        assert!(qwen.get("reasoning_effort").is_none(), "{qwen}");
        assert_eq!(qwen["enable_thinking"], true, "{qwen}");

        let mut api = json!({"model":"reasoning-model"});
        apply_reasoning_options(&mut api, "openai", Some(true), Some("high"));
        assert_eq!(api["reasoning_effort"], "high", "{api}");
    }

    #[test]
    fn each_provider_receives_its_own_tool_window_from_full_evidence() {
        let base = ProviderRef {
            id:"local".into(), name:"local".into(), base_url:String::new(),
            api_key:String::new(), model:"small".into(), tool_mode:"compat".into(),
            reasoning_protocol:String::new(), local:true,
            context_tokens:Some(4096), max_output_tokens:Some(512),
            requests_per_minute: None, kind:"openai".into(), account_id:None,
        };
        let original = vec![
            json!({"role":"system","content":"working context"}),
            json!({"role":"tool","tool_call_id":"old","content":"x".repeat(40_000)}),
            json!({"role":"tool","tool_call_id":"latest","content":"y".repeat(9000)}),
        ];
        let mut local_messages = original.clone();
        fit_tool_context(&base, &mut local_messages, 500, true);
        let local_latest = local_messages[2]["content"].as_str().unwrap();
        assert_eq!(local_latest.chars().count(), 9000, "most recent evidence wins");
        assert!(local_messages[1]["content"].as_str().unwrap().chars().count() < 40_000);
        assert_eq!(local_messages[1]["tool_call_id"], "old");

        let mut api = base.clone();
        api.context_tokens = Some(128_000);
        api.local = false;
        let mut api_messages = original.clone();
        fit_tool_context(&api, &mut api_messages, 500, false);
        assert_eq!(api_messages, original, "large API receives full evidence");
        assert_eq!(original[1]["content"].as_str().unwrap().chars().count(), 40_000);
    }

    #[test]
    fn cache_aware_context_editing_saves_old_reads_but_retains_effects_and_recent_results() {
        let mut original = vec![json!({"role":"system","content":"standing owner task"})];
        let entries = [
            ("a", "workspace_read", "A".repeat(22_000)),
            ("b", "file_read", "B".repeat(22_000)),
            ("write", "workspace_write", "WRITE_PROOF".repeat(600)),
            ("error", "workspace_read", json!({"error":"tool failed","details":"e".repeat(6_000)}).to_string()),
            ("new1", "workspace_read", "X".repeat(5_000)),
            ("new2", "workspace_read", "Y".repeat(5_000)),
            ("new3", "workspace_read", "Z".repeat(5_000)),
        ];
        for (id, name, content) in entries {
            original.push(json!({"role":"assistant","content":"","tool_calls":[{
                "id":id,"type":"function",
                "function":{"name":name,"arguments":"{}"}
            }]}));
            original.push(json!({"role":"tool","tool_call_id":id,"content":content}));
        }
        let before_chars=serde_json::to_string(&original).unwrap().chars().count();
        let mut edited=original.clone();
        let saved=edit_stale_read_context(&mut edited, before_chars + 2_000, 0, false);
        assert!(saved > 30_000, "expected material reduction, got {saved}");
        assert!(serde_json::to_string(&edited).unwrap().chars().count() < before_chars - 30_000);
        assert!(edited[2]["content"].as_str().unwrap().contains("compacted"));
        assert!(edited[4]["content"].as_str().unwrap().contains("compacted"));
        for at in [6,8,10,12,14] {
            assert_eq!(edited[at],original[at], "write, error and newest reads stay exact");
        }
        for at in (1..original.len()).step_by(2) {
            assert_eq!(edited[at],original[at], "tool calls and IDs stay paired");
        }
        assert_eq!(original[2]["content"].as_str().unwrap().len(),22_000,
            "durable context must never be mutated");
        let mut short=original.clone();
        assert!(edit_stale_read_context(&mut short,before_chars * 2,0, false)>30_000,
            "oversized historical reads should not wait for provider context exhaustion");
        assert_eq!(short[6],original[6],"historical writes are never compacted");
    }


    #[test]
    fn oversized_html_read_is_retired_early_on_high_context_cached_provider() {
        let mut rows=vec![json!({"role":"system","content":"owner task"})];
        for (id,tool,text) in [
            ("old","http_fetch",format!("<html>{}</html>","JAVASCRIPT_DATA".repeat(8_000))),
            ("new1","web_search","recent reference 1".repeat(200)),
            ("new2","web_search","recent reference 2".repeat(200)),
            ("new3","web_search","recent reference 3".repeat(200)),
        ] {
            rows.push(json!({"role":"assistant","content":"","tool_calls":[{
                "id":id,"function":{"name":tool,"arguments":"{}"}
            }]}));
            rows.push(json!({"role":"tool","tool_call_id":id,"content":text}));
        }
        let original=rows.clone();
        let cleared=edit_stale_read_context(&mut rows,500_000,0,false);
        assert!(cleared>90_000,"a cached provider must not retain a 120k stale HTML dump");
        assert!(rows[2]["content"].as_str().unwrap().contains("compacted"));
        assert!(rows[2]["content"].as_str().unwrap().contains("http_fetch"));
        for index in [4,6,8] {
            assert_eq!(rows[index],original[index],
                "the three most recent observations remain verbatim");
        }
        assert_eq!(original[2]["content"].as_str().unwrap().len(),
            "<html></html>".len()+"JAVASCRIPT_DATA".len()*8_000,
            "full evidence must remain unchanged in the durable source");
    }

    #[test]
    fn uncached_local_compacts_older_reads_before_the_hard_context_limit() {
        let mut original = vec![json!({"role":"system","content":"stable task"})];
        for (id,content) in [
            ("first","A".repeat(15_000)),("second","B".repeat(15_000)),
            ("fresh1","X".repeat(2_800)),("fresh2","Y".repeat(2_800)),
            ("fresh3","Z".repeat(2_800)),
        ] {
            original.push(json!({"role":"assistant","tool_calls":[{
                "id":id,"function":{"name":"workspace_read","arguments":"{}"}
            }]}));
            original.push(json!({"role":"tool","tool_call_id":id,"content":content}));
        }
        let mut cached = original.clone();
        let mut uncached = original.clone();
        assert!(edit_stale_read_context(&mut cached, 110_000, 0, false)>20_000,
            "large stale observations should retire even on cacheable routes");
        for i in [6,8,10] {
            assert_eq!(cached[i], original[i],
                "newest observations must remain intact while reclaiming stale reads");
        }
        let saved = edit_stale_read_context(&mut uncached, 90_000, 0, true);
        assert!(saved > 20_000,"uncached route paid full repeated prefill: {saved}");
        for i in [6,8,10] {
            assert_eq!(uncached[i], original[i], "newest three reads stay exact");
        }
        assert_eq!(original[2]["content"].as_str().unwrap().len(),15_000);
    }

    #[test]
    fn reused_tool_ids_never_reclassify_an_earlier_write_as_a_read() {
        let mut rows=vec![json!({"role":"system","content":"task"})];
        for (id,name,text) in [
            ("reused","workspace_write","WRITE_PROOF".repeat(4_000)),
            ("reused","workspace_read","READ_RESULT".repeat(4_000)),
            ("r1","workspace_read","new".repeat(2_000)),
            ("r2","workspace_read","new".repeat(2_000)),
            ("r3","workspace_read","new".repeat(2_000)),
        ] {
            rows.push(json!({"role":"assistant","content":"","tool_calls":[{
                "id":id,"function":{"name":name,"arguments":"{}"},"type":"function"
            }]}));
            rows.push(json!({"role":"tool","tool_call_id":id,"content":text}));
        }
        let original=rows.clone();
        let saved=edit_stale_read_context(&mut rows,40_000,0, false);
        assert!(saved>8_000, "older read should be compacted");
        assert_eq!(rows[2],original[2], "earlier write output cannot be cleared");
        assert!(rows[4]["content"].as_str().unwrap().contains("compacted"),
            "the newer read with the same ID is a separate operation");
    }

    #[test]
    fn old_tool_error_and_write_receipt_are_never_context_edited() {
        let mut messages=vec![json!({"role":"system","content":"task"})];
        for (id,name,content) in [
            ("w","workspace_write","updated".repeat(6_000)),
            ("e","workspace_read",json!({"error":"bad","details":"z".repeat(10_000)}).to_string()),
            ("a","workspace_read","new result".repeat(200)),
            ("b","workspace_read","new result".repeat(200)),
            ("c","workspace_read","new result".repeat(200)),
        ] {
            messages.push(json!({"role":"assistant","content":"","tool_calls":[{
                "id":id,"type":"function","function":{"name":name,"arguments":"{}"}
            }]}));
            messages.push(json!({"role":"tool","tool_call_id":id,"content":content}));
        }
        let original=messages.clone();
        let _=edit_stale_read_context(&mut messages,30_000,0, false);
        assert_eq!(messages[2],original[2]);
        assert_eq!(messages[4],original[4]);
    }

    #[test]
    fn json_escaped_tool_output_respects_provider_budget() {
        let original = "\"\n\\세션".repeat(120);
        let clipped = clip_tool_for_provider(&original, 160);
        assert!(escaped_content_chars(&clipped) <= 160);
        assert!(clipped.contains("stored execution_operation"));
    }

    #[test]
    fn native_tool_history_can_be_replayed_to_a_compat_local_model() {
        let before = vec![
            json!({"role":"system","content":"rules"}),
            json!({"role":"assistant","content":"","tool_calls":[{
                "id":"call_1","type":"function","function":{"name":"file_read","arguments":"{}"}
            }]}),
            json!({"role":"tool","tool_call_id":"call_1","content":"파일 내용"}),
        ];
        let compatible = compat_messages(&before);
        assert_eq!(compatible[2]["role"], "user");
        assert!(compatible[2]["content"].as_str().unwrap().contains("파일 내용"));
        assert!(compatible[1]["content"].as_str().unwrap().contains("file_read"));
        assert!(compatible[1].get("tool_calls").is_none());
    }

    #[tokio::test]
    async fn failed_native_cloud_route_switches_to_compat_local_with_tool_manual() {
        use axum::{extract::State, response::IntoResponse, routing::post, Json, Router};
        let observed = std::sync::Arc::new(std::sync::Mutex::new(Vec::<Value>::new()));
        async fn local_model(
            State(observed): State<std::sync::Arc<std::sync::Mutex<Vec<Value>>>>,
            Json(body): Json<Value>,
        ) -> axum::response::Response {
            observed.lock().unwrap().push(body);
            let payload = format!(
                "data: {}\n\ndata: [DONE]\n\n",
                json!({"choices":[{"delta":{"content":"로컬 대체 완료"},"finish_reason":"stop"}]})
            );
            ([(axum::http::header::CONTENT_TYPE, "text/event-stream")], payload)
                .into_response()
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = Router::new().route("/chat/completions", post(local_model))
            .with_state(observed.clone());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let root = std::env::temp_dir().join(format!("dominion-mixed-failover-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config = crate::config::Config {
            port:0, data_dir:root.clone(), web_dir:root.join("web"), workspace:root.clone(),
        };
        let state = AppState::new(config, crate::db::Store::open(&root.join("db.sqlite")).unwrap(),
            crate::vault::Vault::open(&root.join("keys.json")));
        state.store.put("session", &json!({"id":"mixed"}));
        state.store.put("provider", &json!({
            "id":"cloud","baseUrl":"http://127.0.0.1:1","model":"cloud-native",
            "toolMode":"native","enabled":true,
        }));
        state.store.put("provider", &json!({
            "id":"local","baseUrl":format!("http://{address}"),"model":"local-compat",
            "toolMode":"compat","enabled":true,"local":true,"contextTokens":8192,
        }));
        let request = TurnRequest::from_value(&json!({
            "input":"도구로 파일 읽기","sessionId":"mixed","providerId":"cloud",
            "autoLearning":false,
        })).unwrap();
        let primary = select_provider(&state,&request,&state.store.get("session","mixed").unwrap()).unwrap();
        let tools = vec![json!({
            "type":"function","function":{"name":"workspace_read","description":"Read a file",
            "parameters":{"type":"object","properties":{"path":{"type":"string"}}}}
        })];
        let messages = vec![
            json!({"role":"system","content":"You are a helper"}),
            json!({"role":"user","content":"도구로 파일 읽기"}),
            json!({"role":"assistant","content":"","tool_calls":[{
                "id":"tc1","type":"function","function":{"name":"workspace_read","arguments":"{\"path\":\"test.txt\"}"}
            }]}),
            json!({"role":"tool","tool_call_id":"tc1","content":"test.txt 내용"}),
        ];
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let (answer, selected) = tokio::time::timeout(std::time::Duration::from_secs(5),
            stream_completion(&state,&reqwest::Client::new(),&primary,
                &messages,&tools,&request,"mixed",&tx,true)
        ).await.unwrap().unwrap();
        assert_eq!(selected.id,"local");
        assert_eq!(answer.content,"로컬 대체 완료");
        let calls = observed.lock().unwrap();
        assert_eq!(calls.len(),1);
        let body = &calls[0];
        assert!(body.get("tools").is_none());
        let prompt = body["messages"][0]["content"].as_str().unwrap();
        assert!(prompt.contains("Available tools:"));
        assert!(prompt.contains("workspace_read"));
        assert_eq!(body["messages"][3]["role"],"user");
        assert!(body["messages"][3]["content"].as_str().unwrap().contains("test.txt 내용"));
        server.abort();
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn only_proven_undelivered_generations_can_fail_over() {
        assert!(transient_provider_error("remote 연결 설정 실패(요청 전): refused"));
        assert!(transient_provider_error("remote 호출 실패 (HTTP 429 Too Many Requests):"));
        assert!(!transient_provider_error("remote 연결 실패: connection reset after POST"));
        assert!(!transient_provider_error("remote 요청 결과 불명(자동 재시도 금지): timeout"));
        assert!(!transient_provider_error("remote 호출 실패 (HTTP 503 Service Unavailable):"));
        assert!(!transient_provider_error("remote 호출 실패 (HTTP 408 Request Timeout):"));
        assert!(!transient_provider_error("모델 스트림이 완료 신호 없이 종료되었습니다."));
        assert!(!transient_provider_error("스트림 오류: body interrupted"));
        assert!(!transient_provider_error("모델 응답이 콘텐츠 필터로 중단되었습니다."));
        assert!(!transient_provider_error("실행이 중단되었습니다."));
        assert!(!transient_provider_error("remote 호출 실패 (HTTP 400 Bad Request):"));
    }

    #[tokio::test]
    async fn transient_failure_uses_alternative_without_repeating_visible_output() {
        use axum::{routing::post, response::IntoResponse, Router};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = Router::new().route("/chat/completions", post(|| async {
            let events = format!(
                "data: {}\n\ndata: [DONE]\n\n",
                json!({"choices":[{"delta":{"content":"대체 모델 정상 응답"},"finish_reason":"stop"}]})
            );
            ([(axum::http::header::CONTENT_TYPE, "text/event-stream")], events).into_response()
        }));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let root = std::env::temp_dir().join(format!("dominion-failover-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config = crate::config::Config {
            port:0, data_dir:root.clone(), web_dir:root.join("web"), workspace:root.clone(),
        };
        let state = AppState::new(config, crate::db::Store::open(&root.join("db.sqlite")).unwrap(),
            crate::vault::Vault::open(&root.join("keys.json")));
        state.store.put("session", &json!({"id":"session-failover"}));
        state.store.put("provider", &json!({
            "id":"primary","baseUrl":"http://127.0.0.1:1","model":"broken",
            "toolMode":"native","enabled":true,
        }));
        state.store.put("provider", &json!({
            "id":"alternative","baseUrl":format!("http://{address}"),"model":"working",
            "toolMode":"native","enabled":true,
        }));
        let request = TurnRequest::from_value(&json!({
            "input":"응답해","sessionId":"session-failover","providerId":"primary","autoLearning":false,
        })).unwrap();
        let primary = select_provider(&state, &request, &state.store.get("session","session-failover").unwrap()).unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let (answer, selected) = tokio::time::timeout(std::time::Duration::from_secs(5),
            stream_completion(
                &state, &reqwest::Client::new(), &primary,
                &[json!({"role":"user","content":"응답해"})], &[],
                &request, "session-failover", &tx, true,
            )
        ).await.unwrap().unwrap();
        assert_eq!(selected.id, "alternative");
        assert_eq!(answer.content, "대체 모델 정상 응답");
        let mut output = String::new();
        while let Ok(event) = rx.try_recv() {
            if event["type"] == "text" {
                output.push_str(event["text"].as_str().unwrap_or(""));
            }
        }
        assert_eq!(output, "대체 모델 정상 응답");
        server.abort();
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn chat_anthropic_tool_arguments_are_strict_and_prefer_settled_deltas() {
        let original = json!({"path":"initial"});
        assert_eq!(parse_anthropic_tool_arguments("", &original).unwrap(), original);
        assert_eq!(parse_anthropic_tool_arguments("{\"path\":\"settled\"}", &original).unwrap(),
            json!({"path":"settled"}));
        assert!(parse_anthropic_tool_arguments("{\"path\":", &json!({})).is_err());
        assert!(parse_anthropic_tool_arguments("[1]", &json!({})).is_err());
        assert!(parse_anthropic_tool_arguments("", &json!([])).is_err());
    }

    #[test]
    fn chat_final_message_only_supports_text_and_typed_tools_without_fake_args() {
        let (text,calls)=settled_chat_message(&json!({
            "role":"assistant","content":"final only",
            "tool_calls":[{"id":"f1","function":{
                "name":"workspace_read","arguments":"{\"path\":\"README.md\"}"
            }}]
        })).unwrap();
        assert_eq!(text.as_deref(),Some("final only"));
        assert_eq!(calls.len(),1);
        assert_eq!(calls[0].id,"f1");
        assert_eq!(serde_json::from_str::<Value>(&calls[0].arguments).unwrap()["path"],
            "README.md");
        for bad in [
            json!({"tool_calls":[{"id":"f1","function":{"name":"read","arguments":"{broken"}}]}),
            json!({"tool_calls":[{"id":"f1","function":{"name":"read","arguments":"[]"}}]}),
            json!({"tool_calls":[{"id":"","function":{"name":"read","arguments":"{}"}}]})
        ] {
            assert!(settled_chat_message(&bad).is_err());
        }
    }

    #[test]
    fn codex_completion_event_requires_real_provider_terminal_output(){
        for status in ["queued","in_progress","failed","incomplete","cancelled"]{
            assert!(require_settled_codex_response(&json!({
                "status":status,"output":[]
            })).is_err(),"{status} cannot settle a paid model turn");
        }
        assert!(require_settled_codex_response(&json!({
            "status":"completed","output":null
        })).is_err(),"Final response output must be present");
        assert!(require_settled_codex_response(&json!({
            "status":"completed","output":[]
        })).is_ok(),"Empty final output remains subject to normal answer validation");
    }

    #[test]
    fn codex_stream_terminal_state_and_tool_identity_are_closed_contracts(){
        let mut calls=Vec::new();
        let original=json!({"type":"function_call","call_id":"call-1",
            "name":"workspace_read","arguments":json!({"path":"README.md"}).to_string()});
        append_codex_stream_calls(&mut calls,&[original.clone()]).unwrap();
        append_codex_stream_calls(&mut calls,&[original]).unwrap();
        assert_eq!(calls.len(),1,"Same settled tool must not execute twice");
        assert!(append_codex_stream_calls(&mut calls,&[json!({
            "type":"function_call","call_id":"call-1",
            "name":"workspace_write","arguments":"{}"
        })]).is_err(),"Conflicting terminal tool must not overwrite a streamed read");
        assert!(append_codex_stream_calls(&mut calls,&[json!({
            "type":"function_call","call_id":"call-2",
            "name":"workspace_read","arguments":"[1]"
        })]).is_err(),"Malformed tool arguments cannot reach host dispatch");
        assert!(append_codex_stream_calls(&mut calls,&[json!({
            "type":"function_call","status":"incomplete","call_id":"call-3",
            "name":"workspace_read","arguments":"{}"
        })]).is_err(),"Incomplete Codex item must never become a tool receipt");
        assert!(append_codex_stream_calls(&mut calls,&[json!({
            "type":"function_call","name":"workspace_read","arguments":"{}"
        })]).is_err(),"Missing call identity must not be synthesized");
        assert_eq!(calls.len(),1);
    }

    #[test]
    fn chat_codex_stream_rejects_bad_json_and_recovers_final_only_answer() {
        assert!(parse_codex_stream_event("{unfinished").is_err());
        assert_eq!(parse_codex_stream_event("{\"type\":\"response.completed\"}").unwrap()["type"],
            "response.completed");
        let output = vec![
            json!({"type":"reasoning","summary":[]}),
            json!({"type":"message","role":"assistant","content":[
                {"type":"output_text","text":"안녕 "},
                {"type":"output_text","text":"반갑습니다."}
            ]}),
            json!({"type":"function_call","name":"workspace_read","arguments":"{}"}),
        ];
        assert_eq!(codex_settled_text(&output), "안녕 반갑습니다.");
    }

    #[tokio::test]
    async fn chat_openai_sse_requires_complete_terminal_and_unambiguous_tools() {
        use axum::{routing::post,Router,Json};
        async fn model(Json(request):Json<Value>) -> impl axum::response::IntoResponse {
            let model=request["model"].as_str().unwrap_or("");
            let chunk=|delta:Value, reason:Option<&str>|json!({
                "choices":[{"index":0,"delta":delta,"finish_reason":reason}]
            });
            let mut events=Vec::new();
            match model {
                "truncated"=>events.push(chunk(json!({"content":"incomplete"}),Some("length"))),
                "no-terminal"=>events.push(chunk(json!({"content":"incomplete"}),None)),
                "bad-arguments"=>events.extend([
                    chunk(json!({"tool_calls":[{"index":0,"id":"call-a",
                        "function":{"name":"workspace_read","arguments":"{broken"}}]}),None),
                    chunk(json!({}),Some("tool_calls")),
                ]),
                "indexless-unknown"=>events.extend([
                    chunk(json!({"tool_calls":[{"index":0,"id":"call-a",
                        "function":{"name":"workspace_read","arguments":"{\"path\":\""}}]}),None),
                    chunk(json!({"tool_calls":[{"id":"unknown-id",
                        "function":{"arguments":"README.md\"}"}}]}),None),
                    chunk(json!({}),Some("tool_calls")),
                ]),
                "changed-id"=>events.extend([
                    chunk(json!({"tool_calls":[{"index":0,"id":"call-a",
                        "function":{"name":"workspace_read","arguments":"{"}}]}),None),
                    chunk(json!({"tool_calls":[{"index":0,"id":"call-b",
                        "function":{"arguments":"}"}}]}),Some("tool_calls")),
                ]),
                "post-finish"=>events.extend([
                    chunk(json!({"content":"one"}),Some("stop")),
                    chunk(json!({"content":"two"}),None),
                ]),
                "valid-known-id"=>events.extend([
                    chunk(json!({"tool_calls":[{"index":0,"id":"call-a",
                        "function":{"name":"workspace_read","arguments":"{\"path\":\""}}]}),None),
                    chunk(json!({"tool_calls":[{"id":"call-a",
                        "function":{"name":"workspace_read","arguments":"README.md\"}"}}]}),None),
                    chunk(json!({}),Some("tool_calls")),
                ]),
                _=>events.push(chunk(json!({"content":"done"}),Some("stop"))),
            }
            let wire=events.into_iter().map(|event|format!("data: {event}\n\n"))
                .collect::<String>()+"data: [DONE]\n\n";
            ([(axum::http::header::CONTENT_TYPE,"text/event-stream")],wire)
        }
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address=listener.local_addr().unwrap();
        let server=tokio::spawn(async move{
            axum::serve(listener,Router::new().route("/chat/completions",post(model))).await.unwrap();
        });
        let root=std::env::temp_dir().join(format!(
            "dominion-chat-finish-contract-{}",uuid::Uuid::new_v4()));
        let config=crate::config::Config{port:0,data_dir:root.clone(),
            web_dir:root.join("web"),workspace:root.clone()};
        let state=AppState::new(config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()));
        let request=TurnRequest::from_value(&json!({
            "input":"inspect","sessionId":"finish-contract","autoLearning":false
        })).unwrap();
        let messages=vec![json!({"role":"user","content":"inspect"})];
        let (tx,_rx)=tokio::sync::mpsc::unbounded_channel();
        for (model,expected) in [
            ("truncated","출력 제한"),
            ("no-terminal","정상 완료 신호"),
            ("bad-arguments","도구 인수"),
            ("indexless-unknown","호출 대상을 확정"),
            ("changed-id","호출 ID가 같은 인덱스에서 바뀌었습니다"),
            ("post-finish","종료 이후"),
        ] {
            let provider=ProviderRef{id:model.into(),name:"OpenAI fixture".into(),
                base_url:format!("http://{address}"),api_key:"test".into(),
                model:model.into(),tool_mode:"native".into(),
                reasoning_protocol:"openai".into(),local:false,
                context_tokens:None,max_output_tokens:Some(256),
                requests_per_minute:None,kind:"openai".into(),account_id:None};
            let error=stream_completion_once(&state,&reqwest::Client::new(),&provider,
                &messages,&[],&request,"finish-contract",&tx,false).await
                .err().expect("Unsettled native Chat stream must fail");
            assert!(error.contains(expected),"{model} failed for wrong reason: {error}");
        }
        let valid=ProviderRef{id:"valid-known-id".into(),name:"OpenAI fixture".into(),
            base_url:format!("http://{address}"),api_key:"test".into(),
            model:"valid-known-id".into(),tool_mode:"native".into(),
            reasoning_protocol:"openai".into(),local:false,
            context_tokens:None,max_output_tokens:Some(256),
            requests_per_minute:None,kind:"openai".into(),account_id:None};
        let result=stream_completion_once(&state,&reqwest::Client::new(),&valid,
            &messages,&[],&request,"finish-contract",&tx,false).await.unwrap();
        assert_eq!(result.tool_calls.len(),1);
        assert_eq!(result.tool_calls[0].id,"call-a");
        assert_eq!(result.tool_calls[0].name,"workspace_read");
        assert_eq!(serde_json::from_str::<Value>(&result.tool_calls[0].arguments).unwrap(),
            json!({"path":"README.md"}));
        server.abort();
        crate::test_support::cleanup_dir(root);
    }

    #[test]
    fn hides_text_tool_calls_across_split_deltas() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut pending = String::new();
        let mut in_tool = false;
        for piece in [
            "파일을 ",
            "<tool",
            "_call>{\"name\":\"workspace_write\",",
            "\"arguments\":{}}</tool",
            "_call>",
            "생성했습니다.",
        ] {
            stream_visible_text(&tx, piece, &mut pending, &mut in_tool);
        }
        if !in_tool && !pending.is_empty() {
            tx.send(json!({"type":"text","text":pending})).unwrap();
        }
        drop(tx);
        let mut text = String::new();
        while let Ok(event) = rx.try_recv() {
            text.push_str(event["text"].as_str().unwrap_or(""));
        }
        assert_eq!(text, "파일을 생성했습니다.");
        assert!(!text.contains("tool_call"));
    }

    #[tokio::test]
    async fn chat_anthropic_http_rejects_malformed_and_unclosed_tool_blocks() {
        use axum::{routing::post,Router,Json};
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address=listener.local_addr().unwrap();
        let app=Router::new().route("/messages",post(|Json(body):Json<Value>|async move{
            let invalid=body["model"]=="invalid-json";
            let mut events=vec![
                json!({"type":"message_start","message":{"usage":{"input_tokens":10,"output_tokens":0}}}),
                json!({"type":"content_block_start","index":0,"content_block":{
                    "type":"tool_use","id":"call-1","name":"workspace_read","input":{}
                }}),
                json!({"type":"content_block_delta","index":0,"delta":{
                    "type":"input_json_delta",
                    "partial_json":if invalid {"{\"path\":"} else {"{\"path\":\"ok\"}"}
                }}),
            ];
            if invalid {events.push(json!({"type":"content_block_stop","index":0}));}
            events.push(json!({"type":"message_delta","usage":{"output_tokens":4}}));
            events.push(json!({"type":"message_stop"}));
            let payload=events.iter().map(|event|format!("event: x\ndata: {event}\n\n"))
                .collect::<String>();
            ([(axum::http::header::CONTENT_TYPE,"text/event-stream")],payload)
        }));
        let server=tokio::spawn(async move{axum::serve(listener,app).await.unwrap()});
        let root=std::env::temp_dir().join(format!("dominion-chat-bad-tool-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config=crate::config::Config{
            port:0,data_dir:root.clone(),web_dir:root.join("web"),workspace:root.clone()
        };
        let state=AppState::new(config,
            crate::db::Store::open(&root.join("db.sqlite")).unwrap(),
            crate::vault::Vault::open(&root.join("keys.json")));
        let request=TurnRequest::from_value(&json!({
            "input":"read a file","sessionId":"tool-test","autoLearning":false
        })).unwrap();
        let messages=vec![json!({"role":"user","content":"read a file"})];
        let (tx,_rx)=tokio::sync::mpsc::unbounded_channel();
        for (model,expected) in [
            ("invalid-json","Invalid Anthropic streamed tool arguments"),
            ("unclosed-block","message_stop arrived before tool_use block was closed"),
        ] {
            let provider=ProviderRef{
                id:model.into(),name:"Anthropic fixture".into(),
                base_url:format!("http://{address}"),api_key:"test".into(),
                model:model.into(),tool_mode:"native".into(),
                reasoning_protocol:"anthropic".into(),local:false,
                context_tokens:None,max_output_tokens:Some(256),
                requests_per_minute:None,kind:"anthropic".into(),account_id:None,
            };
            let error=stream_completion_once(&state,&reqwest::Client::new(),&provider,
                &messages,&[],&request,"tool-test",&tx,false).await.err().expect("malformed Anthropic tool frame must fail");
            assert!(error.contains(expected),"{model}: {error}");
        }
        server.abort();
        let _=std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn chat_anthropic_stream_refuses_unsettled_and_misbound_tool_effects() {
        use axum::{routing::post,Router,Json};
        async fn model(Json(request):Json<Value>)->impl axum::response::IntoResponse {
            let selected=request["model"].as_str().unwrap_or("");
            let mut events=if selected=="missing-start" {Vec::new()} else {
                vec![json!({"type":"message_start",
                    "message":{"usage":{"input_tokens":7,"output_tokens":0}}})]
            };
            if selected=="spliced-message" {
                events.push(json!({"type":"content_block_start","index":0,
                    "content_block":{"type":"tool_use","id":"half-write",
                        "name":"workspace_write","input":{}}}));
                events.push(json!({"type":"message_start",
                    "message":{"usage":{"input_tokens":2}}}));
            }else if selected=="valid-initial-text" {
                events.extend([
                    json!({"type":"content_block_start","index":0,
                        "content_block":{"type":"text","text":"initial-only"}}),
                    json!({"type":"content_block_stop","index":0}),
                ]);
            }else if selected=="orphan-tool-delta" {
                events.push(json!({"type":"content_block_delta","index":0,
                    "delta":{"type":"input_json_delta","partial_json":"{}"}}));
            }else if selected=="valid-text"||selected=="updated-usage"
                ||selected=="no-stop"||selected=="max-tokens" {
                events.extend([
                    json!({"type":"content_block_start","index":0,
                        "content_block":{"type":"text","text":""}}),
                    json!({"type":"content_block_delta","index":0,
                        "delta":{"type":"text_delta","text":"partial"}}),
                    json!({"type":"content_block_stop","index":0}),
                ]);
            }else {
                events.extend([
                    json!({"type":"content_block_start","index":0,
                        "content_block":{"type":"tool_use","id":"tool-1",
                            "name":"workspace_read","input":{}}}),
                    json!({"type":"content_block_delta","index":0,
                        "delta":{"type":"input_json_delta",
                            "partial_json":"{\"path\":\"README.md\"}"}}),
                    json!({"type":"content_block_stop","index":0}),
                ]);
                if selected=="duplicate-call" {
                    events.extend([
                        json!({"type":"content_block_start","index":1,
                            "content_block":{"type":"tool_use","id":"tool-1",
                                "name":"workspace_read","input":{}}}),
                        json!({"type":"content_block_stop","index":1}),
                    ]);
                }
            }
            let reason=match selected {
                "no-stop"=>None,
                "max-tokens"=>Some("max_tokens"),
                "end-turn-with-tool"=>Some("end_turn"),
                "valid-tool"|"duplicate-call"=>Some("tool_use"),
                _=>Some("end_turn"),
            };
            let usage=if selected=="updated-usage" {
                json!({"input_tokens":0,"cache_read_input_tokens":75,
                    "cache_creation_input_tokens":10,"output_tokens":3})
            }else {json!({"output_tokens":3})};
            events.push(json!({"type":"message_delta","delta":{"stop_reason":reason},
                "usage":usage}));
            events.push(json!({"type":"message_stop"}));
            let wire=events.into_iter().map(|event|
                format!("event: message\ndata: {event}\n\n")).collect::<String>();
            ([(axum::http::header::CONTENT_TYPE,"text/event-stream")],wire)
        }
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr=listener.local_addr().unwrap();
        let server=tokio::spawn(async move {
            axum::serve(listener,Router::new().route("/messages",post(model))).await.unwrap();
        });
        let root=std::env::temp_dir().join(format!(
            "dominion-chat-anthropic-finish-{}",uuid::Uuid::new_v4()));
        let config=crate::config::Config{port:0,data_dir:root.clone(),
            web_dir:root.join("web"),workspace:root.clone()};
        let state=AppState::new(config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()));
        let request=TurnRequest::from_value(&json!({
            "input":"Read a file","sessionId":"anthropic-finish","autoLearning":false
        })).unwrap();
        let messages=vec![json!({"role":"user","content":"Read a file"})];
        let (tx,_rx)=tokio::sync::mpsc::unbounded_channel();
        for (name,expected) in [
            ("no-stop","no settled stop_reason"),
            ("max-tokens","stopped without a settled turn"),
            ("orphan-tool-delta","no open tool block"),
            ("spliced-message","Duplicate Anthropic message_start"),
            ("missing-start","without message_start"),
            ("end-turn-with-tool","contradicts streamed tool calls"),
            ("duplicate-call","duplicate tool call IDs"),
        ] {
            let provider=ProviderRef{id:name.into(),name:"Anthropic mock".into(),
                base_url:format!("http://{addr}"),api_key:"test".into(),
                model:name.into(),tool_mode:"native".into(),
                reasoning_protocol:"anthropic".into(),local:false,
                context_tokens:None,max_output_tokens:Some(256),
                requests_per_minute:None,kind:"anthropic".into(),account_id:None};
            let error=stream_completion_once(&state,&reqwest::Client::new(),&provider,
                &messages,&[],&request,"anthropic-finish",&tx,false).await
                .err().expect("Unsettled Anthropic call must never authorize an effect");
            assert!(error.contains(expected),"{name}: {error}");
        }
        for (name,tool) in [("valid-text",false),("valid-initial-text",false),
            ("updated-usage",false),("valid-tool",true)] {
            let provider=ProviderRef{id:name.into(),name:"Anthropic mock".into(),
                base_url:format!("http://{addr}"),api_key:"test".into(),
                model:name.into(),tool_mode:"native".into(),
                reasoning_protocol:"anthropic".into(),local:false,
                context_tokens:None,max_output_tokens:Some(256),
                requests_per_minute:None,kind:"anthropic".into(),account_id:None};
            let reply=stream_completion_once(&state,&reqwest::Client::new(),&provider,
                &messages,&[],&request,"anthropic-finish",&tx,false).await.unwrap();
            assert_eq!(!reply.tool_calls.is_empty(),tool);
            if tool {assert_eq!(reply.tool_calls[0].id,"tool-1");}
            else {assert_eq!(reply.content,if name=="valid-initial-text" {
                "initial-only"
            }else{"partial"});}
            if name=="updated-usage" {
                assert_eq!(reply.prompt_tokens,85,"Latest zero uncached tokens + cache tokens");
                assert_eq!(reply.cached_prompt_tokens,Some(75));
                assert_eq!(reply.completion_tokens,3);
                assert!(reply.usage_exact);
            }
        }
        server.abort();
        crate::test_support::cleanup_dir(root);
    }

    #[tokio::test]
    async fn anthropic_native_stream_translates_messages_tools_and_usage() {
        use axum::{routing::post, Router, Json};
        use std::sync::{Arc, Mutex};
        let observed = Arc::new(Mutex::new(Vec::<Value>::new()));
        let captured = observed.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = Router::new().route(
            "/messages",
            post(move |headers: axum::http::HeaderMap, Json(body): Json<Value>| {
                let captured = captured.clone();
                async move {
                    captured.lock().unwrap().push(json!({
                        "headerKey": headers.get("x-api-key").and_then(|v| v.to_str().ok()),
                        "headerVersion": headers.get("anthropic-version").and_then(|v| v.to_str().ok()),
                        "body": body,
                    }));
                    let events = [
                        json!({"type":"message_start","message":{"usage":{"input_tokens":10,"output_tokens":0}}}),
                        json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
                        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"안녕"}}),
                        json!({"type":"content_block_stop","index":0}),
                        json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"tool_1","name":"workspace_read","input":{}}}),
                        json!({"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"path\":\"x\"}"}}),
                        json!({"type":"content_block_stop","index":1}),
                        json!({"type":"message_delta",
                            "delta":{"stop_reason":"tool_use"},
                            "usage":{"output_tokens":5}}),
                        json!({"type":"message_stop"}),
                    ];
                    let payload = events
                        .iter()
                        .map(|event| format!("event: x\ndata: {event}\n\n"))
                        .collect::<String>();
                    ([(axum::http::header::CONTENT_TYPE, "text/event-stream")], payload)
                }
            }),
        );
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let root = std::env::temp_dir().join(format!("dominion-anthropic-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config = crate::config::Config {
            port: 0, data_dir: root.clone(), web_dir: root.join("web"), workspace: root.clone(),
        };
        let state = AppState::new(
            config,
            crate::db::Store::open(&root.join("db.sqlite")).unwrap(),
            crate::vault::Vault::open(&root.join("keys.json")),
        );
        let provider = ProviderRef {
            id: "anthropic".into(), name: "Anthropic".into(),
            base_url: format!("http://{address}"), api_key: "secret".into(),
            model: "claude-test".into(), tool_mode: "native".into(),
            reasoning_protocol: "anthropic".into(), local: false,
            context_tokens: None, max_output_tokens: Some(4096),
            requests_per_minute: None, kind: "anthropic".into(), account_id: None,
        };
        let request = TurnRequest::from_value(&json!({
            "input":"안녕","sessionId":"s","autoLearning":false
        })).unwrap();
        let messages = vec![
            json!({"role":"system","content":"system rule"}),
            json!({"role":"user","content":"안녕"}),
            json!({"role":"assistant","content":"","tool_calls":[
                {"id":"call_1","type":"function","function":{"name":"workspace_read","arguments":"{\"path\":\"x\"}"}}
            ]}),
            json!({"role":"tool","tool_call_id":"call_1","content":"ok"}),
        ];
        let tools = vec![json!({"type":"function","function":{
            "name":"workspace_read","description":"read",
            "parameters":{"type":"object","properties":{"path":{"type":"string"}}}
        }})];
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let completion = stream_completion_once(
            &state, &reqwest::Client::new(), &provider, &messages, &tools,
            &request, "s", &tx, false,
        ).await.unwrap();
        assert_eq!(completion.content, "안녕");
        assert_eq!(completion.usage, 15);
        assert_eq!(completion.tool_calls.len(), 1);
        assert_eq!(completion.tool_calls[0].name, "workspace_read");
        assert_eq!(
            serde_json::from_str::<Value>(&completion.tool_calls[0].arguments).unwrap(),
            json!({"path":"x"})
        );
        let calls = observed.lock().unwrap();
        let body = &calls[0]["body"];
        assert_eq!(calls[0]["headerKey"], "secret");
        assert_eq!(calls[0]["headerVersion"], "2023-06-01");
        assert_eq!(anthropic_message_text(&body["system"]), "system rule");
        assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
        assert!(completion.continuity.is_some());
        assert_eq!(body["messages"][0]["content"][0]["type"], "text");
        assert_eq!(body["messages"][1]["content"][0]["type"], "tool_use");
        assert_eq!(body["messages"][2]["content"][0]["type"], "tool_result");
        assert_eq!(body["tools"][0]["input_schema"]["type"], "object");
        drop(calls);
        // Confirm that editing reaches the actual Anthropic HTTP payload;
        // the durable input and assistant/tool IDs are not modified.
        let mut pressure = vec![
            json!({"role":"system","content":"Keep user's objective unchanged"}),
            json!({"role":"user","content":"Continue the same task"}),
        ];
        for (id, name, content) in [
            ("old1","workspace_read","A".repeat(28_000)),
            ("old2","file_read","B".repeat(28_000)),
            ("write","workspace_write","write receipt".repeat(450)),
            ("error","workspace_read",json!({"error":"permission denied","text":"z".repeat(5_000)}).to_string()),
            ("new1","workspace_read","recent-one".repeat(500)),
            ("new2","workspace_read","recent-two".repeat(500)),
            ("new3","workspace_read","recent-three".repeat(500)),
        ] {
            pressure.push(json!({"role":"assistant","content":"","tool_calls":[{
                "id":id,"type":"function",
                "function":{"name":name,"arguments":"{}"}
            }]}));
            pressure.push(json!({"role":"tool","tool_call_id":id,"content":content}));
        }
        let original=pressure.clone();
        let mut limited=provider.clone();
        limited.context_tokens=Some(28_000);
        let (tx2,_rx2)=tokio::sync::mpsc::unbounded_channel();
        let _completion=stream_completion_once(
            &state, &reqwest::Client::new(), &limited, &pressure, &[],
            &request, "s", &tx2, false,
        ).await.unwrap();
        let bodies=observed.lock().unwrap();
        assert_eq!(bodies.len(),2);
        let sent=bodies[1]["body"]["messages"].to_string();
        assert!(sent.contains("compacted"), "large old reads must be reduced");
        assert!(state.store.recent_audit(200).iter().any(|row|
            row["event"]=="chat.context_edit_prepared"
            && row["detail"]["wire"]=="anthropic"
            && row["detail"]["removedJsonCharsEstimate"].as_u64().unwrap_or(0)>=8_000
            && row["detail"]["billedTokenSavings"].is_null()),
            "the reduction must be observable without inventing actual billed tokens");
        assert!(sent.contains("recent-three"), "latest tool observations survive");
        assert!(sent.contains("write receipt"), "write result must survive");
        assert!(sent.contains("permission denied"), "tool errors must survive");
        assert_eq!(pressure,original, "provider must only edit its transmitted copy");
        server.abort();
        let _ = std::fs::remove_dir_all(root);
    }
