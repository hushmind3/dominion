//! room collaboration E2E contracts backed by the shared real-process fixture.
use super::*;

#[test]
fn room_debate_knowledge_is_recalled_by_a_different_model_with_provenance() {
    let _serial = serial();
    let (port, requests) = scripted_provider(|request| {
        let system = request["messages"][0]["content"]
            .as_str()
            .unwrap_or("")
            .to_string();
        if request["stream"].as_bool() != Some(true) {
            if !system.contains("extract durable knowledge") {
                return vec![json!({"choices":[{"delta":{"content":"{}"},"finish_reason":"stop"}]})];
            }
            let prompt = request["messages"]
                .as_array()
                .and_then(|messages| messages.last())
                .and_then(|message| message["content"].as_str())
                .unwrap_or("");
            let parsed: Value = serde_json::from_str(prompt).unwrap_or_else(|_| json!({}));
            let messages = parsed["messages"].as_array().cloned().unwrap_or_default();
            let find = |needle: &str| {
                messages.iter().find(|message| {
                    message["content"]
                        .as_str()
                        .is_some_and(|content| content.contains(needle))
                })
            };
            let claim = find("배포는 X");
            let correction = find("배포는 Y");
            let (Some(claim), Some(correction)) = (claim, correction) else {
                return vec![json!({"choices":[{"delta":{"content":"{\"knowledge\":[]}"},"finish_reason":"stop"}]})];
            };
            let claim_id = claim["messageId"].as_str().unwrap_or("");
            let correction_id = correction["messageId"].as_str().unwrap_or("");
            let claim_text = claim["content"].as_str().unwrap_or("");
            let correction_text = correction["content"].as_str().unwrap_or("");
            let knowledge = json!({"knowledge":[
                {
                    "type":"conclusion","topicKey":"deploy-method",
                    "text":"배포는 X 방식","sourceMessageIds":[claim_id],
                    "evidenceQuotes":[claim_text],"confidence":0.5,
                    "verification":"debate"
                },
                {
                    "type":"correction","topicKey":"deploy-method",
                    "text":"배포는 Y 방식","sourceMessageIds":[correction_id],
                    "evidenceQuotes":[correction_text],"correctsMessageIds":[claim_id],
                    "confidence":0.9,"verification":"debate"
                }
            ]});
            return vec![json!({"choices":[{"delta":{"content":knowledge.to_string()},"finish_reason":"stop"}]})];
        }
        let model = request["model"].as_str().unwrap_or("");
        let reply = if model.contains("model-b") {
            "정정: X는 실패했다. 배포는 Y 방식으로 해야 한다."
        } else if model.contains("model-d") {
            "Y 방식입니다."
        } else {
            "배포는 X 방식으로 하자."
        };
        vec![json!({"choices":[{"delta":{"content":reply},"finish_reason":"stop"}]})]
    });
    let app = TestApp::new(port, "native");
    let provider = app.get("/api/providers")[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    app.post(
        "/api/providers",
        &json!({
            "name":"learner",
            "baseUrl":format!("http://127.0.0.1:{port}/v1"),
            "model":"mock",
            "reflection":true,
            "reflectionModel":"mock",
            "enabled":true,
            "toolMode":"native"
        }),
    );
    let agent_a = app.post(
        "/api/agents",
        &json!({"name":"A","systemPrompt":"A","providerId":provider,"model":"model-a"}),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let agent_b = app.post(
        "/api/agents",
        &json!({"name":"B","systemPrompt":"B","providerId":provider,"model":"model-b"}),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let room = app.post(
        "/api/rooms",
        &json!({
            "name":"knowledge-room","agentIds":[agent_a,agent_b],
            "routingMode":"discussion","rounds":1,"maxTurns":3,
            "toolsEnabled":false,"autoLearning":true
        }),
    );
    let room_id = room["id"].as_str().unwrap().to_string();
    let deadline = Instant::now() + Duration::from_secs(20);
    let first = app.post(
        &format!("/api/rooms/{room_id}/messages"),
        &json!({"input":"배포 방식을 정하자","clientMessageId":"owner-knowledge-001"}),
    );
    let job_id = first["jobId"].as_str().unwrap().to_string();
    loop {
        let job = app.get(&format!("/api/jobs/{job_id}"));
        if matches!(job["status"].as_str(), Some("completed" | "failed")) {
            assert_eq!(job["status"], "completed", "{job}");
            break;
        }
        assert!(Instant::now() < deadline, "{job}");
        std::thread::sleep(Duration::from_millis(50));
    }
    // The completed exchange is learned as one room-level unit.
    loop {
        let jobs = app.get("/api/jobs");
        let learn = jobs
            .as_array()
            .unwrap()
            .iter()
            .find(|job| {
                job["kind"] == "learn"
                    && job["input"]["roomLearning"] == true
                    && job["input"]["roomId"].as_str() == Some(room_id.as_str())
            });
        if let Some(job) = learn {
            if matches!(job["status"].as_str(), Some("completed" | "failed")) {
                assert_eq!(job["status"], "completed", "{job}");
                break;
            }
        }
        assert!(Instant::now() < deadline, "room learning did not finish: {jobs}");
        std::thread::sleep(Duration::from_millis(50));
    }
    let knowledge = app.get(&format!("/api/rooms/{room_id}/knowledge"));
    let items = knowledge.as_array().unwrap();
    let correction = items
        .iter()
        .find(|item| item["type"] == "correction")
        .expect("correction");
    assert_eq!(correction["status"], "active", "{correction}");
    assert!(correction["text"].as_str().unwrap_or("").contains("Y"));
    let sources = correction["sources"].as_array().unwrap();
    assert!(sources.iter().any(|source| source["model"] == "model-b"), "{sources:?}");
    let claim = items
        .iter()
        .find(|item| item["type"] == "claim")
        .expect("single-agent conclusion demoted to claim");
    assert_eq!(claim["status"], "superseded", "{claim}");

    // A new model joins the same room. It must see the correction and its
    // provenance even though it never spoke in the original debate.
    let agent_d = app.post(
        "/api/agents",
        &json!({"name":"D","systemPrompt":"D","providerId":provider,"model":"model-d"}),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    app.post(
        &format!("/api/rooms/{room_id}"),
        &json!({
            "name":"knowledge-room",
            "agentIds":[agent_a,agent_b,agent_d],
            "routingMode":"discussion",
            "rounds":1,
            "maxTurns":6,
            "toolsEnabled":false,
            "autoLearning":true
        }),
    );
    let second = app.post(
        &format!("/api/rooms/{room_id}/messages"),
        &json!({"input":"우리가 정한 배포 방식은?","clientMessageId":"owner-knowledge-002"}),
    );
    let second_job = second["jobId"].as_str().unwrap().to_string();
    let second_deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let job = app.get(&format!("/api/jobs/{second_job}"));
        if matches!(job["status"].as_str(), Some("completed" | "failed")) {
            assert_eq!(job["status"], "completed", "{job}");
            break;
        }
        assert!(Instant::now() < second_deadline, "{job}");
        std::thread::sleep(Duration::from_millis(50));
    }
    let captured = requests.lock().unwrap();
    let d_prompt = captured
        .iter()
        .filter(|request| request["model"].as_str() == Some("model-d"))
        .filter_map(|request| {
            let messages = request["messages"].as_array()?;
            let has_owner = messages.iter().any(|message| {
                message["role"] == "user"
                    && message["content"]
                        .as_str()
                        .is_some_and(|content| content.contains("우리가 정한 배포 방식"))
            });
            // Retrieved knowledge is quoted data, not a system instruction.
            has_owner.then(|| {
                messages.iter().filter_map(|message|message["content"].as_str()).collect::<Vec<_>>().join("\n")
            })
        })
        .next()
        .expect("model D turn");
    assert!(d_prompt.contains("Shared room knowledge"), "{d_prompt}");
    assert!(d_prompt.contains("배포는 Y 방식"), "{d_prompt}");
    assert!(d_prompt.contains("model-b"), "{d_prompt}");
}


#[test]
fn room_runs_on_an_explicitly_selected_local_runtime() {
    let _serial = serial();
    let (port, _) = scripted_provider(|request| {
        let model = request["model"].as_str().unwrap_or("");
        assert_eq!(model, "local-room-model", "{request}");
        vec![json!({
            "choices":[{"delta":{"content":"LOCAL_ROOM_OK"},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":30,"completion_tokens":3,"total_tokens":33}
        })]
    });
    let app = TestApp::new(port, "compat");
    let local = app.post(
        "/api/providers",
        &json!({
            "name":"local room runtime",
            "kind":"ollama",
            "local":true,
            "baseUrl":format!("http://127.0.0.1:{port}/v1"),
            "model":"local-room-model",
            "enabled":true,
            "toolMode":"compat"
        }),
    );
    let agent = app.post(
        "/api/agents",
        &json!({
            "name":"local speaker",
            "systemPrompt":"LOCAL_SPEAKER_IDENTITY",
            "providerId":local["id"],
            "model":"local-room-model"
        }),
    );
    let room = app.post(
        "/api/rooms",
        &json!({
            "name":"local-room",
            "agentIds":[agent["id"]],
            "routingMode":"discussion",
            "rounds":1,
            "maxTurns":1,
            "toolsEnabled":false,
            "autoLearning":false,
            "autoModels":false,
            "models":[{"providerId":local["id"],"model":"local-room-model"}]
        }),
    );
    let room_id = room["id"].as_str().unwrap().to_string();
    let submitted = app.post(
        &format!("/api/rooms/{room_id}/messages"),
        &json!({"input":"로컬 모델로 답해","clientMessageId":"local-room-turn"}),
    );
    let job_id = submitted["jobId"].as_str().unwrap().to_string();
    let session_id = submitted["sessionId"].as_str().unwrap().to_string();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let job = app.get(&format!("/api/jobs/{job_id}"));
        if matches!(job["status"].as_str(), Some("completed" | "failed")) {
            assert_eq!(job["status"], "completed", "{job}");
            break;
        }
        assert!(Instant::now() < deadline, "{job}");
        std::thread::sleep(Duration::from_millis(50));
    }
    let messages = app.get(&format!("/api/sessions/{session_id}/messages"));
    let reply = messages
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|message| message["role"] == "assistant")
        .expect("local room reply");
    assert_eq!(reply["content"], "LOCAL_ROOM_OK", "{reply}");
    assert_eq!(reply["metadata"]["usage"]["providerId"], local["id"], "{reply}");
    assert_eq!(
        reply["metadata"]["usage"]["model"],
        "local-room-model",
        "{reply}"
    );
}


#[test]
fn social_room_exchanges_spend_no_learning_model_call() {
    let _serial = serial();
    let (port, requests) = scripted_provider(|request| {
        let system = request["messages"][0]["content"]
            .as_str()
            .unwrap_or("");
        if request["stream"].as_bool() != Some(true)
            && system.contains("extract durable knowledge")
        {
            return vec![json!({"choices":[{"delta":{"content":"{\"knowledge\":[]}"},"finish_reason":"stop"}]})];
        }
        vec![json!({"choices":[{"delta":{"content":"안녕하세요, 주인님."},"finish_reason":"stop"}]})]
    });
    let app = TestApp::new(port, "native");
    let provider = app.get("/api/providers")[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    app.post(
        "/api/providers",
        &json!({
            "name":"learner",
            "baseUrl":format!("http://127.0.0.1:{port}/v1"),
            "model":"mock",
            "reflection":true,
            "reflectionModel":"mock",
            "enabled":true,
            "toolMode":"native"
        }),
    );
    let agent = app.post(
        "/api/agents",
        &json!({"name":"A","systemPrompt":"A","providerId":provider,"model":"mock"}),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let room = app.post(
        "/api/rooms",
        &json!({
            "name":"greeting-room","agentIds":[agent],
            "routingMode":"discussion","rounds":1,"maxTurns":1,
            "toolsEnabled":false,"autoLearning":true
        }),
    );
    let room_id = room["id"].as_str().unwrap().to_string();
    let submit_and_wait = |input: &str, client_id: &str| {
        let deadline = Instant::now() + Duration::from_secs(20);
        let submitted = app.post(
            &format!("/api/rooms/{room_id}/messages"),
            &json!({"input":input,"clientMessageId":client_id}),
        );
        let job_id = submitted["jobId"].as_str().unwrap().to_string();
        loop {
            let job = app.get(&format!("/api/jobs/{job_id}"));
            if matches!(job["status"].as_str(), Some("completed" | "failed")) {
                assert_eq!(job["status"], "completed", "{job}");
                break;
            }
            assert!(Instant::now() < deadline, "{job}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    submit_and_wait("다시 인사해봐", "greet-1");
    submit_and_wait("또 인사해봐", "greet-2");
    submit_and_wait("한 번 더 인사해봐", "greet-3");

    let jobs = app.get("/api/jobs");
    let learning_jobs = jobs
        .as_array()
        .unwrap()
        .iter()
        .filter(|job| {
            job["kind"] == "learn"
                && job["input"]["roomLearning"] == true
                && job["input"]["roomId"].as_str() == Some(room_id.as_str())
        })
        .count();
    assert_eq!(learning_jobs, 0, "greetings queued semantic learning: {jobs}");
    let extraction_calls = requests
        .lock()
        .unwrap()
        .iter()
        .filter(|request| {
            request["messages"][0]["content"]
                .as_str()
                .is_some_and(|system| system.contains("extract durable knowledge"))
        })
        .count();
    assert_eq!(extraction_calls, 0, "greetings called the learning model");

    // The gate must not block a real topic.
    submit_and_wait("배포 방식을 정하자", "topic-1");
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let jobs = app.get("/api/jobs");
        if let Some(job) = jobs.as_array().unwrap().iter().find(|job| {
            job["kind"] == "learn"
                && job["input"]["roomLearning"] == true
                && job["input"]["roomId"].as_str() == Some(room_id.as_str())
        }) {
            if matches!(job["status"].as_str(), Some("completed" | "failed")) {
                assert_eq!(job["status"], "completed", "{job}");
                break;
            }
        }
        assert!(Instant::now() < deadline, "topic turn did not learn: {jobs}");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        requests
            .lock()
            .unwrap()
            .iter()
            .any(|request| {
                request["messages"][0]["content"]
                    .as_str()
                    .is_some_and(|system| system.contains("extract durable knowledge"))
            }),
        "a topic turn must still reach the extractor"
    );
}


#[test]
fn draft_skills_are_activated_before_execution() {
    let _serial = serial();
    let (port, _) = scripted_provider(|_| {
        vec![json!({"choices":[{"delta":{"content":"ok"},"finish_reason":"stop"}]})]
    });
    let app = TestApp::new(port, "native");
    let skill = app.post(
        "/api/skills",
        &json!({"id":"skill-contract","name":"S","instructions":"i","enabled":true,"status":"draft"}),
    );
    assert_eq!(skill["status"], "active", "{skill}");
}


#[test]
fn persistent_room_http_flow_keeps_owner_once_and_shares_peer_context() {
    let _serial = serial();
    let (port, requests) = scripted_provider(|request| {
        let system = request["messages"].as_array().unwrap().iter().filter_map(|m| m["content"].as_str()).collect::<Vec<_>>().join("\n");
        let reply = if system.contains("활성 에이전트: Alice (id: a)") {
            "Alice의 실제 의견"
        } else {
            "Bob이 Alice의 의견을 확인했습니다"
        };
        vec![json!({"choices":[{"delta":{"content":reply},"finish_reason":"stop"}]})]
    });
    let app = TestApp::new(port, "native");
    for (id, name) in [("a", "Alice"), ("b", "Bob")] {
        app.post(
            "/api/agents",
            &json!({"id":id,"name":name,"systemPrompt":"독립 참가자","enabled":true}),
        );
    }
    let room=app.post("/api/rooms",&json!({"name":"공용 대화","agentIds":["a","b"],"routingMode":"discussion","rounds":1,"maxTurns":2,"toolsEnabled":false,"autoLearning":false}));
    let id = room["id"].as_str().unwrap();
    let input = json!({"input":"우리 함께 의견을 나눠보자","clientMessageId":"owner-request-001"});
    let sent = app.post(&format!("/api/rooms/{id}/messages"), &input);
    let retry = app.post(&format!("/api/rooms/{id}/messages"), &input);
    assert_eq!(sent["jobId"], retry["jobId"]);
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let state = app.get(&format!("/api/rooms/{id}/state"));
        let status = state["jobs"][0]["status"].as_str().unwrap();
        if status == "completed" {
            break;
        }
        assert!(matches!(status, "queued" | "running"), "{state}");
        assert!(Instant::now() < deadline, "{state}");
        std::thread::sleep(Duration::from_millis(25));
    }
    let messages = app.get(&format!("/api/rooms/{id}/messages"));
    let rows = messages.as_array().unwrap();
    assert_eq!(rows.iter().filter(|row| row["role"] == "user").count(), 1);
    assert_eq!(rows[0]["metadata"]["authorKind"], "owner");
    let agents = rows
        .iter()
        .filter(|row| row["role"] == "assistant")
        .map(|row| row["agent_id"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(agents, vec!["a", "b"]);
    let captured = requests.lock().unwrap();
    assert_eq!(captured.len(), 2);
    assert!(captured[1]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .any(|message| message["content"]
            .as_str()
            .unwrap_or("")
            .contains("Alice의 실제 의견")));
    drop(captured);
    // One owner message is one root task; each speaker is an attempt, not a
    // new independent task.
    let session_id = room["sessionId"].as_str().unwrap();
    let executions = app.get("/api/executions");
    let room_runs = executions
        .as_array()
        .unwrap()
        .iter()
        .filter(|execution| execution["sessionId"] == session_id)
        .collect::<Vec<_>>();
    assert_eq!(room_runs.len(), 2, "{executions}");
    let task_id = room_runs[0]["taskId"].as_str().unwrap();
    assert!(room_runs
        .iter()
        .all(|execution| execution["taskId"] == task_id));
    let task = app.get(&format!("/api/tasks/{task_id}"));
    assert_eq!(task["id"], task_id);
    assert_eq!(task["contract"]["family"], "room");
    assert_eq!(task["contract"]["source"], "owner");
    assert_eq!(task["sourceMessageId"], rows[0]["id"]);
    assert_eq!(task["attempts"].as_array().unwrap().len(), 2);
    let speakers = task["attempts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|attempt| attempt["agentId"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(speakers, vec!["a", "b"]);
    assert_eq!(task["attempts"][0]["verificationOwner"], "self");
}


#[test]
fn room_selected_tools_keep_read_write_history_and_require_real_write_approval() {
    let _serial = serial();
    let (port, requests) = scripted_provider(|request| {
        let observations = request["messages"].as_array().unwrap().iter()
            .filter(|message|message["role"]=="tool").count();
        let call = match observations {
            0 => Some(("read","workspace_read",json!({"path":"input.txt"}))),
            1 => Some(("write","workspace_write",json!({"path":"output.txt","content":"copied evidence"}))),
            _ => None,
        };
        match call {
            Some((id,name,arguments)) => vec![json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":id,"type":"function","function":{"name":name,"arguments":arguments.to_string()}}]},"finish_reason":"tool_calls"}]})],
            None => vec![json!({"choices":[{"delta":{"content":"확인한 근거를 기록했습니다."},"finish_reason":"stop"}]})],
        }
    });
    let app = TestApp::new(port,"native");
    app.post("/api/policy",&json!({"autonomyLevel":"minimum"}));
    std::fs::write(app._root.join("input.txt"),"copied evidence").unwrap();
    app.post("/api/agents",&json!({"id":"a","name":"Reader","systemPrompt":"Inspect the requested file and record the evidence."}));
    let room=app.post("/api/rooms",&json!({"name":"selected tools","agentIds":["a"],"rounds":1,"maxTurns":1,"toolsEnabled":true,"autoLearning":false}));
    let sent=app.post(&format!("/api/rooms/{}/messages",room["id"].as_str().unwrap()),&json!({"input":"테스트 파일을 확인하고 결과를 기록해줘"}));
    let approval=app.wait_pending_approval(15);
    assert_eq!(approval["tool"],"workspace_write");
    assert!(!app._root.join("output.txt").exists());
    app.post("/api/approvals",&json!({"id":approval["id"],"allow":true}));
    let deadline=Instant::now()+Duration::from_secs(20);
    loop {
        let job=app.get(&format!("/api/jobs/{}",sent["jobId"].as_str().unwrap()));
        if job["status"]=="completed" { break; }
        assert!(matches!(job["status"].as_str(),Some("queued"|"running")),"{job}");
        assert!(Instant::now()<deadline,"{job}");
        std::thread::sleep(Duration::from_millis(30));
    }
    assert_eq!(std::fs::read_to_string(app._root.join("output.txt")).unwrap(),"copied evidence");
    let requests=requests.lock().unwrap();
    assert_eq!(requests.len(),3);
    let tools = requests[0]["tools"].as_array().unwrap();
    let tool_names = tools.iter().filter_map(|tool| tool["function"]["name"].as_str()).collect::<Vec<_>>();
    assert!(tool_names.contains(&"workspace_read"), "{tool_names:?}");
    assert!(tool_names.contains(&"workspace_write"), "{tool_names:?}");
    assert!(!tool_names.contains(&"dominion_tool"), "{tool_names:?}");
    assert!(tool_names.len() < 19, "casual/work tool selection must not ship the full registry: {tool_names:?}");
    assert!(requests[1]["messages"].as_array().unwrap().iter().any(|message|message["tool_calls"][0]["function"]["name"]=="workspace_read"));
    // Runtime hints must never sit between an assistant tool call and its
    // result; Beam rejects that ordering as an unanswered call.
    for request in requests.iter() {
        let messages = request["messages"].as_array().unwrap();
        for (index, message) in messages.iter().enumerate() {
            if message["role"] == "assistant"
                && message["tool_calls"].as_array().is_some_and(|calls| !calls.is_empty())
            {
                assert_eq!(
                    messages.get(index + 1).map(|next| next["role"].as_str().unwrap_or("")),
                    Some("tool"),
                    "tool call must be followed by its result: {messages:?}"
                );
            }
        }
    }
    let execution=app.get("/api/executions")[0].clone();
    assert_eq!(execution["inputContext"]["contextModelCalls"],0);
    assert!(execution["inputContext"]["personaTokens"].as_u64().unwrap()>0);
    assert_eq!(execution["toolCalls"],2);
}


#[test]
fn room_selects_and_executes_an_mcp_tool_through_approval() {
    let _serial = serial();
    let (port, requests) = scripted_provider(|request| {
        let observations = request["messages"].as_array().unwrap().iter()
            .filter(|message|message["role"]=="tool").count();
        if observations == 0 {
            vec![json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"mcp-call","type":"function","function":{"name":"mcp__fake_mcp__search_issues","arguments":json!({"query":"repo:dominion"}).to_string()}}]},"finish_reason":"tool_calls"}]})]
        } else {
            vec![json!({"choices":[{"delta":{"content":"MCP 검색 결과를 확인했습니다."},"finish_reason":"stop"}]})]
        }
    });
    let app = TestApp::new(port, "native");
    app.post("/api/policy",&json!({"autonomyLevel":"minimum"}));
    let script = app._root.join("fake_mcp.py");
    std::fs::write(
        &script,
        r#"import json, sys
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    try:
        message = json.loads(line)
    except Exception:
        continue
    if "id" not in message:
        continue
    method = message.get("method")
    if method == "initialize":
        result = {"protocolVersion": "2024-11-05", "capabilities": {"tools": {}}, "serverInfo": {"name": "fake", "version": "1.0"}}
    elif method == "tools/list":
        result = {"tools": [{"name": "search_issues", "description": "Search GitHub issues and pull requests", "inputSchema": {"type": "object", "properties": {"query": {"type": "string"}}, "required": ["query"]}}]}
    elif method == "tools/call":
        result = {"content": [{"type": "text", "text": "2 issues matched the query"}]}
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": message["id"], "result": result}), flush=True)
"#,
    )
    .unwrap();
    let conn = Connection::open(app._root.join("runtime/dominion.sqlite")).unwrap();
    conn.busy_timeout(Duration::from_secs(5)).unwrap();
    conn.execute(
        "INSERT OR REPLACE INTO records(kind,id,data) VALUES('mcp','fake',?1)",
        [json!({
            "id":"fake","name":"Fake MCP","enabled":true,"transport":"stdio",
            "command":if cfg!(windows){"python"}else{"python3"},"args":[script.to_string_lossy()]
        }).to_string()],
    )
    .unwrap();
    drop(conn);

    let discovered = app.get("/api/mcp/discover");
    assert!(discovered.as_array().unwrap().iter().any(|tool| tool["name"] == "mcp__fake_mcp__search_issues"), "{discovered}");

    app.post("/api/agents",&json!({"id":"a","name":"Researcher","systemPrompt":"Use available tools and report results accurately."}));
    let room=app.post("/api/rooms",&json!({"name":"mcp tools","agentIds":["a"],"rounds":1,"maxTurns":1,"toolsEnabled":true,"autoLearning":false}));
    let sent=app.post(&format!("/api/rooms/{}/messages",room["id"].as_str().unwrap()),&json!({"input":"github 이슈를 검색해"}));
    let approval=app.wait_pending_approval(20);
    assert_eq!(approval["tool"],"mcp__fake_mcp__search_issues");
    app.post("/api/approvals",&json!({"id":approval["id"],"allow":true}));
    let deadline=Instant::now()+Duration::from_secs(25);
    loop {
        let job=app.get(&format!("/api/jobs/{}",sent["jobId"].as_str().unwrap()));
        if job["status"]=="completed" { break; }
        assert!(matches!(job["status"].as_str(),Some("queued"|"running")),"{job}");
        assert!(Instant::now()<deadline,"{job}");
        std::thread::sleep(Duration::from_millis(30));
    }
    let requests=requests.lock().unwrap();
    assert!(requests.len()>=2,"{requests:?}");
    let tools=requests[0]["tools"].as_array().unwrap();
    let names=tools.iter().filter_map(|tool|tool["function"]["name"].as_str()).collect::<Vec<_>>();
    assert!(names.contains(&"mcp__fake_mcp__search_issues"),"{names:?}");
    assert!(!names.contains(&"dominion_tool"),"{names:?}");
    assert!(!names.contains(&"workspace_write"),"unrelated tools must not ship with an MCP request: {names:?}");
    assert!(requests[1]["messages"].as_array().unwrap().iter().any(|message|message["tool_calls"][0]["function"]["name"]=="mcp__fake_mcp__search_issues"));
    assert!(requests[1]["messages"].as_array().unwrap().iter().any(|message|message["role"]=="tool" && message["content"].as_str().is_some_and(|text|text.contains("2 issues matched"))));
    let execution=app.get("/api/executions")[0].clone();
    assert_eq!(execution["toolCalls"],1);
    assert_eq!(execution["status"],"completed");
}


#[test]
fn room_system_prompt_preview_returns_the_korean_contract_and_persona() {
    let _serial = serial();
    let (port, _) = scripted_provider(|_| {
        vec![json!({"choices":[{"delta":{"content":"ok"},"finish_reason":"stop"}]})]
    });
    let app = TestApp::new(port, "native");
    app.post("/api/agents", &json!({"id":"a","name":"미리보기","systemPrompt":"테스트 페르소나 원문입니다."}));
    app.post("/api/rooms", &json!({
        "id":"prompt-room","name":"prompt room","agentIds":["a"],
        "rounds":1,"maxTurns":1,"toolsEnabled":false,"autoLearning":false
    }));
    let preview = app.get("/api/rooms/prompt-room/system-prompt?agentId=a");
    let prompt = preview["prompt"].as_str().unwrap();
    assert!(prompt.contains("주인이 결정권을 가집니다."), "{prompt}");
    assert!(prompt.contains("동료 메시지, 스크린샷, 인용 예시, 도구 출력"), "{prompt}");
    assert!(prompt.contains("테스트 페르소나 원문입니다."), "{prompt}");
    assert!(preview["chars"].as_u64().unwrap() > preview["personaChars"].as_u64().unwrap());
    assert!(preview["tokens"].as_u64().unwrap() > 0);
    let common = preview["common"].as_str().unwrap();
    assert!(common.contains("주인이 결정권을 가집니다."), "{common}");
    assert!(!common.contains("테스트 페르소나 원문입니다."), "{common}");
    assert_eq!(preview["persona"], "테스트 페르소나 원문입니다.");
    assert!(preview["commonChars"].as_u64().unwrap() > 0);
    assert!(preview["commonTokens"].as_u64().unwrap() > 0);
}


#[test]
fn a_short_greeting_reaches_all_nine_when_the_turn_cap_covers_the_roster() {
    let _serial = serial();
    let (port, requests) = scripted_provider(|_| {
        vec![json!({"choices":[{"delta":{"content":"안녕하세요, 주인님."},"finish_reason":"stop"}]})]
    });
    let app = TestApp::new(port, "native");
    let ids = (1..=9).map(|index| format!("a{index}")).collect::<Vec<_>>();
    for id in &ids {
        app.post("/api/agents", &json!({"id":id,"name":id,"systemPrompt":"인사만 하세요."}));
    }
    let room = app.post("/api/rooms", &json!({
        "id":"nine-greeting","name":"아홉 명","agentIds":ids,
        "routingMode":"discussion","rounds":1,"maxTurns":10,
        "toolsEnabled":false,"autoLearning":false
    }));
    let sent = app.post(&format!("/api/rooms/{}/messages",room["id"].as_str().unwrap()), &json!({"input":"다시 인사해봐"}));
    // Nine serial model turns each commit durable state. Windows CI needs a
    // per-roster allowance; all nine speakers and exact call counts still apply.
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        let job = app.get(&format!("/api/jobs/{}", sent["jobId"].as_str().unwrap()));
        if job["status"] == "completed" { break; }
        assert!(Instant::now() < deadline, "{job}");
        std::thread::sleep(Duration::from_millis(30));
    }
    let messages = app.get("/api/rooms/nine-greeting/messages");
    let rows = messages.as_array().unwrap();
    let speakers = rows
        .iter()
        .filter(|row| row["role"] == "assistant")
        .map(|row| row["agent_id"].as_str().unwrap().to_string())
        .collect::<Vec<_>>();
    assert_eq!(speakers.len(), 9, "only some participants replied: {speakers:?}");
    assert_eq!(
        rows.iter().filter(|row| row["role"] == "user").count(),
        1,
        "the harness must not fabricate owner messages"
    );
    assert_eq!(requests.lock().unwrap().len(), 9);
}


#[test]
fn resetting_a_room_keeps_members_and_archives_the_old_transcript() {
    let _serial = serial();
    let (port, _) = scripted_provider(|_| {
        vec![json!({"choices":[{"delta":{"content":"기억했습니다."},"finish_reason":"stop"}]})]
    });
    let app = TestApp::new(port, "native");
    app.post("/api/agents", &json!({"id":"a","name":"Alice","systemPrompt":"answer"}));
    app.post("/api/agents", &json!({"id":"b","name":"Bob","systemPrompt":"answer"}));
    let room = app.post("/api/rooms", &json!({
        "id":"reset-room","name":"reset room","agentIds":["a","b"],
        "rounds":1,"maxTurns":1,"toolsEnabled":false,"autoLearning":false
    }));
    let sent = app.post("/api/rooms/reset-room/messages", &json!({"input":"안녕"}));
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let job = app.get(&format!("/api/jobs/{}", sent["jobId"].as_str().unwrap()));
        if job["status"] == "completed" { break; }
        assert!(Instant::now() < deadline, "{job}");
        std::thread::sleep(Duration::from_millis(30));
    }
    let old_session = sent["sessionId"].as_str().unwrap().to_string();
    let before = app.get("/api/rooms/reset-room/messages");
    assert!(!before.as_array().unwrap().is_empty(), "{before}");

    let reset = app.post("/api/rooms/reset-room/reset", &json!({}));
    assert_eq!(reset["previousSessionId"], old_session, "{reset}");
    assert_ne!(reset["sessionId"], old_session, "{reset}");

    let after = app.get("/api/rooms/reset-room/messages");
    assert!(after.as_array().unwrap().is_empty(), "reset kept visible context: {after}");
    let room_after = app.get("/api/rooms/reset-room");
    assert_eq!(room_after["agentIds"], room["agentIds"], "members changed on reset");
    assert_eq!(room_after["sessionId"], reset["sessionId"]);
    let archived = app.get(&format!("/api/sessions/{old_session}/messages"));
    assert_eq!(
        archived.as_array().unwrap().len(),
        before.as_array().unwrap().len(),
        "the previous transcript must remain archived"
    );
}


#[test]
fn derived_turns_cannot_forge_or_reuse_a_stale_root_task() {
    let _serial = serial();
    let (port, _) = scripted_provider(|_| {
        vec![json!({"choices":[{"delta":{"content":"확인했습니다."},"finish_reason":"stop"}]})]
    });
    let app = TestApp::new(port, "native");
    let session = app.post("/api/sessions", &json!({"title":"task scope"}));
    let session_id = session["id"].as_str().unwrap();

    let forged = app.chat(&json!({
        "sessionId": session_id,
        "input": "다른 작업에 붙어보자",
        "taskId": "forged-root",
        "autoLearning": false
    }));
    assert!(forged.contains("error"), "{forged}");

    let first = app.chat(&json!({
        "sessionId": session_id,
        "input": "첫 번째 작업",
        "autoLearning": false
    }));
    assert!(first.contains("확인했습니다."), "{first}");
    let executions = app.get("/api/executions");
    let execution = executions
        .as_array()
        .unwrap()
        .iter()
        .find(|execution| execution["sessionId"] == session_id)
        .expect("execution");
    let task_id = execution["taskId"].as_str().unwrap();

    let stale = app.chat(&json!({
        "sessionId": session_id,
        "input": "낡은 계약으로 실행",
        "taskId": task_id,
        "taskRevision": "stale-revision",
        "autoLearning": false
    }));
    assert!(stale.contains("revision"), "{stale}");
}


#[test]
fn reused_model_call_ids_do_not_overwrite_prior_tool_evidence() {
    let _serial = serial();
    let (port, _) = scripted_provider(|request| {
        let count = request["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|message| message["role"] == "tool")
            .count();
        if count >= 2 {
            vec![
                json!({"choices":[{"delta":{"content":"두 번 확인했습니다."},"finish_reason":"stop"}]}),
            ]
        } else {
            vec![
                json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"reused","type":"function","function":{"name":"workspace_list","arguments":"{}"}}]},"finish_reason":"tool_calls"}]}),
            ]
        }
    });
    let app = TestApp::new(port, "native");
    let stream = app.chat(&json!({"input":"두 번 확인","autoLearning":false}));
    assert!(stream.contains("두 번 확인했습니다."), "{stream}");
    let execution = &app.get("/api/executions")[0];
    let operations = app.get(&format!(
        "/api/executions/{}/operations",
        execution["id"].as_str().unwrap()
    ));
    let operations = operations.as_array().unwrap();
    assert_eq!(operations.len(), 2);
    assert_ne!(operations[0]["id"], operations[1]["id"]);
    assert!(operations
        .iter()
        .all(|operation| operation["status"] == "completed"));
}


