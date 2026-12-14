//! Marketplace source resolution and manifest normalization for the
//! Claude Code / Codex plugin standards.
use super::fetch::allowed;
use serde_json::{json, Value};

const MANIFEST_CANDIDATES: [&str; 6] = [
    ".claude-plugin/marketplace.json",
    ".agents/plugins/marketplace.json",
    "marketplace.json",
    ".codex-plugin/plugin.json",
    ".claude-plugin/plugin.json",
    "plugin.json",
];

pub(crate) struct Source {
    pub(crate) repo: Option<String>,
    pub(crate) repo_url: Option<String>,
    pub(crate) base: Option<String>,
    pub(crate) path: String,
    pub(crate) direct: Option<reqwest::Url>,
}

fn valid_segment(part: &str) -> bool {
    !part.is_empty() && part != "." && part != ".." && part.len() <= 120
        && part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'+' | b'~'))
}

pub(crate) fn valid_path(path: &str) -> bool {
    path.len() <= 300 && path.split('/').all(valid_segment)
}

pub(crate) fn parse_source(source: &str) -> Result<Source, String> {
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
pub(crate) struct Target {
    pub(crate) repo: Option<String>,
    pub(crate) repo_url: Option<String>,
    pub(crate) path: String,
    pub(crate) reference: String,
    pub(crate) resolved: bool,
}

pub(crate) fn valid_ref(reference: &str) -> bool {
    !reference.is_empty()
        && reference.len() <= 120
        && reference
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'))
}

/// Joins a plugin's declared source onto the manifest location. A relative
/// source stays inside the same repository; `github`, `git`, `git-subdir` and
/// HTTPS sources point at a repository, optionally at one folder and ref.
pub(crate) fn plugin_source(manifest: &Source, raw: Option<&Value>) -> Target {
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

pub(crate) fn github_target(repo: &str, path: &str) -> Target {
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

pub(crate) fn text(value: &Value, key: &str) -> String {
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

pub(crate) fn strings(value: Option<&Value>) -> Vec<String> {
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

pub(crate) fn declares(value: &Value, key: &str) -> bool {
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

pub(crate) fn normalize(manifest: &Source, value: &Value) -> Result<Value, String> {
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

pub(crate) fn candidate_urls(source: &Source) -> Vec<reqwest::Url> {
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
