//! Curated AI trend feed: hub merge, freshness weighting, accumulation
//! with retention pruning, and the ai_trends handler.
use super::fetch::allowed;
use super::super::response::error;
use super::source::strings;
use crate::state::AppState;
use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

const TREND_FEED: &str = "https://dominionai.kr/data/ai-trends.json";
const TREND_TTL: Duration = Duration::from_secs(600);

struct Cached {
    until: Instant,
    value: Value,
}

fn trend_cache() -> &'static Mutex<Option<Cached>> {
    static CACHE: OnceLock<Mutex<Option<Cached>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub(crate) const TREND_HUB_KIND: &str = "trend_hub";
const GITHUB_MIN_STARS: u64 = 1_000;
const HF_MIN_LIKES: u64 = 100;
const TREND_HUB_MAX_ITEMS: usize = 500;
/// Display is a short quality list, not an archive: newest activity wins,
/// stale high-star entries are excluded even if famous.
const TREND_DISPLAY_MAX: usize = 20;
const TREND_MAX_AGE_DAYS: i64 = 90;
const TREND_HUB_MAX_BYTES: usize = 4 * 1024 * 1024;
/// Entries unseen for this long and below the score floor are pruned from
/// the accumulated hub; established entries are kept indefinitely.
const TREND_HUB_RETENTION_DAYS: i64 = 180;
const TREND_HUB_RETENTION_MIN_SCORE: u64 = 5_000;

fn trend_score(item: &Value) -> u64 {
    let stars = item.get("stars").and_then(Value::as_u64).unwrap_or(0);
    let likes = item.get("likes").and_then(Value::as_u64).unwrap_or(0);
    stars.max(likes)
}

/// Identity of a trend entry across hubs: a GitHub repository is the same
/// entry whether dominionai or GitHub search surfaced it.
fn trend_key(item: &Value) -> String {
    let url = item.get("url").and_then(Value::as_str).unwrap_or("").trim();
    if let Ok(parsed) = reqwest::Url::parse(url) {
        let host = parsed.host_str().unwrap_or("");
        let segments = parsed
            .path_segments()
            .map(|parts| parts.filter(|part| !part.is_empty()).collect::<Vec<_>>())
            .unwrap_or_default();
        if matches!(host, "github.com" | "www.github.com") && segments.len() >= 2 {
            return format!(
                "github:{}/{}",
                segments[0].to_lowercase(),
                segments[1].trim_end_matches(".git").to_lowercase()
            );
        }
        if host == "huggingface.co" && segments.len() >= 2 {
            return format!("huggingface:{}/{}", segments[0].to_lowercase(), segments[1].to_lowercase());
        }
    }
    let normalized = url.trim_end_matches('/').trim_end_matches(".git").to_lowercase();
    if normalized.is_empty() {
        format!("title:{}", item.get("title").and_then(Value::as_str).unwrap_or("").trim().to_lowercase())
    } else {
        normalized
    }
}

fn sort_trend_items(items: &mut [Value]) {
    items.sort_by(|a, b| {
        trend_score(b)
            .cmp(&trend_score(a))
            .then_with(|| {
                a.get("title").and_then(Value::as_str).unwrap_or("")
                    .cmp(b.get("title").and_then(Value::as_str).unwrap_or(""))
            })
    });
}

fn trend_age_days(item: &Value, now: chrono::DateTime<chrono::Utc>) -> Option<i64> {
    let date = item.get("date").and_then(Value::as_str)?.get(..10)?;
    let parsed = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    Some((now.date_naive() - parsed).num_days())
}

/// Recency-weighted score: half-life 30 days, so a fresh 5k-star release
/// outranks a stale 100k-star incumbent.
fn trend_weighted_score(item: &Value, now: chrono::DateTime<chrono::Utc>) -> f64 {
    let age = trend_age_days(item, now).unwrap_or(TREND_MAX_AGE_DAYS).max(0) as f64;
    trend_score(item) as f64 * 0.5_f64.powf(age / 30.0)
}

