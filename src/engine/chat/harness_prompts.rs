//! Editable model-facing prompts. Tool authority and execution policy remain
//! enforced by Rust regardless of these natural-language instructions.
use crate::state::AppState;
use serde_json::{json, Value};

#[derive(Clone, Copy)]
pub(crate) struct PromptSpec {
    pub id: &'static str,
    pub category: &'static str,
    pub title: &'static str,
    pub location: &'static str,
    pub default: &'static str,
    pub required: &'static [&'static str],
}

pub(crate) const SPECS: &[PromptSpec] = &[
    PromptSpec { id: "identity.chat", category: "대화", title: "일반 대화 정체성", location: "chat_context.rs", default: "당신은 DOMINION 대화형 AI입니다. 사용자 질문에 직접 답하고 자연스럽게 대화를 이어가십시오.", required: &[] },
    PromptSpec { id: "identity.agent", category: "에이전트", title: "에이전트 정체성", location: "context.rs", default: "DOMINION 지속 에이전트. 정체성과 개인 경험은 에이전트 ID에 속하며 대화 장소가 바뀌어도 유지한다. 실제 권한과 도구는 현재 실행 경계에 따른다.", required: &[] },
    PromptSpec { id: "agent.general", category: "에이전트", title: "작업 에이전트 역할", location: "context.rs", default: "당신은 Rust 엔진에서 동작하는 에이전트형 AI 작업 공간 DOMINION입니다. 사용자가 다른 언어로 쓰지 않는 한 한국어로 답하십시오.", required: &[] },
    PromptSpec { id: "agent.tools", category: "에이전트", title: "도구 사용·결과 보고", location: "context.rs", default: "작업에 필요하면 사용 가능한 도구를 사용하십시오. 도구 결과를 정확히 보고하십시오.", required: &[] },
    PromptSpec { id: "chat.no_tools", category: "대화", title: "도구 비활성 안내", location: "context.rs", default: "이번 턴에는 도구가 비활성화되어 있습니다. 일반 대화에서는 도구와 외부 작업을 실행하지 않습니다. 외부 작업을 수행했다고 말하지 마십시오.", required: &[] },
    PromptSpec { id: "chat.direct_no_tools", category: "대화", title: "직접 대화 무도구 안내", location: "chat_context.rs", default: "사용자가 다른 언어로 쓰지 않는 한 한국어로 답하십시오. 일반 대화에서는 도구와 외부 작업을 실행하지 않습니다. 실제로 수행하지 않은 행동을 완료했다고 말하지 마십시오.", required: &[] },
    PromptSpec { id: "agent.plan", category: "실행", title: "사전 계획 담당", location: "runtime/planning.rs", default: "You are the planner of a computer-use agent. Produce a short ordered plan (max 5 steps) in Korean. Include how to verify the result. Do not claim work was done.", required: &[] },
    PromptSpec { id: "compat.tool_header", category: "로컬 모델", title: "텍스트 도구 프로토콜", location: "protocol.rs", default: "You cannot use native function calling. To call a tool, output exactly one line:\n<tool_call>{\"name\":\"tool_name\",\"arguments\":{...}}</tool_call>\nAvailable tools:", required: &[] },
    PromptSpec { id: "agent.decomposition", category: "실행", title: "작업 분해", location: "runtime/turn.rs", default: "실행할 하위 작업 목록:\n{subtasks}", required: &["subtasks"] },
    PromptSpec { id: "agent.procedure_retry", category: "실행", title: "절차 재시도", location: "runtime/turn.rs", default: "다음 절차 위반을 해결하고 계속하십시오: {violations}", required: &["violations"] },
    PromptSpec { id: "agent.acceptance_retry", category: "실행", title: "완료 조건 재시도", location: "runtime/turn.rs", default: "미충족 조건: {gaps}\n{guidance}", required: &["gaps", "guidance"] },
    PromptSpec { id: "agent.procedure_observation", category: "실행", title: "절차 오류 안내", location: "runtime/turn.rs", default: "도구 실행 오류: {error}", required: &["error"] },
    PromptSpec { id: "agent.adaptation_result", category: "실행", title: "도구 적응 결과", location: "runtime/turn.rs", default: "대체 도구 {tool} ({id}) 결과: {result}\n검증: {certificate}\n진단: {probes}\n가설: {hypotheses}", required: &["id", "tool", "result", "certificate", "probes", "hypotheses"] },
    PromptSpec { id: "agent.adaptation_error", category: "실행", title: "도구 적응 오류", location: "runtime/turn.rs", default: "도구 대체 실행 실패: {error}", required: &["error"] },
    PromptSpec { id: "compat.tool_example", category: "로컬 모델", title: "도구 호출 예시", location: "protocol.rs", default: "Example: <tool_call>{\"name\":\"workspace_read\",\"arguments\":{\"path\":\"a.txt\"}}</tool_call>", required: &[] },
];

pub(crate) fn spec(id: &str) -> Option<&'static PromptSpec> { SPECS.iter().find(|item| item.id == id) }
pub(crate) fn revision(state: &AppState, id: &str) -> String {
    state.store.get("harness_prompt_override", id)
        .and_then(|row| row["revision"].as_str().map(str::to_owned))
        .unwrap_or_else(|| "builtin".to_owned())
}
pub(crate) fn effective(state: &AppState, id: &str) -> String {
    let default = spec(id).map(|item| item.default).unwrap_or("");
    state.store.get("harness_prompt_override", id)
        .and_then(|row| row["text"].as_str().map(str::to_owned))
        .unwrap_or_else(|| default.to_owned())
}
pub(crate) fn validate(spec: &PromptSpec, text: &str) -> Result<(), String> {
    if text.chars().count() > 12_000 { return Err("실행 지침은 항목당 12,000자 이하여야 합니다.".into()); }
    for key in spec.required {
        if !text.contains(&format!("{{{key}}}")) { return Err(format!("실제 실행 데이터를 넣을 {{{key}}} 자리표시자가 필요합니다.")); }
    }
    Ok(())
}
pub(crate) fn render(state: &AppState, id: &str, vars: &[(&str, &str)]) -> String {
    let mut text = effective(state, id);
    for (key, value) in vars {
        text = text.replace(&format!("{{{key}}}"), value);
    }
    text
}

pub(crate) fn catalog(state: &AppState) -> Value {
    json!({"items":SPECS.iter().map(|item| {
        let row=state.store.get("harness_prompt_override",item.id);
        json!({"id":item.id,"category":item.category,"title":item.title,"location":item.location,
            "default":item.default,"text":row.as_ref().and_then(|v|v["text"].as_str()).unwrap_or(item.default),
            "customized":row.as_ref().and_then(|v|v["revision"].as_str()).is_some_and(|rev|rev!="builtin"),"revision":row.as_ref().and_then(|v|v["revision"].as_str()).unwrap_or("builtin"),
            "required":item.required})
    }).collect::<Vec<_>>(),"scope":"execution-harness","runtimeGuardsEditable":false})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prompt_catalog_ids_are_unique_and_defaults_validate() {
        let mut ids=std::collections::HashSet::new();
        for item in SPECS { assert!(ids.insert(item.id)); validate(item,item.default).unwrap(); }
    }
}
