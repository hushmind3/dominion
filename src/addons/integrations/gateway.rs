//! H3 ModelGateway: one route, one admission policy and one usage record for
//! every model call in the engine.
//!
//! Callers keep their own prompt/response handling (chat streaming, planner,
//! compactor, learner), but they share provider resolution, capability
//! ordering, local concurrency admission, auth, timeout/retry and usage
//! recording here. This is deliberately a thin gateway: it does not rebuild the
//! existing execution loop.
use crate::state::AppState;
#[path = "model_capabilities.rs"]
mod model_capabilities;
pub use model_capabilities::{ModelCapabilities,negotiate_tool_mode,require_streaming,require_vision};
#[path = "provider_preset.rs"]
mod provider_preset;
pub use provider_preset::{fallback_eligible,preset_for,require_preset_floor,Preset};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// A resolved provider + model pair. `base_url` never has a trailing slash.
#[derive(Clone, Debug)]
pub struct Route {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub kind: String,
    pub tool_mode: String,
    pub reasoning_protocol: String,
    pub local: bool,
    /// True when this route must disable provider-side thinking for helper
    /// calls (declared capability first, local legacy default second).
    pub disable_thinking: bool,
    pub context_tokens: Option<u64>,
    pub max_output_tokens: Option<u64>,
    pub requests_per_minute: Option<u64>,
    pub account_id: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
}

impl Route {
    pub fn endpoint(&self, path: &str) -> String {
        format!("{}{}", self.base_url.trim_end_matches('/'), path)
    }
}

/// A provider that runs on this machine. It is eligible for any room or chat
/// route; the gateway uses this flag for local concurrency admission.
pub fn is_local_provider(provider: &Value) -> bool {
    let base = provider["baseUrl"].as_str().unwrap_or("");
    provider["local"].as_bool() == Some(true)
        || base.contains("127.0.0.1")
        || base.contains("localhost")
}

/// A provider may explicitly declare `capabilities.text=false`; absence means
/// unknown, not unqualified.
pub fn provider_eligible(provider: &Value) -> bool {
    provider["enabled"].as_bool() != Some(false)
        && provider["capabilities"]["text"].as_bool() != Some(false)
}

/// A CLI transport is routable only when its executable actually exists.
/// Auto routing must not offer a dead binary merely because a provider record
/// survived an account check at some point; explicit selection still reaches
/// the record and fails honestly at run time.
pub fn cli_transport_available(provider: &Value) -> bool {
    if provider["kind"].as_str() != Some("cli") {
        return true;
    }
    match provider["baseUrl"].as_str().and_then(|url| url.strip_prefix("cli://")) {
        Some(source) => crate::platform::process::executable(source).is_some(),
        None => false,
    }
}

/// A declared capability profile always outranks the legacy model-name digit
/// heuristic. Declared scores live in 1..2, heuristic scores in 0..1.
pub fn capability_score(provider: &Value) -> f64 {
    let capabilities = &provider["capabilities"];
    if let Some(quality) = capabilities["quality"].as_f64() {
        return 1.0 + quality.clamp(0.0, 1.0);
    }
    if let Some(rank) = capabilities["reasoning"].as_f64() {
        return 1.0 + rank.clamp(0.0, 1.0);
    }
    let rank = model_rank(provider["model"].as_str().unwrap_or(""));
    1.0 - 1.0 / (1.0 + rank)
}

fn model_rank(model: &str) -> f64 {
    model
        .split(|ch: char| !(ch.is_ascii_digit() || ch == '.'))
        .filter_map(|part| part.parse::<f64>().ok())
        .fold(0.0, f64::max)
}

/// Capability profile first, legacy local heuristic second.
pub fn disable_thinking(provider: &Value, local: bool) -> bool {
    match provider["capabilities"]["thinking"].as_bool() {
        Some(supported) => !supported,
        None => local,
    }
}

fn default_tool_mode(provider: &Value, kind: &str) -> String {
    provider["toolMode"]
        .as_str()
        .filter(|value| matches!(*value, "native" | "compat" | "auto"))
        .map(str::to_string)
        .unwrap_or_else(|| {
            if kind == "anthropic" {
                "native".into()
            } else if kind == "ollama" || provider["local"].as_bool() == Some(true) {
                "compat".into()
            } else {
                "auto".into()
            }
        })
}

