//! Native Rust chat engine: shared request contract and stable public entry points.
mod approval;
mod budget;
mod codex_ws;
mod context;
mod continuity;
pub(crate) mod hybrid_retrieval;
pub(crate) mod harness_prompts;
mod kernel_bridge;
mod plain_context;
pub(crate) mod harness_prompts;
mod room_context;

pub(crate) fn estimate_text_tokens(text: &str) -> u64 {
    room_context::estimate(text) as u64
}

/// Native SDK shares the persistent GUI-visible approval gate.
/// The model cannot grant itself write or shell permissions.
pub(crate) async fn approve_native_tool(
    state: &crate::state::AppState,
    session_id: &str,
    name: &str,
    args: &serde_json::Value,
    run_id: &str,
    operation_id: &str,
) -> bool {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let drain = tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let approved = approval::request_approval(
        state,
        &tx,
        session_id,
        name,
        args,
        run_id,
        operation_id,
        None,
    )
    .await;
    drop(tx);
    let _ = drain.await;
    approved
}

mod evidence;
pub(crate) use evidence::prepare_owner_action;
mod protocol;
mod provider;
mod runtime;
#[cfg(test)]
mod tests;
mod transport;

pub use protocol::parse_text_tool_calls;
pub use runtime::{run_room_turn, run_turn, run_turn_background, run_turn_plain, run_turn_resume};

/// The coordinator owns the fixture and assertions. Only aliases to the real
/// runtime functions cross this boundary; candidate-owned test helpers cannot
/// manufacture the oracle's observations.
#[cfg(test)]
pub(crate) mod context_oracle {
    pub(crate) use super::continuity::{commit, commit_projection, dependencies, prepare, project};
    pub(crate) use super::provider::select_provider;
    pub(crate) use super::room_context::compile;
}

/// Cancel approvals bound to a session that is being archived/reset.
pub(crate) fn close_session_approvals(state: &crate::state::AppState, session_id: &str) {
    approval::close_pending_approvals(state, session_id);
}

/// Static prompt preview for the private-chat prompt editor. No model call,
/// no persisted turn.
pub fn private_system_prompt_preview(
    state: &crate::state::AppState,
    session_id: Option<&str>,
    agent_id: Option<&str>,
    input: &str,
    tools_enabled: bool,
    korean_reasoning: bool,
) -> Result<serde_json::Value, String> {
    let agent = match agent_id {
        Some(id) => Some(
            state
                .store
                .get("agent", id)
                .ok_or("선택한 도우미를 찾을 수 없습니다.")?,
        ),
        None => None,
    };
    let request = TurnRequest::from_value(&serde_json::json!({
        "input": input,
        "sessionId": session_id,
        "agentId": agent_id,
        "toolsEnabled": tools_enabled,
        "toolsExecutionEnabled": tools_enabled,
        "reasoningLanguage": if korean_reasoning { "ko" } else { "original" }
    }))?;
    let session = session_id.unwrap_or("prompt-preview:private");
    let (prompt, dynamic_context) = if agent_id.is_none() {
        let compiled = plain_context::compile(state, &request, session);
        (compiled.prompt, compiled.dynamic_context)
    } else {
        let compiled =
            context::system_prompt_with_manifest_at(state, &request, session, input, None, None);
        (compiled.prompt, compiled.dynamic_context)
    };
    let owner = state
        .store
        .get("assistant_settings", "global")
        .unwrap_or_else(|| serde_json::json!({"id":"global","instructions":"","enabled":true}));
    let agent_override = agent
        .as_ref()
        .and_then(|a| a["systemPromptOverride"].as_str());
    let owner_override = owner["systemPromptOverride"].as_str();
    let own_override = agent_override.or(owner_override);
    let scope = if agent_override.is_some() {
        Some("agent")
    } else if owner_override.is_some() {
        Some("global")
    } else {
        None
    };
    Ok(serde_json::json!({
        "systemPrompt": prompt,
        "dynamicContext": dynamic_context,
        "systemChars": prompt.chars().count(),
        "systemTokensEstimated": room_context::estimate(&prompt),
        "contextChars": dynamic_context.chars().count(),
        "contextTokensEstimated": room_context::estimate(&dynamic_context),
        "mode": if agent_id.is_some() {"agent"} else {"chat"},
        "agentId": agent_id,
        "agentName": agent.as_ref().and_then(|a| a["name"].as_str()),
        "ownerEnabled": owner["enabled"] != false,
        "sampleInput": input,
        "sessionId": session_id,
        "ownOverrideActive": own_override.is_some(),
        "ownOverrideText": own_override,
        "effectiveOverrideScope": scope
    }))
}

