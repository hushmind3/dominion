//! Native Rust chat engine: shared request contract and stable public entry points.
pub(crate) mod approval;
mod budget;
mod codex_ws;
#[path = "../../addons/knowledge/chat_context.rs"]
mod context;
mod context_engine;
mod continuity;
pub(crate) mod hybrid_retrieval;
#[path = "../../addons/integrations/chat_room_context.rs"]
mod room_context;
mod web_research;

pub(crate) fn estimate_text_tokens(text:&str)->u64 {room_context::estimate(text) as u64}
mod evidence;
pub(crate) mod harness_prompts;
pub(crate) use evidence::prepare_owner_action;
mod protocol;
mod provider;
mod runtime;
#[cfg(test)]
mod tests;
mod transport;

pub use protocol::parse_text_tool_calls;
pub use runtime::{run_room_turn, run_turn, run_turn_background, run_turn_resume};
pub(crate) use context::paired_device_context;
pub(crate) use transport::run_with_http_epoch;

/// Cancel approvals bound to a session that is being archived/reset.
pub(crate) fn close_session_approvals(state: &crate::state::AppState, session_id: &str) {
    approval::close_pending_approvals(state, session_id);
}

/// Static prompt preview for the room settings UI.
pub(crate) fn system_prompt_preview(
    state: &crate::state::AppState,
    room_id: &str,
    agent_id: Option<&str>,
) -> Result<serde_json::Value, String> {
    let tools = state
        .store
        .get(crate::kinds::room::ROOM, room_id)
        .and_then(|room| room["toolsEnabled"].as_bool())
        .unwrap_or(true);
    room_context::preview(state, room_id, agent_id, tools)
}

/// Read-only preview of the same private-chat prompt compiler used by
/// ordinary turns. No fake inference, history writes, or remote model calls.
/// Retrieved context is a separate message, not part of the system role.
pub(crate) fn private_system_prompt_preview(
    state: &crate::state::AppState,
    session_id: Option<&str>,
    agent_id: Option<&str>,
    input: &str,
    tools_enabled: bool,
    korean_reasoning: bool,
) -> Result<Value, String> {
    if let Some(id) = session_id {
        let session = state.store.get(crate::kinds::session::SESSION, id)
            .ok_or("선택한 대화를 찾을 수 없습니다.")?;
        if session[crate::fields::identity::ROOM_ID].is_string() {
            return Err("그룹 대화의 시스템 프롬프트는 그룹 화면에서 확인하세요.".into());
        }
    }
    let agent = match agent_id {
        Some(id) => Some(state.store.get(crate::kinds::agent::AGENT, id)
            .ok_or("선택한 에이전트를 찾을 수 없습니다.")?),
        None => None,
    };
    let request = TurnRequest::from_value(&serde_json::json!({
        "input":input,
        "sessionId":session_id,
        "agentId":agent_id,
        "directChat":agent_id.is_none(),
        "toolsEnabled":tools_enabled,
        "toolsExecutionEnabled":tools_enabled,
        "reasoningLanguage":if korean_reasoning{"ko"}else{"original"}
    }))?;
    let session = session_id.unwrap_or("prompt-preview:private");
    let compiled = context::system_prompt_with_manifest_at(
        state,&request,session,&request.input,None,None
    );
    let owner = state.store.get(crate::kinds::infrastructure::ASSISTANT_SETTINGS,"global")
        .unwrap_or_else(||serde_json::json!({"id":"global","instructions":"","enabled":true}));
    let own_override=if let Some(agent)=agent.as_ref(){
        agent["systemPromptOverride"].as_str()
    }else{owner["systemPromptOverride"].as_str()};
    let effective_scope=if agent.as_ref().and_then(|a|a["systemPromptOverride"].as_str()).is_some(){
        Some("agent")
    }else if owner["systemPromptOverride"].is_string(){Some("global")}else{None};
    let prompt_tokens = room_context::estimate(&compiled.prompt);
    let context_tokens = room_context::estimate(&compiled.dynamic_context);
    Ok(serde_json::json!({
        "systemPrompt":compiled.prompt,
        "dynamicContext":compiled.dynamic_context,
        "systemChars":compiled.prompt.chars().count(),
        "systemTokensEstimated":prompt_tokens,
        "contextChars":compiled.dynamic_context.chars().count(),
        "contextTokensEstimated":context_tokens,
        "agentId":agent_id,
        "agentName":agent.as_ref().and_then(|a|a["name"].as_str()),
        "agentInstructions":agent.as_ref().and_then(|a|a["systemPrompt"].as_str()).unwrap_or(""),
        "ownerInstructions":owner["instructions"],
        "ownerEnabled":owner["enabled"] != false,
        "ownOverrideActive":own_override.is_some(),
        "ownOverrideText":own_override,
        "effectiveOverrideScope":effective_scope,
        "sessionId":session_id,
        "sampleInput":request.input,
        "toolsEnabled":tools_enabled,
        "reasoningLanguage":if korean_reasoning{"ko"}else{"original"},
        "scope":"private-chat",
        "note":"현재 코드를 통한 일반 채팅 프롬프트 조립 미리보기입니다. 직접 편집한 전체 프롬프트는 일반 채팅에서 기본 시스템 지침을 대체합니다. 도구 스키마·실제 이전 대화·캐시 상태는 별도입니다."
    }))
}