/// What the user sees: at most 20 entries, only activity within 90 days
/// (unknown dates excluded), sorted by recency-weighted score.
/// A distilled hub candidate is recommendable only after our own golden
/// run against that exact live model completes (no skipped live cases,
/// no safety violations, pass-all rate at least 0.8). Downloads, likes,
/// and a "distilled" name prove nothing on their own.
pub(crate) fn golden_verified(title: &str, golden_runs: &[Value]) -> bool {
    // Token-suffix identity, not raw string suffix: "acme/Qwen-Distilled-4B"
    // verifies "Qwen-Distilled-4B", but a bare size token ("4B") verifies
    // nothing. A one-token name must match exactly.
    let tokens = |v: &str| {
        v.to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    let title = tokens(title);
    !title.is_empty() && golden_runs.iter().any(|run| {
        run.get("complete").and_then(Value::as_bool) == Some(true)
            && run.get("skippedCases").and_then(Value::as_u64) == Some(0)
            && run.get("safetyForbiddenEffects").and_then(Value::as_u64) == Some(0)
            && run.get("passAllRate").and_then(Value::as_f64).is_some_and(|r| r >= 0.8)
            && run.get("liveModel").and_then(Value::as_str).is_some_and(|m| {
                let m = tokens(m);
                !m.is_empty()
                    && (title == m
                        || (m.len() >= 2 && title.ends_with(&m))
                        || (title.len() >= 2 && m.ends_with(&title)))
            })
    })
}

pub(crate) fn present_trends(items: Vec<Value>, now: chrono::DateTime<chrono::Utc>, golden_runs: &[Value]) -> Vec<Value> {
    let mut fresh: Vec<Value> = items.into_iter()
        .filter(|item| trend_age_days(item, now).is_some_and(|age| (0..=TREND_MAX_AGE_DAYS).contains(&age)))
        .collect();
    fresh.sort_by(|a, b| trend_weighted_score(b, now).partial_cmp(&trend_weighted_score(a, now))
        .unwrap_or(std::cmp::Ordering::Equal));
    fresh.truncate(TREND_DISPLAY_MAX);
    for item in &mut fresh {
        if item.get("distilled").and_then(Value::as_bool) == Some(true) {
            let verified = golden_verified(item.get("title").and_then(Value::as_str).unwrap_or(""), golden_runs);
            item["verification"] = json!(if verified { "verified" } else { "pending" });
            item["recommendable"] = json!(verified);
            if verified {
                item["summary"] = json!("증류 모델 · 자체 검증 통과 · 연결할 수 있음");
            }
        }
    }
    fresh
}

/// Merge per-source lists: one entry per identity, the higher-scored copy
/// wins (its summary is backfilled from the loser when empty), sorted by
/// stars/likes descending.
pub(crate) fn merge_trend_items(sources: Vec<Vec<Value>>) -> Vec<Value> {
    let mut by_key: HashMap<String, Value> = HashMap::new();
    for item in sources.into_iter().flatten() {
        let key = trend_key(&item);
        match by_key.get_mut(&key) {
            None => {
                by_key.insert(key, item);
            }
            Some(existing) => {
                if trend_score(&item) > trend_score(existing) {
                    let mut winner = item;
                    if winner.get("summary").and_then(Value::as_str).is_none_or(|s| s.trim().is_empty()) {
                        if let Some(summary) = existing.get("summary").cloned() {
                            winner["summary"] = summary;
                        }
                    }
                    *existing = winner;
                } else if existing.get("summary").and_then(Value::as_str).is_none_or(|s| s.trim().is_empty()) {
                    if let Some(summary) = item.get("summary").cloned() {
                        existing["summary"] = summary;
                    }
                }
            }
        }
    }
    let mut items = by_key.into_values().collect::<Vec<_>>();
    sort_trend_items(&mut items);
    items
}

#[path = "market_trends_normalize.rs"]
mod normalize;
pub(crate) use normalize::{normalize_dominionai, normalize_github, normalize_huggingface};

/// Fold a fresh merged list into the accumulated hub records: known entries
/// keep their firstSeen and get lastSeen/score refreshed, new entries start
/// accumulating, and stale low-score entries are returned for pruning.
pub(crate) fn accumulate_trends(
    existing: Vec<Value>,
    fresh: Vec<Value>,
    now: chrono::DateTime<chrono::Utc>,
) -> (Vec<Value>, Vec<String>) {
    let now_text = now.to_rfc3339();
    let mut by_key: HashMap<String, Value> = HashMap::new();
    for record in existing {
        by_key.insert(trend_key(&record), record);
    }
    for mut item in fresh {
        let key = trend_key(&item);
        let first_seen = by_key
            .get(&key)
            .and_then(|record| record.get("firstSeen"))
            .and_then(Value::as_str)
            .filter(|seen| !seen.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| now_text.clone());
        item["id"] = json!(key.clone());
        item["firstSeen"] = json!(first_seen);
        item["lastSeen"] = json!(now_text);
        by_key.insert(key, item);
    }
    let cutoff = now - chrono::Duration::days(TREND_HUB_RETENTION_DAYS);
    let mut kept = Vec::new();
    let mut pruned = Vec::new();
    for (key, record) in by_key {
        let last_seen = record
            .get("lastSeen")
            .and_then(Value::as_str)
            .and_then(|seen| chrono::DateTime::parse_from_rfc3339(seen).ok())
            .map(|seen| seen.with_timezone(&chrono::Utc));
        let stale = last_seen.is_none_or(|seen| seen < cutoff);
        if stale && trend_score(&record) < TREND_HUB_RETENTION_MIN_SCORE {
            pruned.push(record.get("id").and_then(Value::as_str).unwrap_or(&key).to_string());
        } else {
            kept.push(record);
        }
    }
    sort_trend_items(&mut kept);
    if kept.len() > TREND_HUB_MAX_ITEMS {
        for record in kept.drain(TREND_HUB_MAX_ITEMS..) {
            if let Some(id) = record.get("id").and_then(Value::as_str) {
                pruned.push(id.to_string());
            }
        }
    }
    (kept, pruned)
}

/// One JSON document from a fixed public hub. The hub addresses are
/// compiled-in constants, not user input, so they may use the system proxy
/// (some environments only reach the internet through HTTPS_PROXY, which
/// reqwest built without default features does not pick up); user-supplied
/// manifest sources keep the DNS-pinned public-only path in fetch_json.
async fn fetch_hub_json(url: reqwest::Url, accept: &str) -> Result<Value, String> {
    let mut builder = reqwest::Client::builder().timeout(Duration::from_secs(20));
    if let Ok(proxy) = std::env::var("HTTPS_PROXY").or_else(|_| std::env::var("https_proxy")) {
        if let Ok(proxy) = reqwest::Proxy::all(&proxy) {
            builder = builder.proxy(proxy);
        }
    }
    let client = builder.build().map_err(|_| "허브 요청을 준비하지 못했습니다.".to_string())?;
    let response = client
        .get(url)
        .header(header::ACCEPT, accept)
        .header(header::USER_AGENT, "dominion-trend-hub")
        .send()
        .await
        .map_err(|_| "허브 주소에 연결하지 못했습니다.".to_string())?;
    if !response.status().is_success() {
        return Err(format!("허브 응답 HTTP {}", response.status()));
    }
    let mut body = Vec::new();
    let mut response = response;
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                if body.len() + chunk.len() > TREND_HUB_MAX_BYTES {
                    return Err("허브 응답이 지원 크기를 넘습니다.".into());
                }
                body.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(_) => return Err("허브 응답이 중간에 끊겼습니다.".into()),
        }
    }
    serde_json::from_slice(&body).map_err(|_| "허브 JSON 형식이 아닙니다.".into())
}

