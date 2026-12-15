//! Computer-use MCP server over stdio — the DeepSeek Harness
//! `dsh --profile cua-mcp` parity surface
//! (docs/COMPUTER-USE-BENCHMARK-2026-12-15.md).
//!
//! `dominion --computer-mcp` speaks MCP (JSON-RPC 2.0, one message
//! per line) so Claude Code, Cursor, Codex or any MCP client can
//! drive this machine's desktop through the same guarded
//! `computer` execution path the built-in tool uses — same
//! accessibility-first ladder, same per-app consent gate, no
//! second implementation to drift.
//!
//! Consent mode mirrors DeepSeek's `DSH_CUA_CONSENT`:
//! `DOMINION_CUA_CONSENT=elicit|allow|deny` (default `deny`).
//! - `deny`: only apps already approved in the consent store may
//!   be manipulated; anything else is refused.
//! - `elicit`: an undecided app triggers an MCP
//!   `elicitation/create` request to the client with a
//!   "결정 저장" (remember) checkbox; accepting records the
//!   decision (persisted only when the box is checked).
//! - `allow`: operator opt-in — every app is session-approved on
//!   first touch. Explicit, never the default.

use super::accessibility::AccessibilityPort;
use super::consent::{self, ConsentStore, Decision};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{BufRead, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsentMode {
    Elicit,
    Allow,
    Deny,
}

impl ConsentMode {
    pub fn from_env() -> Self {
        match std::env::var("DOMINION_CUA_CONSENT")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "elicit" => Self::Elicit,
            "allow" => Self::Allow,
            _ => Self::Deny,
        }
    }
}

const MUTATING: [&str; 6] = ["click", "double_click", "move", "type", "key", "scroll"];

fn tool_definitions() -> Value {
    let app = json!({"type": "string", "description": "Target application name. Required for coordinate/key/scroll actions: only user-approved apps may be manipulated."});
    let coords = |extra: Value| {
        let mut props = json!({
            "x": {"type": "integer", "minimum": 0},
            "y": {"type": "integer", "minimum": 0},
            "app": app.clone(),
        });
        if let (Some(base), Some(more)) = (props.as_object_mut(), extra.as_object()) {
            base.extend(more.clone());
        }
        json!({"type": "object", "properties": props, "required": ["x", "y", "app"]})
    };
    json!([
        {"name": "computer_status", "description": "Report desktop backends, screen size, accessibility permission and per-app consent state.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "computer_snapshot", "description": "List interactive accessibility elements with refs (g<generation>:e<index>), role, name, bounds and owning app. Prefer ref-addressed actions over coordinates.",
         "inputSchema": {"type": "object", "properties": {"app": {"type": "string", "description": "Optional application name filter"}}}},
        {"name": "computer_screenshot", "description": "Capture the primary screen as a PNG image.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "computer_click", "description": "Click an element by snapshot ref or label (accessibility first), or by x/y coordinates as fallback. The owning app must be user-approved.",
         "inputSchema": {"type": "object", "properties": {
             "ref": {"type": "string"}, "label": {"type": "string"},
             "x": {"type": "integer", "minimum": 0}, "y": {"type": "integer", "minimum": 0},
             "button": {"type": "string", "enum": ["left", "right", "middle"]},
             "app": app.clone()}}},
        {"name": "computer_double_click", "description": "Double-click at x/y in an approved app.",
         "inputSchema": coords(json!({"button": {"type": "string", "enum": ["left", "right", "middle"]}}))},
        {"name": "computer_move", "description": "Move the mouse to x/y in an approved app.",
         "inputSchema": coords(json!({}))},
        {"name": "computer_type", "description": "Type text, or set an element's value when ref/label is given. The owning app must be user-approved.",
         "inputSchema": {"type": "object", "properties": {
             "text": {"type": "string"}, "ref": {"type": "string"},
             "label": {"type": "string"}, "app": app.clone()},
             "required": ["text"]}},
        {"name": "computer_key", "description": "Press a key (Enter, Escape, Tab, arrows, F1-F20, a-z, 0-9) with optional modifiers, in an approved app.",
         "inputSchema": {"type": "object", "properties": {
             "key": {"type": "string"},
             "modifiers": {"type": "array", "items": {"type": "string", "enum": ["ctrl", "alt", "shift", "win"]}},
             "app": app.clone()},
             "required": ["key", "app"]}},
        {"name": "computer_scroll", "description": "Scroll by notch units (positive down) in an approved app.",
         "inputSchema": {"type": "object", "properties": {
             "delta": {"type": "integer"}, "app": app},
             "required": ["app"]}},
        {"name": "computer_consent_status", "description": "List per-app consent decisions (persisted and session-only) and enforcement mode.",
         "inputSchema": {"type": "object", "properties": {}}},
    ])
}

pub struct Server {
    mode: ConsentMode,
    next_elicit_id: u64,
    /// Client messages read while waiting for an elicitation
    /// answer; processed after the current call finishes.
    queued: VecDeque<Value>,
}

