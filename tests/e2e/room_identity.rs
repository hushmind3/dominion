//! room identity E2E contracts backed by the shared real-process fixture.
use super::*;

#[test]
fn thinking_off_overrides_saved_agent_and_provider_settings_on_wire() {
    let _serial=serial();
    let (port, requests)=scripted_provider(|_|vec![json!({
        "choices":[{"delta":{"content":"off-ack"},"finish_reason":"stop"}],
        "usage":{"prompt_tokens":28,"completion_tokens":3,"total_tokens":31}
    })]);
    let app=TestApp::new(port,"native");
    let provider=app.get("/api/providers").as_array().unwrap()[0].clone();
    let mut configured=provider.clone();
    configured["reasoningProtocol"]=json!("deepseek");
    configured["reasoningEffort"]=json!("high");
    app.post("/api/providers",&configured);
    let agent=app.post("/api/agents",&json!({
        "name":"effort-agent","systemPrompt":"standalone",
        "reasoningEffort":"high"
    }));
    let session=app.post("/api/sessions",&json!({
        "title":"thinking off","agentId":agent["id"],
        "providerId":configured["id"],"model":configured["model"]
    }));
    let stream=app.chat(&json!({
        "sessionId":session["id"],"agentId":agent["id"],
        "providerId":configured["id"],"model":configured["model"],
        "input":"안녕","thinking":false,"toolsEnabled":false,
        "toolsExecutionEnabled":false,"autoLearning":false
    }));
    assert!(stream.contains("off-ack"),"{stream}");
    let captured=requests.lock().unwrap();
    assert_eq!(captured.len(),1);
    assert_eq!(captured[0]["thinking"]["type"],"disabled",
        "explicit off must reach DeepSeek wire even with saved high tier");
    assert!(captured[0].get("reasoning_effort").is_none(),
        "a saved reasoning tier must not silently re-enable thinking");
    assert!(captured[0].get("tools").is_none(),
        "disabled tool access must not leak tool schemas");
}

#[test]
fn shared_agent_empty_and_reset_prompts_match_real_provider_wire() {
    let _serial=serial();
    let (port, requests)=scripted_provider(|_|vec![json!({
        "choices":[{"delta":{"content":"prompt-ack"},"finish_reason":"stop"}],
        "usage":{"prompt_tokens":32,"completion_tokens":3,"total_tokens":35}
    })]);
    let app=TestApp::new(port,"native");
    let agent=app.post("/api/agents",&json!({
        "name":"prompt-agent","systemPrompt":"AGENT_BASE_PERSONA"
    }));
    let agent_id=agent["id"].as_str().unwrap();
    let session=app.post("/api/sessions",&json!({
        "title":"prompt wire comparison","agentId":agent_id
    }));
    let session_id=session["id"].as_str().unwrap();
    let send=|app:&TestApp|app.chat(&json!({
        "sessionId":session_id,"agentId":agent_id,"input":"안녕",
        "toolsEnabled":false,"autoLearning":false,"thinking":false
    }));
    let last_wire=||{
        requests.lock().unwrap().last().unwrap()["messages"][0]["content"]
            .as_str().unwrap().to_string()
    };
    let common=app.post("/api/settings/system-prompt/override",
        &json!({"prompt":"GLOBAL_PROMPT_SENTINEL"}));
    assert_eq!(common["overrideActive"],true);
    let preview=app.get("/api/settings/system-prompt/preview?input=%EC%95%88%EB%85%95&toolsEnabled=false");
    assert_eq!(preview["systemPrompt"],"GLOBAL_PROMPT_SENTINEL");
    assert!(send(&app).contains("prompt-ack"));
    assert_eq!(last_wire(),preview["systemPrompt"]);

    let agent_saved=app.post("/api/settings/system-prompt/override",
        &json!({"agentId":agent_id,"prompt":"AGENT_OVERRIDE_SENTINEL"}));
    assert_eq!(agent_saved["overrideActive"],true);
    let scoped_preview=app.get(&format!(
        "/api/settings/system-prompt/preview?input=%EC%95%88%EB%85%95&toolsEnabled=false&agentId={agent_id}"));
    assert_eq!(scoped_preview["effectiveOverrideScope"],"agent");
    assert!(send(&app).contains("prompt-ack"));
    assert_eq!(last_wire(),scoped_preview["systemPrompt"]);
    assert_eq!(last_wire(),"AGENT_OVERRIDE_SENTINEL");

    let empty=app.post("/api/settings/system-prompt/override",
        &json!({"agentId":agent_id,"prompt":""}));
    assert_eq!(empty["overrideActive"],true);
    assert!(send(&app).contains("prompt-ack"));
    assert_eq!(last_wire(),"","empty override must not resurrect default persona");

    let reset_agent=app.post("/api/settings/system-prompt/override",
        &json!({"agentId":agent_id,"prompt":null}));
    assert_eq!(reset_agent["overrideActive"],false);
    assert!(send(&app).contains("prompt-ack"));
    assert_eq!(last_wire(),"GLOBAL_PROMPT_SENTINEL");

    let reset_common=app.post("/api/settings/system-prompt/override",
        &json!({"prompt":null}));
    assert_eq!(reset_common["overrideActive"],false);
    assert!(send(&app).contains("prompt-ack"));
    assert!(last_wire().contains("DOMINION"),
        "reset must recover generated built-in identity");
    assert_eq!(requests.lock().unwrap().len(),5);
}