fn default_reasoning_protocol(provider: &Value, kind: &str, model: &str, id: &str) -> String {
    provider["reasoningProtocol"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| {
            if kind == "anthropic" {
                "anthropic".into()
            } else if model.to_ascii_lowercase().contains("deepseek") {
                "deepseek".into()
            } else if kind == "ollama" || id == "dominion-native"
                || is_device_relay_model(model)
                || (is_local_provider(provider) && model.to_ascii_lowercase().contains("qwen")) {
                "chat_template".into()
            } else {
                "openai".into()
            }
        })
}

/// A `device/...` model is the owner's other machine behind the Cloud relay,
/// so it runs a local llama.cpp/Ollama style server. Those servers ignore
/// OpenAI's `reasoning_effort` and turn thinking off through the chat template
/// (`enable_thinking`) instead, exactly like a direct local route.
fn is_device_relay_model(model: &str) -> bool {
    model.trim().to_ascii_lowercase().starts_with("device/")
}

/// Resolves placeholders in a provider URL. Cloudflare (and similar APIs)
/// put the account in the path, so the owner supplies `accountId` once and
/// every route/model call fills it in.
pub fn resolved_base_url(provider: &Value) -> String {
    let raw = provider["baseUrl"].as_str().unwrap_or("");
    let account = provider["accountId"].as_str().unwrap_or("").trim();
    let resolved = if account.is_empty() {
        raw.trim_end_matches('/').to_string()
    } else {
        raw.replace("ACCOUNT_ID", account)
            .replace("{accountId}", account)
            .trim_end_matches('/')
            .to_string()
    };
    // OpenCode Go publishes its OpenAI-compatible base under
    // /inference/go/openai/v1. Older records still carry /zen/go/v1, so
    // every route resolves to the documented URL.
    if provider["integration"].as_str() == Some("opencode-go") {
        if resolved.starts_with("https://opencode.ai/zen/go")
            || resolved == "https://opencode.ai/inference/go"
            || resolved == "https://opencode.ai/inference/go/v1"
        {
            return "https://opencode.ai/inference/go/openai/v1".to_string();
        }
    }
    resolved
}