/// Static prompt preview for the room settings UI.
pub(crate) fn system_prompt_preview(
    state: &crate::state::AppState,
    room_id: &str,
    agent_id: Option<&str>,
) -> Result<serde_json::Value, String> {
    let tools = state
        .store
        .get("room", room_id)
        .and_then(|room| room["toolsEnabled"].as_bool())
        .unwrap_or(true);
    room_context::preview(state, room_id, agent_id, tools)
}

/// Clean up old durable approvals at startup and in the maintenance loop.
pub(crate) fn expire_stale_approvals(state: &crate::state::AppState) -> usize {
    approval::expire_stale_approvals(state)
}
use serde_json::Value;
use std::time::Duration;
pub use transport::run;
pub use transport::{run_command, ChatCommand};

const MAX_ROUNDS: usize = 8;

const MAX_TOOL_CALLS: usize = 40;

/// Hard token budget per turn. Usage is read from the provider stream.
const MAX_TOKENS: u64 = 250_000;

const MAX_ELAPSED: Duration = Duration::from_secs(600);

const HISTORY_LIMIT: usize = 40;

// One logical turn: a user prompt, optional agent/provider/model overrides.
// Workflows, rooms and the chat UI all go through this.

#[derive(Clone, Debug)]
pub struct TurnRequest {
    pub session_id: Option<String>,
    pub input: String,
    pub attachment_ids: Vec<String>,
    pub agent_id: Option<String>,
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub tools_enabled: bool,
    /// Explicit overall tool execution permission. `tools_enabled` only
    /// controls whether the model may call tools directly.
    pub tools_execution_enabled: bool,
    pub thinking: Option<bool>,
    pub reasoning_effort: Option<String>,
    pub reasoning_language: Option<String>,
    pub auto_learning: bool,
    pub system_override: Option<String>,
    /// Root task episode this turn attempts. Derived prompts (goal iterations,
    /// room speakers) must attach to an existing root instead of creating a
    /// new owner instruction.
    pub task_id: Option<String>,
    pub parent_task_id: Option<String>,
    /// Frozen contract revision the caller believes it is executing.
    pub task_revision: Option<String>,
    /// `parent` means the parent lifecycle owns final verification (a goal
    /// reviewer). The child still runs deterministic checks and records
    /// evidence, but does not call a second semantic reviewer.
    pub verification_owner: Option<String>,
}

impl TurnRequest {
    pub fn effective_reasoning_language(&self) -> Option<&str> {
        match self.reasoning_language.as_deref() {
            Some("original") => None,
            None | Some("auto") => self.input.chars()
                .any(|ch| matches!(ch, '\u{AC00}'..='\u{D7A3}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}'))
                .then_some("ko"),
            language => language,
        }
    }