#[test]
fn private_chat_selects_one_current_context_and_evicts_old_long_input() {
    let _serial=serial();
    let (port,requests)=scripted_provider(|body|{
        let text=body.to_string();
        let content=if is_compaction(body){
            let mut summary=String::from("이전 사용자 지시 요약: ");
            for marker in ["OLD_LARGE_MARKER_PRIVATE","NEW_LARGE_MARKER_PRIVATE"] {
                if text.contains(marker){summary.push_str(marker);summary.push(' ');}
            }
            summary
        }else{"private-ack".to_string()};
        vec![json!({"choices":[{"delta":{"content":content},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":128,"completion_tokens":4,"total_tokens":132}})]
    });
    let app=TestApp::new(port,"native");
    let session=app.post("/api/sessions",&json!({"title":"private context budget"}));
    // An old complete turn larger than the retired 24K summary input cap
    // must still compact when it fits the selected model window.
    let old=format!("OLD_LARGE_MARKER_PRIVATE:{}","A".repeat(110_000));
    let new=format!("NEW_LARGE_MARKER_PRIVATE:{}","B".repeat(24_000));
    for input in [old.as_str(),"short follow-up",new.as_str(),"latest question"] {
        let stream=app.chat(&json!({"sessionId":session["id"],"input":input,"toolsEnabled":false,"autoLearning":false,"thinking":false}));
        assert!(stream.contains("private-ack"),"{stream}");
    }
    let captured=requests.lock().unwrap();
    let chat=captured.iter().filter(|body|!is_compaction(body)).collect::<Vec<_>>();
    assert_eq!(chat.len(),4,"일반 대화는 턴마다 한 번만 모델을 호출해야 합니다.");
    assert!(captured.iter().any(is_compaction),"오래된 지시를 버리기 전에 압축해야 합니다.");
    let final_wire=chat.last().unwrap().to_string();
    assert!(final_wire.contains("OLD_LARGE_MARKER_PRIVATE"),"이전 결정은 요약으로 이어져야 합니다.");
    assert!(!final_wire.contains(&"A".repeat(1000)),"오래된 대용량 원문을 계속 전송하면 안 됩니다.");
    assert!(final_wire.contains("NEW_LARGE_MARKER_PRIVATE"),"최근 원문은 유지해야 합니다.");
    let messages=app.get(&format!("/api/sessions/{}/messages",session["id"].as_str().unwrap()));
    assert_eq!(messages.as_array().unwrap().len(),8,"요약 때문에 원문이나 세션을 바꾸면 안 됩니다.");
}

/// Automatic context compaction is a real, separate model call. It must not be
/// mistaken for a second chat call on the same owner turn.
fn is_compaction(body:&Value)->bool{
    body["messages"].as_array().and_then(|messages|messages.first())
        .and_then(|message|message["content"].as_str())
        .is_some_and(|text|text.starts_with("대화 연속성을 위한 요약"))
}

/// Measures the actual provider-wire JSON requests; this is not a claimed
/// billed-token percentage (the fake provider's usage is synthetic).
fn private_chat_wire_budget_probe(turns:usize) {
    let _serial=serial();
    let (port,requests)=scripted_provider(|_|vec![json!({
        "choices":[{"delta":{"content":"cost-fixture-ack"},"finish_reason":"stop"}],
        "usage":{"prompt_tokens":128,"completion_tokens":5,"total_tokens":133}
    })]);
    let app=TestApp::new(port,"native");
    let persona=format!("STABLE_PERSONA_COST_FIXTURE_{}", "P".repeat(6_000));
    let agent=app.post("/api/agents",&json!({"name":"cost probe","systemPrompt":persona}));
    let session=app.post("/api/sessions",&json!({
        "title":"private wire budget probe","agentId":agent["id"]}));
    let mut inputs=Vec::new();
    for i in 0..turns {
        let message=format!("WIRE_OWNER_TURN_{i:03}_{}", "Q".repeat(4_000));
        let stream=app.chat(&json!({"sessionId":session["id"],
            "agentId":agent["id"],"input":message,
            "toolsEnabled":false,"autoLearning":false,"thinking":false}));
        assert!(stream.contains("cost-fixture-ack"),"turn {i}: {stream}");
        inputs.push(message);
    }
    let seen=requests.lock().unwrap();
    // Automatic context compaction is a real, separate model call. It must not
    // be mistaken for a second chat call on the same owner turn.
    let chat_requests=seen.iter().filter(|body|!is_compaction(body)).collect::<Vec<_>>();
    assert_eq!(chat_requests.len(),turns,"each owner turn should require exactly one chat model call");
    let observed=chat_requests.iter().map(|body|body.to_string().len()).sum::<usize>();
    let static_bytes=chat_requests[0]["messages"][0].to_string().len();
    let naive=(0..turns).map(|i|static_bytes+
        inputs[..=i].iter().map(String::len).sum::<usize>()).sum::<usize>();
    let compacted=seen.iter().any(is_compaction);
    if turns==10 {
        assert!(!compacted,"40KB of history fits the unreported route's 32K operating fallback");
    } else {
        assert!(compacted,"long fallback-route history must be summarized before eviction");
        assert!(observed<naive,
            "compacted context should cost less than full replay: observed {observed} vs {naive}");
    }
    let last=chat_requests.last().unwrap().to_string();
    assert!(last.contains(&format!("WIRE_OWNER_TURN_{:03}",turns-1)));
    assert_eq!(last.contains("WIRE_OWNER_TURN_000_"),!compacted,
        "history that fits the effective window stays intact; represented old turns use the summary");
    assert!(!last.contains("Current date:"),
        "a token-cost probe does not request current dates");
    assert!(!last.contains("dominion_tool_search"),
        "model-only chat must not send an irrelevant discovery schema");
    let executions=app.get("/api/executions");
    let latest=executions.as_array().unwrap().iter().find(|run|run["sessionId"]==session["id"]).unwrap();
    let execution=app.get(&format!("/api/executions/{}",latest["id"].as_str().unwrap()));
    assert_eq!(execution["inputContext"]["contextCapacitySource"],"fallback");
    assert_eq!(execution["inputContext"]["providerContextTokens"],Value::Null);
    assert_eq!(execution["inputContext"]["effectiveContextTokens"],32768);
    eprintln!("PRIVATE_CONTEXT_WIRE_PROBE turns={turns} requests={turns} observed_json_bytes={observed} naive_unbounded_json_bytes={naive} ratio={:.3}",
        observed as f64 / naive as f64);
    drop(seen);
    let greeting=app.chat(&json!({"sessionId":session["id"],
        "agentId":agent["id"],"input":"안녕",
        "toolsEnabled":true,"autoLearning":false,"thinking":false}));
    assert!(greeting.contains("cost-fixture-ack"));
    let calls=requests.lock().unwrap();
    let mut chat_calls=calls.iter().filter(|body|!is_compaction(body)).cloned().collect::<Vec<_>>();
    assert_eq!(chat_calls.len(),turns+1);
    let social=chat_calls.pop().unwrap();
    let social_messages=social["messages"].as_array().unwrap();
    assert_eq!(social_messages.len(),2,
        "an ordinary greeting after a long task must carry only identity and current owner text");
    assert!(!social.to_string().contains("WIRE_OWNER_TURN_"),
        "earlier large task messages must stay in SQLite, not the social provider request");
    assert!(!social.to_string().contains("dominion_tool_search"),
        "a social request must not incur tool schemas");
    eprintln!("PRIVATE_CONTEXT_SOCIAL turns_before={turns} social_wire_bytes={}",
        social.to_string().len());
}

#[test]
fn private_chat_ten_turn_wire_budget_regression() {
    private_chat_wire_budget_probe(10);
}

#[test]
fn private_chat_hundred_turn_wire_budget_regression() {
    private_chat_wire_budget_probe(100);
}

#[test]
fn failed_auto_compaction_keeps_the_owners_turn_alive_without_losing_originals() {
    let _serial=serial();
    let (port,requests)=scripted_provider(|body|{
        if is_compaction(body) {
            // An empty summary used to abort the whole owner turn.
            return vec![json!({
                "choices":[{"delta":{"content":""},"finish_reason":"stop"}],
                "usage":{"prompt_tokens":64,"completion_tokens":0,"total_tokens":64}
            })];
        }
        vec![json!({
            "choices":[{"delta":{"content":"graceful-ack"},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":128,"completion_tokens":2,"total_tokens":130}
        })]
    });
    let app=TestApp::new(port,"native");
    let agent=app.post("/api/agents",&json!({"name":"graceful agent","systemPrompt":"persona"}));
    let session=app.post("/api/sessions",&json!({
        "title":"graceful compaction","agentId":agent["id"]
    }));
    let session_id=session["id"].as_str().unwrap();
    let mut stream=String::new();
    for i in 0..24 {
        let message=format!("GRACEFUL_TURN_{i:03}_{}","Q".repeat(4_000));
        stream=app.chat(&json!({"sessionId":session_id,"agentId":agent["id"],
            "input":message,"toolsEnabled":false,"autoLearning":false,"thinking":false}));
        assert!(stream.contains("graceful-ack"),"turn {i} must still answer: {stream}");
    }
    assert!(stream.contains("context_compaction"),"the owner is told compaction was skipped");
    let seen=requests.lock().unwrap();
    assert!(seen.iter().any(is_compaction),"the long history really attempted auto-compaction");
    drop(seen);
    let messages=app.get(&format!("/api/sessions/{session_id}/messages"));
    let stored=messages.as_array().into_iter().flatten().filter(|message|
        message["content"].as_str().is_some_and(|text|text.contains("GRACEFUL_TURN_"))
    ).count();
    assert_eq!(stored,24,"every owner message stays in SQLite even when the summary failed");
    let executions=app.get("/api/executions");
    let latest=executions.as_array().unwrap().iter().find(|run|run["sessionId"]==session_id).unwrap();
    let execution=app.get(&format!("/api/executions/{}",latest["id"].as_str().unwrap()));
    let failure=execution["inputContext"]["contextCompactionError"].as_str().unwrap_or_default();
    assert!(failure.contains("보존"),"the skipped summary reason is recorded: {failure}");
}

fn local_search_page(results:bool)->(u16,Arc<Mutex<usize>>){
    let listener=TcpListener::bind("127.0.0.1:0").unwrap();
    let port=listener.local_addr().unwrap().port();
    let observed=Arc::new(Mutex::new(0usize));
    let calls=observed.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream)=stream else {break};
            *calls.lock().unwrap()+=1;
            let mut read=[0u8;4096];
            let _=stream.set_read_timeout(Some(Duration::from_secs(3)));
            let _=stream.read(&mut read);
            let body=if results {
                "<html><a class=\"result__a\" href=\"https://example.org/verified-2026\">2026 official release</a></html>"
            } else {
                "<html><body>no results</body></html>"
            };
            let response=format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),body);
            let _=stream.write_all(response.as_bytes());
        }
    });
    (port,observed)
}

#[test]
fn private_web_search_must_execute_and_receipt_before_model_response() {
    let _serial=serial();
    let (port,captured)=scripted_provider(|_|vec![json!({
        "choices":[{"delta":{"content":"verified research answer"},"finish_reason":"stop"}],
        "usage":{"prompt_tokens":500,"completion_tokens":6,"total_tokens":506}
    })]);
    let (web_port,search_requests)=local_search_page(true);
    let endpoint=format!("http://127.0.0.1:{web_port}/html/");
    let app=TestApp::new_with_env(port,"native",
        &[("DOMINION_WEB_SEARCH_TEST_ENDPOINT",&endpoint)]);
    let session=app.post("/api/sessions",&json!({"title":"required real web research"}));
    let input="2026년 Rust 자료 웹에서 검색해줘";
    let events=app.chat(&json!({"sessionId":session["id"],"input":input,
        "toolsEnabled":true,"toolsExecutionEnabled":true,
        "autoLearning":false,"thinking":false}));
    assert!(events.contains("verified research answer"),"{events}");
    assert!(events.contains("web_research"),"tool verification event missing: {events}");
    assert!(events.contains("web_search"),"tool execution not visible: {events}");
    assert_eq!(*search_requests.lock().unwrap(),1,
        "explicit search must issue one real outbound request");
    let seen=captured.lock().unwrap();
    assert_eq!(seen.len(),1,"tool preflight should not spend a separate model call");
    let wire=&seen[0];
    assert!(wire.to_string().contains("https://example.org/verified-2026"),
        "model must receive actual observed source URLs");
    let messages=wire["messages"].as_array().unwrap();
    assert!(messages.iter().any(|r|r["role"]=="assistant"
        &&r["tool_calls"].as_array().is_some_and(|c|c.iter().any(|v|
            v["function"]["name"]=="web_search"))),
        "real search must appear in compatible assistant/tool-call history");
    assert!(messages.iter().any(|r|r["role"]=="tool" &&
        r["content"].as_str().is_some_and(|v|v.contains("verified-2026"))));
    let saved=app.get(&format!("/api/sessions/{}/messages",
        session["id"].as_str().unwrap()));
    assert!(saved.as_array().unwrap().iter().any(|r|r["role"]=="tool" &&
        r["content"].as_str().is_some_and(|v|v.contains("verified-2026"))),
        "receipt must persist into SQLite history");
    assert!(!wire.to_string().contains("_dominion_context_snapshot"));
}

#[test]
fn private_web_search_disabled_or_empty_fails_without_fabricated_answer() {
    let _serial=serial();
    let (port,captured)=scripted_provider(|_|vec![json!({
        "choices":[{"delta":{"content":"fabricated result"},"finish_reason":"stop"}],
        "usage":{"prompt_tokens":10,"completion_tokens":3,"total_tokens":13}
    })]);
    let (web_port,search_requests)=local_search_page(false);
    let endpoint=format!("http://127.0.0.1:{web_port}/html/");
    let app=TestApp::new_with_env(port,"native",
        &[("DOMINION_WEB_SEARCH_TEST_ENDPOINT",&endpoint)]);
    let session=app.post("/api/sessions",&json!({"title":"unavailable search"}));
    let disabled=app.chat(&json!({"sessionId":session["id"],
        "input":"2026년 최신자료 인터넷 검색해줘",
        "toolsEnabled":false,"toolsExecutionEnabled":false,
        "autoLearning":false}));
    assert!(!disabled.contains("fabricated result"));
    assert!(disabled.contains("도구 실행"),"{disabled}");
    assert_eq!(*search_requests.lock().unwrap(),0,
        "disabled tool must not issue a public request");
    let failed=app.chat(&json!({"sessionId":session["id"],
        "input":"2026년 공식 문서 웹에서 검색해줘",
        "toolsEnabled":true,"toolsExecutionEnabled":true,
        "autoLearning":false}));
    assert!(!failed.contains("fabricated result"),"{failed}");
    assert!(failed.contains("검색 공급자")||failed.contains("검색 결과"),"{failed}");
    assert_eq!(*search_requests.lock().unwrap(),1);
    assert!(captured.lock().unwrap().is_empty(),
        "unverified research must not create a fluent, unsupported model answer");
}

#[test]
fn backend_extensions_are_isolated_from_the_core_conversation() {
    let _serial=serial();
    let (port,captured)=scripted_provider(|_|vec![json!({
        "choices":[{"delta":{"content":"core survives disabled extensions"},"finish_reason":"stop"}],
        "usage":{"prompt_tokens":90,"completion_tokens":5,"total_tokens":95}
    })]);
    let app=TestApp::new(port,"native");
    let session=app.post("/api/sessions",&json!({
        "title":"extension isolation proof",
        "extensions":{"mcp":false,"memory":false,"skills":false,"channels":false}
    }));
    assert_eq!(session["extensions"]["memory"],false);
    let id=session["id"].as_str().unwrap();
    let all=app.get("/api/extensions/runtime");
    assert_eq!(all["enabled"]["mcp"],true,
        "the default global policy does not forcibly disable existing users");
    let stream=app.chat(&json!({"sessionId":id,
        "input":"기억을 쓰지 말고 오늘의 생각을 설명해",
        "toolsEnabled":true,"toolsExecutionEnabled":true,
        "autoLearning":true,"thinking":false}));
    assert!(stream.contains("core survives disabled extensions"),"{stream}");
    let saved=app.get(&format!("/api/sessions/{id}/messages"));
    assert!(saved.as_array().unwrap().iter().any(|m|m["role"]=="user"));
    assert!(saved.as_array().unwrap().iter().any(|m|m["role"]=="assistant"));
    let seen=captured.lock().unwrap();
    assert_eq!(seen.len(),1);
    let body=&seen[0];
    let tools=body["tools"].as_array().cloned().unwrap_or_default();
    assert!(tools.iter().all(|t|{
        let name=t["function"]["name"].as_str().unwrap_or("");
        name!="memory_search"&&name!="memory_store"&&
            name!="skill_view"&&name!="skill_propose"&&
            !name.starts_with("mcp__")
    }),"disabled extension tools were advertised: {body}");
    assert!(!body.to_string().contains("Enabled skills index"));
    drop(seen);
    let updated=app.post(&format!("/api/sessions/{id}/extensions"),
        &json!({"mcp":false,"memory":false,"skills":false,"channels":true}));
    assert_eq!(updated["extensions"]["channels"],true);
    assert_eq!(app.get(&format!("/api/sessions/{id}"))["extensions"]["mcp"],false);
    let global=app.post("/api/extensions/runtime",&json!({
        "mcp":false,"memory":false,"skills":false,"channels":false
    }));
    assert_eq!(global["enabled"]["channels"],false);
    assert_eq!(app.get("/api/extensions/runtime")["enabled"]["memory"],false);
    assert_eq!(app.get("/api/mcp/discover"),json!([]),
        "globally disabled MCP must not enumerate remote servers");
    let exposed=app.get("/api/tools");
    assert!(exposed.as_array().unwrap().iter().all(|tool|{
        let name=tool["name"].as_str().unwrap_or("");
        name!="memory_search"&&name!="memory_store"&&name!="skill_view"
            &&name!="skill_propose"&&!name.starts_with("mcp__")
    }),"the host must not advertise globally disabled add-ons: {exposed}");
    // The runtime policy does not erase the core's transcript.
    let persisted=app.get(&format!("/api/sessions/{id}/messages"));
    assert_eq!(persisted.as_array().unwrap().len(),2);
    let invalid=app.client.post(format!("{}/api/extensions/runtime",app.base))
        .json(&json!({"mcp":"off","unknown":false})).send().unwrap();
    assert_eq!(invalid.status(),reqwest::StatusCode::BAD_REQUEST);
}

#[test]
fn common_participant_state_follows_provider_and_protocol_changes() {
    let _serial=serial();
    let (port,requests)=scripted_provider(|body| {
        if body["input"].is_array() {
            vec![json!({"type":"response.output_text.delta","delta":"COMMON_LOGICAL_42"}),json!({"type":"response.completed","response":{"usage":{"input_tokens":100,"output_tokens":5,"total_tokens":105}}})]
        } else if !body["system"].is_null() {
            vec![json!({"type":"message_start","message":{"usage":{"input_tokens":100,"output_tokens":0}}}),json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"COMMON_LOGICAL_42"}}),json!({"type":"message_delta","usage":{"output_tokens":5}}),json!({"type":"message_stop"})]
        } else {
            vec![json!({"choices":[{"delta":{"content":"COMMON_LOGICAL_42"},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5,"total_tokens":105}})]
        }
    });
    let app=TestApp::new(port,"native");
    let agent=app.post("/api/agents",&json!({"name":"portable participant","systemPrompt":"SHARED_IDENTITY_MUST_STAY","providerId":"","model":""}));
    let session=app.post("/api/sessions",&json!({"title":"same logical conversation","agentId":agent["id"]}));
    let mut participant=Value::Null;
    let mut previous_reply=Value::Null;
    for (index,kind) in ["openai","anthropic","codex","ollama"].into_iter().enumerate() {
        let provider=app.post("/api/providers",&json!({"name":format!("{kind} protocol fixture"),"kind":kind,"local":kind=="ollama","baseUrl":format!("http://127.0.0.1:{port}/v1"),"enabled":true,"model":format!("route-{index}"),"accountId":"fixture-account","apiKey":"fixture-only","toolMode":"native"}));
        let stream=app.chat(&json!({"sessionId":session["id"],"agentId":agent["id"],"providerId":provider["id"],"model":provider["model"],"input":if index==0{"식별자를 말해라"}else{"앞서 말한 식별자는?"},"toolsEnabled":false,"autoLearning":false}));
        assert!(stream.contains("COMMON_LOGICAL_42"),"{kind}: {stream}");
        let messages=app.get(&format!("/api/sessions/{}/messages",session["id"].as_str().unwrap()));
        let last=messages.as_array().unwrap().iter().rev().find(|row|row["role"]=="assistant").unwrap();
        let continuity=&last["metadata"]["continuity"];
        if index==0 {participant=continuity["participantId"].clone();}
        assert_eq!(continuity["participantId"],participant,"{kind}");
        assert_eq!(continuity["previousReplyMessageId"],previous_reply,"{kind}");
        previous_reply=last["id"].clone();
        assert!(last["metadata"]["usage"]["cachedPromptTokens"].is_null(),"missing cache telemetry is unknown: {last}");
        let seen=requests.lock().unwrap();
        assert_eq!(seen.len(),index+1);
        let body=seen.last().unwrap();
        assert!(body.to_string().contains("SHARED_IDENTITY_MUST_STAY"));
        if index>0 {assert!(body.to_string().contains("COMMON_LOGICAL_42"));}
        if kind=="anthropic" {
            assert_eq!(body["system"][0]["cache_control"]["type"],"ephemeral");
        } else {assert!(body["prompt_cache_key"].is_string());}
    }
}


