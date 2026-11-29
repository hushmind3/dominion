//! OpenAI-compatible provider resolution, native thinking controls and HTTP streaming.
use super::{protocol::SseBuffer, protocol, codex_ws, continuity, room_context, Completion, ProviderRef, ToolCall, TurnRequest, MAX_TOOL_CALLS};
use crate::state::AppState;
use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedSender;

#[path = "provider/routing.rs"]
mod routing;
pub(crate) use routing::*;
#[path = "provider/context_budget.rs"]
mod context_budget;
pub(crate) use context_budget::*;
#[path = "provider/openai_http.rs"]
mod openai_http;
pub(crate) use openai_http::*;
#[path = "provider/wire_formats.rs"]
mod wire_formats;
pub(crate) use wire_formats::*;
#[path = "provider/codex_http.rs"]
mod codex_http;
pub(crate) use codex_http::*;
#[path = "provider/anthropic_http.rs"]
mod anthropic_http;
pub(crate) use anthropic_http::*;

#[cfg(test)]
#[path = "provider/tests.rs"]
mod tests;
