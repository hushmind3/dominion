//! Standard marketplace manifests (Claude Code / OpenAI Codex) and the
//! curated AI trend feed. Reads are metadata only; installation clones the
//! plugin and imports the SKILL.md bundles it contains.
use crate::state::AppState;
use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use super::response::error;

const TREND_FEED: &str = "https://dominionai.kr/data/ai-trends.json";
const TREND_TTL: Duration = Duration::from_secs(600);
const MAX_MANIFEST: usize = 1024 * 1024;
const MANIFEST_CANDIDATES: [&str; 4] = [
    ".claude-plugin/marketplace.json",
    "marketplace.json",
    ".claude-plugin/plugin.json",
    "plugin.json",
];

struct Cached {
    until: Instant,
    value: Value,
}

fn trend_cache() -> &'static Mutex<Option<Cached>> {
    static CACHE: OnceLock<Mutex<Option<Cached>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn public_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(ip) => {
            !ip.is_private()
                && !ip.is_loopback()
                && !ip.is_link_local()
                && !ip.is_unspecified()
                && !ip.is_multicast()
                && !ip.is_broadcast()
                && !ip.is_documentation()
                && ip.octets()[0] != 0
                && ip.octets()[0] < 224
                && !(ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1]))
                && !(ip.octets()[0] == 198 && matches!(ip.octets()[1], 18 | 19))
        }
        std::net::IpAddr::V6(ip) => ip
            .to_ipv4_mapped()
            .map(|ip| public_ip(ip.into()))
            .unwrap_or_else(|| {
                ip.segments()[0] & 0xe000 == 0x2000
                    && !(ip.segments()[0] == 0x2001 && ip.segments()[1] == 0x0db8)
            }),
    }
}

fn allowed(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some()
}

/// Fetches one JSON document from a public HTTPS address. DNS is pinned to
/// public addresses for every hop and redirects are re-validated, so a
/// manifest source cannot reach loopback, a private network or a metadata
/// endpoint.
async fn fetch_json(url: reqwest::Url) -> Result<Value, String> {
    let mut url = url;
    for _ in 0..3 {
        let host = url.host_str().ok_or("주소에 호스트가 없습니다.")?.to_string();
        let addresses = match tokio::time::timeout(
            Duration::from_secs(8),
            tokio::net::lookup_host((host.as_str(), 443)),
        )
        .await
        {
            Ok(Ok(addresses)) => addresses
                .filter(|address| public_ip(address.ip()))
                .collect::<Vec<_>>(),
            _ => return Err("마켓 주소를 확인하지 못했습니다.".into()),
        };
        if addresses.is_empty() {
            return Err("공개 HTTPS 주소만 사용할 수 있습니다.".into());
        }
        let client = reqwest::Client::builder()
            .no_proxy()
            .resolve_to_addrs(&host, &addresses)
            .timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| "마켓 요청을 준비하지 못했습니다.".to_string())?;
        let response = client
            .get(url.clone())
            .header(header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|_| "마켓 주소에 연결하지 못했습니다.".to_string())?;
        if response.status().is_redirection() {
            let next = response
                .headers()
                .get(header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| url.join(value).ok())
                .filter(allowed);
            match next {
                Some(next) => {
                    url = next;
                    continue;
                }
                None => return Err("지원하지 않는 마켓 리다이렉트입니다.".into()),
            }
        }
        if !response.status().is_success() {
            return Err(format!("마켓 응답 HTTP {}", response.status()));
        }
        let mut body = Vec::new();
        let mut response = response;
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) => {
                    if body.len() + chunk.len() > MAX_MANIFEST {
                        return Err("마켓 파일이 지원 크기를 넘습니다.".into());
                    }
                    body.extend_from_slice(&chunk);
                }
                Ok(None) => break,
                Err(_) => return Err("마켓 응답이 중간에 끊겼습니다.".into()),
            }
        }
        return serde_json::from_slice(&body).map_err(|_| "마켓 JSON 형식이 아닙니다.".into());
    }
    Err("마켓 리다이렉트가 너무 많습니다.".into())
}

/// One resolved manifest location. `repo` is the installable GitHub
/// repository; `base` is the raw directory that candidates are joined onto.
struct Source {
    repo: Option<String>,
    repo_url: Option<String>,
    base: Option<String>,
    path: String,
    direct: Option<reqwest::Url>,
}