/// Clean up old durable approvals at startup and in the maintenance loop.
pub(crate) fn expire_stale_approvals(state: &crate::state::AppState) -> usize {
    approval::expire_stale_approvals(state)
}
use serde_json::Value;

pub(crate) use provider::summarize_context;
pub(crate) fn estimate_context(text: &str) -> usize { room_context::estimate(text) }
use std::time::Duration;

const MAX_ROUNDS: usize = 8;

const MAX_TOOL_CALLS: usize = 40;

/// Default allowance for new work beyond the initial input; not a billing cap.
pub(crate) const MAX_TOKENS: u64 = 64_000;

const MAX_ELAPSED: Duration = Duration::from_secs(600);

/// Per-turn wall-clock allowance. Ordinary chat keeps the 10-minute default;
/// autonomous sessions (secretary-style background work) may raise it up to
/// eight hours through the session record's `autoElapsedSeconds`. The floor
/// is one minute so a typo cannot produce an instantly-killed turn, and the
/// ceiling bounds a runaway agent even if the operator is away. Token
/// budgets (MAX_TOKENS, execution budget ledger) still apply independently.
pub(crate) fn elapsed_limit_for(session: &Value) -> Duration {
    session["autoElapsedSeconds"]
        .as_u64()
        .map(|seconds| Duration::from_secs(seconds.clamp(60, 28_800)))
        .unwrap_or(MAX_ELAPSED)
}


// One logical turn: a user prompt, optional agent/provider/model overrides.
// Workflows, rooms and the chat UI all go through this.

#[derive(Clone, Debug)]
pub struct TurnRequest {
    pub session_id: Option<String>,
    /// Optional client-generated idempotency key, scoped to one private session.
    pub client_turn_id: Option<String>,
    pub input: String,
    pub attachment_ids: Vec<String>,
    pub agent_id: Option<String>,
    /// Explicit model-only conversation: no agent binding, tool execution or learning.
    pub direct_chat: bool,
    /// Automatic conversation keeps a lazy capability gateway available.
    pub auto_mode: bool,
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
    /// Use a small conversational prompt without disabling available tools.
    pub(crate) fn lightweight_context(&self) -> bool {
        self.direct_chat || (self.auto_mode
            && !dominion_algorithms::tool_selection::private_tool_request(&self.input))
    }

