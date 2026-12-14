//! Spare-phone (공기계) client path.
//!
//! A spare Android phone running an MCP server (e.g. DroidPod-style,
//! accessibility-tree based) becomes a hand the orchestrator can use for
//! apps with no API (KakaoTalk, Danggeun, ...). This module is only the
//! client: it speaks JSON-RPC `tools/call` to the phone's MCP endpoint.
//! No phone code is copied; any server exposing these tool names works:
//! `accessibility_tree`, `tap`, `type_text`, `notification_reply`.
//!
//! Honest states: no endpoint configured -> `not_connected`, never a
//! fake success. Endpoint configured but unreachable -> `unreachable`
//! with the transport error. Tool errors pass through verbatim.
//!
//! Config (env, vault-backed settings can replace later):
//! - `DOMINION_SPARE_PHONE_MCP_URL`   e.g. https://phone.tailnet/mcp
//! - `DOMINION_SPARE_PHONE_MCP_TOKEN` optional bearer token

use axum::{http::StatusCode, response::IntoResponse, Json};
use serde_json::{json, Value};
use std::time::Duration;

fn endpoint() -> Option<String> {
    std::env::var("DOMINION_SPARE_PHONE_MCP_URL")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn token() -> Option<String> {
    std::env::var("DOMINION_SPARE_PHONE_MCP_TOKEN")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

pub async fn status() -> Json<Value> {
    match endpoint() {
        None => Json(json!({
            "connected": false,
            "state": "not_connected",
            "reason": "공기계 MCP 주소가 설정되지 않았다. 공기계에 MCP 서버 앱을 깔고 DOMINION_SPARE_PHONE_MCP_URL 을 설정해라.",
            "tools": ["accessibility_tree", "tap", "type_text", "notification_reply"],
        })),
        Some(url) => {
            // Probe with tools/list; report reachability honestly.
            match rpc(&url, "tools/list", json!({})).await {
                Ok(result) => Json(json!({
                    "connected": true,
                    "state": "connected",
                    "endpoint": url,
                    "server_tools": result.get("tools").cloned().unwrap_or(json!([])),
                })),
                Err(error) => Json(json!({
                    "connected": false,
                    "state": "unreachable",
                    "endpoint": url,
                    "error": error,
                })),
            }
        }
    }
}

async fn rpc(url: &str, method: &str, params: Value) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    let mut request = client
        .post(url)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}));
    if let Some(token) = token() {
        request = request.bearer_auth(token);
    }
    let response = request.send().await.map_err(|e| e.to_string())?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("HTTP {status}: {}", text.chars().take(300).collect::<String>()));
    }
    // Streamable HTTP may answer as SSE; take the last data: line.
    let payload = text
        .lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .last()
        .map(|line| line.trim().to_string())
        .unwrap_or(text);
    let value: Value = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
    if let Some(error) = value.get("error") {
        return Err(error.to_string());
    }
    Ok(value.get("result").cloned().unwrap_or(json!({})))
}

async fn call_tool(tool: &str, arguments: Value) -> impl IntoResponse {
    let Some(url) = endpoint() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({
                "ok": false,
                "state": "not_connected",
                "reason": "공기계가 연결되지 않았다.",
            })),
        );
    };
    match rpc(&url, "tools/call", json!({"name": tool, "arguments": arguments})).await {
        Ok(result) => (StatusCode::OK, Json(json!({"ok": true, "result": result}))),
        Err(error) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({"ok": false, "state": "unreachable", "error": error})),
        ),
    }
}

/// Read the phone's accessibility tree (text structure, not a screenshot).
pub async fn tree() -> impl IntoResponse {
    call_tool("accessibility_tree", json!({})).await
}

/// Tap at coordinates or on a node id from the tree.
pub async fn tap(Json(body): Json<Value>) -> impl IntoResponse {
    call_tool("tap", body).await
}

/// Type text into the focused field.
pub async fn type_text(Json(body): Json<Value>) -> impl IntoResponse {
    call_tool("type_text", body).await
}

/// Reply to a notification without opening the app (screen-off KakaoTalk).
pub async fn notification_reply(Json(body): Json<Value>) -> impl IntoResponse {
    call_tool("notification_reply", body).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unconfigured_endpoint_is_honest() {
        // No env in test process by default; if set externally, skip.
        if std::env::var("DOMINION_SPARE_PHONE_MCP_URL").is_ok() {
            return;
        }
        assert!(endpoint().is_none());
    }
}
