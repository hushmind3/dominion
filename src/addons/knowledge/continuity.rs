//! Only durable references travel through the queue. Never replay arbitrary
//! history on startup (in particular, cleared memories must stay cleared).
use crate::{
    engine::{
        extensions::{enabled, Extension},
        memory,
    },
    state::AppState,
};
use serde_json::{json, Value};

const PENDING: &str = "pending_owner_memory";

fn allowed(state: &AppState, session: &str, agent: Option<&str>) -> bool {
    state
        .store
        .get(crate::kinds::session::SESSION, session)
        .is_some_and(|s| {
            s["delegated"] != true
                && !s["roomId"].is_string()
                && !s["channelContext"].is_object()
                && enabled(state, session, agent, Extension::Memory)
        })
}

fn category(input: &str) -> Option<(&'static str, &'static str)> {
    let text = input.trim().to_lowercase();
    if !(5..=400).contains(&text.chars().count())
        || memory::contains_secret(input)
        || [
            "기억하지",
            "저장하지",
            "잊어",
            "don't remember",
            "do not remember",
            "forget ",
        ]
        .iter()
        .any(|m| text.contains(m))
    {
        return None;
    }
    for (path, label, markers) in [
        (
            "GOALS.md",
            "목표",
            &["목표는", "목표:", "목표로", "my goal", "goal:"][..],
        ),
        (
            "GOALS.md",
            "후속 작업",
            &[
                "다음에 이어",
                "이어서 해",
                "계속 해",
                "남은 작업",
                "할 일:",
                "다음 작업",
                "todo:",
                "next step",
                "continue with",
            ][..],
        ),
        (
            "MEMORY.md",
            "사용자 결정",
            &["기억해", "잊지마", "결정", "확정", "remember", "decide"][..],
        ),
    ] {
        if markers.iter().any(|m| text.contains(m)) {
            return Some((path, label));
        }
    }
    None
}

pub fn record(state: &AppState, mut message: Value, direct: bool) -> Option<Value> {
    let session = message["session_id"].as_str()?;
    if direct
        || category(message["content"].as_str()?).is_none()
        || !allowed(state, session, message["agent_id"].as_str())
    {
        return state.store.write_message(&message);
    }
    let id = uuid::Uuid::new_v4().to_string();
    let marker = json!({"id":id,"sessionId":session});
    message["id"] = json!(id);
    state
        .store
        .write_message_with_record(&message, PENDING, &marker)
        .map(|pair| pair.0)
}

pub fn flush(state: &AppState, only: Option<&str>) {
    for marker in state.store.all(PENDING) {
        let (Some(id), Some(session)) = (marker["id"].as_str(), marker["sessionId"].as_str())
        else {
            continue;
        };
        if only.is_some_and(|s| s != session) {
            continue;
        }
        if let Some(m) = state.store.message(id) {
            let agent = m["agent_id"].as_str();
            let text = m["content"].as_str().unwrap_or("").trim();
            if m["session_id"] == session
                && m["role"] == "user"
                && m["metadata"]["authorKind"] == "owner"
                && allowed(state, session, agent)
            {
                if let Some((path, label)) = category(text) {
                    let date = m["created_at"]
                        .as_str()
                        .and_then(|s| s.get(..10))
                        .unwrap_or("");
                    let line = format!(
                        "- [{label} {date}] {}",
                        text.split_whitespace().collect::<Vec<_>>().join(" ")
                    );
                    if append(state, session, agent, path, &line, Some(id)).is_err() {
                        continue;
                    }
                }
            }
        }
        state.store.remove(PENDING, id);
    }
}

pub fn compact(state: &AppState, session: &str, summary: &str, through: &Value) {
    let record = state
        .store
        .get(crate::kinds::session::SESSION, session)
        .unwrap_or_default();
    let agent = record["agentId"].as_str();
    if !allowed(state, session, agent)
        || summary.trim().chars().count() < 8
        || memory::contains_secret(summary)
    {
        return;
    }
    let excerpt = summary
        .lines()
        .take(3)
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(600)
        .collect::<String>();
    let line = format!(
        "- [대화 요약 {}] {}",
        chrono::Utc::now().format("%Y-%m-%d"),
        excerpt.trim()
    );
    let _ = append(state, session, agent, "MEMORY.md", &line, through.as_str());
}

use super::notebook::append;