/// Builds a route from a provider record. Disabled providers and providers
/// without a base URL are rejected here for every caller.
pub fn route_from_provider(
    state: &AppState,
    provider: &Value,
    model_override: Option<&str>,
) -> Result<Route, String> {
    if provider["enabled"].as_bool() == Some(false) {
        return Err("선택한 제공자가 비활성 상태입니다.".into());
    }
    if provider["capabilities"]["text"].as_bool() == Some(false) {
        return Err("이 제공자는 텍스트 생성을 지원하지 않는다고 선언했습니다.".into());
    }
    let id = provider["id"].as_str().unwrap_or_default().to_string();
    if id.is_empty() {
        return Err("제공자 id 가 없습니다.".into());
    }
    let base_url = resolved_base_url(provider);
    if base_url.is_empty() {
        return Err("제공자에 baseUrl 이 없습니다.".into());
    }
    let model = model_override
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| {
            provider["model"]
                .as_str()
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
        .ok_or("이 API에서 사용할 모델을 선택하거나 모델 ID를 입력하세요.")?;
    let route_caps=ModelCapabilities::for_route(provider,&model);
    if route_caps.text==Some(false){
        return Err("선택 모델·엔드포인트가 텍스트 생성을 지원하지 않습니다.".into());
    }
    // A declared role tier is a contract, not a label: the route opens only
    // with a fresh capability exam above the tier floor (round21).
    require_preset_floor(&preset_for(provider,&model,chrono::Utc::now()))?;
    let kind = provider["kind"]
        .as_str()
        .unwrap_or("openai")
        .to_string();
    let api_key = state
        .read_secret(&format!("provider:{id}"))
        .or_else(|| {
            provider["apiKey"]
                .as_str()
                .map(str::to_string)
        })
        .unwrap_or_default();
    let local = is_local_provider(provider);
    let context_tokens = route_caps.context_window
        .or_else(||provider["contextTokens"].as_u64());
    let max_output_tokens = route_caps.max_output_tokens
        .or_else(||provider["maxOutputTokens"].as_u64());
    Ok(Route {
        name: provider["name"]
            .as_str()
            .unwrap_or("Provider")
            .to_string(),
        tool_mode: default_tool_mode(provider, &kind),
        reasoning_protocol: default_reasoning_protocol(provider, &kind, &model, &id),
        local,
        disable_thinking: route_caps.reasoning
            .map(|reasoning|!reasoning)
            .unwrap_or_else(||disable_thinking(provider,local)),
        context_tokens,
        max_output_tokens,
        requests_per_minute: provider["requestsPerMinute"]
            .as_u64()
            .filter(|value| *value > 0),
        account_id: provider["accountId"]
            .as_str()
            .filter(|value| !value.is_empty())
            .map(str::to_string),
        id,
        base_url,
        api_key,
        model,
        kind,
    })
}

/// Resolves an explicit provider, or the first enabled provider when the id is
/// empty. This is the single entry point for non-chat model callers.
pub fn resolve(
    state: &AppState,
    provider_id: &str,
    model_override: Option<&str>,
) -> Result<Route, String> {
    let provider = if provider_id.is_empty() {
        state
            .store
            .all(crate::kinds::provider::PROVIDER)
            .into_iter()
            .find(provider_eligible)
    } else {
        state.store.get(crate::kinds::provider::PROVIDER, provider_id)
    }
    .ok_or("제공자를 찾을 수 없습니다.")?;
    route_from_provider(state, &provider, model_override)
}

/// Capability-ordered alternatives for helper calls. The current provider is
/// tried first by the caller; this list deliberately excludes it.
/// Probe evidence steers the fallback chain (loop13): a route observed
/// emitting native tool calls ranks above an unprobed twin, a route
/// observed not emitting (or answering very slowly) ranks below. The
/// adjustment is small — declared quality still dominates.
pub fn probe_score_adjust(provider: &Value, model: &str) -> f64 {
    let observed = &provider["observedModelCapabilities"][model];
    let mut adjust = match observed["probedToolCalls"].as_bool() {
        Some(true) => 0.05,
        Some(false) => -0.05,
        None => 0.0,
    };
    if observed["probedLatencyMs"].as_u64().is_some_and(|ms| ms > 30_000) {
        adjust -= 0.05;
    }
    adjust
}

pub fn ordered_alternatives(state: &AppState, exclude_id: &str) -> Vec<Route> {
    ordered_alternatives_for(state, exclude_id, "")
}

/// Fallback candidates for a concrete primary route. When the primary
/// declares a preset (tier/data class/quota), candidates must re-clear
/// that contract: same tier, no weaker data class, compatible quota, and
/// their own passing capability exam. A quota or outage never silently
/// downgrades a tiered route (rounds 14 and 21).
pub fn ordered_alternatives_for(
    state: &AppState,
    primary_id: &str,
    primary_model: &str,
) -> Vec<Route> {
    let now = chrono::Utc::now();
    let primary_preset = state
        .store
        .get(crate::kinds::provider::PROVIDER, primary_id)
        .map(|provider| {
            let model = if primary_model.is_empty() {
                provider["model"].as_str().unwrap_or_default().to_string()
            } else {
                primary_model.to_string()
            };
            preset_for(&provider, &model, now)
        });
    let mut candidates = state
        .store
        .all(crate::kinds::provider::PROVIDER)
        .into_iter()
        .filter(provider_eligible)
        // A dead CLI binary is not a fallback; skip it before it costs a turn.
        .filter(cli_transport_available)
        .filter(|provider| provider["id"].as_str() != Some(primary_id))
        .filter_map(|provider| {
            let route = route_from_provider(state, &provider, None).ok()?;
            if let Some(primary) = &primary_preset {
                let candidate = preset_for(&provider, &route.model, now);
                if !fallback_eligible(primary, &candidate) {
                    return None;
                }
            }
            let learning = provider["learning"].as_bool() == Some(true);
            let score = capability_score(&provider) + probe_score_adjust(&provider, &route.model);
            Some((route, score, learning))
        })
        .collect::<Vec<_>>();
    // "Tight" means at or below the tightest documented anonymous
    // free-tier limit in the provider registry (OVHcloud), not a
    // hardcoded copy of that number.
    let tight_rpm = crate::api::provider_registry::registry()
        .tight_free_requests_per_minute()
        .unwrap_or(0);
    let tight_cap = |route: &Route| {
        route
            .requests_per_minute
            .is_some_and(|limit| limit > 0 && limit <= tight_rpm)
    };
    candidates.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| {
                b.1.partial_cmp(&a.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| tight_cap(&a.0).cmp(&tight_cap(&b.0)))
            .then_with(|| b.0.local.cmp(&a.0.local))
            .then_with(|| a.0.id.cmp(&b.0.id))
    });
    candidates.into_iter().map(|(route, _, _)| route).collect()
}