fn valid_segment(part: &str) -> bool {
    !part.is_empty() && part != "." && part != ".." && part.len() <= 120
        && part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'+' | b'~'))
}

fn valid_path(path: &str) -> bool {
    path.len() <= 300 && path.split('/').all(valid_segment)
}

fn parse_source(source: &str) -> Result<Source, String> {
    let source = source.trim();
    if source.is_empty() || source.len() > 500 {
        return Err("마켓 주소가 필요합니다.".into());
    }
    if let Ok(url) = reqwest::Url::parse(source) {
        if !allowed(&url) {
            return Err("https 주소만 사용할 수 있습니다.".into());
        }
        let segments = url
            .path_segments()
            .map(|parts| parts.filter(|part| !part.is_empty()).collect::<Vec<_>>())
            .unwrap_or_default();
        let github = matches!(url.host_str(), Some("github.com") | Some("www.github.com"));
        let raw = url.host_str() == Some("raw.githubusercontent.com");
        if github {
            if segments.len() < 2 {
                return Err("GitHub 저장소 주소는 owner/repo 형식이어야 합니다.".into());
            }
            let owner = segments[0].to_string();
            let repo = segments[1].trim_end_matches(".git").to_string();
            if !valid_segment(&owner) || !valid_segment(&repo) {
                return Err("GitHub 저장소 이름이 올바르지 않습니다.".into());
            }
            let (branch, path) = if segments.len() >= 4 && segments[2] == "tree" {
                (Some(segments[3].to_string()), segments[4..].join("/"))
            } else {
                (None, String::new())
            };
            if !path.is_empty() && !valid_path(&path) {
                return Err("저장소 안의 경로가 올바르지 않습니다.".into());
            }
            return Ok(Source {
                repo: Some(format!("{owner}/{repo}")),
                repo_url: Some(format!("https://github.com/{owner}/{repo}")),
                base: Some(format!(
                    "https://raw.githubusercontent.com/{owner}/{repo}/{}/",
                    branch.unwrap_or_else(|| "HEAD".into())
                )),
                path,
                direct: None,
            });
        }
        if raw {
            if segments.len() < 4 {
                return Err("raw 저장소 주소는 owner/repo/branch/path 형식이어야 합니다.".into());
            }
            let owner = segments[0].to_string();
            let repo = segments[1].to_string();
            if !valid_segment(&owner) || !valid_segment(&repo) {
                return Err("GitHub 저장소 이름이 올바르지 않습니다.".into());
            }
            let branch = segments[2].to_string();
            let file = segments[3..].join("/");
            if !valid_path(&file) {
                return Err("저장소 안의 경로가 올바르지 않습니다.".into());
            }
            let base = format!("https://raw.githubusercontent.com/{owner}/{repo}/{branch}/");
            // The manifest document's own folder is the base for relative
            // plugin sources, not the file name itself.
            let folder = file.rsplit_once('/').map(|(parent, _)| parent.to_string()).unwrap_or_default();
            return Ok(Source {
                repo: Some(format!("{owner}/{repo}")),
                repo_url: Some(format!("https://github.com/{owner}/{repo}")),
                base: Some(base.clone()),
                path: folder,
                direct: Some(match reqwest::Url::parse(&format!("{base}{file}")) {
                    Ok(url) => url,
                    Err(_) => return Err("마켓 주소가 올바르지 않습니다.".into()),
                }),
            });
        }
        if url.host_str().is_some_and(|host| host.parse::<std::net::IpAddr>().is_ok()) {
            return Err("도메인 주소만 사용할 수 있습니다.".into());
        }
        // A plain HTTPS URL points straight at a manifest document. Relative
        // plugin sources in it resolve against the document's own folder.
        let path = segments.join("/");
        if !valid_path(&path) {
            return Err("마켓 문서 경로가 올바르지 않습니다.".into());
        }
        let mut base = url.clone();
        let parent = path.rsplit_once('/').map(|(parent, _)| parent).unwrap_or("");
        base.set_path(&format!("/{}{}", parent, if parent.is_empty() { "" } else { "/" }));
        base.set_query(None);
        base.set_fragment(None);
        return Ok(Source {
            repo: None,
            repo_url: None,
            base: Some(base.to_string()),
            path: String::new(),
            direct: Some(url),
        });
    }
    let (owner, repo) = source
        .split_once('/')
        .ok_or("GitHub 저장소는 owner/repo 형식이어야 합니다.")?;
    let repo = repo.trim_end_matches(".git");
    if !valid_segment(owner) || !valid_segment(repo) {
        return Err("GitHub 저장소 이름이 올바르지 않습니다.".into());
    }
    Ok(Source {
        repo: Some(format!("{owner}/{repo}")),
        repo_url: Some(format!("https://github.com/{owner}/{repo}")),
        base: Some(format!("https://raw.githubusercontent.com/{owner}/{repo}/HEAD/")),
        path: String::new(),
        direct: None,
    })
}