#[test]
fn strict_provider_cache_rejection_is_learned_and_keeps_the_same_conversation() {
    let _serial=serial();
    for kind in ["ollama","anthropic"] {
        let (port,requests)=scripted_provider(|body| {
            let field=if body["prompt_cache_key"].is_string(){Some("prompt_cache_key")}
                else if body["system"].as_array().is_some_and(|parts|parts.iter().any(|part|part.get("cache_control").is_some())){Some("cache_control")}else{None};
            if let Some(field)=field {
                return vec![json!({"_testHttpStatus":400,"body":{"error":{"param":field,"message":format!("Unsupported parameter: {field}")}}})];
            }
            if !body["system"].is_null() {
                vec![json!({"type":"message_start","message":{"usage":{"input_tokens":30}}}),json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"state kept"}}),json!({"type":"message_delta","usage":{"output_tokens":3}}),json!({"type":"message_stop"})]
            } else {
                vec![json!({"choices":[{"delta":{"content":"state kept"},"finish_reason":"stop"}],"usage":{"prompt_tokens":30,"completion_tokens":3,"total_tokens":33}})]
            }
        });
        let app=TestApp::new(port,"native");
        let provider=app.post("/api/providers",&json!({"name":"strict wire fixture","kind":kind,"local":kind=="ollama","baseUrl":format!("http://127.0.0.1:{port}/v1"),"enabled":true,"model":"strict-model","toolMode":"native"}));
        let agent=app.post("/api/agents",&json!({"name":"strict participant","systemPrompt":"FULL_IDENTITY","providerId":provider["id"],"model":"strict-model"}));
        let session=app.post("/api/sessions",&json!({"title":"strict provider","agentId":agent["id"]}));
        let mut participant=Value::Null;
        for index in 0..2 {
            let stream=app.chat(&json!({"sessionId":session["id"],"agentId":agent["id"],"input":"안녕","toolsEnabled":false,"autoLearning":false}));
            assert!(stream.contains("state kept"),"{kind}: {stream}");
            let rows=app.get(&format!("/api/sessions/{}/messages",session["id"].as_str().unwrap()));
            let last=rows.as_array().unwrap().iter().rev().find(|row|row["role"]=="assistant").unwrap();
            let continuity=&last["metadata"]["continuity"];
            if index==0 {participant=continuity["participantId"].clone();}
            assert_eq!(continuity["participantId"],participant);
            assert_eq!(continuity["cacheHintAcceptance"],false);
            assert_eq!(continuity["httpRequests"],if index==0{2}else{1});
            assert!(last["metadata"]["usage"]["cachedPromptTokens"].is_null());
            let seen=requests.lock().unwrap();
            assert_eq!(seen.len(),if index==0{2}else{3});
            assert!(seen.last().unwrap().to_string().contains("FULL_IDENTITY"));
        }
    }
}


