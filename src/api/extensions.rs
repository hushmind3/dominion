use crate::engine;
use crate::state::AppState;
use axum::{extract::{Path,Query,State},http::StatusCode,response::{IntoResponse,Response},Json};
use serde_json::{json,Value};
use std::collections::HashMap;
use std::time::Duration;
use super::response::error;

/// Product-level optional extensions. This does not change frontend tabs.
/// The engine always keeps the conversation journal and native run kernel.
pub async fn runtime_extensions(State(state):State<AppState>)->Json<Value>{
    Json(json!({
        "enabled":engine::extensions::status(&state,None,None),
        "configured":state.store.get(crate::kinds::policy::EXTENSION_POLICY,"default")
            .and_then(|record|record.get("extensions").cloned())
            .unwrap_or_else(||json!({})),
        "runtime":"optional-extensions-v1"
    }))
}
pub async fn set_runtime_extensions(
    State(state):State<AppState>,Json(body):Json<Value>,
)->Response{
    let policy=match engine::extensions::validate_policy(&body){
        Ok(value)=>value,
        Err(message)=>return error(StatusCode::BAD_REQUEST,&message),
    };
    let Some(saved)=state.store.put(crate::kinds::policy::EXTENSION_POLICY,&json!({
        "id":"default","extensions":policy,
    })) else {
        return error(StatusCode::INTERNAL_SERVER_ERROR,"부가기능 실행 정책을 저장할 수 없습니다.");
    };
    state.bus.record(crate::kinds::policy::EXTENSION_POLICY,&saved);
    Json(json!({"enabled":engine::extensions::status(&state,None,None),
        "configured":saved["extensions"]})).into_response()
}

pub async fn list_tools(State(state): State<AppState>) -> Json<Value> {
    let mut items = engine::tools::definitions()
        .into_iter()
        .filter_map(|definition| {
            let function = definition.get("function")?;
            let name = function.get("name")?.as_str()?.to_string();
            if engine::extensions::Extension::from_tool(&name)
                .is_some_and(|extension|
                    !engine::extensions::globally_enabled(&state,extension)) {
                return None;
            }
            Some(json!({
                "name": name,
                "description": function.get("description"),
                "parameters": function.get("parameters"),
                "approval": engine::tools::requires_approval(&name),
                "source": "builtin",
            }))
        })
        .collect::<Vec<_>>();

    if engine::extensions::globally_enabled(
        &state,engine::extensions::Extension::Mcp) {
    for tool in engine::mcp::tools(&state).await {
        let qualified = tool.qualified();
        items.push(json!({
            "name": qualified,
            "description": format!("[MCP · {}] {}", tool.server_name, tool.description),
            "parameters": tool.schema,
            "approval": engine::mcp::requires_approval(&state, &qualified),
            "source": "mcp",
            "server": tool.server_name,
        }));
    }
    }
    Json(json!(items))
}

pub async fn mcp_presets() -> Json<Value> {
    // Filesystem, git, memory and shell are native Rust tools. Do not push
    // third-party npm MCP servers for capabilities the engine already owns.
    Json(json!([]))
}

pub async fn mcp_discover(State(state): State<AppState>) -> Json<Value> {
    if !engine::extensions::globally_enabled(
        &state,engine::extensions::Extension::Mcp) {
        return Json(json!([]));
    }
    let items = engine::mcp::tools(&state)
        .await
        .into_iter()
        .map(|tool| {
            let qualified = tool.qualified();
            json!({
                "server": tool.server_name,
                "name": qualified,
                "tool": tool.tool,
                "description": tool.description,
                "parameters": tool.schema,
                "approval": engine::mcp::requires_approval(&state, &qualified),
            })
        })
        .collect::<Vec<_>>();
    Json(json!(items))
}

pub async fn export_skill(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.store.get(crate::kinds::agent::SKILL, &id) {
        Some(skill) => Json(skill).into_response(),
        None => error(StatusCode::NOT_FOUND, "스킬을 찾을 수 없습니다."),
    }
}

pub async fn skill_catalog(State(state): State<AppState>) -> Json<Value> {
    Json(engine::skills::catalog(&state))
}

pub async fn skill_catalog_meta(State(state): State<AppState>) -> Json<Value> {
    Json(json!({
        "roots": engine::skills::roots(&state).into_iter().map(|(source, path)| json!({
            "source": source,
            "path": path.to_string_lossy(),
        })).collect::<Vec<_>>(),
    }))
}