impl Server {
    pub fn new(mode: ConsentMode) -> Self {
        Server {
            mode,
            next_elicit_id: 1,
            queued: VecDeque::new(),
        }
    }

    /// Handle one client message. Returns the response to write,
    /// or `None` for notifications. `emit` writes server-initiated
    /// requests (elicitation); `read_line` supplies the client's
    /// next line while an elicitation is outstanding.
    pub fn handle(
        &mut self,
        message: &Value,
        emit: &mut dyn FnMut(&Value),
        read_line: &mut dyn FnMut() -> Option<String>,
    ) -> Option<Value> {
        let method = message["method"].as_str().unwrap_or("");
        let id = message.get("id").cloned();
        if id.is_none() {
            return None; // notification
        }
        let id = id.unwrap();
        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": message["params"]["protocolVersion"]
                    .as_str().unwrap_or("2025-03-26"),
                "capabilities": {"tools": {}},
                "serverInfo": {
                    "name": "dominion-computer",
                    "version": env!("CARGO_PKG_VERSION"),
                },
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tool_definitions()})),
            "tools/call" => self.call_tool(&message["params"], emit, read_line),
            other => Err((-32601, format!("method not found: {other}"))),
        };
        Some(match result {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err((code, text)) => {
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": text}})
            }
        })
    }

    fn call_tool(
        &mut self,
        params: &Value,
        emit: &mut dyn FnMut(&Value),
        read_line: &mut dyn FnMut() -> Option<String>,
    ) -> Result<Value, (i64, String)> {
        let name = params["name"].as_str().unwrap_or("");
        let Some(action) = name.strip_prefix("computer_") else {
            return Err((-32602, format!("unknown tool: {name}")));
        };
        let args = if params["arguments"].is_object() {
            params["arguments"].clone()
        } else {
            json!({})
        };
        if MUTATING.contains(&action) {
            if let Err(error) = self.ensure_consent(action, &args, emit, read_line) {
                return Ok(error_result(&error));
            }
        }
        let outcome = super::execute_blocking(
            action,
            &args,
            &super::backend,
            &AccessibilityPort::shared(),
            ConsentStore::shared(),
        );
        Ok(match outcome {
            Ok(result) => success_result(action, &result),
            Err(error) => error_result(&error),
        })
    }

    /// The consent pre-check that can ask the user. The execution
    /// path re-checks the gate itself, so this layer only adds
    /// the asking — it cannot wave an unapproved app through.
    fn ensure_consent(
        &mut self,
        action: &str,
        args: &Value,
        emit: &mut dyn FnMut(&Value),
        read_line: &mut dyn FnMut() -> Option<String>,
    ) -> Result<(), String> {
        let store = ConsentStore::shared();
        if !consent::enforcement_enabled() {
            return Ok(());
        }
        let declared = args["app"].as_str();
        let ref_app = args["ref"]
            .as_str()
            .and_then(|reference| AccessibilityPort::shared().app_for_ref(reference));
        let target = ref_app.as_deref().or(declared).map(str::trim).filter(|n| !n.is_empty());
        let Some(app) = target else {
            // Anonymous target: let the execution gate refuse it
            // with the canonical message.
            return Ok(());
        };
        match store.decision(app) {
            Some(Decision::Allow) => Ok(()),
            Some(Decision::Deny) => Err(format!(
                "CONSENT_DENIED: '{app}' 앱은 사용자가 조작을 거부한 앱입니다."
            )),
            None => match self.mode {
                ConsentMode::Deny => Err(format!(
                    "CONSENT_REQUIRED: '{app}' 앱은 아직 승인되지 않았습니다. \
                     DOMINION에서 승인하거나 DOMINION_CUA_CONSENT=elicit으로 실행하세요."
                )),
                ConsentMode::Allow => {
                    store.decide(app, Decision::Allow, false)?;
                    let _ = action;
                    Ok(())
                }
                ConsentMode::Elicit => self.elicit(app, emit, read_line),
            },
        }
    }

    fn elicit(
        &mut self,
        app: &str,
        emit: &mut dyn FnMut(&Value),
        read_line: &mut dyn FnMut() -> Option<String>,
    ) -> Result<(), String> {
        let id = format!("dominion-elicit-{}", self.next_elicit_id);
        self.next_elicit_id += 1;
        emit(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "elicitation/create",
            "params": {
                "message": format!("DOMINION이 '{app}' 앱을 조작하려고 합니다. 승인하시겠습니까?"),
                "requestedSchema": {
                    "type": "object",
                    "properties": {
                        "remember": {
                            "type": "boolean",
                            "title": "결정 저장",
                            "description": "체크하면 이 앱에 대한 승인을 저장해 다음에도 묻지 않습니다.",
                            "default": false
                        }
                    }
                }
            }
        }));
        loop {
            let Some(line) = read_line() else {
                return Err("CONSENT_REQUIRED: 승인 응답을 받기 전에 연결이 끊겼습니다.".into());
            };
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if message["id"].as_str() != Some(id.as_str()) {
                if message.get("method").is_some() && message.get("id").is_some() {
                    self.queued.push_back(message);
                }
                continue;
            }
            let result = &message["result"];
            if result["action"].as_str() == Some("accept") {
                let remember = result["content"]["remember"].as_bool().unwrap_or(false);
                ConsentStore::shared().decide(app, Decision::Allow, remember)?;
                return Ok(());
            }
            return Err(format!(
                "CONSENT_DENIED: 사용자가 '{app}' 앱 조작을 승인하지 않았습니다."
            ));
        }
    }
}