/// Where one marketplace entry installs from.
#[derive(Default)]
struct Target {
    repo: Option<String>,
    repo_url: Option<String>,
    path: String,
    reference: String,
    resolved: bool,
}

fn valid_ref(reference: &str) -> bool {
    !reference.is_empty()
        && reference.len() <= 120
        && reference
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'))
}

/// Joins a plugin's declared source onto the manifest location. A relative
/// source stays inside the same repository; `github`, `git`, `git-subdir` and
/// HTTPS sources point at a repository, optionally at one folder and ref.
fn plugin_source(manifest: &Source, raw: Option<&Value>) -> Target {
    let text = match raw {
        Some(Value::String(text)) => text.trim().to_string(),
        Some(Value::Object(fields)) => {
            let kind = fields.get("source").and_then(Value::as_str).unwrap_or("");
            if matches!(kind, "github" | "git" | "git-subdir" | "git-url") {
                let repo = fields
                    .get("repo")
                    .or_else(|| fields.get("repository"))
                    .or_else(|| fields.get("url"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let path = fields.get("path").and_then(Value::as_str).unwrap_or("").trim_matches('/');
                let reference = fields.get("ref").and_then(Value::as_str).unwrap_or("").trim().to_string();
                let mut target = github_target(&repo, path);
                if target.resolved && valid_ref(&reference) {
                    target.reference = reference;
                }
                return target;
            }
            fields
                .get("url")
                .or_else(|| fields.get("path"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        }
        _ => String::new(),
    };
    let text = text.trim();
    if text.starts_with("./") || text.starts_with('/') || (!text.contains("://") && !text.starts_with("github:")) {
        let relative = text.trim_start_matches("./").trim_matches('/');
        if relative.is_empty() {
            return Target {
                repo: manifest.repo.clone(),
                repo_url: manifest.repo_url.clone(),
                path: manifest.path.clone(),
                reference: String::new(),
                resolved: true,
            };
        }
        if !valid_path(relative) {
            return Target::default();
        }
        let path = if manifest.path.is_empty() {
            relative.to_string()
        } else {
            format!("{}/{}", manifest.path.trim_matches('/'), relative)
        };
        return Target {
            repo: manifest.repo.clone(),
            repo_url: manifest.repo_url.clone(),
            path,
            reference: String::new(),
            resolved: true,
        };
    }
    if let Some(repo) = text.strip_prefix("github:") {
        return github_target(repo.trim().trim_end_matches(".git"), "");
    }
    if let Ok(url) = reqwest::Url::parse(text) {
        return github_target(url.as_str(), "");
    }
    Target::default()
}

fn github_target(repo: &str, path: &str) -> Target {
    let cleaned = repo
        .trim()
        .trim_matches('/')
        .trim_start_matches("https://github.com/")
        .trim_start_matches("http://github.com/")
        .trim_start_matches("git@github.com:")
        .trim_end_matches(".git");
    let mut segments = cleaned.split('/').filter(|part| !part.is_empty());
    let (owner, name) = match (segments.next(), segments.next()) {
        (Some(owner), Some(name)) => (owner, name),
        _ => return Target::default(),
    };
    if !valid_segment(owner) || !valid_segment(name) || !(path.is_empty() || valid_path(path)) {
        return Target::default();
    }
    Target {
        repo: Some(format!("{owner}/{name}")),
        repo_url: Some(format!("https://github.com/{owner}/{name}")),
        path: path.trim_matches('/').to_string(),
        reference: String::new(),
        resolved: true,
    }
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .chars()
        .take(2000)
        .collect()
}

fn author(value: &Value) -> String {
    match value.get("author") {
        Some(Value::String(name)) => name.trim().chars().take(120).collect(),
        Some(Value::Object(fields)) => fields
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .chars()
            .take(120)
            .collect(),
        _ => String::new(),
    }
}

fn strings(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(|item| item.trim().chars().take(60).collect::<String>())
            .filter(|item| !item.is_empty())
            .take(8)
            .collect(),
        Some(Value::String(item)) => vec![item.trim().chars().take(60).collect()],
        _ => Vec::new(),
    }
}

fn declares(value: &Value, key: &str) -> bool {
    !matches!(value.get(key), None | Some(Value::Null) | Some(Value::Bool(false)))
        || value
            .get(key)
            .and_then(Value::as_array)
            .is_some_and(|items| !items.is_empty())
}

fn normalize_plugin(manifest: &Source, value: &Value) -> Option<Value> {
    let name = text(value, "name");
    if name.is_empty() || name.len() > 120 {
        return None;
    }
    let raw_source = value.get("source").or_else(|| value.get("path"));
    let target = plugin_source(manifest, raw_source);
    let display = {
        let display = text(value, "displayName");
        if display.is_empty() { name.clone() } else { display }
    };
    Some(json!({
        "name": name,
        "displayName": display,
        "description": text(value, "description"),
        "version": text(value, "version"),
        "author": author(value),
        "category": text(value, "category"),
        "tags": strings(value.get("tags").or_else(|| value.get("keywords"))),
        "homepage": text(value, "homepage"),
        "repository": if text(value, "repository").is_empty() { target.repo_url.clone().unwrap_or_default() } else { text(value, "repository") },
        "repo": target.repo,
        "path": target.path,
        "ref": target.reference,
        "resolved": target.resolved,
        "skills": declares(value, "skills"),
        "commands": declares(value, "commands"),
        "agents": declares(value, "agents"),
        "mcpServers": value.get("mcpServers").cloned().unwrap_or(Value::Null),
    }))
}

fn normalize(manifest: &Source, value: &Value) -> Result<Value, String> {
    if let Some(plugins) = value.get("plugins").and_then(Value::as_array) {
        let items = plugins
            .iter()
            .take(200)
            .filter_map(|plugin| normalize_plugin(manifest, plugin))
            .collect::<Vec<_>>();
        if items.is_empty() {
            return Err("마켓 파일에 설치할 플러그인이 없습니다.".into());
        }
        let owner = value
            .get("owner")
            .map(|owner| match owner {
                Value::String(name) => name.trim().to_string(),
                Value::Object(fields) => fields.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string(),
                _ => String::new(),
            })
            .unwrap_or_default();
        return Ok(json!({
            "kind": "marketplace",
            "name": text(value, "name"),
            "owner": owner.chars().take(120).collect::<String>(),
            "description": value.get("metadata").and_then(|meta| meta.get("description")).and_then(Value::as_str)
                .or_else(|| value.get("description").and_then(Value::as_str))
                .unwrap_or("").trim().chars().take(2000).collect::<String>(),
            "repo": manifest.repo.clone(),
            "repoUrl": manifest.repo_url.clone(),
            "path": manifest.path.clone(),
            "plugins": items,
        }));
    }
    if value.get("name").and_then(Value::as_str).is_some() {
        let plugin = normalize_plugin(manifest, value)
            .ok_or("플러그인 이름이 올바르지 않습니다.")?;
        return Ok(json!({
            "kind": "plugin",
            "name": text(value, "name"),
            "owner": author(value),
            "description": text(value, "description"),
            "repo": manifest.repo.clone(),
            "repoUrl": manifest.repo_url.clone(),
            "path": manifest.path.clone(),
            "plugins": [plugin],
        }));
    }
    Err("Claude·Codex 마켓 파일 형식이 아닙니다.".into())
}

fn candidate_urls(source: &Source) -> Vec<reqwest::Url> {
    if let Some(direct) = &source.direct {
        return vec![direct.clone()];
    }
    let Some(base) = &source.base else { return Vec::new() };
    let mut urls = Vec::new();
    for prefix in [source.path.as_str(), ""] {
        for candidate in MANIFEST_CANDIDATES {
            let path = if prefix.is_empty() {
                candidate.to_string()
            } else {
                format!("{}/{}", prefix.trim_matches('/'), candidate)
            };
            if let Ok(url) = reqwest::Url::parse(&format!("{base}{path}")) {
                if allowed(&url) && !urls.iter().any(|existing: &reqwest::Url| existing == &url) {
                    urls.push(url);
                }
            }
        }
        if !source.path.is_empty() {
            break;
        }
    }
    urls
}

pub async fn manifests(Query(query): Query<HashMap<String, String>>) -> Response {
    let Some(raw) = query.get("source") else {
        return error(StatusCode::BAD_REQUEST, "마켓 주소가 필요합니다.");
    };
    let source = match parse_source(raw) {
        Ok(source) => source,
        Err(message) => return error(StatusCode::BAD_REQUEST, &message),
    };
    let mut failures = Vec::new();
    for url in candidate_urls(&source) {
        match fetch_json(url.clone()).await {
            Ok(value) => match normalize(&source, &value) {
                Ok(mut manifest) => {
                    manifest["source"] = json!(raw);
                    manifest["manifestUrl"] = json!(url.as_str());
                    return Json(manifest).into_response();
                }
                Err(message) => failures.push(message),
            },
            Err(message) => failures.push(message),
        }
    }
    let reason = failures
        .into_iter()
        .find(|message| !message.contains("HTTP 404"))
        .unwrap_or_else(|| "저장소에 .claude-plugin/marketplace.json, marketplace.json, .claude-plugin/plugin.json 또는 plugin.json이 없습니다.".into());
    error(StatusCode::NOT_FOUND, &format!("표준 마켓 파일을 읽지 못했습니다: {reason}"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Install {
    repo: String,
    #[serde(default)]
    path: Option<String>,
    #[serde(default, rename = "ref")]
    reference: Option<String>,
}

pub async fn install(State(state): State<AppState>, Json(input): Json<Install>) -> Response {
    let source = match parse_source(&input.repo) {
        Ok(source) => source,
        Err(message) => return error(StatusCode::BAD_REQUEST, &message),
    };
    let Some(repo) = source.repo_url else {
        return error(StatusCode::BAD_REQUEST, "설치는 GitHub 저장소 주소가 필요합니다.");
    };
    let path = input
        .path
        .as_deref()
        .unwrap_or(&source.path)
        .trim()
        .trim_matches('/')
        .to_string();
    if !path.is_empty() && !valid_path(&path) {
        return error(StatusCode::BAD_REQUEST, "설치할 플러그인 경로가 올바르지 않습니다.");
    }
    let reference = input.reference.unwrap_or_default().trim().to_string();
    if !reference.is_empty() && !valid_ref(&reference) {
        return error(StatusCode::BAD_REQUEST, "설치할 브랜치나 태그가 올바르지 않습니다.");
    }
    let clone_url = if reference.is_empty() { repo.clone() } else { format!("{repo}/tree/{reference}") };
    match crate::engine::skills::import_prefix(&state, &clone_url, &path).await {
        Ok(result) => {
            state.store.audit(
                "market.installed",
                json!({"repo": repo, "path": path, "skills": result["installed"]}),
            );
            Json(json!({"repo": repo, "path": path, "installed": result["installed"].clone()})).into_response()
        }
        Err(message) => error(
            StatusCode::BAD_REQUEST,
            &format!(
                "플러그인을 설치하지 못했습니다: {message} 이 마켓 항목이 SKILL.md 스킬 묶음을 포함하는지 원문에서 확인하세요."
            ),
        ),
    }
}

/// The curated Korean feed is cached so a slow or unreachable origin never
/// blocks the tab and a stale copy still renders with an explicit marker.
pub async fn ai_trends(State(_state): State<AppState>) -> Response {
    {
        let locked = trend_cache().lock().unwrap();
        if let Some(entry) = locked.as_ref().filter(|entry| entry.until > Instant::now()) {
            return Json(entry.value.clone()).into_response();
        }
    }
    let previous = trend_cache().lock().unwrap().as_ref().map(|entry| entry.value.clone());
    let url = match reqwest::Url::parse(TREND_FEED) {
        Ok(url) if allowed(&url) => url,
        _ => return error(StatusCode::INTERNAL_SERVER_ERROR, "AI 트렌드 주소가 올바르지 않습니다."),
    };
    match fetch_json(url).await {
        Ok(mut feed) if feed.get("items").and_then(Value::as_array).is_some_and(|items| !items.is_empty()) => {
            feed["fetchedAt"] = json!(chrono::Utc::now().to_rfc3339());
            feed["stale"] = json!(false);
            *trend_cache().lock().unwrap() = Some(Cached { until: Instant::now() + TREND_TTL, value: feed.clone() });
            Json(feed).into_response()
        }
        Ok(_) => error(StatusCode::BAD_GATEWAY, "AI 트렌드 피드에 항목이 없습니다."),
        Err(message) => match previous {
            Some(mut stale) => {
                stale["stale"] = json!(true);
                Json(stale).into_response()
            }
            None => error(
                StatusCode::BAD_GATEWAY,
                &format!("AI 트렌드를 불러오지 못했습니다: {message} 잠시 후 다시 시도하세요."),
            ),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(raw: &str) -> Source {
        parse_source(raw).expect("source")
    }

    #[test]
    fn repository_shorthand_and_tree_urls_resolve_to_a_raw_manifest_base() {
        let shorthand = source("anthropics/claude-code");
        assert_eq!(shorthand.repo.as_deref(), Some("anthropics/claude-code"));
        assert!(shorthand.base.as_deref().unwrap().ends_with("/HEAD/"));
        let tree = source("https://github.com/owner/repo/tree/main/plugins/review");
        assert_eq!(tree.path, "plugins/review");
        assert!(tree.base.as_deref().unwrap().contains("/main/"));
        assert!(candidate_urls(&tree)
            .iter()
            .any(|url| url.as_str() == "https://raw.githubusercontent.com/owner/repo/main/plugins/review/.claude-plugin/marketplace.json"));
    }

    #[test]
    fn manifest_sources_reject_private_hosts_and_path_escapes() {
        for raw in ["http://github.com/a/b", "https://127.0.0.1/a/b", "https://user:pw@github.com/a/b"] {
            assert!(parse_source(raw).is_err(), "{raw}");
        }
        assert!(parse_source("a/b?x=1").is_err());
        // A manifest may not point a plugin outside its repository.
        let manifest = source("owner/marketplace");
        assert!(!plugin_source(&manifest, Some(&json!("../../etc"))).resolved);
        assert!(!plugin_source(&manifest, Some(&json!("./plugins/../../secret"))).resolved);
        let inside = plugin_source(&manifest, Some(&json!("./plugins/review")));
        assert!(inside.resolved);
        assert_eq!(inside.repo.as_deref(), Some("owner/marketplace"));
        assert_eq!(inside.path, "plugins/review");
    }

    #[test]
    fn claude_marketplace_entries_become_installable_plugins() {
        let manifest = source("owner/marketplace");
        let value = json!({
            "name": "team-market",
            "owner": {"name": "Team"},
            "metadata": {"description": "Team plugins"},
            "plugins": [
                {"name": "reviewer", "source": "./plugins/reviewer", "description": "Reviews diffs", "version": "1.2.0", "category": "dev", "tags": ["review"], "skills": "./skills/"},
                {"name": "remote", "source": {"source": "github", "repo": "other/tools", "path": "skills/audit"}},
                {"name": "subdir", "source": {"source": "git-subdir", "url": "https://github.com/acme/plugins.git", "path": "plugins/sub", "ref": "main"}}
            ]
        });
        let normalized = normalize(&manifest, &value).expect("marketplace");
        assert_eq!(normalized["kind"], "marketplace");
        let plugins = normalized["plugins"].as_array().unwrap();
        assert_eq!(plugins.len(), 3);
        assert_eq!(plugins[0]["repo"], "owner/marketplace");
        assert_eq!(plugins[0]["path"], "plugins/reviewer");
        assert_eq!(plugins[0]["skills"], true);
        assert_eq!(plugins[1]["repo"], "other/tools");
        assert_eq!(plugins[1]["path"], "skills/audit");
        assert_eq!(plugins[2]["repo"], "acme/plugins");
        assert_eq!(plugins[2]["path"], "plugins/sub");
        assert_eq!(plugins[2]["ref"], "main");
    }

    #[test]
    fn single_plugin_manifest_uses_the_repository_as_its_source() {
        let manifest = source("https://github.com/owner/plugin/tree/main/packages/one");
        let value = json!({"name": "one", "description": "A plugin", "version": "0.1.0", "author": {"name": "Owner"}, "skills": ["SKILL.md"]});
        let normalized = normalize(&manifest, &value).expect("plugin");
        assert_eq!(normalized["kind"], "plugin");
        assert_eq!(normalized["plugins"][0]["path"], "packages/one");
        assert_eq!(normalized["plugins"][0]["author"], "Owner");
    }

    #[test]
    fn unrelated_json_is_not_treated_as_a_marketplace() {
        assert!(normalize(&source("owner/repo"), &json!({"hello": "world"})).is_err());
        assert!(normalize(&source("owner/repo"), &json!({"plugins": []})).is_err());
    }
}