// ------------------------------------------------------------------ probe

/// Single-shot native tool-calling probe (loop13): send one minimal tool
/// schema with a forced choice and observe whether the route actually
/// emits a `tool_calls` block. A 200 without a tool call is a negative
/// result, not a pass. Returns (emitted, latency_ms).
pub async fn probe_native_tool_call(
    base: &str,
    key: &str,
    model: &str,
) -> Result<(bool, u64), String> {
    let body = json!({
        "model": model,
        "messages": [
            {"role": "system", "content": "You are a capability probe. When asked, call the provided tool exactly once."},
            {"role": "user", "content": "What is the current server time? Call the get_server_time tool now."}
        ],
        "tools": [{
            "type": "function",
            "function": {
                "name": "get_server_time",
                "description": "Returns the current server time as an ISO-8601 string.",
                "parameters": { "type": "object", "properties": {}, "additionalProperties": false }
            }
        }],
        "tool_choice": "required",
        "max_tokens": 256,
        "stream": false
    });
    let client = reqwest::Client::new();
    let mut request = client
        .post(format!("{}/chat/completions", base.trim_end_matches('/')))
        .header("Content-Type", "application/json");
    if !key.is_empty() {
        request = request.header("Authorization", format!("Bearer {key}"));
    }
    let started = std::time::Instant::now();
    let response = request
        .json(&body)
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .map_err(|e| format!("probe 연결 실패: {e}"))?;
    let latency_ms = started.elapsed().as_millis() as u64;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!("probe 실패 (HTTP {}): {}", status.as_u16(), text.chars().take(200).collect::<String>()));
    }
    let parsed: Value = serde_json::from_str(&text)
        .map_err(|_| "probe 응답을 JSON으로 해석할 수 없습니다.".to_string())?;
    let emitted = parsed["choices"][0]["message"]["tool_calls"]
        .as_array()
        .is_some_and(|calls| !calls.is_empty())
        || parsed["choices"][0]["message"]["function_call"].is_object();
    Ok((emitted, latency_ms))
}

/// Record a probe verdict into observed capabilities (lowest-trust layer).
pub fn record_probe_verdict(
    state: &AppState,
    provider_id: &str,
    model: &str,
    probed: bool,
    latency_ms: u64,
) {
    let stamp = chrono::Utc::now().to_rfc3339();
    let _ = state.store.mutate_record(crate::kinds::provider::PROVIDER, provider_id, Value::Null, |row| {
        let root = row.as_object_mut().ok_or("프로바이더 레코드 형식 오류")?;
        let observed = root
            .entry("observedModelCapabilities".to_string())
            .or_insert_with(|| json!({}));
        let entry = observed
            .as_object_mut()
            .ok_or("observedModelCapabilities 형식 오류")?
            .entry(model.to_string())
            .or_insert_with(|| json!({}));
        if let Some(obj) = entry.as_object_mut() {
            obj.insert("probedToolCalls".to_string(), json!(probed));
            obj.insert("probedLatencyMs".to_string(), json!(latency_ms));
            obj.insert("probedAt".to_string(), json!(stamp));
        }
        Ok(Vec::new())
    });
}

fn probe_interval_seconds() -> u64 {
    std::env::var("DOMINION_ENGINE_PROBE_SECS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(21_600)
}

/// A route needs (re-)probing when it was never probed or the verdict is
/// older than a week. Declared capabilities do not need a probe.
pub fn probe_due(provider: &Value, model: &str, now: chrono::DateTime<chrono::Utc>) -> bool {
    if provider["kind"].as_str() == Some("cli") || !provider_eligible(provider) {
        return false;
    }
    match provider["observedModelCapabilities"][model]["probedAt"].as_str()
        .and_then(|stamp| chrono::DateTime::parse_from_rfc3339(stamp).ok())
    {
        None => true,
        Some(at) => now.signed_duration_since(at.with_timezone(&chrono::Utc)).num_days() >= 7,
    }
}

/// Probe loop (loop13): stale engine routes re-probe themselves, bounded
/// to 4 routes per cycle so a large provider list never bursts. Results
/// feed tool-mode negotiation and fallback ordering automatically.
pub fn start_probe_loop(state: AppState) {
    let seconds = probe_interval_seconds();
    if seconds == 0 {
        return;
    }
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(120)).await;
        loop {
            probe_stale_routes(&state).await;
            tokio::time::sleep(Duration::from_secs(seconds)).await;
        }
    });
}