#[test]
fn room_bot_continuity_is_distinct_and_survives_an_engine_restart() {
    let _serial=serial();
    let (port,requests)=scripted_provider(|_|vec![
        json!({"type":"response.output_text.delta","delta":"MY_BOT_PREVIOUS_ANSWER_42"}),
        json!({"type":"response.completed","response":{"usage":{"input_tokens":200,"input_tokens_details":{"cached_tokens":128},"output_tokens":10,"total_tokens":210}}}),
    ]);
    let app=TestApp::new(port,"native");
    let provider=app.post("/api/providers",&json!({"name":"continuity","kind":"codex","baseUrl":format!("http://127.0.0.1:{port}/codex"),"accountId":"fixture-account","apiKey":"fixture-only","enabled":true,"model":"fixture-model"}));
    let a=app.post("/api/agents",&json!({"name":"A","systemPrompt":"A identity stays verbatim","providerId":provider["id"],"model":"fixture-model"}));
    let b=app.post("/api/agents",&json!({"name":"B","systemPrompt":"B identity stays verbatim","providerId":provider["id"],"model":"fixture-model"}));
    let room=app.post("/api/rooms",&json!({"name":"continuous bots","agentIds":[a["id"],b["id"]],"routingMode":"mentioned","rounds":1,"autoModels":false,"autoLearning":false,"toolsEnabled":false,"models":[{"providerId":provider["id"],"model":"fixture-model","reasoningEffort":"low"}]}));
    fn send(app:&TestApp,room:&Value,agent:&Value,input:&str) {
        let submitted=app.post(&format!("/api/rooms/{}/messages",room["id"].as_str().unwrap()),&json!({"input":input,"agentIds":[agent["id"]]}));
        let job=submitted["job"]["id"].as_str().unwrap();
        let deadline=Instant::now()+Duration::from_secs(10);
        loop {
            let record=app.get(&format!("/api/jobs/{job}"));
            if record["status"]=="completed" {break;}
            assert_ne!(record["status"],"failed","{record}");
            assert!(Instant::now()<deadline,"{record}");
            std::thread::sleep(Duration::from_millis(40));
        }
    }
    send(&app,&room,&a,"처음 선택한 식별자를 말해라.");
    send(&app,&room,&b,"동료도 자기 식별자를 말해라.");
    let root=app._root.clone();
    drop(app);
    let app=TestApp::from_root(port,"native",root,&[]);
    send(&app,&room,&a,"앞서 네가 말했던 식별자는?");
    let seen=requests.lock().unwrap();
    assert_eq!(seen.len(),3,"no extra model for continuity");
    assert_eq!(seen[0]["prompt_cache_key"],seen[2]["prompt_cache_key"]);
    assert_ne!(seen[0]["prompt_cache_key"],seen[1]["prompt_cache_key"]);
    assert_eq!(seen[0]["instructions"],seen[2]["instructions"]);
    assert!(seen[0]["instructions"].as_str().unwrap().contains("A identity stays verbatim"));
    assert!(seen[1]["instructions"].as_str().unwrap().contains("B identity stays verbatim"));
    for request in seen.iter() {
        let headers=request["_testHttpHeaders"].as_str().unwrap().to_lowercase();
        assert!(headers.contains("session_id:"));
        assert!(headers.contains(&format!("x-client-request-id: {}",request["prompt_cache_key"].as_str().unwrap())));
        assert!(request.get("prompt_cache_options").is_none(),"consumer Codex owns cache policy");
    }
    assert!(seen[2]["input"].as_array().unwrap().iter().any(|row|row["role"]=="assistant" && row["content"][0]["text"]=="MY_BOT_PREVIOUS_ANSWER_42"));
    let messages=app.get(&format!("/api/rooms/{}/messages",room["id"].as_str().unwrap()));
    let rows=messages.as_array().unwrap();
    let last=rows.iter().rev().find(|row|row["role"]=="assistant").unwrap();
    assert_eq!(last["metadata"]["continuity"]["samePrefixAsPreviousRequest"],true);
    assert_eq!(last["metadata"]["usage"]["cachedPromptTokens"],128);
    assert_eq!(last["metadata"]["usage"]["uncachedPromptTokens"],72);
    let c=Connection::open(app._root.join("runtime/dominion.sqlite")).unwrap();
    let saved:String=c.query_row("SELECT data FROM records WHERE kind='model_conversation' AND id=?1",[last["metadata"]["continuity"]["id"].as_str().unwrap()],|row|row.get(0)).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&saved).unwrap()["lastReplyMessageId"],last["id"]);
}


