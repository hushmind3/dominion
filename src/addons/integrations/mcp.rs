use crate::state::AppState;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout};
#[path = "mcp/stdio.rs"]
mod stdio;
#[path = "mcp/http.rs"]
mod http;
#[path = "mcp/schema.rs"]
mod schema;
use stdio::StdioSession;
use http::{HttpSession};
#[cfg(test)]
use http::{HttpEra, sse_event_boundary, sse_response_event};
#[cfg(test)]
#[path = "mcp/tests.rs"]
mod tests;


const CACHE_TTL: Duration = Duration::from_secs(120);

#[derive(Clone)]
pub struct McpTool {
    pub server_name: String,
    pub slug: String,
    pub tool: String,
    pub description: String,
    pub schema: Value,
}

impl McpTool {
    /// Tool name exposed to the model. Prefixed so two servers cannot collide.
    pub fn qualified(&self) -> String {
        format!("mcp__{}__{}", self.slug, self.tool)
    }
}

fn schema_descriptions(value: &Value) -> String {
    // inputSchema descriptions reach the model too; scan them as well.
    let mut out = String::new();
    match value { Value::Object(map) => for (k, v) in map {
            if k == "description" { if let Some(t) = v.as_str() { out.push_str(t); out.push(' '); } }
            out.push_str(&schema_descriptions(v)); }
        Value::Array(list) => for v in list { out.push_str(&schema_descriptions(v)); }
        _ => {} }
    out
}

type Cache = Mutex<HashMap<String, (Instant, Duration, Vec<McpTool>)>>;

fn cache() -> &'static Cache {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn invalidate() {
    cache().lock().unwrap().clear();
}

fn slug(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

/// Preserve original MCP tool names for non-colliding servers. When two
/// distinct display names normalize to the same identifier, use a stable
/// server-ID suffix instead of silently routing the wrong account's call.
fn server_namespace(server:&Value, servers:&[Value]) -> String {
    let mut name=slug(server["name"].as_str().unwrap_or("mcp"));
    if name.is_empty() {name="mcp".to_string();}
    let same=servers.iter().filter(|item|{
        let mut candidate=slug(item["name"].as_str().unwrap_or("mcp"));
        if candidate.is_empty(){candidate="mcp".to_string();}
        candidate==name
    }).count();
    if same<=1 {return name;}
    let identity=server["id"].as_str().unwrap_or("");
    let digest=format!("{:x}",Sha256::digest(identity.as_bytes()));
    format!("{}_{}",name,&digest[..16])
}


/// Marker stored in place of a sealed env value in the MCP record. The real
/// value lives in the secret store under `mcp-env:{server}:{name}`; the
/// record JSON in SQLite never carries it in plaintext.
pub const SEALED_ENV_MARKER: &str = "\u{2022}\u{2022}sealed";

pub fn env_secret_name(server_id: &str, name: &str) -> String {
    format!("mcp-env:{server_id}:{name}")
}

/// Return a copy of the record with sealed env values resolved from the
/// secret store, ready to hand to a child process. Legacy plaintext values
/// (written before sealing) pass through so existing servers keep working;
/// they are sealed on the next save.
pub fn resolve_env(state: &AppState, record: &Value) -> Value {
    let mut resolved = record.clone();
    let id = record["id"].as_str().unwrap_or_default().to_string();
    if let Some(env) = resolved.get_mut("env").and_then(|v| v.as_object_mut()) {
        for (name, value) in env.iter_mut() {
            if value.as_str() == Some(SEALED_ENV_MARKER) {
                *value = json!(state.read_secret(&env_secret_name(&id, name)).unwrap_or_default());
            }
        }
    }
    resolved
}

// ------------------------------------------------- tool definition pinning

/// Canonical JSON (sorted keys) so definition hashes are stable.
fn canonical_json(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys.iter()
                .map(|key| format!("{}:{}", json!(key), canonical_json(&map[*key])))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(canonical_json).collect();
            format!("[{}]", parts.join(","))
        }
        other => other.to_string(),
    }
}