    pub fn from_value(value: &Value) -> Result<Self, String> {
        if !value.is_object() {
            return Err("대화 요청은 객체여야 합니다.".into());
        }
        for (key, max) in [
            ("input", 64_000),
            ("sessionId", 256),
            ("agentId", 256),
            ("providerId", 160),
            ("model", 256),
            ("systemOverride", 32_000),
            ("taskId", 256),
            ("parentTaskId", 256),
            ("taskRevision", 256),
            ("verificationOwner", 32),
            ("reasoningLanguage", 16),
        ] {
            if value.get(key).is_some_and(|item| {
                !item.is_null() && item.as_str().is_none_or(|text| text.chars().count() > max)
            }) {
                return Err(format!("{key}는 {max}자 이내 문자열이어야 합니다."));
            }
        }
        for key in [
            "toolsEnabled",
            "toolsExecutionEnabled",
            "thinking",
            "autoLearning",
        ] {
            if value
                .get(key)
                .is_some_and(|item| !item.is_null() && !item.is_boolean())
            {
                return Err(format!("{key}는 true/false여야 합니다."));
            }
        }
        if value.get("reasoningLanguage").is_some_and(|item| {
            !item.is_null()
                && !matches!(
                    item.as_str(),
                    Some("" | "ko" | "original" | "default" | "auto")
                )
        }) {
            return Err("추론 언어 설정이 올바르지 않습니다.".into());
        }
        crate::engine::reasoning::validate(value)?;
        let text = value
            .get("input")
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let attachment_ids = crate::engine::attachments::ids(&value["attachmentIds"])?;
        if text.is_empty() && attachment_ids.is_empty() {
            return Err("메시지가 비어 있습니다.".into());
        }
        let string = |key: &str| {
            value
                .get(key)
                .and_then(|item| item.as_str())
                .filter(|item| !item.is_empty())
                .map(str::to_string)
        };
        Ok(Self {
            session_id: string("sessionId"),
            input: text,
            attachment_ids,
            agent_id: string("agentId"),
            provider_id: string("providerId"),
            model: string("model"),
            tools_enabled: value
                .get("toolsEnabled")
                .and_then(|item| item.as_bool())
                .unwrap_or(true),
            tools_execution_enabled: value
                .get("toolsExecutionEnabled")
                .and_then(|item| item.as_bool())
                .unwrap_or(true),
            thinking: value.get("thinking").and_then(|item| item.as_bool()),
            reasoning_effort: match string("reasoningEffort") {
                Some(effort) if crate::engine::reasoning::valid_effort(&effort) => Some(effort),
                Some(_) => return Err("추론 강도 값이 올바르지 않습니다.".into()),
                None => None,
            },
            reasoning_language: string("reasoningLanguage").map(|language| {
                if language == "default" {
                    "original".into()
                } else {
                    language
                }
            }),
            // Experience recording and strategy improvement require an
            // Explicit owner opt-in; ordinary chat does not start unattended learning.
            auto_learning: value
                .get("autoLearning")
                .and_then(|item| item.as_bool())
                .unwrap_or(false),
            system_override: string("systemOverride"),
            task_id: string("taskId"),
            parent_task_id: string("parentTaskId"),
            task_revision: string("taskRevision"),
            verification_owner: string("verificationOwner"),
        })
    }
}

#[derive(Clone, Debug, Default)]
struct ToolCall {
    id: String,
    name: String,
    arguments: String,
}

#[derive(Default)]
struct Completion {
    continuity: Option<Value>,
    // Internal working history; never serialized into client message metadata.
    projection: Option<continuity::Projection>,
    content: String,
    reasoning: String,
    tool_calls: Vec<ToolCall>,
    usage: u64,
    prompt_tokens: u64,
    completion_tokens: u64,
    // None means the provider did not report cache usage, not a cache miss.
    cached_prompt_tokens: Option<u64>,
    usage_exact: bool,
    first_delta_ms: Option<u64>,
}

#[derive(Clone, Debug)]
pub(crate) struct ProviderRef {
    id: String,
    name: String,
    base_url: String,
    api_key: String,
    model: String,
    tool_mode: String,
    reasoning_protocol: String,
    local: bool,
    context_tokens: Option<u64>,
    max_output_tokens: Option<u64>,
    requests_per_minute: Option<u64>,
    kind: String,
    account_id: Option<String>,
}

// SSE entry point used by `POST /api/chat`.

#[derive(Default)]
struct Metrics {
    model_calls: u32,
    tool_calls: u32,
    iterations: u32,
    tokens: u64,
    first_token_ms: Option<u64>,
    model_elapsed_ms: u64,
    tool_elapsed_ms: u64,
    context_elapsed_ms: u64,
}