#[test]
fn nine_room_participants_keep_actual_request_prefix_across_sliding_windows_and_restart() {
    let _serial=serial();
    let (port,requests)=scripted_provider(|_|vec![
        json!({"type":"response.output_text.delta","delta":"인사했습니다."}),
        json!({"type":"response.completed","response":{"usage":{"input_tokens":200,"output_tokens":5,"total_tokens":205}}}),
    ]);
    let mut app=TestApp::new(port,"native");
    let provider=app.post("/api/providers",&json!({"name":"prefix fixture","kind":"codex","baseUrl":format!("http://127.0.0.1:{port}/codex"),"accountId":"fixture-account","apiKey":"fixture-only","enabled":true,"model":"fixture-model"}));
    let agents=(0..9).map(|i|app.post("/api/agents",&json!({"name":format!("participant-{i}"),"systemPrompt":format!("VERBATIM_IDENTITY_{i}"),"providerId":provider["id"],"model":"fixture-model"}))).collect::<Vec<_>>();
    let room=app.post("/api/rooms",&json!({"name":"nine continuous participants","agentIds":agents.iter().map(|a|a["id"].clone()).collect::<Vec<_>>(),"routingMode":"discussion","rounds":1,"maxTurns":9,"autoModels":false,"autoLearning":false,"toolsEnabled":false,"models":[{"providerId":provider["id"],"model":"fixture-model","reasoningEffort":"low"}]}));
    for round in 0..3 {
        if round==2 {
            let root=app._root.clone();drop(app);
            app=TestApp::from_root(port,"native",root,&[]);
        }
        let submitted=app.post(&format!("/api/rooms/{}/messages",room["id"].as_str().unwrap()),&json!({"input":"다들 인사해라","agentIds":agents.iter().map(|a|a["id"].clone()).collect::<Vec<_>>()}));
        let deadline=Instant::now()+Duration::from_secs(20);
        loop {
            let job=app.get(&format!("/api/jobs/{}",submitted["job"]["id"].as_str().unwrap()));
            if job["status"]=="completed" {break;}
            assert_ne!(job["status"],"failed","{job}");
            assert!(Instant::now()<deadline,"{job}");
            std::thread::sleep(Duration::from_millis(30));
        }
        let seen=requests.lock().unwrap();
        assert_eq!(seen.len(),(round+1)*9,"exactly one model call per participant");
        if round>0 {
            for current in &seen[round*9..] {
                let previous=seen[(round-1)*9..round*9].iter().find(|old|old["prompt_cache_key"]==current["prompt_cache_key"]).unwrap();
                assert_eq!(current["instructions"],previous["instructions"]);
                let prefix=previous["input"].as_array().unwrap();
                let next=current["input"].as_array().unwrap();
                // A stable persona/cache key is independent of volatile room
                // status. Repeating a completed owner turn must not resurrect
                // the stale "no replies yet" observation from round one.
                assert!(next.iter().any(|item|item.to_string().contains("다들 인사해라")));
                if round==1 {
                    assert_ne!(next,prefix,"completed room status must refresh");
                    let current_text=json!(next).to_string();
                    assert!(current_text.contains("직전 요청 응답 9/9명."),"{current_text}");
                    assert!(!current_text.contains("첫 주인 요청. 이전 응답 없음"),"{current_text}");
                }
                assert!(!current.to_string().contains("_dominion_"));
            }
        }
    }
}