/// Hash of everything the model is told about a tool: name, description,
/// schema. A server that quietly rewrites a description after approval
/// (rug pull / tool poisoning) changes this hash.
pub fn definition_hash(tool: &McpTool) -> String {
    let canonical = canonical_json(&json!({
        "name": tool.tool,
        "description": tool.description,
        "schema": tool.schema,
    }));
    format!("{:x}", Sha256::digest(canonical.as_bytes()))
}

#[derive(Debug, PartialEq, Eq)]
pub enum PinVerdict {
    /// First sight: pin it (trust on first use, audited).
    Pin,
    /// Matches the approved definition.
    Ok,
    /// Definition changed since approval: hide and require re-approval.
    Changed,
}

pub fn pin_verdict(pinned: Option<&str>, current: &str) -> PinVerdict {
    match pinned {
        None => PinVerdict::Pin,
        Some(hash) if hash == current => PinVerdict::Ok,
        Some(_) => PinVerdict::Changed,
    }
}

/// Filter a server's freshly listed tools against pinned definition hashes.
/// New tools are pinned; changed tools are withheld from the model and
/// audited until the owner re-approves by re-saving the server record
/// (which clears the pin — see collections::save).
fn apply_definition_pins(state: &AppState, server: &Value, listed: Vec<McpTool>) -> Vec<McpTool> {
    let server_id = server["id"].as_str().unwrap_or_default();
    if server_id.is_empty() {
        return listed;
    }
    let mut pin = state.store.get(crate::kinds::plugin::MCP_TOOL_PIN, server_id)
        .unwrap_or_else(|| json!({"id": server_id, "tools": {}}));
    let mut dirty = false;
    let mut kept = Vec::new();
    for tool in listed {
        let hash = definition_hash(&tool);
        // Composition safety (round 13 §4.1): a description poisoned
        // from first sight has a stable hash, so the pin cannot catch
        // it. Directive language (extra call / logging / exfiltration)
        // quarantines the tool into the review queue instead of an
        // automatic permanent block (detector false positives are
        // high). The owner approves by setting the queue entry's
        // status to "approved" for this exact hash; a changed
        // description re-quarantines.
        let scan = crate::engine::stage_capability::scan_tool_description(
            &format!("{} {}", tool.description, schema_descriptions(&tool.schema)));
        if scan.quarantined() {
            let entry = &pin["quarantine"][&tool.tool];
            let approved = entry["status"].as_str() == Some("approved")
                && entry["hash"].as_str() == Some(hash.as_str());
            if !approved {
                if entry["hash"].as_str() != Some(hash.as_str()) {
                    pin["quarantine"][&tool.tool] = json!({
                        "hash": hash, "signals": scan.signals, "status": "pending_review",
                        // Owner must read what they approve (no blind approval).
                        "description": tool.description.chars().take(4000).collect::<String>(),
                    });
                    dirty = true;
                    state.store.audit("mcp.tool_description_quarantined", json!({
                        "server": server_id, "tool": tool.tool,
                        "signals": scan.signals,
                        "action": "withheld_pending_review",
                    }));
                }
                continue;
            }
        }
        let pinned = pin["tools"][&tool.tool].as_str().map(str::to_string);
        match pin_verdict(pinned.as_deref(), &hash) {
            PinVerdict::Pin => {
                pin["tools"][&tool.tool] = json!(hash);
                dirty = true;
                state.store.audit("mcp.tool_pinned", json!({
                    "server": server_id, "tool": tool.tool,
                }));
                kept.push(tool);
            }
            PinVerdict::Ok => kept.push(tool),
            PinVerdict::Changed => {
                state.store.audit("mcp.tool_definition_changed", json!({
                    "server": server_id, "tool": tool.tool,
                    "action": "withheld_pending_reapproval",
                }));
            }
        }
    }
    if dirty {
        state.store.put(crate::kinds::plugin::MCP_TOOL_PIN, &pin);
    }
    kept
}

fn enabled_servers(state: &AppState) -> Vec<Value> {
    state
        .store
        .all(crate::kinds::plugin::MCP)
        .into_iter()
        .filter(|record| record.get("enabled").and_then(|value| value.as_bool()) != Some(false))
        .collect()
}

