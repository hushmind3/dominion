//! Only durable references travel through the queue. Never replay arbitrary
//! history on startup (in particular, cleared memories must stay cleared).
use crate::{
    db::MemoryCheckpoint,
    engine::{
        extensions::{enabled, Extension},
        memory,
    },
    state::AppState,
};
use serde_json::{json, Value};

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
        || text.ends_with(['?', '？'])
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
    if let Some(key) = subject(&text) {
        return if key.ends_with(" 목표") || key.ends_with(" goal") {
            Some(("GOALS.md", "목표"))
        } else {
            Some(("MEMORY.md", "사용자 결정"))
        };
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
    let normalized = body
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let (key, value) = normalized
        .split_once([':', '：'])
        .or_else(|| {
            normalized
                .split_once(" 목표는 ")
                .map(|(name, v)| (&normalized[..name.len() + " 목표".len()], v))
        })
        .or_else(|| {
            normalized
                .split_once(" 결정은 ")
                .map(|(name, v)| (&normalized[..name.len() + " 결정".len()], v))
        })?;
    let key = key
        .trim()
        .trim_start_matches("정정 ")
        .trim_start_matches("변경 ");
    if !value.trim().is_empty()
        && key.chars().count() <= 80
        && [" 목표", " 결정", " goal", " decision"]
            .iter()
            .any(|suffix| key.ends_with(suffix))
    {
        Some(key.to_owned())
    } else {
        None
    }
}

fn parts(line: &str) -> Option<(&str, &str)> {
    let (head, body) = line.strip_prefix("- [")?.split_once("] ")?;
    let (label, date) = head.rsplit_once(' ')?;
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    Some((label, body))
}

/// Match the named topic, not incidental words in the stored answer.
/// Return a character offset for the bounded model context.
pub(crate) fn topic_offset(text: &str, query: &str) -> Option<usize> {
    let query = query.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let mut best = None;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if let Some((_, body)) = parts(line) {
            if let Some(key) = subject(body) {
                let matched = query.match_indices(&key).any(|(start, _)| {
                    let before = query[..start].chars().next_back();
                    let after = query[start + key.len()..].chars().next();
                    !before.is_some_and(char::is_alphanumeric)
                        && !after.is_some_and(|c| c.is_ascii_alphanumeric())
                });
                if matched {
                    best = best.max(Some((key.chars().count(), offset)));
                }
            }
        }
        offset += line.chars().count();
    }
    best.map(|(_, start)| start)
}

#[test]
fn named_recall_finds_the_latest_specific_topic_outside_the_tail() {
    let line = "- [목표 2027-01-02] 서울 A 목표: 출시\n";
    let prefix = format!("한글\n{line}이전\n");
    let doc = format!("{prefix}{line}- [목표 2027-01-02] A 목표: 산책\n{}", "긴 문서".repeat(300));
    assert_eq!(topic_offset(&doc, "서울  A 목표가 뭐야?"), Some(prefix.chars().count()));
    assert_eq!(topic_offset(&doc, "BA 목표는?"), None);
    assert_eq!(topic_offset(&doc, "서울 A 결정은?"), None);
}

pub(crate) fn merge(old: &str, entry: &str) -> Option<String> {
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

#[test]
fn named_corrections_do_not_confuse_topics_or_questions() {
    assert_eq!(
        category("A 결정: 다음 작업은 로컬 검증"),
        Some(("MEMORY.md", "사용자 결정"))
    );
    assert_eq!(category("A 목표는 뭐야?"), None);
    assert_eq!(subject("목표: 출시"), None);
    let old = "- [목표 2027-01-01] A 목표: 기획";
    let new = "- [목표 2027-01-02] 정정 A 목표는 출시";
    assert_eq!(merge(old, new).as_deref(), Some(new));
}

pub fn record(state: &AppState, message: Value, direct: bool) -> Option<Value> {
    let session = message["session_id"].as_str()?;
    let agent = message["agent_id"].as_str();
    let text = message["content"].as_str()?;
    if direct
        || message["role"] != "user"
        || message["metadata"]["authorKind"] != "owner"
        || !allowed(state, session, agent)
    {
        return state.store.write_message(&message);
    }
    let Some((path, label)) = category(text) else {
        return state.store.write_message(&message);
    };
    let slot = match subject(text) {
        Some(key) => memory::stable_id(&[
            "owner-checkpoint-v1",
            &json!(agent).to_string(),
            path,
            label,
            &key,
        ]),
        None => uuid::Uuid::new_v4().to_string(),
    };
    state.store.write_owner_checkpoint(&message, &slot)
}

fn flush_one(state: &AppState, marker: &Value) -> Result<(), String> {
    let slot = marker["id"].as_str().ok_or("missing checkpoint slot")?;
    let session = marker["sessionId"]
        .as_str()
        .ok_or("missing checkpoint session")?;
    // Old queue rows used the original message ID as the record ID.
    let id = marker["messageId"].as_str().unwrap_or(slot);
    let checkpoint = MemoryCheckpoint {
        slot,
        message_id: id,
    };
    if let Some(m) = state.store.checkpoint_message(id)? {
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
                append(
                    state,
                    session,
                    agent,
                    path,
                    &line,
                    Some(id),
                    Some(&checkpoint),
                )?;
            }
        }
    }
    // No-op/disabled/cleared messages still need acknowledgement. The same
    // compare-and-delete cannot remove a later correction queued meanwhile.
    state.store.discard_checkpoint(&checkpoint)?;
    Ok(())
}

pub fn flush(state: &AppState, only: Option<&str>) -> bool {
    let Ok(markers) = state.store.pending_checkpoints(only) else {
        return false;
    };
    let mut complete = true;
    for marker in markers {
        if flush_one(state, &marker).is_err() {
            complete = false;
        }
    }
    complete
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
    let _ = append(
        state,
        session,
        agent,
        "MEMORY.md",
        &line,
        through.as_str(),
        None,
    );
}

use super::notebook::append;