pub async fn import_skill(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let id = body
        .get("id")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    match engine::skills::import(&state, id) {
        Ok(record) => Json(record).into_response(),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

pub async fn import_skill_repo(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let repo = body
        .get("repo")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    match engine::skills::import_repo(&state, repo).await {
        Ok(result) => Json(result).into_response(),
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}

pub async fn mcp_catalog(Query(query): Query<HashMap<String, String>>) -> Response {
    // The official public registry, read live: `version=latest` so a renamed or
    // newly published server appears without shipping a list with the app.
    let mut endpoint = match reqwest::Url::parse(
        "https://registry.modelcontextprotocol.io/v0.1/servers",
    ) {
        Ok(url) => url,
        Err(message) => return error(StatusCode::INTERNAL_SERVER_ERROR, &message.to_string()),
    };
    let search = query.get("q").cloned().unwrap_or_default();
    {
        let mut pairs = endpoint.query_pairs_mut();
        pairs.append_pair("version", "latest").append_pair("limit", "60");
        if search.trim().chars().count() >= 2 {
            pairs.append_pair("search", search.trim());
        }
    }
    let response = reqwest::Client::new()
        .get(endpoint)
        .header(reqwest::header::USER_AGENT, "DOMINION")
        .header(reqwest::header::ACCEPT, "application/json")
        .timeout(Duration::from_secs(15))
        .send()
        .await;
    let response = match response {
        Ok(response) if response.status().is_success() => response,
        Ok(response) => {
            return error(
                StatusCode::BAD_GATEWAY,
                &format!("MCP 레지스트리 응답 HTTP {}", response.status()),
            )
        }
        Err(message) => {
            return error(
                StatusCode::BAD_GATEWAY,
                &format!("MCP 레지스트리에 연결하지 못했습니다: {message}"),
            )
        }
    };
    let value: Value = match response.json().await {
        Ok(value) => value,
        Err(message) => {
            return error(
                StatusCode::BAD_GATEWAY,
                &format!("MCP 레지스트리 응답을 해석하지 못했습니다: {message}"),
            )
        }
    };
    let mut seen = std::collections::HashSet::new();
    let mut items = Vec::new();
    for entry in value
        .get("servers")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        let server = entry.get("server").unwrap_or(entry);
        let Some(name) = server.get("name").and_then(Value::as_str) else { continue };
        // Only servers the publisher marked active are installable; withdrawn
        // or deprecated entries stay out of the catalog.
        let status = registry_status(entry).or_else(|| registry_status(server));
        if status.as_deref().is_some_and(|status| status != "active") {
            continue;
        }
        if !seen.insert(name.to_string()) {
            continue;
        }
        let packages = server
            .get("packages")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(registry_package).collect::<Vec<_>>())
            .unwrap_or_default();
        let remotes = server
            .get("remotes")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(registry_remote).collect::<Vec<_>>())
            .unwrap_or_default();
        // A hosted endpoint is the shortest connection; otherwise the first npm
        // or PyPI package runs locally through the engine's stdio host.
        let remote = remotes.iter().find(|remote| remote["url"].as_str().is_some());
        let package = packages
            .iter()
            .find(|package| matches!(package["registryType"].as_str(), Some("npm") | Some("pypi")))
            .or_else(|| packages.first());
        items.push(json!({
            "name": name,
            "title": server.get("title"),
            "description": server.get("description"),
            "version": server.get("version"),
            "websiteUrl": server.get("websiteUrl"),
            "repository": server.pointer("/repository/url").cloned().unwrap_or(Value::Null),
            "official": status.is_some(),
            "registry": "modelcontextprotocol.io",
            "transport": if remote.is_some() { "http" } else if package.is_some() { "stdio" } else { "" },
            "url": remote.map(|remote| remote["url"].clone()).unwrap_or(Value::Null),
            "packageName": package.map(|package| package["identifier"].clone()).unwrap_or(Value::Null),
            "packageVersion": package.map(|package| package["version"].clone()).unwrap_or(Value::Null),
            "packageRegistry": package.map(|package| package["registryType"].clone()).unwrap_or(Value::Null),
            "remotes": remotes,
            "packages": packages,
        }));
    }
    Json(json!(items)).into_response()
}

/// `_meta["io.modelcontextprotocol.registry/official"].status` in a JSON pointer.
fn registry_status(entry: &Value) -> Option<String> {
    entry
        .pointer("/_meta/io.modelcontextprotocol.registry~1official/status")
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn registry_remote(remote: &Value) -> Option<Value> {
    let url = remote.get("url").and_then(Value::as_str)?.trim();
    if !url.starts_with("https://") {
        return None;
    }
    let kind = remote.get("type").and_then(Value::as_str).unwrap_or("streamable-http");
    Some(json!({ "type": kind, "url": url }))
}

fn registry_package(package: &Value) -> Option<Value> {
    let identifier = package
        .get("identifier")
        .or_else(|| package.get("name"))
        .and_then(Value::as_str)?
        .trim();
    if identifier.is_empty() {
        return None;
    }
    let registry_type = package
        .get("registryType")
        .or_else(|| package.get("registry_type"))
        .and_then(Value::as_str)
        .unwrap_or("npm");
    let transport = package
        .get("transport")
        .and_then(|transport| transport.as_str().map(str::to_string)
            .or_else(|| transport.get("type").and_then(Value::as_str).map(str::to_string)))
        .unwrap_or_else(|| "stdio".to_string());
    // The registry names the variables a server needs; the connect dialog can
    // ask for exactly those instead of guessing per service.
    let environment = package
        .get("environmentVariables")
        .or_else(|| package.get("environment_variables"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let name = item
                        .get("name")
                        .or_else(|| item.as_str().map(|_| item))
                        .and_then(Value::as_str)?
                        .trim();
                    if name.is_empty() {
                        return None;
                    }
                    Some(json!({
                        "name": name,
                        "required": item.get("isRequired").or_else(|| item.get("required"))
                            .and_then(Value::as_bool).unwrap_or(false),
                        "description": item.get("description").cloned().unwrap_or(Value::Null),
                    }))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Some(json!({
        "registryType": registry_type,
        "identifier": identifier,
        "version": package.get("version").cloned().unwrap_or(Value::Null),
        "transport": transport,
        "runtimeHint": package.get("runtimeHint").cloned().unwrap_or(Value::Null),
        "environmentVariables": environment,
    }))
}