#[test]
fn codex_effort_survives_agent_bulk_chat_override_and_room_selection() {
    let _serial = serial();
    let (port, requests) = scripted_provider(|_| vec![
        json!({"type":"response.output_text.delta","delta":"확인했습니다."}),
        json!({"type":"response.completed","response":{"usage":{"input_tokens":30,"output_tokens":5,"total_tokens":35}}}),
    ]);
    let app = TestApp::new(port,"native");
    let provider = app.post("/api/providers", &json!({"name":"Codex test","kind":"codex","baseUrl":format!("http://127.0.0.1:{port}/codex"),"accountId":"test-account","apiKey":"test-only","enabled":true,"model":"catalog-model","reasoningEffort":"high"}));
    // Seed the normalized account catalog, without a real login or generation.
    let catalog = json!({"id":provider["id"],"accountId":"test-account","models":[{"id":"catalog-model","reasoningEfforts":["none","low","medium","high","xhigh","max","ultra"]}]});
    Connection::open(app._root.join("runtime/dominion.sqlite")).unwrap().execute(
        "INSERT INTO records(kind,id,data) VALUES('codex_model_catalog',?1,?2)",
        rusqlite::params![provider["id"].as_str().unwrap(),catalog.to_string()],
    ).unwrap();
    let agent = app.post("/api/agents", &json!({"name":"Effort agent","systemPrompt":"간결하게 응답하세요.","providerId":provider["id"],"model":"catalog-model","reasoningEffort":"ultra","thinking":false}));
    let chat = |effort: Option<&str>, expected:&str| {
        let session=app.post("/api/sessions",&json!({"title":"reasoning","agentId":agent["id"]}));
        let mut body=json!({"sessionId":session["id"],"agentId":agent["id"],"input":"안녕하세요","toolsEnabled":false,"autoLearning":false});
        if let Some(effort)=effort {body["reasoningEffort"]=json!(effort);}
        let before=requests.lock().unwrap().len();
        let stream=app.chat(&body);
        assert!(stream.contains("확인했습니다"),"{stream}");
        let seen=requests.lock().unwrap();
        assert_eq!(seen.len(),before+1,"no discovery/review calls: {seen:?}");
        assert_eq!(seen.last().unwrap()["reasoning"]["effort"],expected);
    };
    chat(None,"ultra");
    for effort in ["xhigh","max","ultra","none"] {chat(Some(effort),effort);}
    let off_session=app.post("/api/sessions",&json!({"title":"off","agentId":agent["id"]}));
    let off=app.chat(&json!({"sessionId":off_session["id"],"agentId":agent["id"],"input":"안녕하세요","thinking":false,"toolsEnabled":false,"autoLearning":false}));
    assert!(off.contains("확인했습니다"),"{off}");
    assert_eq!(requests.lock().unwrap().last().unwrap()["reasoning"]["effort"],"none");
    let bulk=app.post("/api/agents/bulk-model",&json!({"agentIds":[agent["id"]],"providerId":provider["id"],"model":"catalog-model","reasoningEffort":"max"}));
    assert_eq!(bulk["agents"][0]["reasoningEffort"],"max");
    chat(None,"max");
    let mut updated=bulk["agents"][0].clone();updated["reasoningEffort"]=json!("");
    app.post("/api/agents",&updated);
    chat(None,"high"); // Provider default is inherited only when agent/turn are unset.

    let room=app.post("/api/rooms",&json!({"name":"Effort room","agentIds":[agent["id"]],"routingMode":"mentioned","rounds":1,"autoModels":false,"autoLearning":false,"toolsEnabled":false,"reasoningEffort":"xhigh","models":[{"providerId":provider["id"],"model":"catalog-model","reasoningEffort":"ultra"}]}));
    let before=requests.lock().unwrap().len();
    let submitted=app.post(&format!("/api/rooms/{}/messages",room["id"].as_str().unwrap()),&json!({"input":"안녕하세요","agentIds":[agent["id"]]}));
    let job_id=submitted["job"]["id"].as_str().unwrap();
    let deadline=Instant::now()+Duration::from_secs(10);
    loop {
        let job=app.get(&format!("/api/jobs/{job_id}"));
        if job["status"]=="completed" {break;}
        assert!(job["status"]!="failed","{job}");
        assert!(Instant::now()<deadline,"{job}");
        std::thread::sleep(Duration::from_millis(50));
    }
    let seen=requests.lock().unwrap();
    assert_eq!(seen.len(),before+1);
    assert_eq!(seen.last().unwrap()["reasoning"]["effort"],"ultra");
}


#[test]
fn command_failure_persists_actual_evidence() {
    let _serial = serial();
    let (port, _) = scripted_provider(|request| {
        let saw_tool = request["messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|message| message["role"] == "tool");
        if saw_tool {
            vec![
                json!({"choices":[{"delta":{"content":"명령 실패를 확인했습니다."},"finish_reason":"stop"}]}),
            ]
        } else {
            vec![
                json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"failed-shell","type":"function","function":{"name":"shell_exec","arguments":"{\"command\":\"exit 7\"}"}}]},"finish_reason":"tool_calls"}]}),
            ]
        }
    });
    let app = TestApp::new(port, "native");
    app.post("/api/policy", &json!({"autoApproveAll":true}));
    let session = app.post("/api/sessions", &json!({"title":"failure"}));
    let stream =
        app.chat(&json!({"sessionId":session["id"],"input":"실패 명령 실행","autoLearning":false}));
    assert!(stream.contains("tool_error"), "{stream}");
    assert!(!stream.contains("\"type\":\"tool_end\""));
    let executions = app.get("/api/executions");
    let operations = app.get(&format!(
        "/api/executions/{}/operations",
        executions[0]["id"].as_str().unwrap()
    ));
    assert_eq!(operations[0]["status"], "failed");
    assert_eq!(operations[0]["arguments"]["command"], "exit 7");
    assert_eq!(operations[0]["result"]["exitCode"], 7);
}


#[test]
fn compatibility_tools_are_available_and_round_limit_is_a_failure() {
    let _serial = serial();
    let (port, requests) = scripted_provider(|_| {
        vec![
            json!({"choices":[{"delta":{"content":"<tool_call>{\"name\":\"workspace_list\",\"arguments\":{}}</tool_call>"},"finish_reason":"stop"}]}),
        ]
    });
    let app = TestApp::new(port, "compat");
    let session = app.post("/api/sessions", &json!({"title":"limit"}));
    let stream =
        app.chat(&json!({"sessionId":session["id"],"input":"계속 확인","autoLearning":false}));
    // Repeating a read call carries information, so the harness lets the
    // model continue until the round budget; it still must fail and never
    // save a raw tool-call fragment as the final answer.
    assert!(stream.contains("tool_start") || stream.contains("tool_error"), "{stream}");
    assert!(!stream.contains("assistant_saved"), "{stream}");
    let calls = requests.lock().unwrap();
    assert!(calls.len() >= 8, "round budget was not reached: {} calls", calls.len());
    assert!(calls[0]["messages"][0]["content"]
        .as_str()
        .unwrap()
        .contains("workspace_list"));
    assert!(calls[0].get("tools").is_none());
    assert_eq!(app.get("/api/executions")[0]["status"], "failed");
    assert_eq!(app.get("/api/executions")[0]["taskOutcome"], "failed");
    let messages = app.get(&format!(
        "/api/sessions/{}/messages",
        session["id"].as_str().unwrap()
    ));
    assert!(messages
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["role"] == "assistant")
        .all(|row| row["tool_calls"].is_array()));
}


#[test]
fn cancelling_a_stalled_model_does_not_wait_for_network_data() {
    let _serial = serial();
    let (port, _) = scripted_provider(|_| {
        std::thread::sleep(Duration::from_secs(5));
        vec![json!({"choices":[{"delta":{"content":"too late"},"finish_reason":"stop"}]})]
    });
    let app = TestApp::new(port, "native");
    let session = app.post("/api/sessions", &json!({"title":"cancel"}));
    let id = session["id"].as_str().unwrap().to_string();
    let base = app.base.clone();
    let chat_id = id.clone();
    let started = Instant::now();
    let turn = std::thread::spawn(move || {
        reqwest::blocking::Client::new()
            .post(format!("{base}/api/chat"))
            .json(&json!({"sessionId":chat_id,"input":"wait","autoLearning":false}))
            .send()
            .unwrap()
            .text()
            .unwrap()
    });
    while app
        .get("/api/executions/active")
        .as_array()
        .unwrap()
        .is_empty()
    {
        assert!(started.elapsed() < Duration::from_secs(3));
        std::thread::sleep(Duration::from_millis(20));
    }
    app.post(&format!("/api/sessions/{id}/cancel"), &json!({}));
    let stream = turn.join().unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "cancellation stalled"
    );
    assert!(stream.contains("중단"));
    assert!(!stream.contains("too late"));
    assert_eq!(app.get("/api/executions")[0]["status"], "cancelled");
    assert_eq!(app.get("/api/executions")[0]["taskOutcome"], "cancelled");
}


