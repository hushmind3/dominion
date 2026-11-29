//! Session creation, titles, budgets and tool statistics.
use super::*;

pub(super) fn mark_budget_exhausted(state: &AppState, execution_id: &str) {
    if let Some(mut execution) = state.store.get("execution", execution_id) {
        execution["budgetExhausted"] = json!(true);
        state.store.put("execution", &execution);
    }
}

pub(super) fn retitle_if_placeholder(state: &AppState, session: &Value, text: &str) {
    let title = session
        .get("title")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim();
    if !title.is_empty() && title != "새 대화" {
        return;
    }
    let mut updated = session.clone();
    updated["title"] = json!(text.chars().take(40).collect::<String>());
    if let Some(saved) = state.store.put("session", &updated) {
        state.bus.record("session", &saved);
    }
}

pub(super) fn ensure_session(state: &AppState, request: &TurnRequest) -> Result<Value, String> {
    if let Some(id) = &request.session_id {
        if let Some(session) = state.store.get("session", id) {
            return Ok(session);
        }
        return Err("세션을 찾을 수 없습니다.".into());
    }
    let title = request.input.chars().take(40).collect::<String>();
    let session = state.store.put(
        "session",
        &json!({
            "title": title,
            "agentId": request.agent_id,
            "providerId": request.provider_id,
            "model": request.model,
        }),
    );
    session.ok_or_else(|| "세션을 만들 수 없습니다.".to_string())
}

pub(super) fn record_tool_stat(
    state: &AppState,
    session_id: &str,
    agent_id: Option<&str>,
    name: &str,
    ok: bool,
) {
    let Some(stat) = state.store.increment_counters(
        "tool_stat",
        name,
        &["attempts", if ok { "successes" } else { "failures" }],
    ) else {
        return;
    };
    let attempts = stat["attempts"].as_u64().unwrap_or(0);
    let failures = stat["failures"].as_u64().unwrap_or(0);
    if attempts >= 3 && failures * 2 >= attempts {
        let scope =
            crate::engine::memory::MemoryScope::for_session(&state.store, session_id, agent_id);
        let text = format!(
            "{name} 도구의 실패가 반복됩니다. 가능하면 다른 도구를 먼저 사용하고, 사용할 때는 인자를 단순화하세요."
        );
        let _ = crate::engine::improve::propose(
            state,
            &scope,
            "tool_policy",
            &text,
            "도구별 성공/실패 통계에서 반복 실패를 확인했습니다.",
            &[format!("tool-stat:{name}")],
            Some(name),
            "shared",
        );
    }
}