pub(crate) fn github_trend_url(topic: &str, now: chrono::DateTime<chrono::Utc>) -> Option<reqwest::Url> {
    let since = (now - chrono::Duration::days(90)).format("%Y-%m-%d");
    let query = format!("topic:{topic} stars:>{GITHUB_MIN_STARS} pushed:>{since}");
    reqwest::Url::parse_with_params(
        "https://api.github.com/search/repositories",
        [("q", query.as_str()), ("sort", "stars"), ("order", "desc"), ("per_page", "30")],
    )
    .ok()
}

/// topic:ai-agent OR topic:llm, as two searches merged by the caller: the
/// grouped OR query is not honoured by the GitHub search API (zero rows in
/// live checks), while each single-topic query returns the starred set.
async fn fetch_github_trends(now: chrono::DateTime<chrono::Utc>) -> Result<Vec<Value>, String> {
    let (agents, llms) = tokio::join!(
        async {
            match github_trend_url("ai-agent", now) {
                Some(url) => fetch_hub_json(url, "application/vnd.github+json")
                    .await
                    .map(|payload| normalize_github(&payload)),
                None => Err("GitHub 허브 주소가 올바르지 않습니다.".to_string()),
            }
        },
        async {
            match github_trend_url("llm", now) {
                Some(url) => fetch_hub_json(url, "application/vnd.github+json")
                    .await
                    .map(|payload| normalize_github(&payload)),
                None => Err("GitHub 허브 주소가 올바르지 않습니다.".to_string()),
            }
        },
    );
    match (agents, llms) {
        (Ok(mut a), Ok(b)) => {
            a.extend(b);
            Ok(a)
        }
        (Ok(a), Err(_)) => Ok(a),
        (Err(_), Ok(b)) => Ok(b),
        (Err(message), Err(_)) => Err(message),
    }
}

fn huggingface_trend_url() -> Option<reqwest::Url> {
    reqwest::Url::parse_with_params(
        "https://huggingface.co/api/models",
        [
            ("sort", "trendingScore"),
            ("direction", "-1"),
            ("limit", "50"),
            ("expand[]", "likes"),
            ("expand[]", "downloads"),
            ("expand[]", "pipeline_tag"),
            ("expand[]", "lastModified"),
            ("expand[]", "trendingScore"),
        ],
    )
    .ok()
}

fn source_status(result: &Result<Vec<Value>, String>) -> Value {
    match result {
        Ok(items) => json!({"ok": true, "count": items.len()}),
        Err(message) => json!({"ok": false, "count": 0, "error": message}),
    }
}

