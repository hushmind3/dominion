use super::*;
use crate::config::Config;
use crate::db::Store;
use crate::vault::Vault;

fn state() -> AppState {
    let dir = std::env::temp_dir().join(format!("dominion-gateway-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = Config {
        port: 0,
        data_dir: dir.clone(),
        web_dir: dir.join("web"),
        workspace: dir.clone(),
    };
    let store = Store::open(&config.db_path()).unwrap();
    let vault = Vault::open(&config.key_path());
    AppState::new(config, store, vault)
}

#[test]
fn empty_key_omits_authorization_header() {
    // Live-verified: Kilo Gateway 401s an empty Bearer header
    // but answers the identical keyless call without it.
    let client = reqwest::Client::new();
    for key in ["", "   "] {
        let request = apply_bearer(client.post("http://127.0.0.1/v1/chat/completions"), key)
            .build()
            .unwrap();
        assert!(request.headers().get("Authorization").is_none(), "key={key:?}");
    }
    let request = apply_bearer(client.post("http://127.0.0.1/v1/chat/completions"), "secret")
        .build()
        .unwrap();
    assert_eq!(
        request.headers().get("Authorization").unwrap(),
        "Bearer secret"
    );
}

#[test]
fn a_route_marked_slow_is_skipped_without_waiting() {
    mark_slow("http://slow.invalid/v1", "slow-model");
    let error = reserve_generation("http://slow.invalid/v1", "slow-model", None).unwrap_err();
    assert!(error.contains("느렸던"));
    assert!(reserve_generation("http://fast.invalid/v1", "fast-model", None).is_ok());
}

#[test]
fn ovh_anonymous_limit_is_two_per_model_and_cooldowns_on_429() {
    let base = "https://oai.endpoints.kepler.ai.cloud.ovh.net/v1";
    let model = "Qwen3.8-27B-test";
    let limit = crate::api::provider_registry::registry()
        .tight_free_requests_per_minute()
        .expect("registry documents the OVH anonymous limit");
    assert_eq!(limit, 2);
    for _ in 0..limit {
        assert!(reserve_generation(base, model, Some(limit)).is_ok());
    }
    let err = reserve_generation(base, model, Some(limit)).unwrap_err();
    assert!(err.contains(&format!("분당 {limit}회")), "{err}");
    // A roomier limit must be reported as itself, never as the OVH cap.
    let roomy = "https://api.example.test/v1";
    for _ in 0..30 {
        assert!(reserve_generation(roomy, model, Some(30)).is_ok());
    }
    let err = reserve_generation(roomy, model, Some(30)).unwrap_err();
    assert!(err.contains("분당 30회"), "{err}");
    assert!(reserve_generation(base, "Qwen3.6-27B-test", Some(2)).is_ok());
    mark_rate_limited(base, "Qwen3.6-27B-test");
    assert!(reserve_generation(base, "Qwen3.6-27B-test", Some(2)).is_err());
    // Keyed routes are not subject to the anonymous limit.
    assert!(reserve_generation(base, "Qwen3.8-27B-test", None).is_ok());
}

#[test]
fn cli_transport_requires_a_live_binary_but_never_touches_other_kinds() {
    // Non-CLI providers (http/strata/local) are always routable candidates.
    assert!(cli_transport_available(
        &json!({"kind":"strata","baseUrl":"http://127.0.0.1:8080/v1"})));
    // A CLI record whose executable is missing from PATH is not routable.
    assert!(!cli_transport_available(
        &json!({"kind":"cli","baseUrl":"cli://dominion-cli-absent-7f3a9c"})));
    // Malformed CLI records without a source are not routable either.
    assert!(!cli_transport_available(&json!({"kind":"cli","baseUrl":"http://x"})));
    // A CLI record pointing at a real absolute-path executable is routable.
    let dir = std::env::temp_dir()
        .join(format!("dominion-cli-probe-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("probe.exe");
    std::fs::write(&exe, b"").unwrap();
    assert!(cli_transport_available(&json!({
        "kind":"cli","baseUrl":format!("cli://{}",exe.display())})));
    let _ = std::fs::remove_file(&exe);
    let _ = std::fs::remove_dir(&dir);
}

#[test]
fn disabled_or_text_incapable_providers_are_not_resolved() {
    let state = state();
    state.store.put(crate::kinds::provider::PROVIDER,
        &json!({"id":"off","name":"off","baseUrl":"http://x/v1","model":"m","enabled":false}),
    );
    assert!(resolve(&state, "off", None).is_err());
    state.store.put(crate::kinds::provider::PROVIDER,
        &json!({"id":"no-text","name":"x","baseUrl":"http://x/v1","model":"m","capabilities":{"text":false}}),
    );
    assert!(resolve(&state, "no-text", None).is_err());
}

#[test]
fn gateway_refuses_model_specific_text_denial_and_reserves_endpoint_limits(){
    let state=state();
    let record=json!({"id":"route","name":"Endpoint","baseUrl":"http://localhost:5555/v1",
        "model":"shared","endpointId":"local","capabilities":{
            "text":true,"contextTokens":32768,"maxOutputTokens":8192},
        "modelCapabilities":{"shared":{"text":false}},
        "endpointCapabilities":{"local":{"contextTokens":4096,
            "maxOutputTokens":1024}}});
    assert!(route_from_provider(&state,&record,None).is_err());
    let mut usable=record.clone();
    usable["modelCapabilities"]["shared"]["text"]=json!(true);
    let route=route_from_provider(&state,&usable,None).unwrap();
    assert_eq!(route.context_tokens,Some(4096));
    assert_eq!(route.max_output_tokens,Some(1024));
    let mut disabled=usable;
    disabled["endpointModelCapabilities"]=json!({"local":{"shared":{"text":false}}});
    assert!(route_from_provider(&state,&disabled,None).is_err());
}
#[test]
fn capability_order_is_deterministic_and_declared_wins() {
    let state = state();
    for (id, model, quality) in [
        ("a", "gpt-4o", Value::Null),
        ("b", "tiny", json!(0.9)),
        ("c", "tiny", json!(0.9)),
    ] {
        let mut provider = json!({"id":id,"name":id,"baseUrl":format!("http://{id}/v1"),"model":model});
        if !quality.is_null() {
            provider["capabilities"] = json!({"quality":quality});
        }
        state.store.put(crate::kinds::provider::PROVIDER, &provider);
    }
    let ordered = ordered_alternatives(&state, "missing");
    assert_eq!(ordered[0].id, "b");
    assert_eq!(ordered[1].id, "c");
    assert_eq!(ordered[2].id, "a");
    assert_eq!(ordered[0].model, "tiny");
}

#[tokio::test]
async fn accepted_http_timeout_is_not_retried_or_labelled_unbilled() {
    use std::sync::atomic::{AtomicUsize,Ordering};
    let calls=Arc::new(AtomicUsize::new(0));let captured=calls.clone();
    let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address=listener.local_addr().unwrap();
    let app=axum::Router::new().route("/v1/chat/completions",axum::routing::post(move || {
        let captured=captured.clone();async move {
            captured.fetch_add(1,Ordering::SeqCst);
            tokio::time::sleep(Duration::from_secs(1)).await;
            axum::Json(json!({"choices":[]}))
        }
    }));
    let server=tokio::spawn(async move { axum::serve(listener,app).await.unwrap(); });
    let state=state();
    state.store.put(crate::kinds::provider::PROVIDER,&json!({"id":"timeout","name":"timeout","enabled":true,"baseUrl":format!("http://{address}/v1"),"model":"m"}));
    let route=resolve(&state,"timeout",None).unwrap();
    let error=send(&route,&reqwest::Client::new(),&json!({}),Duration::from_millis(100)).await.err().unwrap();
    assert!(!error.contains("[model_not_started]"),"{error}");
    assert_eq!(calls.load(Ordering::SeqCst),1,"an accepted request may already be billed");
    server.abort();
}

#[tokio::test]
async fn openai_compatible_adapter_round_trips_against_a_live_endpoint() {
    // Adapter kind 1 of 2 (stage E): OpenAI-compatible HTTP. A real
    // socket, real auth header, real JSON both ways.
    use axum::{routing::post, Json, Router};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = Router::new().route("/v1/chat/completions", post(
        |headers: axum::http::HeaderMap, Json(body): Json<Value>| async move {
            assert_eq!(headers.get("authorization").unwrap(), "Bearer test-key");
            assert_eq!(body["model"], "fake-model");
            Json(json!({"choices":[{"message":{"content":"adapter-ok"},
                "finish_reason":"stop"}],
                "usage":{"prompt_tokens":11,"completion_tokens":3,"total_tokens":14}}))
        }));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let state = state();
    state.store.put(crate::kinds::provider::PROVIDER,
        &json!({"id":"mock","name":"Mock","kind":"openai",
            "baseUrl":format!("http://{addr}/v1"),"model":"fake-model",
            "apiKey":"test-key","enabled":true})).unwrap();
    let route = resolve(&state, "mock", None).unwrap();
    assert_eq!(route.kind, "openai");
    let client = reqwest::Client::new();
    let sent = send(&route, &client,
        &json!({"model":"fake-model","messages":[{"role":"user","content":"hi"}]}),
        Duration::from_secs(10)).await.unwrap();
    assert!(sent.response.status().is_success());
    let value: Value = sent.response.json().await.unwrap();
    assert_eq!(value["choices"][0]["message"]["content"], "adapter-ok");
    assert_eq!(usage_from(&value).total_tokens, 14);
    server.abort();
}

#[test]
fn probe_due_only_for_stale_or_never_probed_routes() {
    let now = chrono::Utc::now();
    let fresh = json!({"kind":"openai","observedModelCapabilities":{"m":{
        "probedAt": now.to_rfc3339()}}});
    assert!(!probe_due(&fresh, "m", now));
    let stale = json!({"kind":"openai","observedModelCapabilities":{"m":{
        "probedAt": (now - chrono::Duration::days(8)).to_rfc3339()}}});
    assert!(probe_due(&stale, "m", now));
    assert!(probe_due(&json!({"kind":"openai"}), "m", now));
    assert!(!probe_due(&json!({"kind":"cli"}), "m", now));
    assert!(!probe_due(&json!({"kind":"openai","enabled":false}), "m", now));
}

#[test]
fn fallback_order_uses_probe_evidence_and_skips_dead_cli() {
    let state = state();
    for (id, observed) in [
        ("unprobed", Value::Null),
        ("probed", json!({"m":{"probedToolCalls":true,"probedLatencyMs":500}})),
        ("negative", json!({"m":{"probedToolCalls":false,"probedLatencyMs":500}})),
    ] {
        let mut provider = json!({"id":id,"name":id,
            "baseUrl":format!("http://{id}/v1"),"model":"m",
            "capabilities":{"quality":0.5}});
        if !observed.is_null() {
            provider["observedModelCapabilities"] = observed;
        }
        state.store.put(crate::kinds::provider::PROVIDER, &provider);
    }
    state.store.put(crate::kinds::provider::PROVIDER, &json!({
        "id":"dead-cli","name":"dead","kind":"cli",
        "baseUrl":"cli://dominion-cli-absent-7f3a9c","model":"m",
        "capabilities":{"quality":1.0}}));
    let ordered = ordered_alternatives(&state, "missing");
    let ids: Vec<&str> = ordered.iter().map(|route| route.id.as_str()).collect();
    assert_eq!(ids, ["probed", "unprobed", "negative"]);
}

#[test]
fn tiered_primary_fallback_never_downgrades() {
    let state = state();
    let exam = |passed: u64| json!({
        "examinedAt": chrono::Utc::now().to_rfc3339(),
        "toolSelection": {"passed": passed, "total": 400},
        "abstention": {"passed": passed, "total": 400},
        "schemaValidity": {"passed": 400, "total": 400},
        "longContextRecall": {"passed": passed, "total": 400}
    });
    let record = |id: &str, tier: &str, data: &str, passed: u64| json!({
        "id": id, "name": id, "baseUrl": format!("https://{id}.example/v1"),
        "model": "m", "enabled": true, "presetTier": tier, "dataClass": data,
        "requestsPerMinute": 10, "dailyBudgetUsd": 5.0, "maxConcurrency": 2,
        "observedModelCapabilities": {"m": {"capabilityExam": exam(passed)}}
    });
    state.store.put(crate::kinds::provider::PROVIDER,
        &record("primary", "lead", "zdr", 380)).unwrap();
    state.store.put(crate::kinds::provider::PROVIDER,
        &record("twin", "lead", "zdr", 390)).unwrap();
    state.store.put(crate::kinds::provider::PROVIDER,
        &record("worker", "worker", "zdr", 390)).unwrap();
    state.store.put(crate::kinds::provider::PROVIDER,
        &record("leaky", "lead", "any", 390)).unwrap();
    state.store.put(crate::kinds::provider::PROVIDER,
        &record("unproven", "lead", "zdr", 40)).unwrap();
    let ordered = ordered_alternatives_for(&state, "primary", "m");
    let ids: Vec<&str> = ordered.iter().map(|route| route.id.as_str()).collect();
    assert_eq!(ids, ["twin"],
        "same tier + data class + quota + passing exam only");
}

#[tokio::test]
async fn probe_observes_native_tool_call_and_records_verdict() {
    use axum::{routing::post, Json, Router};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = Router::new().route("/v1/chat/completions", post(
        |Json(body): Json<Value>| async move {
            assert_eq!(body["tool_choice"], "required");
            Json(json!({"choices":[{"message":{"tool_calls":[
                {"id":"1","type":"function","function":{"name":"get_server_time","arguments":"{}"}}
            ]}}]}))
        }));
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let (emitted, _latency) = probe_native_tool_call(
        &format!("http://{addr}/v1"), "", "m").await.unwrap();
    assert!(emitted);
    let state = state();
    state.store.put(crate::kinds::provider::PROVIDER,
        &json!({"id":"p","name":"p","baseUrl":"http://x/v1","model":"m"})).unwrap();
    record_probe_verdict(&state, "p", "m", true, 42);
    let record = state.store.get(crate::kinds::provider::PROVIDER, "p").unwrap();
    assert_eq!(record["observedModelCapabilities"]["m"]["probedToolCalls"], true);
    assert_eq!(record["observedModelCapabilities"]["m"]["probedLatencyMs"], 42);
    assert!(!probe_due(&record, "m", chrono::Utc::now()));
    server.abort();
}

#[test]
fn usage_parses_snake_and_camel_case() {
    assert_eq!(
        usage_from(&json!({"usage":{"prompt_tokens":3,"completion_tokens":5,"total_tokens":8}})),
        Usage { prompt_tokens: 3, completion_tokens: 5, total_tokens: 8 }
    );
    assert_eq!(
        usage_from(&json!({"usage":{"promptTokens":1,"completionTokens":2,"totalTokens":3}})),
        Usage { prompt_tokens: 1, completion_tokens: 2, total_tokens: 3 }
    );
    assert_eq!(usage_from(&json!({})), Usage::default());
}

#[test]
fn device_relay_routes_control_thinking_through_the_chat_template() {
    let state = state();
    let provider = json!({
        "id":"cloud-device","name":"DOMINION Cloud · 뫼비우스",
        "baseUrl":"https://dominion-cloud.example.workers.dev/v1",
        "kind":"openai","local":false,"enabled":true,
        "toolMode":"compat",
        "model":"device/20f557d124784ee98a4fdaf2dcbcad0d/qwen4-35b-a3b-ud-iq2_xxs"
    });
    let route = route_from_provider(&state, &provider, None).unwrap();
    // OpenAI's reasoning_effort is ignored by the PC's llama.cpp server;
    // the off switch travels as enable_thinking instead.
    assert_eq!(route.reasoning_protocol, "chat_template");
    let mut hosted = provider.clone();
    hosted["model"] = json!("dominion/free-auto");
    let hosted_route = route_from_provider(&state, &hosted, None).unwrap();
    assert_eq!(hosted_route.reasoning_protocol, "openai");
}

#[tokio::test]
async fn local_admission_serializes_generations() {
    let first = acquire("http://127.0.0.1:9999/v1", true).await;
    let started = std::time::Instant::now();
    let waiter = tokio::spawn(async move {
        let _second = acquire("http://127.0.0.1:9999/v1", true).await;
        started.elapsed()
    });
    tokio::time::sleep(Duration::from_millis(80)).await;
    drop(first);
    let waited = waiter.await.unwrap();
    assert!(waited >= Duration::from_millis(70), "local calls overlapped");
}