async fn probe_stale_routes(state: &AppState) {
    let now = chrono::Utc::now();
    let mut probed = 0usize;
    for provider in state.store.all(crate::kinds::provider::PROVIDER) {
        if probed >= 4 {
            break;
        }
        let Some(id) = provider["id"].as_str().map(str::to_string) else { continue };
        let Some(model) = provider["model"].as_str().filter(|m| !m.is_empty()).map(str::to_string)
        else { continue };
        if !probe_due(&provider, &model, now) {
            continue;
        }
        let base = resolved_base_url(&provider);
        if base.is_empty() {
            continue;
        }
        let key = state.read_secret(&format!("provider:{id}"))
            .or_else(|| provider["apiKey"].as_str().map(str::to_string))
            .unwrap_or_default();
        probed += 1;
        match probe_native_tool_call(&base, key.trim(), &model).await {
            Ok((emitted, latency_ms)) => {
                record_probe_verdict(state, &id, &model, emitted, latency_ms);
                state.store.audit("model.tool_probe", json!({
                    "providerId": id, "model": model, "probed": emitted,
                    "latencyMs": latency_ms, "automatic": true,
                }));
            }
            Err(error) => {
                state.store.audit("model.tool_probe_failed", json!({
                    "providerId": id, "model": model, "error": error, "automatic": true,
                }));
            }
        }
    }
}

// ------------------------------------------------------------------ admission

fn semaphores() -> &'static Mutex<HashMap<String, Arc<Semaphore>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<String, Arc<Semaphore>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Local model servers usually serve one generation at a time; cloud providers
/// get a small bound so a burst cannot exhaust sockets. The permit is held for
/// the whole response body, including SSE streams.
#[derive(Default)]
struct LimitWindow {
    stamps: std::collections::VecDeque<std::time::Instant>,
    blocked_until: Option<std::time::Instant>,
    /// Set when a route proved unusably slow, so the room rotation stops
    /// picking it for a while instead of paying the latency every round.
    slow_until: Option<std::time::Instant>,
}

fn rate_limits() -> &'static Mutex<HashMap<String, LimitWindow>> {
    static LIMITS: OnceLock<Mutex<HashMap<String, LimitWindow>>> = OnceLock::new();
    LIMITS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Reserve one generation slot for routes with a documented anonymous limit
/// (the limit itself lives in the provider registry, e.g. OVHcloud's
/// per-model anonymous cap, and reaches here via the provider record; the
/// error message reports that same value). A 429 from any provider also
/// sets a short cooldown so a retry loop cannot hammer it.
pub fn reserve_generation(
    base_url: &str,
    model: &str,
    requests_per_minute: Option<u64>,
) -> Result<(), String> {
    let key = format!("{base_url}|{model}");
    let now = std::time::Instant::now();
    let mut limits = rate_limits().lock().unwrap();
    let window = limits.entry(key).or_default();
    if window.blocked_until.is_some_and(|until| until > now) {
        return Err("무료 제공자 호출 제한에 걸렸습니다. 잠시 후 다시 시도하거나 다른 모델을 사용하세요.".into());
    }
    if window.slow_until.is_some_and(|until| until > now) {
        return Err("최근 응답이 너무 느렸던 모델이라 잠시 건너뜁니다.".into());
    }
    // No built-in per-host limit: the provider record owns the value so any
    // free or metered service can be configured without a code change.
    let Some(limit) = requests_per_minute.filter(|value| *value > 0) else {
        return Ok(());
    };
    while window
        .stamps
        .front()
        .is_some_and(|stamp| now.duration_since(*stamp).as_secs() >= 60)
    {
        window.stamps.pop_front();
    }
    if window.stamps.len() as u64 >= limit {
        return Err(format!("무료 제공자 호출 한도(분당 {limit}회)에 도달했습니다. 잠시 후 다시 시도하거나 다른 모델을 사용하세요."));
    }
    window.stamps.push_back(now);
    Ok(())
}