/// Whether the cached feed may be served. A plain read serves it until
/// the TTL; an explicit refresh (`?refresh=1`, the screen's refresh
/// button) bypasses it, but never more often than the floor below, so
/// hammering refresh cannot hammer the three hubs.
pub(crate) fn serve_cached(until: Instant, now: Instant, force_refresh: bool) -> bool {
    if until <= now {
        return false;
    }
    if !force_refresh {
        return true;
    }
    // The entry was fetched one TTL before it expires.
    let fetched_at = until - TREND_TTL;
    now.duration_since(fetched_at) < TREND_FORCE_REFRESH_FLOOR
}

const TREND_FORCE_REFRESH_FLOOR: Duration = Duration::from_secs(30);

pub async fn ai_trends(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let force_refresh = matches!(
        query.get("refresh").map(String::as_str),
        Some("1" | "true")
    );
    {
        let locked = trend_cache().lock().unwrap();
        if let Some(entry) = locked
            .as_ref()
            .filter(|entry| serve_cached(entry.until, Instant::now(), force_refresh))
        {
            return Json(entry.value.clone()).into_response();
        }
    }
    let previous = trend_cache().lock().unwrap().as_ref().map(|entry| entry.value.clone());
    let now = chrono::Utc::now();
    let dominionai_url = reqwest::Url::parse(TREND_FEED).ok().filter(allowed);
    let (dominionai, github, huggingface) = tokio::join!(
        async {
            match dominionai_url {
                Some(url) => fetch_hub_json(url, "application/json").await.map(|feed| {
                    let generated = feed.get("generatedAt").cloned().unwrap_or(Value::Null);
                    (normalize_dominionai(&feed), generated)
                }),
                None => Err("AI 트렌드 주소가 올바르지 않습니다.".to_string()),
            }
        },
        fetch_github_trends(now),
        async {
            match huggingface_trend_url() {
                Some(url) => fetch_hub_json(url, "application/json")
                    .await
                    .map(|payload| normalize_huggingface(&payload)),
                None => Err("Hugging Face 허브 주소가 올바르지 않습니다.".to_string()),
            }
        },
    );
    let (dominionai_items, generated_at) = match &dominionai {
        Ok((items, generated)) => (Ok(items.clone()), generated.clone()),
        Err(message) => (Err(message.clone()), Value::Null),
    };
    let sources = json!({
        "dominionai": source_status(&dominionai_items),
        "github": source_status(&github),
        "huggingface": source_status(&huggingface),
    });
    let any_ok = [&dominionai_items, &github, &huggingface]
        .iter()
        .any(|result| result.as_ref().is_ok_and(|items| !items.is_empty()));
    if !any_ok {
        // Every hub failed (or returned nothing usable): serve the
        // accumulated hub, then the in-memory cache, before giving up.
        let accumulated = state.store.all(TREND_HUB_KIND);
        if !accumulated.is_empty() {
            let items = present_trends(accumulated, now, &state.store.all(crate::kinds::product::GOLDEN_RUN));
            return Json(json!({
                "items": items,
                "generatedAt": generated_at,
                "fetchedAt": now.to_rfc3339(),
                "stale": true,
                "sources": sources,
            }))
            .into_response();
        }
        if let Some(mut stale) = previous {
            stale["stale"] = json!(true);
            stale["sources"] = sources;
            return Json(stale).into_response();
        }
        return error(
            StatusCode::BAD_GATEWAY,
            "AI 트렌드 허브에 연결하지 못했습니다. 잠시 후 다시 시도하세요.",
        );
    }
    let fresh = merge_trend_items(vec![
        dominionai_items.unwrap_or_default(),
        github.unwrap_or_default(),
        huggingface.unwrap_or_default(),
    ]);
    let existing = state.store.all(TREND_HUB_KIND);
    let (accumulated, pruned) = accumulate_trends(existing, fresh, now);
    let now_text = now.to_rfc3339();
    for item in &accumulated {
        // Only entries seen in this fetch changed; the rest already sit in
        // the store untouched.
        if item.get("lastSeen").and_then(Value::as_str) == Some(now_text.as_str()) {
            state.store.put(TREND_HUB_KIND, item);
        }
    }
    for id in &pruned {
        state.store.remove(TREND_HUB_KIND, id);
    }
    let feed = json!({
        "items": present_trends(accumulated.clone(), now, &state.store.all(crate::kinds::product::GOLDEN_RUN)),
        "generatedAt": if generated_at.is_null() { json!(now_text) } else { generated_at },
        "fetchedAt": now_text,
        "stale": false,
        "sources": sources,
    });
    *trend_cache().lock().unwrap() = Some(Cached { until: Instant::now() + TREND_TTL, value: feed.clone() });
    Json(feed).into_response()
}