#[test]
fn usage_only_stream_is_failed_but_provider_tokens_stay_accounted() {
    let _serial=serial();
    let (port,requests)=scripted_provider(|_|vec![json!({
        "choices":[],
        "usage":{"prompt_tokens":30,"completion_tokens":8,"total_tokens":38}
    })]);
    let app=TestApp::new(port,"native");
    let session=app.post("/api/sessions",&json!({"title":"usage-only terminal"}));
    let id=session["id"].as_str().unwrap();
    let stream=app.chat(&json!({"sessionId":id,"input":"안녕",
        "toolsEnabled":false,"autoLearning":false}));
    assert!(stream.contains("읽을 수 있는 답변"),"{stream}");
    let executions=app.get("/api/executions");
    let execution=&executions[0];
    assert_eq!(execution["status"],"failed","{execution}");
    let call=&execution["inputContext"]["modelCallUsage"][0];
    assert_eq!(call["promptTokens"],30);
    assert_eq!(call["outputTokens"],8);
    assert_eq!(call["usageExact"],true);
    let usage=app.get(&format!("/api/sessions/{id}/usage"));
    assert!(usage["totalTokens"].as_u64().unwrap_or(0)>=38,
        "failed charged calls must remain in session usage: {usage}");
    assert_eq!(requests.lock().unwrap().len(),1,
        "a charge without an answer must never be automatically replayed");
}

#[test]
fn final_message_only_stream_becomes_one_visible_answer() {
    let _serial=serial();
    let (port,requests)=scripted_provider(|_|vec![json!({
        "choices":[{"message":{"role":"assistant","content":"최종 본문 복원"},
            "finish_reason":"stop"}],
        "usage":{"prompt_tokens":40,"completion_tokens":5,"total_tokens":45}
    })]);
    let app=TestApp::new(port,"native");
    let stream=app.chat(&json!({"input":"안녕","toolsEnabled":false,"autoLearning":false}));
    assert!(stream.contains("최종 본문 복원"),"{stream}");
    let executions=app.get("/api/executions");
    let execution=&executions[0];
    assert_eq!(execution["status"],"completed","{execution}");
    assert_eq!(execution["inputContext"]["modelCallUsage"][0]["finishReason"],"stop");
    assert_eq!(requests.lock().unwrap().len(),1);
}

#[test]
fn length_limited_stream_records_usage_and_never_claims_success() {
    let _serial=serial();
    let (port,requests)=scripted_provider(|_|vec![json!({
        "choices":[{"delta":{"content":"잘린 답변"},"finish_reason":"length"}],
        "usage":{"prompt_tokens":22,"completion_tokens":9,"total_tokens":31}
    })]);
    let app=TestApp::new(port,"native");
    let session=app.post("/api/sessions",&json!({"title":"truncation"}));
    let id=session["id"].as_str().unwrap();
    let stream=app.chat(&json!({"sessionId":id,"input":"설명해",
        "toolsEnabled":false,"autoLearning":false}));
    assert!(stream.contains("출력 토큰 제한"),"{stream}");
    let executions=app.get("/api/executions");
    let execution=&executions[0];
    assert_eq!(execution["status"],"failed","{execution}");
    assert_eq!(execution["inputContext"]["modelCallUsage"][0]["finishReason"],"length");
    assert_eq!(execution["inputContext"]["modelCallUsage"][0]["outputTokens"],9);
    let usage=app.get(&format!("/api/sessions/{id}/usage"));
    assert!(usage["totalTokens"].as_u64().unwrap_or(0)>=31,"{usage}");
    assert_eq!(requests.lock().unwrap().len(),1);
}

#[test]
fn disabled_tools_cannot_be_enabled_by_the_model() {
    let _serial = serial();
    let (port, _) = scripted_provider(|_| {
        vec![
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"forbidden","type":"function","function":{"name":"workspace_write","arguments":"{\"path\":\"forbidden.txt\",\"content\":\"should never exist\"}"}}]},"finish_reason":"tool_calls"}]}),
        ]
    });
    let app = TestApp::new(port, "native");
    app.post("/api/policy", &json!({"autoApproveAll":true}));
    let stream = app.chat(&json!({"input":"대화만","toolsEnabled":false,"autoLearning":false}));
    assert!(stream.contains("도구가 비활성"), "{stream}");
    assert!(!app._root.join("forbidden.txt").exists());
    assert!(app.get("/api/approvals").as_array().unwrap().is_empty());
    assert_eq!(app.get("/api/executions")[0]["status"], "failed");
}


#[test]
fn a_room_greeting_reaches_the_whole_discussion_room() {
    let _serial = serial();
    let (port, requests) = scripted_provider(|_| {
        vec![json!({"choices":[{"delta":{"content":"안녕하세요, 주인님."},"finish_reason":"stop"}]})]
    });
    let app = TestApp::new(port, "native");
    for (id, name) in [("a", "Alice"), ("b", "Bob")] {
        app.post(
            "/api/agents",
            &json!({"id":id,"name":name,"systemPrompt":"독립 참가자","enabled":true}),
        );
    }
    app.post("/api/policy", &json!({"autoApproveAll":true}));
    let room = app.post(
        "/api/rooms",
        &json!({"name":"인사방","agentIds":["a","b"],"routingMode":"discussion","rounds":1,"maxTurns":9,"toolsEnabled":true,"autoLearning":false}),
    );
    let id = room["id"].as_str().unwrap();
    let sent = app.post(
        &format!("/api/rooms/{id}/messages"),
        &json!({"input":"안녕","clientMessageId":"owner-greeting-001"}),
    );
    let job_id = sent["jobId"].as_str().unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let job = app.get(&format!("/api/jobs/{job_id}"));
        let status = job["status"].as_str().unwrap_or("");
        if matches!(status, "completed" | "failed") {
            assert_eq!(status, "completed", "{job}");
            break;
        }
        assert!(Instant::now() < deadline, "{job}");
        std::thread::sleep(Duration::from_millis(25));
    }
    let messages = app.get(&format!("/api/rooms/{id}/messages"));
    let assistants = messages
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["role"] == "assistant")
        .collect::<Vec<_>>();
    assert_eq!(assistants.len(), 2, "{messages}");
    assert_eq!(assistants[0]["agent_id"], "a", "{messages}");
    assert_eq!(assistants[1]["agent_id"], "b", "{messages}");
    let captured = requests.lock().unwrap();
    assert_eq!(
        captured.len(),
        2,
        "discussion mode must reach every configured participant"
    );
    let system = captured[0]["messages"][0]["content"]
        .as_str()
        .unwrap_or("");
    assert!(system.contains("자연스럽게 응답하십시오"), "{system}");
    assert!(system.contains("자신의 기여만 하십시오"), "{system}");
    assert!(
        !system.contains("If the owner only greets you"),
        "the harness must not dictate the reply wording: {system}"
    );
}


