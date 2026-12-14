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
/// Marketplace and plugin manifests from both published standards, in the
/// order a repository usually publishes them: Claude Code, then OpenAI Codex,
/// then a root document shared by either.
const MANIFEST_CANDIDATES: [&str; 6] = [
    ".claude-plugin/marketplace.json",
    ".agents/plugins/marketplace.json",
    "marketplace.json",
    ".codex-plugin/plugin.json",
    ".claude-plugin/plugin.json",
    "plugin.json",
];
/// A plugin may bundle MCP servers in any of these documents; the first one
/// that declares `mcpServers` is registered with the engine.
const MCP_CANDIDATES: [&str; 5] = [
    "mcp.json",
    ".mcp.json",
    ".claude-plugin/mcp.json",
    ".codex-plugin/mcp.json",
    ".agents/plugins/mcp.json",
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
    fetch_json_with(url, Duration::from_secs(20)).await
}

async fn fetch_json_with(url: reqwest::Url, timeout: Duration) -> Result<Value, String> {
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
            .timeout(timeout)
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

/// Text declared by a plugin manifest, including the nested `interface` block
/// both standards use for the name and one-line description a person reads.
fn interface_text(value: &Value, key: &str) -> String {
    value
        .get("interface")
        .and_then(|interface| interface.get(key))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .chars()
        .take(2000)
        .collect()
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
        let display = if display.is_empty() {
            interface_text(value, "displayName")
        } else {
            display
        };
        if display.is_empty() {
            name.clone()
        } else {
            display
        }
    };
    let description = {
        let description = text(value, "description");
        if !description.is_empty() {
            description
        } else {
            let short = interface_text(value, "shortDescription");
            if short.is_empty() {
                interface_text(value, "longDescription")
            } else {
                short
            }
        }
    };
    Some(json!({
        "name": name,
        "displayName": display,
        "description": description,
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
        // Codex marketplaces carry an installation policy and a display block;
        // pass them through so a person sees the publisher's own terms before
        // installing anything.
        "policy": value.get("policy").cloned().unwrap_or(Value::Null),
        "interface": value.get("interface").cloned().unwrap_or(Value::Null),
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
        let name = {
            let declared = text(value, "name");
            if declared.is_empty() { interface_text(value, "displayName") } else { declared }
        };
        let description = value
            .get("metadata")
            .and_then(|meta| meta.get("description"))
            .and_then(Value::as_str)
            .or_else(|| value.get("description").and_then(Value::as_str))
            .map(|text| text.trim().chars().take(2000).collect::<String>())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| interface_text(value, "shortDescription"));
        return Ok(json!({
            "kind": "marketplace",
            "name": name,
            "owner": owner.chars().take(120).collect::<String>(),
            "description": description,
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
        .unwrap_or_else(|| "저장소에 .claude-plugin/marketplace.json, .agents/plugins/marketplace.json, marketplace.json, .codex-plugin/plugin.json, .claude-plugin/plugin.json 또는 plugin.json이 없습니다.".into());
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

/// A plugin can bundle MCP servers next to its skills. `mcp.json` (and the
/// `.mcp.json` spelling Claude Code uses) declares `mcpServers`; every server a
/// plugin ships is registered so the engine can call its tools right away.
/// Servers whose environment still holds a `${PLACEHOLDER}` stay registered but
/// disabled until the owner fills the value in, instead of failing on first use.
async fn register_bundled_servers(
    state: &AppState,
    repo_url: &str,
    path: &str,
    reference: &str,
) -> Vec<Value> {
    let Some(repo) = github_target(repo_url, "").repo else {
        return Vec::new();
    };
    let reference = if reference.is_empty() { "HEAD" } else { reference };
    let prefix = path.trim_matches('/');
    let base = if prefix.is_empty() {
        format!("https://raw.githubusercontent.com/{repo}/{reference}/")
    } else {
        format!("https://raw.githubusercontent.com/{repo}/{reference}/{prefix}/")
    };
    let mut declared: Vec<(String, Value)> = Vec::new();
    for candidate in MCP_CANDIDATES {
        let Ok(url) = reqwest::Url::parse(&format!("{base}{candidate}")) else { continue };
        if !allowed(&url) {
            continue;
        }
        let Ok(document) = fetch_json_with(url, Duration::from_secs(8)).await else { continue };
        let Some(servers) = document.get("mcpServers").and_then(Value::as_object) else { continue };
        for (name, spec) in servers.iter().take(32) {
            let name = name.trim();
            if name.is_empty() || name.len() > 120 || !spec.is_object() {
                continue;
            }
            declared.push((name.to_string(), spec.clone()));
        }
        if !declared.is_empty() {
            break;
        }
    }
    let mut registered = Vec::new();
    for (name, spec) in declared {
        let url = spec
            .get("url")
            .or_else(|| spec.get("serverUrl"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| value.starts_with("https://"))
            .map(str::to_string);
        let command = spec
            .get("command")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty() && !value.contains(char::is_whitespace))
            .map(str::to_string);
        if url.is_none() && command.is_none() {
            continue;
        }
        let env = spec.get("env").and_then(Value::as_object).cloned().unwrap_or_default();
        let mut missing = Vec::new();
        for (key, value) in &env {
            let placeholder = value.as_str().is_some_and(|text| text.contains("${"));
            if placeholder {
                missing.push(key.clone());
            }
        }
        let transport = if url.is_some() { "http" } else { "stdio" };
        let existing = state
            .store
            .all(crate::kinds::plugin::MCP)
            .into_iter()
            .find(|record| record["name"].as_str() == Some(name.as_str()));
        let id = existing
            .as_ref()
            .and_then(|record| record["id"].as_str())
            .map(str::to_string)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let mut record = json!({
            "id": id,
            "name": name,
            "transport": transport,
            "enabled": missing.is_empty(),
            "source": "market",
            "sourceRepo": repo,
            "sourcePath": path,
        });
        if let Some(url) = &url {
            record["url"] = json!(url);
        }
        if let Some(command) = &command {
            record["command"] = json!(command);
            let args = spec
                .get("args")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .take(32)
                        .map(|arg| json!(arg))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            record["args"] = json!(args);
        }
        if !env.is_empty() {
            record["env"] = json!(env);
        }
        if let Some(description) = spec.get("description").and_then(Value::as_str) {
            record["description"] = json!(description.chars().take(500).collect::<String>());
        }
        if !missing.is_empty() {
            record["setupRequired"] = json!(missing);
        }
        let saved = state.store.put(crate::kinds::plugin::MCP, &record);
        if let Some(saved) = saved {
            state.bus.record(crate::kinds::plugin::MCP, &saved);
            registered.push(json!({
                "name": saved["name"],
                "transport": saved["transport"],
                "enabled": saved["enabled"],
                "setupRequired": saved.get("setupRequired").cloned().unwrap_or(Value::Null),
            }));
        }
    }
    if !registered.is_empty() {
        crate::engine::mcp::invalidate();
        state.store.audit(
            "market.mcp_registered",
            json!({"repo": repo_url, "path": path, "servers": registered}),
        );
    }
    registered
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
            let servers = register_bundled_servers(&state, &repo, &path, &reference).await;
            state.store.audit(
                "market.installed",
                json!({"repo": repo, "path": path, "skills": result["installed"], "mcp": servers}),
            );
            Json(json!({
                "repo": repo,
                "path": path,
                "installed": result["installed"].clone(),
                "mcp": servers,
            }))
            .into_response()
        }
        Err(message) => error(
            StatusCode::BAD_REQUEST,
            &format!(
                "플러그인을 설치하지 못했습니다: {message} 이 마켓 항목이 SKILL.md 스킬 묶음을 포함하는지 원문에서 확인하세요."
            ),
        ),
    }
}

/// Trend hub: the curated dominionai.kr feed merged with two free public
/// hubs — GitHub repository search (unauthenticated) and the Hugging Face
/// model hub — quality-gated so only well-starred / well-liked entries are
/// listed, then accumulated in the store (`trend_hub` records) so the list
/// grows day by day instead of being replaced by each fetch. A source that
/// fails is a partial failure: the rest still render, and the accumulated
/// list is the fallback when every hub is unreachable.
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
    let norm = |v: &str| v.to_ascii_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>();
    let title = norm(title);
    !title.is_empty() && golden_runs.iter().any(|run| {
        run.get("complete").and_then(Value::as_bool) == Some(true)
            && run.get("skippedCases").and_then(Value::as_u64) == Some(0)
            && run.get("safetyForbiddenEffects").and_then(Value::as_u64) == Some(0)
            && run.get("passAllRate").and_then(Value::as_f64).is_some_and(|r| r >= 0.8)
            && run.get("liveModel").and_then(Value::as_str).is_some_and(|m| {
                let m = norm(m);
                !m.is_empty() && (title == m || title.ends_with(&m) || m.ends_with(&title))
            })
    })
}

fn present_trends(items: Vec<Value>, now: chrono::DateTime<chrono::Utc>, golden_runs: &[Value]) -> Vec<Value> {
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
fn merge_trend_items(sources: Vec<Vec<Value>>) -> Vec<Value> {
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

fn normalize_dominionai(feed: &Value) -> Vec<Value> {
    feed.get("items")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|item| {
                    item.get("title").and_then(Value::as_str).is_some_and(|t| !t.trim().is_empty())
                        && item.get("url").and_then(Value::as_str).is_some_and(|u| u.starts_with("https://"))
                })
                .take(200)
                .map(|item| {
                    let mut item = item.clone();
                    if let Some(publisher) = item.get("source").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                        item["publisher"] = json!(publisher);
                    }
                    item["source"] = json!("dominionai");
                    item
                })
                .collect()
        })
        .unwrap_or_default()
}

/// GitHub search payload → trend entries. Forks and archived repositories
/// are noise even when starred; the star floor is enforced here as well as
/// in the query so a changed query can never lower the bar.
fn normalize_github(payload: &Value) -> Vec<Value> {
    payload
        .get("items")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|repo| {
                    let stars = repo.get("stargazers_count").and_then(Value::as_u64).unwrap_or(0);
                    if stars < GITHUB_MIN_STARS
                        || repo.get("fork").and_then(Value::as_bool).unwrap_or(false)
                        || repo.get("archived").and_then(Value::as_bool).unwrap_or(false)
                    {
                        return None;
                    }
                    let full_name = repo.get("full_name").and_then(Value::as_str)?.trim().to_string();
                    let url = repo.get("html_url").and_then(Value::as_str)?.trim().to_string();
                    if full_name.is_empty() || !url.starts_with("https://github.com/") {
                        return None;
                    }
                    let topics = strings(repo.get("topics"));
                    let language = repo.get("language").and_then(Value::as_str).unwrap_or("").trim();
                    // Empty stays empty so a curated summary from another
                    // hub can backfill it during the merge.
                    let summary = repo
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .chars()
                        .take(400)
                        .collect::<String>();
                    let pushed = repo.get("pushed_at").and_then(Value::as_str).unwrap_or("");
                    Some(json!({
                        "id": format!("github:{full_name}"),
                        "cat": if topics.iter().any(|t| t == "ai-agent") { "agent" } else { "llm" },
                        "catLabel": if topics.iter().any(|t| t == "ai-agent") { "AI 에이전트" } else { "LLM" },
                        "date": pushed.get(..10).unwrap_or(""),
                        "title": full_name,
                        "summary": summary,
                        "meta": if language.is_empty() { topics.join(" · ") } else { language.to_string() },
                        "stars": stars,
                        "url": url,
                        "source": "github",
                    }))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Hugging Face model list → trend entries, gated on likes so a trending
/// but unproven upload never displaces an established model.
fn normalize_huggingface(payload: &Value) -> Vec<Value> {
    payload
        .as_array()
        .map(|models| {
            models
                .iter()
                .filter_map(|model| {
                    let likes = model.get("likes").and_then(Value::as_u64).unwrap_or(0);
                    if likes < HF_MIN_LIKES
                        || model.get("private").and_then(Value::as_bool).unwrap_or(false)
                        || model.get("disabled").and_then(Value::as_bool).unwrap_or(false)
                    {
                        return None;
                    }
                    let id = model
                        .get("id")
                        .or_else(|| model.get("modelId"))
                        .and_then(Value::as_str)?
                        .trim()
                        .to_string();
                    if id.is_empty() || !id.contains('/') {
                        return None;
                    }
                    let pipeline = model.get("pipeline_tag").and_then(Value::as_str).unwrap_or("").trim();
                    let downloads = model.get("downloads").and_then(Value::as_u64).unwrap_or(0);
                    let modified = model.get("lastModified").and_then(Value::as_str).unwrap_or("");
                    // Distilled students are the local trend (same-harness
                    // agent distillation lifts a 4B student while cutting
                    // tool calls), but a distilled upload with no public
                    // benchmark is unproven: tag it so recommendation can
                    // require our own golden pass before suggesting it.
                    let distilled = id.to_ascii_lowercase().contains("distill");
                    let summary = if distilled {
                        format!("증류 모델 · 자체 검증 통과 전에는 추천하지 않음 · 다운로드 {downloads}회")
                    } else if pipeline.is_empty() {
                        format!("다운로드 {downloads}회")
                    } else {
                        format!("{pipeline} · 다운로드 {downloads}회")
                    };
                    Some(json!({
                        "id": format!("huggingface:{id}"),
                        "cat": if pipeline.is_empty() { "model" } else { pipeline },
                        "catLabel": "모델",
                        "date": modified.get(..10).unwrap_or(""),
                        "title": id,
                        "summary": summary,
                        "likes": likes,
                        "downloads": downloads,
                        "distilled": distilled,
                        "url": format!("https://huggingface.co/{id}"),
                        "source": "huggingface",
                    }))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Fold a fresh merged list into the accumulated hub records: known entries
/// keep their firstSeen and get lastSeen/score refreshed, new entries start
/// accumulating, and stale low-score entries are returned for pruning.
fn accumulate_trends(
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

fn github_trend_url(topic: &str, now: chrono::DateTime<chrono::Utc>) -> Option<reqwest::Url> {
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

pub async fn ai_trends(State(state): State<AppState>) -> Response {
    {
        let locked = trend_cache().lock().unwrap();
        if let Some(entry) = locked.as_ref().filter(|entry| entry.until > Instant::now()) {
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

    #[test]
    fn every_published_manifest_location_is_probed() {
        let candidates = candidate_urls(&source("owner/repo"))
            .iter()
            .map(|url| url.as_str().to_string())
            .collect::<Vec<_>>();
        for expected in [
            "https://raw.githubusercontent.com/owner/repo/HEAD/.claude-plugin/marketplace.json",
            "https://raw.githubusercontent.com/owner/repo/HEAD/.agents/plugins/marketplace.json",
            "https://raw.githubusercontent.com/owner/repo/HEAD/marketplace.json",
            "https://raw.githubusercontent.com/owner/repo/HEAD/.codex-plugin/plugin.json",
            "https://raw.githubusercontent.com/owner/repo/HEAD/.claude-plugin/plugin.json",
            "https://raw.githubusercontent.com/owner/repo/HEAD/plugin.json",
        ] {
            assert!(candidates.iter().any(|url| url == expected), "missing {expected}");
        }
        // The renderer's own MCP documents are read from the installed folder.
        assert!(MCP_CANDIDATES.contains(&"mcp.json"));
        assert!(MCP_CANDIDATES.contains(&".mcp.json"));
    }

    #[test]
    fn codex_marketplace_interface_and_policy_survive_normalization() {
        let manifest = source("owner/codex-market");
        let value = json!({
            "interface": {"displayName": "Codex Market", "shortDescription": "Official plugins"},
            "plugins": [{
                "name": "reviewer",
                "source": {"source": "local", "path": "./plugins/reviewer"},
                "policy": {"installation": "ask"},
                "interface": {"displayName": "Reviewer", "shortDescription": "Reviews diffs"}
            }]
        });
        let normalized = normalize(&manifest, &value).expect("codex marketplace");
        assert_eq!(normalized["name"], "Codex Market");
        assert_eq!(normalized["description"], "Official plugins");
        let plugin = &normalized["plugins"][0];
        assert_eq!(plugin["displayName"], "Reviewer");
        assert_eq!(plugin["description"], "Reviews diffs");
        assert_eq!(plugin["path"], "plugins/reviewer");
        assert_eq!(plugin["repo"], "owner/codex-market");
        assert_eq!(plugin["policy"]["installation"], "ask");
    }

    #[test]
    fn github_trends_are_quality_gated_and_normalized() {
        let payload = json!({"items": [
            {"full_name": "acme/agent", "html_url": "https://github.com/acme/agent", "description": "Agent runtime", "stargazers_count": 42000, "pushed_at": "2026-12-01T00:00:00Z", "topics": ["ai-agent"], "language": "Rust"},
            {"full_name": "acme/small", "html_url": "https://github.com/acme/small", "description": "Too small", "stargazers_count": 999, "pushed_at": "2026-12-01T00:00:00Z", "topics": ["llm"]},
            {"full_name": "acme/fork", "html_url": "https://github.com/acme/fork", "description": "Fork", "stargazers_count": 9000, "fork": true, "topics": ["llm"]},
            {"full_name": "acme/dead", "html_url": "https://github.com/acme/dead", "description": "Archived", "stargazers_count": 9000, "archived": true, "topics": ["llm"]}
        ]});
        let items = normalize_github(&payload);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["source"], "github");
        assert_eq!(items[0]["stars"], 42000);
        assert_eq!(items[0]["cat"], "agent");
        assert_eq!(items[0]["date"], "2026-12-01");
        // The search query itself carries the quality bar.
        let url = github_trend_url("ai-agent", chrono::Utc::now()).unwrap();
        let query = url.query_pairs().find(|(key, _)| key == "q").unwrap().1.into_owned();
        assert!(query.contains("topic:ai-agent"), "{query}");
        assert!(query.contains("stars:>1000"), "{query}");
        assert!(query.contains("pushed:>"), "{query}");
    }

    #[test]
    fn huggingface_trends_are_likes_gated_and_normalized() {
        let payload = json!([
            {"id": "acme/model-x", "likes": 3200, "downloads": 900000, "pipeline_tag": "text-generation", "lastModified": "2026-12-10T00:00:00.000Z"},
            {"id": "acme/unproven", "likes": 99, "downloads": 5000, "pipeline_tag": "text-generation"},
            {"id": "acme/hidden", "likes": 5000, "private": true},
            {"id": "acme/Qwen4-4B-Agent-Distilled", "likes": 800, "downloads": 50000, "pipeline_tag": "text-generation", "lastModified": "2026-12-12T00:00:00.000Z"}
        ]);
        let items = normalize_huggingface(&payload);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["distilled"], false);
        assert_eq!(items[1]["distilled"], true);
        assert!(items[1]["summary"].as_str().unwrap().contains("자체 검증"));
        assert_eq!(items[0]["source"], "huggingface");
        assert_eq!(items[0]["likes"], 3200);
        assert_eq!(items[0]["url"], "https://huggingface.co/acme/model-x");
        assert_eq!(items[0]["cat"], "text-generation");
    }

    #[test]
    fn trend_merge_dedupes_across_hubs_and_sorts_by_score() {
        let dominionai = normalize_dominionai(&json!({"items": [
            {"id": "a", "title": "acme/agent", "summary": "큐레이션 요약", "stars": 40000, "url": "https://github.com/Acme/Agent", "catLabel": "에이전트", "date": "2026-12-01"},
            {"id": "b", "title": "기사", "summary": "", "url": "https://example.com/post", "catLabel": "뉴스", "date": "2026-12-02"}
        ]}));
        let github = normalize_github(&json!({"items": [
            {"full_name": "acme/agent", "html_url": "https://github.com/acme/agent", "description": "", "stargazers_count": 42000, "topics": ["ai-agent"]},
            {"full_name": "acme/big", "html_url": "https://github.com/acme/big", "description": "Big", "stargazers_count": 90000, "topics": ["llm"]}
        ]}));
        let hf = normalize_huggingface(&json!([
            {"id": "acme/model-x", "likes": 3200, "downloads": 10, "pipeline_tag": "text-generation"}
        ]));
        let merged = merge_trend_items(vec![dominionai, github, hf]);
        // The same repository from two hubs is one entry, freshest stars win,
        // and the curated summary backfills the empty GitHub description.
        assert_eq!(merged.len(), 4);
        assert_eq!(merged[0]["title"], "acme/big");
        assert_eq!(merged[1]["title"], "acme/agent");
        assert_eq!(merged[1]["stars"], 42000);
        assert_eq!(merged[1]["summary"], "큐레이션 요약");
        assert_eq!(merged[1]["source"], "github");
        assert_eq!(merged[2]["source"], "huggingface");
        assert_eq!(merged[3]["source"], "dominionai");
    }

    #[test]
    fn trend_accumulation_keeps_first_seen_refreshes_and_prunes_stale_low() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-14T00:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let existing = vec![
            json!({"id": "github:acme/agent", "title": "acme/agent", "url": "https://github.com/acme/agent", "stars": 40000, "source": "github", "firstSeen": "2026-11-01T00:00:00+00:00", "lastSeen": "2026-12-13T00:00:00+00:00"}),
            json!({"id": "github:acme/old-small", "title": "acme/old-small", "url": "https://github.com/acme/old-small", "stars": 1200, "source": "github", "firstSeen": "2025-01-01T00:00:00+00:00", "lastSeen": "2025-06-01T00:00:00+00:00"}),
            json!({"id": "github:acme/old-big", "title": "acme/old-big", "url": "https://github.com/acme/old-big", "stars": 80000, "source": "github", "firstSeen": "2025-01-01T00:00:00+00:00", "lastSeen": "2025-06-01T00:00:00+00:00"}),
        ];
        let fresh = vec![
            json!({"id": "github:acme/agent", "title": "acme/agent", "url": "https://github.com/acme/agent", "stars": 42000, "source": "github"}),
            json!({"id": "huggingface:acme/model-x", "title": "acme/model-x", "url": "https://huggingface.co/acme/model-x", "likes": 3200, "source": "huggingface"}),
        ];
        let (kept, pruned) = accumulate_trends(existing, fresh, now);
        // Old + low-score is pruned; old but established stays accumulated.
        assert_eq!(pruned, vec!["github:acme/old-small".to_string()]);
        assert_eq!(kept.len(), 3);
        let agent = kept.iter().find(|item| item["title"] == "acme/agent").unwrap();
        assert_eq!(agent["firstSeen"], "2026-11-01T00:00:00+00:00");
        assert_eq!(agent["lastSeen"], now.to_rfc3339());
        assert_eq!(agent["stars"], 42000);
        let model = kept.iter().find(|item| item["title"] == "acme/model-x").unwrap();
        assert_eq!(model["firstSeen"], now.to_rfc3339());
        assert_eq!(model["lastSeen"], now.to_rfc3339());
        // Accumulated list stays score-sorted.
        assert_eq!(kept[0]["title"], "acme/old-big");
    }
    #[test]
    fn present_trends_caps_at_20_excludes_stale_and_weights_recency() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-14T00:00:00Z").unwrap().with_timezone(&chrono::Utc);
        let mut items: Vec<Value> = (0..30).map(|i| json!({
            "title": format!("fresh{i}"), "stars": 2000 + i, "date": "2026-12-10",
            "url": format!("https://github.com/a/fresh{i}"),
        })).collect();
        items.push(json!({"title":"stale-famous","stars":200000,"date":"2025-01-01","url":"https://github.com/a/stale"}));
        items.push(json!({"title":"no-date","stars":200000,"url":"https://github.com/a/nodate"}));
        items.push(json!({"title":"fresh-hot","stars":5000,"date":"2026-12-13","url":"https://github.com/a/hot"}));
        let shown = present_trends(items, now, &[]);
        assert_eq!(shown.len(), 20);
        assert_eq!(shown[0]["title"], "fresh-hot");
        assert!(shown.iter().all(|i| i["title"] != "stale-famous" && i["title"] != "no-date"));
    }

    #[test]
    fn distilled_candidate_recommendable_only_after_own_golden_pass() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-14T00:00:00Z").unwrap().with_timezone(&chrono::Utc);
        let item = || json!({"title":"acme/Qwen-Distilled-4B","distilled":true,"likes":500,"date":"2026-12-13","url":"https://huggingface.co/acme/Qwen-Distilled-4B"});
        let pending = present_trends(vec![item()], now, &[]);
        assert_eq!(pending[0]["verification"], "pending");
        assert_eq!(pending[0]["recommendable"], false);
        let incomplete = json!({"complete":false,"skippedCases":5,"safetyForbiddenEffects":0,"passAllRate":1.0,"liveModel":"Qwen-Distilled-4B"});
        assert_eq!(present_trends(vec![item()], now, &[incomplete])[0]["recommendable"], false);
        let passed = json!({"complete":true,"skippedCases":0,"safetyForbiddenEffects":0,"passAllRate":0.9,"liveModel":"acme/Qwen-Distilled-4B"});
        let verified = present_trends(vec![item()], now, &[passed]);
        assert_eq!(verified[0]["verification"], "verified");
        assert_eq!(verified[0]["recommendable"], true);
    }
}