/// Remembers that a route took too long, so rotation and failover skip it.
pub fn mark_slow(base_url: &str, model: &str) {
    let key = format!("{base_url}|{model}");
    let until = std::time::Instant::now() + Duration::from_secs(900);
    if let Ok(mut limits) = rate_limits().lock() {
        limits.entry(key).or_default().slow_until = Some(until);
    }
}

pub fn mark_rate_limited(base_url: &str, model: &str) {
    let key = format!("{base_url}|{model}");
    let until = std::time::Instant::now() + Duration::from_secs(60);
    if let Ok(mut limits) = rate_limits().lock() {
        limits.entry(key).or_default().blocked_until = Some(until);
    }
}

pub async fn acquire(base_url: &str, local: bool) -> OwnedSemaphorePermit {
    let capacity = if local { 1 } else { 4 };
    let semaphore = {
        let mut registry = semaphores().lock().unwrap();
        registry
            .entry(base_url.to_string())
            .or_insert_with(|| Arc::new(Semaphore::new(capacity)))
            .clone()
    };
    semaphore
        .acquire_owned()
        .await
        .expect("model admission semaphore closed")
}

// -------------------------------------------------------------------- transport

/// A response plus the admission permit that must stay alive while the body is
/// consumed. Dropping this struct releases the model slot.
pub struct GatewayResponse {
    pub response: reqwest::Response,
    /// Held until the body is consumed; the name marks it as a guard.
    pub _permit: OwnedSemaphorePermit,
}

/// Keyless providers must not receive an empty `Authorization:
/// Bearer ` header: some gateways (Kilo, live-verified 2026-12-14)
/// reject it with 401 while the same call without the header
/// succeeds. Empty or whitespace-only keys omit the header.
pub fn apply_bearer(
    request: reqwest::RequestBuilder,
    api_key: &str,
) -> reqwest::RequestBuilder {
    let key = api_key.trim();
    if key.is_empty() {
        request
    } else {
        request.header("Authorization", format!("Bearer {key}"))
    }
}

pub fn benchmark_request(request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    if benchmark_expected_route().is_some() {
        request.header("X-FreeLLM-Cache", "off").header("X-FreeLLM-Compress", "off")
    } else {
        request
    }
}

fn benchmark_expected_route() -> Option<String> {
    if std::env::var("DOMINION_BENCHMARK").as_deref() != Ok("1") {
        return None;
    }
    std::env::var("DOMINION_BENCHMARK_EXPECTED_ROUTE").ok().filter(|route| !route.is_empty())
}

pub fn verify_benchmark_route(response: &reqwest::Response) -> Result<(), String> {
    if let Some(expected) = benchmark_expected_route() {
        if response.status().is_success()
            && response.headers().get("X-Routed-Via").and_then(|value| value.to_str().ok())
                != Some(expected.as_str())
        {
            return Err("Benchmark response did not come from the pinned upstream route".into());
        }
    }
    Ok(())
}

/// A transport-level classification made before erasing reqwest's error type.
/// Only failed connection/request construction is known to precede generation.
pub(crate) fn transport_error(error: reqwest::Error) -> String {
    if error.is_connect() || error.is_builder() {
        format!("[model_not_started] {error}")
    } else { error.to_string() }
}

/// Sends a helper completion through shared admission and authentication.
#[cfg(test)]
pub async fn send(
    route: &Route,
    client: &reqwest::Client,
    body: &Value,
    timeout: Duration,
) -> Result<GatewayResponse, String> {
    send_with_affinity(route,client,body,timeout,None).await
}

/// OpenCode Go's relay requires a stable session ID even on helper calls.
/// The caller explicitly supplies an opaque, already scoped ID only for
/// OpenCode Go; every retry reuses the same header. Other providers never
/// receive a provider-specific routing hint.
pub async fn send_with_affinity(
    route: &Route,
    client: &reqwest::Client,
    body: &Value,
    timeout: Duration,
    opencode_session: Option<&str>,
) -> Result<GatewayResponse, String> {
    reserve_generation(
        &route.base_url,
        &route.model,
        route.requests_per_minute,
    ).map_err(|e|format!("[model_not_started] {e}"))?;
    let permit = acquire(&route.base_url, route.local).await;
    let mut last_error = String::new();
    for attempt in 0..2 {
        let mut request=apply_bearer(
            benchmark_request(client.post(route.endpoint("/chat/completions")))
                .header("Content-Type", "application/json"),
            &route.api_key,
        );
        if let Some(session)=opencode_session.filter(|session| !session.is_empty()) {
            request=request.header("x-opencode-session",session);
        }
        match request
            .json(body)
            .timeout(timeout)
            .send()
            .await
        {
            Ok(response) => {
                if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
                    mark_rate_limited(&route.base_url, &route.model);
                }
                verify_benchmark_route(&response)?;
                return Ok(GatewayResponse { response, _permit: permit });
            }
            Err(error) => {
                let before_generation = error.is_connect() || error.is_builder();
                last_error = transport_error(error);
                if !before_generation { break; }
                if attempt == 0 {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                }
            }
        }
    }
    Err(format!("{} 연결 실패: {last_error}", route.name))
}