#[test]
fn private_chat_declared_256k_continues_after_a_tool_with_hundred_k_input() {
    let _serial=serial();
    let (port,requests)=scripted_provider(|body|{
        let after_tool=body["messages"].as_array().unwrap().iter().any(|row|row["role"]=="tool");
        if after_tool {
            vec![json!({"choices":[{"delta":{"content":"large-context-finished"},"finish_reason":"stop"}],
                "usage":{"prompt_tokens":100300,"completion_tokens":32,"total_tokens":100332}})]
        } else {
            vec![json!({"choices":[{"delta":{"tool_calls":[{
                "index":0,"id":"read-root","type":"function",
                "function":{"name":"workspace_list","arguments":"{}"}
            }]},"finish_reason":"tool_calls"}],
                "usage":{"prompt_tokens":100100,"completion_tokens":128,"total_tokens":100228}})]
        }
    });
    let app=TestApp::new(port,"native");
    app.post("/api/policy",&json!({"autoApproveAll":true}));
    let mut provider=app.get("/api/providers").as_array().unwrap()[0].clone();
    provider["contextTokens"]=json!(262144);
    provider["maxOutputTokens"]=json!(8192);
    app.post("/api/providers",&provider);
    let session=app.post("/api/sessions",&json!({"title":"large context tool continuity"}));
    let input=format!("코드 파일을 확인하고 workspace_list 도구를 실행한 뒤 완료를 보고하세요.\n{}","x".repeat(400_000));
    let stream=app.chat(&json!({"sessionId":session["id"],"input":input,
        "providerId":provider["id"],"model":provider["model"],
        "toolsEnabled":true,"autoLearning":false,"thinking":false}));
    assert!(stream.contains("large-context-finished"),"{stream}");
    assert!(stream.contains("assistant_saved"),"{stream}");
    let seen=requests.lock().unwrap();
    assert_eq!(seen.len(),2,"large context must permit model, tool, model, final answer");
    assert!(!seen.iter().any(is_compaction),"100K tokens fit the declared 256K window");
    assert!(seen[1]["messages"].to_string().contains(&"x".repeat(1000)));
    assert!(seen[1]["messages"].as_array().unwrap().iter().any(|row|
        row["role"]=="tool" && row["tool_call_id"]=="read-root"));
    drop(seen);
    let runs=app.get("/api/executions");
    let run=app.get(&format!("/api/executions/{}",runs[0]["id"].as_str().unwrap()));
    assert_eq!(run["status"],"completed");
    assert_eq!(run["tokens"],200560,"actual repeated provider input remains fully charged");
    assert_eq!(run["inputContext"]["providerPromptTokens"],200400);
    assert_eq!(run["inputContext"]["providerContextTokens"],262144);
    assert!(run["operatingWorkTokensEstimated"].as_u64().unwrap()<164000);
    let messages=app.get(&format!("/api/sessions/{}/messages",session["id"].as_str().unwrap()));
    assert!(messages.as_array().unwrap().iter().any(|row|
        row["role"]=="user" && row["content"]==input),"the original 100K input remains exact");
}


#[test]
fn automatic_unfamiliar_intent_discovers_and_executes_without_a_routing_model() {
    let _serial=serial();
    let (port, requests)=scripted_provider(|body| {
        let messages=body["messages"].as_array().unwrap();
        let last=messages.last().unwrap();
        let available=body["tools"].as_array().is_some_and(|tools|
            tools.iter().any(|tool|tool["function"]["name"]=="dominion_tool_search"));
        let owner=messages.iter().rev().find(|row|row["role"]=="user")
            .and_then(|row|row["content"].as_str()).unwrap_or("");
        let next=if last["tool_call_id"]=="automatic-search" {
            Some(("automatic-call","dominion_tool_call",json!({"name":"workspace_list","arguments":{"path":"."}})))
        } else if available && last["role"]!="tool" && owner.contains("여기 뭐 들어있어") {
            Some(("automatic-search","dominion_tool_search",json!({"query":"workspace_list","limit":1})))
        } else {None};
        if let Some((id,name,args))=next {
            vec![json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":id,"type":"function","function":{"name":name,"arguments":args.to_string()}}]},"finish_reason":"tool_calls"}]})]
        } else {
            vec![json!({"choices":[{"delta":{"content":"automatic-complete"},"finish_reason":"stop"}]})]
        }
    });
    let app=TestApp::new(port,"native");
    let session=app.post("/api/sessions",&json!({"title":"unfamiliar natural request"}));
    std::fs::write(app._root.join("natural-request-evidence.txt"),"real workspace entry").unwrap();
    let request=json!({"sessionId":session["id"],"interactionMode":"auto","thinking":false,
        "input":"여기 뭐 들어있어? 직접 보고 알려줄래?"});
    assert!(app.chat(&request).contains("automatic-complete"));
    {
        let seen=requests.lock().unwrap();
        assert_eq!(seen.len(),3,"search, admitted execution, answer: no routing-model pass");
        assert_eq!(seen[0]["tools"].as_array().unwrap().iter()
            .map(|tool|tool["function"]["name"].as_str().unwrap()).collect::<Vec<_>>(),
            ["dominion_tool_search","dominion_tool_call"]);
        let evidence=seen[2]["messages"].as_array().unwrap().iter()
            .find(|row|row["tool_call_id"]=="automatic-call").unwrap();
        assert!(evidence.to_string().contains("natural-request-evidence.txt"),"must see a real filesystem result");
    }
    let followup=json!({"sessionId":session["id"],"interactionMode":"auto","thinking":false,
        "input":"방금 결과를 한 문장으로 말해줘"});
    assert!(app.chat(&followup).contains("automatic-complete"));
    assert_eq!(requests.lock().unwrap().len(),4,"conversation needs one answer call, zero tools");
    let mut disabled=request; disabled["toolsEnabled"]=json!(false);
    assert!(app.chat(&disabled).contains("automatic-complete"));
    let seen=requests.lock().unwrap();
    assert_eq!(seen.len(),5);
    assert!(seen.last().unwrap()["tools"].is_null(),"explicit denial remains authoritative");
}


#[test]
fn automatic_development_continues_after_file_change_to_execution_and_answer() {
    let _serial=serial();
    let (port,requests)=scripted_provider(|body| {
        let messages=body["messages"].as_array().unwrap();
        let written=messages.iter().any(|row|row["tool_call_id"]=="edit-first");
        let executed=messages.iter().any(|row|row["tool_call_id"]=="verify-after");
        if executed {
            return vec![json!({"choices":[{"delta":{"content":"수정 후 실제 명령 실행까지 확인했습니다."},"finish_reason":"stop"}]})];
        }
        let (id,name,args)=if written {
            ("verify-after","terminal_exec",json!({"command":"git","args":["--version"]}))
        } else {
            ("edit-first","workspace_write",json!({"path":"natural-edit.txt","content":"verified edit"}))
        };
        vec![json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":id,"type":"function","function":{"name":name,"arguments":args.to_string()}}]},"finish_reason":"tool_calls"}]})]
    });
    let app=TestApp::new(port,"native");
    app.post("/api/policy",&json!({"autonomyLevel":"minimum"}));
    std::fs::write(app._root.join("natural-edit.txt"),"original source").unwrap();
    let session=app.post("/api/sessions",&json!({"title":"edit then execute"}));
    let handle=app.chat_async(&json!({"sessionId":session["id"],"interactionMode":"auto","thinking":false,
        "input":"natural-edit.txt 파일을 수정하고 git --version을 직접 실행해서 확인해줘"}));
    for tool in ["workspace_write","terminal_exec"] {
        let approval=app.wait_pending_approval(15);
        assert_eq!(approval["tool"],tool,"the original approval boundary must remain active");
        app.post("/api/approvals",&json!({"id":approval["id"],"allow":true}));
    }
    let stream=handle.join().unwrap();
    assert!(stream.contains("수정 후 실제 명령 실행까지 확인했습니다."),"{stream}");
    assert_eq!(std::fs::read_to_string(app._root.join("natural-edit.txt")).unwrap(),"verified edit");
    let seen=requests.lock().unwrap();
    assert_eq!(seen.len(),3,"file change must not bypass execution or the model's answer");
    let command_result=seen[2]["messages"].as_array().unwrap().iter()
        .find(|row|row["tool_call_id"]=="verify-after").unwrap();
    assert!(command_result.to_string().to_lowercase().contains("git version"),"{command_result}");
    let initial=seen[0].clone();drop(seen);
    assert!(app.chat(&json!({"sessionId":session["id"],"interactionMode":"auto","thinking":false,
        "input":"방금 결과를 쉽게 설명해줘"})).contains("수정 후 실제 명령 실행까지 확인했습니다."));
    let seen=requests.lock().unwrap();let followup=seen.last().unwrap();
    assert_eq!(initial["tools"],followup["tools"]);
    assert_eq!(initial["messages"][0],followup["messages"][0]);
}