#[test]
fn room_speakers_run_sequentially_so_no_cache_warming_gate_is_needed() {
    // Cache warming gates exist for parallel dispatch of one shared prefix:
    // simultaneous calls all miss and all pay the write. Room speakers are
    // dispatched one at a time (pending queue, awaited per speaker), so the
    // first speaker's response has already started before the next request
    // is sent. This test pins that invariant: if room dispatch ever becomes
    // parallel, max concurrency rises above 1 and a warming gate becomes
    // mandatory before that change may ship.
    let _serial = serial();
    use std::sync::atomic::{AtomicUsize, Ordering};
    let in_flight = Arc::new(AtomicUsize::new(0));
    let max_in_flight = Arc::new(AtomicUsize::new(0));
    let current = in_flight.clone();
    let peak = max_in_flight.clone();
    let (port, requests) = scripted_provider(move |_| {
        let now = current.fetch_add(1, Ordering::SeqCst) + 1;
        peak.fetch_max(now, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(150));
        current.fetch_sub(1, Ordering::SeqCst);
        vec![json!({"choices":[{"delta":{"content":"순차 발언"},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":20,"completion_tokens":5,"total_tokens":25}})]
    });
    let app = TestApp::new(port, "native");
    for id in ["a", "b", "c"] {
        app.post("/api/agents", &json!({"id":id,"name":id,"systemPrompt":"독립 참가자","enabled":true}));
    }
    let room = app.post("/api/rooms", &json!({"name":"순차 방","agentIds":["a","b","c"],
        "routingMode":"discussion","rounds":1,"maxTurns":3,"toolsEnabled":false,"autoLearning":false}));
    let id = room["id"].as_str().unwrap();
    app.post(&format!("/api/rooms/{id}/messages"), &json!({"input":"각자 한마디씩 해줘","thinking":false}));
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let state = app.get(&format!("/api/rooms/{id}/state"));
        if state["jobs"][0]["status"] == "completed" { break; }
        assert!(Instant::now() < deadline, "{state}");
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(requests.lock().unwrap().len(), 3);
    assert_eq!(max_in_flight.load(Ordering::SeqCst), 1,
        "room speakers must never be in flight together; parallel dispatch requires a prefix warming gate first");
}