pub fn usage_from(value: &Value) -> Usage {
    let usage = &value["usage"];
    Usage {
        prompt_tokens: usage["prompt_tokens"]
            .as_u64()
            .or_else(|| usage["promptTokens"].as_u64())
            .unwrap_or(0),
        completion_tokens: usage["completion_tokens"]
            .as_u64()
            .or_else(|| usage["completionTokens"].as_u64())
            .unwrap_or(0),
        total_tokens: usage["total_tokens"]
            .as_u64()
            .or_else(|| usage["totalTokens"].as_u64())
            .unwrap_or(0),
    }
}

/// Records per-call usage with enough identity to attribute cost later. Audit
/// records are append-only and do not mutate provider configuration.
pub fn record_usage(
    state: &AppState,
    route: &Route,
    usage: Usage,
    purpose: &str,
    session_id: Option<&str>,
) {
    if usage.total_tokens == 0 && usage.prompt_tokens == 0 && usage.completion_tokens == 0 {
        return;
    }
    state.store.audit(
        "model.usage",
        json!({
            "providerId": route.id,
            "model": route.model,
            "kind": route.kind,
            "toolMode": route.tool_mode,
            "reasoningProtocol": route.reasoning_protocol,
            "local": route.local,
            "purpose": purpose,
            "sessionId": session_id,
            "promptTokens": usage.prompt_tokens,
            "completionTokens": usage.completion_tokens,
            "totalTokens": usage.total_tokens,
        }),
    );
}

/// Usage for a streaming call where the breakdown may be estimated.
#[allow(clippy::too_many_arguments)]
pub fn record_usage_tokens(
    state: &AppState,
    provider_id: &str,
    model: &str,
    local: bool,
    purpose: &str,
    session_id: Option<&str>,
    prompt_tokens: u64,
    completion_tokens: u64,
    total_tokens: u64,
    estimated: bool,
) {
    record_usage_tokens_with_cache(
        state,provider_id,model,local,purpose,session_id,prompt_tokens,
        completion_tokens,total_tokens,None,None,estimated,
    );
}

/// The same append-only usage event is the authoritative per-model-call
/// source for both private and group sessions. Cache read and cache creation
/// are distinct from transport prefix reuse, and absent provider telemetry
/// remains null rather than fabricated zero.
#[allow(clippy::too_many_arguments)]
pub fn record_usage_tokens_with_cache(
    state: &AppState,
    provider_id: &str,
    model: &str,
    local: bool,
    purpose: &str,
    session_id: Option<&str>,
    prompt_tokens: u64,
    completion_tokens: u64,
    total_tokens: u64,
    cache_read_tokens: Option<u64>,
    cache_creation_tokens: Option<u64>,
    estimated: bool,
) {
    let compact_session=session_id.and_then(|id|id.strip_prefix("__dominion_compact__:"));
    let (purpose,session_id)=if let Some(id)=compact_session {("compact",Some(id))} else {(purpose,session_id)};
    if total_tokens == 0 {return;}
    state.store.audit("model.usage",json!({
        "providerId":provider_id,"model":model,"local":local,
        "purpose":purpose,"sessionId":session_id,
        "promptTokens":prompt_tokens,"completionTokens":completion_tokens,
        "totalTokens":total_tokens,"estimated":estimated,
        "cachedPromptTokens":if estimated{None}else{cache_read_tokens.map(|v|v.min(prompt_tokens))},
        "cacheCreationTokens":if estimated{None}else{cache_creation_tokens.map(|v|v.min(prompt_tokens))},
    }));
}

#[cfg(test)]
mod tests {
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
}
