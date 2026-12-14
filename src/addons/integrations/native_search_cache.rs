//! Search HTTP client (shared pool), race grace and short-TTL result
//! cache for web_search.
use super::{SearchKeys, SEARCH_PROVIDER_TIMEOUT};
use serde_json::{json, Value};
use std::time::Duration;

pub(super) fn search_client()->Result<reqwest::Client,String>{
    // One shared client: connection pool and TLS sessions survive
    // across searches instead of cold-starting every query.
    static CLIENT: std::sync::OnceLock<Result<reqwest::Client, String>> =
        std::sync::OnceLock::new();
    CLIENT.get_or_init(build_search_client).clone()
}

fn build_search_client()->Result<reqwest::Client,String>{
    // The keyless search endpoints answer requests shaped like a browser and
    // reject a bare product client with HTTP 403. http_fetch keeps DOMINION's
    // own identity for the pages it reads.
    let mut headers=reqwest::header::HeaderMap::new();
    headers.insert(reqwest::header::ACCEPT,
        reqwest::header::HeaderValue::from_static("text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8"));
    headers.insert(reqwest::header::ACCEPT_LANGUAGE,
        reqwest::header::HeaderValue::from_static("ko-KR,ko;q=0.9,en;q=0.8"));
    reqwest::Client::builder()
        .timeout(SEARCH_PROVIDER_TIMEOUT)
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .default_headers(headers)
        .build()
        .map_err(|error|format!("검색 HTTP 클라이언트를 만들지 못했습니다: {error}"))
}

/// Grace after the first useful reply: a strong answer (>=3 hits)
/// only waits briefly for enrichment; a thin one (1-2 hits) waits a
/// little longer instead of blocking on the slowest provider.
pub(super) fn grace_for(hit_count: usize) -> Option<Duration> {
    match hit_count {
        0 => None,
        1..=2 => Some(Duration::from_millis(1_200)),
        _ => Some(Duration::from_millis(400)),
    }
}

pub(super) const SEARCH_CACHE_TTL: Duration = Duration::from_secs(60);

pub(super) fn search_cache() -> &'static std::sync::Mutex<
    std::collections::HashMap<String, (std::time::Instant, Value)>,
> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, (std::time::Instant, Value)>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

pub(super) struct ProviderReply {
    pub(super) provider: &'static str,
    pub(super) hits: Vec<Value>,
    pub(super) error: Option<String>,
    pub(super) elapsed_ms: u64,
}

impl ProviderReply {
    pub(super) fn failed(provider: &'static str, error: String) -> Self {
        Self { provider, hits: Vec::new(), error: Some(error), elapsed_ms: 0 }
    }
    pub(super) fn report(&self) -> Value {
        json!({
            "provider":self.provider,
            "ok":self.error.is_none() && !self.hits.is_empty(),
            "count":self.hits.len(),
            "error":self.error,
            "elapsedMs":self.elapsed_ms,
        })
    }
}

pub(super) fn search_cache_key(query: &str, keys: &SearchKeys) -> String {
    format!(
        "{}|{}|{}|{}",
        query.trim().to_lowercase(),
        keys.perplexity.is_some(),
        keys.exa.is_some(),
        keys.brave.is_some()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn race_grace_never_blocks_on_the_slowest_provider() {
        assert_eq!(grace_for(0), None);
        assert_eq!(grace_for(1), Some(Duration::from_millis(1_200)));
        assert_eq!(grace_for(2), Some(Duration::from_millis(1_200)));
        assert_eq!(grace_for(3), Some(Duration::from_millis(400)));
        assert_eq!(grace_for(10), Some(Duration::from_millis(400)));
    }

    #[test]
    fn search_cache_key_normalizes_query_and_provider_set() {
        let bare = SearchKeys::default();
        assert_eq!(
            search_cache_key("  Rust  ", &bare),
            search_cache_key("rust", &bare)
        );
        let keyed = SearchKeys { exa: Some("k".into()), ..Default::default() };
        assert_ne!(search_cache_key("rust", &bare), search_cache_key("rust", &keyed));
    }
}