fn success_result(action: &str, result: &Value) -> Value {
    if action == "screenshot" {
        if let Some(data_url) = result["dataUrl"].as_str() {
            let base64 = data_url
                .strip_prefix("data:image/png;base64,")
                .unwrap_or(data_url);
            return json!({
                "content": [
                    {"type": "image", "data": base64, "mimeType": "image/png"},
                    {"type": "text", "text": json!({
                        "width": result["width"], "height": result["height"]
                    }).to_string()},
                ],
                "isError": false,
            });
        }
    }
    json!({
        "content": [{"type": "text", "text": result.to_string()}],
        "isError": false,
    })
}

fn error_result(error: &str) -> Value {
    json!({
        "content": [{"type": "text", "text": error}],
        "isError": true,
    })
}

/// Stdio entry point (`dominion --computer-mcp`). stdout carries
/// protocol messages only; diagnostics go to stderr.
pub fn serve_stdio() -> Result<(), String> {
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    let stdout = std::io::stdout();
    let mut server = Server::new(ConsentMode::from_env());
    eprintln!(
        "dominion-computer MCP server (stdio), consent mode: {:?}",
        server.mode
    );
    loop {
        let message = match server.queued.pop_front() {
            Some(message) => Some(message),
            None => match lines.next() {
                Some(Ok(line)) if !line.trim().is_empty() => {
                    serde_json::from_str::<Value>(&line).ok()
                }
                Some(Ok(_)) => continue,
                _ => None,
            },
        };
        let Some(message) = message else { break };
        let mut emit = |request: &Value| {
            let mut out = stdout.lock();
            let _ = writeln!(out, "{request}");
            let _ = out.flush();
        };
        let mut read_line = || lines.next().and_then(|line| line.ok());
        if let Some(response) = server.handle(&message, &mut emit, &mut read_line) {
            let mut out = stdout.lock();
            writeln!(out, "{response}").map_err(|error| error.to_string())?;
            out.flush().map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_io() -> (impl FnMut(&Value), impl FnMut() -> Option<String>) {
        (|_: &Value| {}, || None)
    }

    #[test]
    fn initialize_list_and_ping_follow_mcp_shape() {
        let mut server = Server::new(ConsentMode::Deny);
        let (mut emit, mut read) = no_io();
        let init = server
            .handle(
                &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                        "params": {"protocolVersion": "2025-03-26"}}),
                &mut emit,
                &mut read,
            )
            .unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "dominion-computer");
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        let list = server
            .handle(
                &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
                &mut emit,
                &mut read,
            )
            .unwrap();
        let names: Vec<&str> = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        assert!(names.contains(&"computer_click"), "{names:?}");
        assert!(names.contains(&"computer_snapshot"), "{names:?}");
        assert!(names.contains(&"computer_consent_status"), "{names:?}");
        // Notifications get no response; unknown methods error.
        assert!(server
            .handle(
                &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
                &mut emit,
                &mut read
            )
            .is_none());
        let unknown = server
            .handle(
                &json!({"jsonrpc": "2.0", "id": 3, "method": "nope"}),
                &mut emit,
                &mut read,
            )
            .unwrap();
        assert_eq!(unknown["error"]["code"], -32601);
    }

    #[test]
    fn deny_mode_refuses_unapproved_app_without_touching_desktop() {
        // Isolated consent store so the test never reads the
        // operator's real decisions.
        let dir = std::env::temp_dir().join(format!("dominion-mcp-test-{}", std::process::id()));
        std::env::set_var(
            "DOMINION_COMPUTER_CONSENT_FILE",
            dir.join("consent.json").display().to_string(),
        );
        let mut server = Server::new(ConsentMode::Deny);
        let (mut emit, mut read) = no_io();
        let response = server
            .handle(
                &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                        "params": {"name": "computer_click",
                                   "arguments": {"x": 1, "y": 1, "app": "미승인앱"}}}),
                &mut emit,
                &mut read,
            )
            .unwrap();
        assert_eq!(response["result"]["isError"], true);
        assert!(response["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("CONSENT_REQUIRED"));
        std::env::remove_var("DOMINION_COMPUTER_CONSENT_FILE");
    }
}
