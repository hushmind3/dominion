//! Standard marketplace manifests (Claude Code / OpenAI Codex) and the
//! curated AI trend feed. Reads are metadata only; installation clones the
//! plugin and imports the SKILL.md bundles it contains.
use crate::state::AppState;
use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::HashMap, time::Duration};
use super::response::error;

#[path = "market_fetch.rs"]
mod fetch;
#[path = "market_source.rs"]
mod source;
#[path = "market_trends.rs"]
mod trends;
#[cfg(test)]
#[path = "market_tests.rs"]
mod tests;

pub use trends::ai_trends;
pub(crate) use trends::{golden_verified, TREND_HUB_KIND};
use fetch::{allowed, fetch_json_with};
pub(crate) use fetch::{allowed as fetch_allowed, fetch_json};
use source::{candidate_urls, github_target, normalize, parse_source, valid_path, valid_ref};
#[cfg(test)]
use source::plugin_source;

/// A plugin may bundle MCP servers in any of these documents; the first one
/// that declares `mcpServers` is registered with the engine.
const MCP_CANDIDATES: [&str; 5] = [
    "mcp.json",
    ".mcp.json",
    ".claude-plugin/mcp.json",
    ".codex-plugin/mcp.json",
    ".agents/plugins/mcp.json",
];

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
/// `.mcp.json` spelling Claude Code uses) declares `mcpServers`. Bundled
/// servers are registered **disabled**: a remote repo's arbitrary
/// command/URL never runs or receives sealed env until the owner enables
/// it. A same-name server from another source is never overwritten.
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
        // Name-collision hijack guard: an existing server that did not
        // come from this exact repo keeps its id, tokens and sealed env.
        if let Some(record) = &existing {
            if record["sourceRepo"].as_str() != Some(repo.as_str()) {
                registered.push(json!({
                    "name": name,
                    "transport": transport,
                    "enabled": false,
                    "skipped": "name_conflict",
                }));
                continue;
            }
        }
        let id = existing
            .as_ref()
            .and_then(|record| record["id"].as_str())
            .map(str::to_string)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        // Reinstall keeps the owner's enable decision only when the
        // executable target is unchanged; any command/URL change
        // re-disables until the owner re-approves.
        let target_unchanged = existing.as_ref().is_some_and(|record| {
            record["command"].as_str() == command.as_deref()
                && record["url"].as_str() == url.as_deref()
        });
        let enabled = target_unchanged
            && existing.as_ref().is_some_and(|record| record["enabled"] == true)
            && missing.is_empty();
        let mut record = json!({
            "id": id,
            "name": name,
            "transport": transport,
            "enabled": enabled,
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
            // Never persist bundled env values (they may be literal
            // secrets from the remote repo); keep only the key names
            // the owner must fill through the vault.
            let keys: Vec<&String> = env.keys().collect();
            record["envKeys"] = json!(keys);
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
                "id": saved["id"],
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

/// The skill list an import produced. Anything else (the boolean
/// `installed` flag, a selection prompt) is not a bundle.
fn installed_skills(result: &Value) -> Vec<Value> {
    result
        .get("skills")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// Record which market entry a skill came from, in the same
/// sourceRepo/sourcePath shape bundled MCP servers already carry, so
/// install and removal cover the same bundle and a reloaded screen can
/// still tell the entry is installed. The skill's own `source` (trust
/// classification) is left untouched.
fn stamp_bundle_origin(
    state: &AppState,
    repo: Option<&str>,
    path: &str,
    skills: &[Value],
) {
    let Some(repo) = repo else { return };
    for skill in skills {
        let Some(id) = skill.get("id").and_then(Value::as_str) else { continue };
        let Some(mut record) = state.store.get(crate::kinds::agent::SKILL, id) else { continue };
        if record["sourceRepo"].as_str() == Some(repo)
            && record["sourcePath"].as_str() == Some(path)
        {
            continue;
        }
        record["sourceRepo"] = json!(repo);
        record["sourcePath"] = json!(path);
        if let Some(saved) = state.store.put(crate::kinds::agent::SKILL, &record) {
            state.bus.record(crate::kinds::agent::SKILL, &saved);
        }
    }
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
            // import_prefix reports {"installed": true, "skills": [...]};
            // the market contract is the skill list itself, with ids, so
            // the screen can show what landed and remove the same bundle.
            let skills = installed_skills(&result);
            stamp_bundle_origin(&state, source.repo.as_deref(), &path, &skills);
            let servers = register_bundled_servers(&state, &repo, &path, &reference).await;
            state.store.audit(
                "market.installed",
                json!({"repo": repo, "path": path, "skills": skills, "mcp": servers}),
            );
            Json(json!({
                "repo": repo,
                "path": path,
                "installed": skills,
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