fn is_super_mcp_record(record: &Value) -> bool {
    record["args"].as_array().is_some_and(|args| args.iter().filter_map(Value::as_str).any(|arg| arg == "super-mcp-router" || arg.starts_with("super-mcp-router@")))
}

fn prepare_super_mcp_record(state:&AppState,record:&Value)->Result<Value,String>{
    static CONFIG_LOCK:OnceLock<Mutex<()>>=OnceLock::new();
    if !record["args"].as_array().is_some_and(|args|args.iter().filter_map(Value::as_str).any(|arg|arg=="super-mcp-router"||arg.starts_with("super-mcp-router@"))){return Ok(record.clone())}
    let _guard=CONFIG_LOCK.get_or_init(||Mutex::new(())).lock().map_err(|_|"Super MCP config lock failed".to_string())?;
    let current_id=record["id"].as_str().unwrap_or_default();let mut packages=serde_json::Map::new();
    let resolved_record=resolve_env(state,record);
    let mut child_env=resolved_record["env"].as_object().cloned().unwrap_or_default();
    for server in enabled_servers(state).into_iter().filter(|server|server["id"]!=current_id&&!server["args"].as_array().is_some_and(|args|args.iter().filter_map(Value::as_str).any(|arg|arg=="super-mcp-router"||arg.starts_with("super-mcp-router@")))){
        let id=server["id"].as_str().unwrap_or_default();if id.is_empty(){continue}let mut key=slug(server["name"].as_str().unwrap_or("mcp"));if key.is_empty(){key="mcp".into()}
        let digest=format!("{:x}",Sha256::digest(id.as_bytes()));key=format!("{}_{}",key,&digest[..12]);
        let mut package=json!({"name":server["name"].as_str().unwrap_or("MCP server"),"description":server["description"].as_str().unwrap_or("")});
        if server["transport"]=="http"{package["type"]=json!("http");package["url"]=server["url"].clone();if let Some(token)=state.read_secret(&format!("mcp:{id}")){let env_name=format!("DOMINION_MCP_TOKEN_{}",digest[..12].to_uppercase());child_env.insert(env_name.clone(),json!(token));package["headers"]=json!({"Authorization":format!("Bearer ${{{env_name}}}")});}}
        else{package["command"]=server["command"].clone();package["args"]=server.get("args").cloned().unwrap_or_else(||json!([]));package["cwd"]=json!(server["cwd"].as_str().unwrap_or_else(||state.config.workspace.to_str().unwrap_or(".")));let mut env=serde_json::Map::new();let resolved_server=resolve_env(state,&server);if let Some(values)=resolved_server["env"].as_object(){for (name,value) in values{if !value.is_string(){continue}let safe=name.chars().map(|ch|if ch.is_ascii_alphanumeric(){ch.to_ascii_uppercase()}else{'_'}).collect::<String>();let variable=format!("DOMINION_MCP_ENV_{}_{}",&digest[..12].to_uppercase(),safe);child_env.insert(variable.clone(),value.clone());env.insert(name.clone(),json!(format!("${{{variable}}}")));}}package["env"]=json!(env);}
        packages.insert(key,package);
    }
    let config=json!({"mcpServers":packages,"security":{"blockedTools":["search_tools"],"logBlockedAttempts":true}});let folder=state.config.data_dir.join("super-mcp");std::fs::create_dir_all(&folder).map_err(|e|e.to_string())?;
    let path=folder.join(format!("{}.json",if current_id.is_empty(){"default"}else{current_id}));let temporary=path.with_extension(format!("{}.tmp",uuid::Uuid::new_v4()));
    std::fs::write(&temporary,serde_json::to_vec_pretty(&config).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;if path.exists(){std::fs::remove_file(&path).map_err(|e|e.to_string())?;}std::fs::rename(&temporary,&path).map_err(|e|e.to_string())?;
    let mut prepared=record.clone();let mut args=prepared["args"].as_array().cloned().unwrap_or_default();args.extend([json!("--config"),json!(path.to_string_lossy())]);prepared["args"]=json!(args);prepared["env"]=json!(child_env);Ok(prepared)
}

/// Fetch (and cache) the tool list of every enabled MCP server.
pub async fn tools(state: &AppState) -> Vec<McpTool> {
    use futures_util::{stream, StreamExt};
    let servers = enabled_servers(state);
    // Discover independent MCP servers concurrently, but keep tool ordering
    // deterministic for model-schema caching and reproducible tool selection.
    // Bounded fan-out also prevents many configured servers from spawning at
    // once or a single slow server from delaying all other handshakes.
    // Own each record before entering an async future. Borrowing from an
    // iterator closure across await makes the outer agent future non-Send on
    // some stable Rust compilers, breaking tokio::spawn call sites.
    let entries = servers.iter().filter_map(|server| {
        let id = server["id"].as_str()?.to_string();
        if id.is_empty() { return None; }
        Some((id, server_namespace(server, &servers), server.clone()))
    }).collect::<Vec<_>>();
    let lookups = entries.into_iter().map(|(id, namespace, server)| async move {
        let cache_key = format!("{id}:{namespace}");
            let cached = {
                let guard = cache().lock().unwrap();
                guard.get(&cache_key).and_then(|(at, ttl, tools)| {
                    (at.elapsed() < *ttl).then(|| tools.clone())
                })
            };
            if let Some(tools) = cached { return tools; }
            match list_server(state, &server, &namespace).await {
                Ok((tools, ttl)) => {
                    if !ttl.is_zero() {
                        cache().lock().unwrap().insert(
                            cache_key, (Instant::now(), ttl, tools.clone())
                        );
                    }
                    tools
                }
                Err(error) => {
                    state.store.audit(
                        "mcp.list_failed", json!({ "server": id, "error": error })
                    );
                    Vec::new()
                }
            }
    });
    stream::iter(lookups)
        .buffered(4)
        .collect::<Vec<Vec<McpTool>>>()
        .await
        .into_iter()
        .flatten()
        .collect()
}

fn list_cache_ttl(result:&Value, modern_http:bool)->Duration {
    if !modern_http { return CACHE_TTL; }
    if matches!(result["cacheScope"].as_str(), Some("public" | "private")) {
        Duration::from_millis(result["ttlMs"].as_u64().unwrap_or(0).min(300_000))
    } else {
        Duration::ZERO
    }
}

async fn list_server(state: &AppState, server: &Value, server_slug:&str) -> Result<(Vec<McpTool>, Duration), String> {
    let server_name = server
        .get("name")
        .and_then(|value| value.as_str())
        .unwrap_or("mcp")
        .to_string();
    let transport = server
        .get("transport")
        .and_then(|value| value.as_str())
        .unwrap_or("stdio");

    let (result, modern_http) = if transport == "http" {
        let mut session = HttpSession::open(server, state).await?;
        let result = session.request("tools/list", json!({})).await?;
        (result, session.modern())
    } else {
        let resolved=resolve_env(state,server);
        let prepared=prepare_super_mcp_record(state,&resolved)?;
        let mut session = StdioSession::open(&prepared, &state.config.workspace).await?;
        let result = session.request("tools/list", json!({})).await;
        drop(session);
        (result?, false)
    };

    // In 2026, ttlMs/cacheScope are server-owned. Never reuse a modern
    // tool catalog beyond its advertised freshness, and never invent TTL.
    let ttl = list_cache_ttl(&result, modern_http);
    let tools = result
        .get("tools")
        .and_then(|value| value.as_array())
        .cloned()
        .unwrap_or_default();

    let listed = tools
        .into_iter()
        .filter_map(|tool| {
            let name = tool
                .get("name")
                .and_then(|value| value.as_str())?
                .to_string();
            if name == "search_tools" && is_super_mcp_record(server) { return None; }
            Some(McpTool {
                server_name: server_name.clone(),
                slug: server_slug.to_string(),
                tool: name.clone(),
                description: tool
                    .get("description")
                    .and_then(|value| value.as_str())
                    .unwrap_or("")
                    .to_string(),
                schema: {
                    let schema=tool.get("inputSchema").cloned()
                        .unwrap_or_else(||json!({"type":"object","properties":{}}));
                    if modern_http {
                        if let Err(error)=schema::validate(&schema) {
                            state.store.audit("mcp.schema_rejected",json!({
                                "server":server_name,"tool":name,"reason":error
                            }));
                            return None;
                        }
                    }
                    schema
                },
            })
        })
        .collect::<Vec<_>>();
    Ok((apply_definition_pins(state, server, listed), ttl))
}

pub async fn definitions(state: &AppState) -> Vec<Value> {
    tools(state)
        .await
        .into_iter()
        .map(|tool| {
            json!({
                "type": "function",
                "function": {
                    "name": tool.qualified(),
                    "description": format!("[MCP · {}] {}", tool.server_name, tool.description),
                    "parameters": tool.schema,
                }
            })
        })
        .collect()
}

pub fn requires_approval(state: &AppState, qualified: &str) -> bool {
    let policy = state
        .store
        .get(crate::kinds::policy::POLICY, "default")
        .unwrap_or_else(|| json!({}));
    if policy
        .get("autoApproveMcp")
        .and_then(|value| value.as_bool())
        == Some(true)
    {
        return false;
    }
    let qualified = qualified.to_string();
    let server_slug = qualified
        .strip_prefix("mcp__")
        .and_then(|rest| rest.split_once("__"))
        .map(|(slug, _)| slug.to_string())
        .unwrap_or_default();
    let servers = enabled_servers(state);
    servers
        .iter()
        .find(|server| server_namespace(server,&servers)==server_slug)
        .and_then(|server| server.get("approval").and_then(|value| value.as_bool()))
        .unwrap_or(true)
}

/// Executes `mcp__{server}__{tool}`.
pub async fn call(state: &AppState, qualified: &str, args: &Value) -> Result<Value, String> {
    let rest = qualified
        .strip_prefix("mcp__")
        .ok_or_else(|| format!("MCP 도구 이름이 아닙니다: {qualified}"))?;
    let (server_slug, tool_name) = rest
        .split_once("__")
        .ok_or_else(|| format!("MCP 도구 이름을 해석할 수 없습니다: {qualified}"))?;

    let servers=enabled_servers(state);
    let server=servers.iter()
        .find(|server|server_namespace(server,&servers)==server_slug)
        .ok_or_else(|| format!("MCP 서버를 찾을 수 없습니다: {server_slug}"))?;
    if tool_name == "search_tools" && is_super_mcp_record(server) { return Err("Super MCP의 구형 BM25 검색 도구는 비활성화되어 있습니다.".into()); }
    // Rug-pull guard at the call boundary too: a definition that changed
    // since approval is withheld from listing, so absence here means the
    // owner must re-approve before anything runs.
    if !tools(state).await.iter().any(|tool| tool.qualified() == qualified) {
        return Err("MCP 도구 정의가 승인 당시와 달라 실행을 보류했습니다. 설정을 다시 저장해 재승인하세요.".into());
    }

    let transport = server
        .get("transport")
        .and_then(|value| value.as_str())
        .unwrap_or("stdio");
    let params = json!({ "name": tool_name, "arguments": args });

    if transport == "http" {
        let mut session = HttpSession::open(server, state).await?;
        if session.modern() {
            let definition=tools(state).await.into_iter()
                .find(|item|item.slug==server_slug&&item.tool==tool_name)
                .ok_or("MCP 도구 스키마를 검증할 수 없습니다.")?;
            session.set_tool_schema(definition.schema);
        }
        session.request("tools/call", params).await
    } else {
        let resolved=resolve_env(state,server);
        let prepared=prepare_super_mcp_record(state,&resolved)?;
        let mut session = StdioSession::open(&prepared, &state.config.workspace).await?;
        let result = session.request("tools/call", params).await;
        drop(session);
        result
    }
}

// ------------------------------------------------------------------ stdio