    /// Cross-session recall is lazy for the automatic owner assistant.
    /// Current transcript, compaction and standing owner preferences remain core.
    pub(crate) fn optional_recall(&self, query: &str, delegated:bool) -> bool {
        let compact=query.to_lowercase().split_whitespace().collect::<String>();
        let explicit=["기억","지난","예전","이전대화","전에말","스킬","skill","remember","memory_search"]
            .iter().any(|term|compact.contains(term));
        explicit || !(delegated || self.lightweight_context() || (self.auto_mode && self.agent_id.is_none()))
    }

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
        // Lexical hints select schemas; they cannot revoke an automatic
        // request's capabilities. Unfamiliar wording is decided by the model.
        let selected = value["agentId"].as_str().is_some_and(|id| !id.is_empty());
        let auto_mode = value["interactionMode"] == "auto"
            || (selected && value["interactionMode"] == "agent");
        let automatic_chat = auto_mode
            && (value["toolsEnabled"] == false || value["toolsExecutionEnabled"] == false
                || context_engine::is_social_turn(&text));
        let direct_chat = value.get("directChat").and_then(Value::as_bool).unwrap_or(false)
            || (automatic_chat && !selected);
        let allow_actions = !direct_chat && !automatic_chat;
        let string = |key: &str| {
            value
                .get(key)
                .and_then(|item| item.as_str())
                .filter(|item| !item.is_empty())
                .map(str::to_string)
        };
        let client_turn_id = match string("clientTurnId") {
            Some(id) => Some(uuid::Uuid::parse_str(&id)
                .map_err(|_|"clientTurnId는 유효한 UUID여야 합니다.")?
                .to_string()),
            None => None,
        };
        Ok(Self {
            session_id: string("sessionId"),
            client_turn_id,
            input: text,
            attachment_ids,
            agent_id: if direct_chat { None } else { string("agentId") },
            direct_chat,
            auto_mode,
            provider_id: string("providerId"),
            model: string("model"),
            tools_enabled: allow_actions && value
                .get("toolsEnabled")
                .and_then(|item| item.as_bool())
                .unwrap_or(true),
            tools_execution_enabled: allow_actions && value
                .get("toolsExecutionEnabled")
                .and_then(|item| item.as_bool())
                .unwrap_or(true),
            thinking: value.get("thinking").and_then(|item| item.as_bool()),
            reasoning_effort: match string("reasoningEffort") {
                Some(effort) if crate::engine::reasoning::valid_effort(&effort) =>
                {
                    Some(effort)
                }
                Some(_) => {
                    return Err(
                        "추론 강도 값이 올바르지 않습니다.".into(),
                    )
                }
                None => None,
            },
            reasoning_language: string("reasoningLanguage"),
            auto_learning: allow_actions && value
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
    finish_reason: Option<String>,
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
    /// Logical non-streaming helper calls; retries are separately receipted.
    auxiliary_calls: u32,
    tool_calls: u32,
    iterations: u32,
    tokens: u64,
    first_token_ms: Option<u64>,
    model_elapsed_ms: u64,
    tool_elapsed_ms: u64,
    context_elapsed_ms: u64,
}


#[cfg(test)]
mod private_prompt_preview_tests {
    use super::*;
    use crate::{config::Config,db::Store,state::AppState,vault::Vault};
    use serde_json::json;

    fn fixture() -> AppState {
        let dir=std::env::temp_dir().join(format!("dominion-prompt-preview-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config=Config{port:0,data_dir:dir.clone(),web_dir:dir.join("web"),workspace:dir};
        AppState::new(
            config.clone(),Store::open(&config.db_path()).unwrap(),
            Vault::open(&config.key_path())
        )
    }

    #[test]
    fn private_preview_uses_real_owner_and_agent_instruction_compiler_without_writing_history(){
        let state=fixture();
        state.store.put(crate::kinds::session::SESSION,&json!({"id":"private:preview"})).unwrap();
        state.store.put(crate::kinds::agent::AGENT,&json!({
            "id":"worker","name":"검토자","systemPrompt":"TEST_AGENT_PROMPT_256"
        })).unwrap();
        state.store.put(crate::kinds::infrastructure::ASSISTANT_SETTINGS,&json!({
            "id":"global","enabled":true,"instructions":"TEST_OWNER_RULE_384"
        })).unwrap();
        let preview=private_system_prompt_preview(
            &state,Some("private:preview"),Some("worker"),
            "코드 확인",false,true
        ).unwrap();
        let content=preview["systemPrompt"].as_str().unwrap();
        assert!(content.contains("개인 AI 비서"));
        assert!(content.contains("TEST_AGENT_PROMPT_256"));
        assert!(content.contains("TEST_OWNER_RULE_384"));
        assert!(content.contains("도구가 비활성화"));
        assert_eq!(preview["scope"],"private-chat");
        assert!(preview["systemTokensEstimated"].as_u64().is_some());
        assert!(state.store.messages("private:preview").is_empty(),
            "preview must not add a user or assistant message");
        assert!(state.store.all(crate::kinds::execution::EXECUTION).is_empty(),
            "preview must not run or bill a model");
    }

    #[test]
    fn full_prompt_editor_overrides_all_builtin_private_text_including_empty() {
        let state=fixture();
        state.store.put(crate::kinds::agent::AGENT,&json!({
            "id":"worker","name":"worker","systemPrompt":"OLD_PERSONA",
            "systemPromptOverride":"단 1줄만 출력하세요."
        })).unwrap();
        state.store.put(crate::kinds::infrastructure::ASSISTANT_SETTINGS,&json!({
            "id":"global","enabled":true,"instructions":"OLD_OWNER_RULE",
            "systemPromptOverride":"SHARED_CUSTOM"
        })).unwrap();
        let edited=private_system_prompt_preview(
            &state,None,Some("worker"),"코드 작성",true,true
        ).unwrap();
        assert_eq!(edited["systemPrompt"],"단 1줄만 출력하세요.");
        assert_eq!(edited["ownOverrideActive"],true);
        assert_eq!(edited["effectiveOverrideScope"],"agent");
        let fallback=private_system_prompt_preview(&state,None,None,"코드 작성",true,true).unwrap();
        assert_eq!(fallback["systemPrompt"],"SHARED_CUSTOM");
        let mut worker=state.store.get(crate::kinds::agent::AGENT,"worker").unwrap();
        worker["systemPromptOverride"]=json!("");
        state.store.put(crate::kinds::agent::AGENT,&worker).unwrap();
        let empty=private_system_prompt_preview(&state,None,Some("worker"),"코드 작성",true,true).unwrap();
        assert_eq!(empty["systemPrompt"],"");
        assert_eq!(empty["systemTokensEstimated"],0);
        worker.as_object_mut().unwrap().remove("systemPromptOverride");
        state.store.put(crate::kinds::agent::AGENT,&worker).unwrap();
        let inherited=private_system_prompt_preview(&state,None,Some("worker"),"코드 작성",true,true).unwrap();
        assert_eq!(inherited["systemPrompt"],"SHARED_CUSTOM");
    }

    #[test]
    fn private_preview_respects_owner_opt_out_and_refuses_room_scope() {
        let state=fixture();
        state.store.put(crate::kinds::agent::AGENT,&json!({"id":"worker","name":"worker"})).unwrap();
        state.store.put(crate::kinds::infrastructure::ASSISTANT_SETTINGS,&json!({
            "id":"global","enabled":false,"instructions":"HIDDEN_DISABLED_OWNER_PROMPT"
        })).unwrap();
        let preview=private_system_prompt_preview(
            &state,None,Some("worker"),"설명",false,false
        ).unwrap();
        assert!(!preview["systemPrompt"].as_str().unwrap()
            .contains("HIDDEN_DISABLED_OWNER_PROMPT"));
        state.store.put(crate::kinds::session::SESSION,&json!({"id":"group-room","roomId":"room-1"})).unwrap();
        let error=private_system_prompt_preview(
            &state,Some("group-room"),Some("worker"),"설명",true,false
        ).unwrap_err();
        assert!(error.contains("그룹"));
    }
}

#[cfg(test)]
mod direct_chat_request_tests {
    use super::TurnRequest;
    use serde_json::json;

    #[test]
    fn direct_chat_never_inherits_agent_tools_or_auto_learning() {
        let request = TurnRequest::from_value(&json!({
            "input":"안녕하세요","agentId":"existing-agent","directChat":true,
            "toolsEnabled":true,"toolsExecutionEnabled":true,"autoLearning":true,
        })).unwrap();
        assert!(request.direct_chat);
        assert_eq!(request.agent_id, None);
        assert!(!request.tools_enabled);
        assert!(!request.tools_execution_enabled);
        assert!(!request.auto_learning);
    }

    #[test]
    fn automatic_mode_keeps_unknown_intents_capable_and_preserves_explicit_boundaries() {
        for (input, work) in [("안녕하세요",false),("검색 엔진 원리를 설명해줘",true),
            ("같은 대화에서 이어서 답해줘",true),("그럼 빨리해",true),("여기 뭐 들어있어? 직접 보고 알려줄래?",true),
            ("이 스킬 유명하더라 깔아봐라",true),("Rust 공식 홈페이지 검색해서 알려줘",true)] {
            let request=TurnRequest::from_value(&json!({"input":input,"interactionMode":"auto"})).unwrap();
            assert_eq!(request.tools_execution_enabled,work,"{input}");
            assert_eq!(request.direct_chat,!work,"{input}");
        }
        for extra in [json!({"directChat":true}),json!({"toolsEnabled":false}),json!({"toolsExecutionEnabled":false})] {
            let mut value=json!({"input":"파일을 수정해","interactionMode":"auto"});
            value.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            assert!(!TurnRequest::from_value(&value).unwrap().tools_execution_enabled);
        }
    }

    #[test]
    fn client_turn_ids_are_optional_validated_uuids() {
        let request=TurnRequest::from_value(&json!({
            "input":"다시 시도","clientTurnId":"00000000-0000-4000-8000-000000000042"
        })).unwrap();
        assert_eq!(request.client_turn_id.as_deref(),
            Some("00000000-0000-4000-8000-000000000042"));
        assert!(TurnRequest::from_value(&json!({
            "input":"다시 시도","clientTurnId":"invalid-turn-id"
        })).is_err());
        let legacy=TurnRequest::from_value(&json!({"input":"레거시"})).unwrap();
        assert!(legacy.client_turn_id.is_none());
    }

    #[test]
    fn a_tool_free_turn_keeps_the_selected_assistant_without_enabling_actions() {
        for mode in ["agent", "auto"] {
            for (input, tools) in [("안녕하세요", true), ("지난 목표는?", false)] {
                let request = TurnRequest::from_value(&json!({
                    "input":input, "agentId":"personal", "interactionMode":mode,
                    "toolsEnabled":tools, "toolsExecutionEnabled":true, "autoLearning":true
                })).unwrap();
                assert_eq!(request.agent_id.as_deref(), Some("personal"));
                assert!(!request.direct_chat && !request.tools_enabled);
                assert!(!request.tools_execution_enabled && !request.auto_learning);
            }
        }
    }

    #[test]
    fn existing_agent_requests_remain_unchanged() {
        let request = TurnRequest::from_value(&json!({
            "input":"작업해","agentId":"existing-agent","toolsEnabled":true,
        })).unwrap();
        assert!(!request.direct_chat);
        assert_eq!(request.agent_id.as_deref(), Some("existing-agent"));
        assert!(request.tools_enabled);
    }
}


#[cfg(test)]
mod delegated_recall_tests {
    use super::*;
    #[test]
    fn self_contained_workers_skip_optional_recall_but_can_request_it(){
        let worker=TurnRequest::from_value(&serde_json::json!({"input":"README.md만 읽고 목적 한 문장을 답해","agentId":"reader"})).unwrap();
        assert!(worker.optional_recall(&worker.input,false),"ordinary agent recall remains available");
        assert!(!worker.optional_recall(&worker.input,true),"self-contained delegation must not replay old memories");
        assert!(worker.optional_recall("지난 결정의 기억을 찾아",true));
        assert!(worker.optional_recall("관련 스킬을 읽어",true));
    }
}

#[cfg(test)]
mod elapsed_limit_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ordinary_sessions_keep_the_ten_minute_default() {
        assert_eq!(elapsed_limit_for(&json!({})), MAX_ELAPSED);
        assert_eq!(elapsed_limit_for(&json!({"autoElapsedSeconds":"fast"})), MAX_ELAPSED);
        assert_eq!(elapsed_limit_for(&json!({"autoElapsedSeconds":null})), MAX_ELAPSED);
    }

    #[test]
    fn autonomous_sessions_raise_the_allowance_within_bounds() {
        let raised = elapsed_limit_for(&json!({"autoElapsedSeconds":7200}));
        assert_eq!(raised, std::time::Duration::from_secs(7200));
        // Below the floor and above the ceiling both clamp, so a typo can
        // never produce an instantly-killed or an unbounded turn.
        assert_eq!(elapsed_limit_for(&json!({"autoElapsedSeconds":1})), std::time::Duration::from_secs(60));
        assert_eq!(elapsed_limit_for(&json!({"autoElapsedSeconds":999_999})), std::time::Duration::from_secs(28_800));
    }
}
