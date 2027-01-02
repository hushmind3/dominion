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
            &[
                "기억해",
                "잊지마",
                "결정",
                "확정",
                "remember",
                "decide",
                "decision:",
            ][..],
        ),
    ] {
        if markers.iter().any(|m| text.contains(m)) {
            return Some((path, label));
        }
    }
    None
}

// Only a named subject can supersede a prior automatic entry. A bare
// "goal:" could refer to another project and must not discard its context.
fn subject(body: &str) -> Option<String> {
    let (key, value) = body.split_once(':')?;
    let key = key.trim().to_lowercase();
    if !value.trim().is_empty()
        && key.chars().count() <= 80
        && [" 목표", " 결정", " goal", " decision"]
            .iter()
            .any(|suffix| key.ends_with(suffix))
    {
        Some(key)
    } else {
        None
    }
}

pub(crate) fn merge(old: &str, entry: &str) -> Option<String> {
    fn parts(line: &str) -> Option<(&str, &str)> {
        let (head, body) = line.strip_prefix("- [")?.split_once("] ")?;
        let (label, date) = head.rsplit_once(' ')?;
        chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
        Some((label, body))
    }
    let incoming = parts(entry);
    let key = incoming.and_then(|(_, body)| subject(body));
    let mut next = String::new();
    for line in old.split_inclusive('\n') {
        if let (Some((label, body)), Some((previous, text))) = (incoming, parts(line.trim_end())) {
            if label == previous {
                if body == text {
                    return None;
                }
                if key.is_some() && subject(text) == key {
                    continue;
                }
            }
        } else if line.trim_end() == entry {
            return None;
        }
        next.push_str(line);
    }
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    next.push_str(entry);
    Some(next)
}

#[cfg(test)]
#[test]
fn revisions_keep_other_goals_and_manual_notes() {
    let old = "manual\n- [목표 2027-01-01] A 목표: old\n- [목표 2027-01-01] B 목표: keep";
    let next = merge(old, "- [목표 2027-01-02] A 목표: new").unwrap();
    assert_eq!(
        next,
        "manual\n- [목표 2027-01-01] B 목표: keep\n- [목표 2027-01-02] A 목표: new"
    );
    assert!(merge(&next, "- [목표 2027-01-03] A 목표: new").is_none());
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
    for marker in state.store.all(PENDING).into_iter().rev() {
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
