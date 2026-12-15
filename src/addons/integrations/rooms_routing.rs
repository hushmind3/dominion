//! Room routing and mention parsing: who speaks, in what mode, and
//! who a message addresses. Split from rooms.rs (audit recovery):
//! turn execution stays there, addressing rules live here and are
//! exercised through the parent module's tests.

use super::MAX_PARTICIPANTS;
use crate::state::AppState;
use serde_json::Value;
use std::collections::{HashSet, VecDeque};

pub(super) fn route_peers(
    pending: &mut VecDeque<String>,
    mentions: &[String],
    speaker: &str,
    used: usize,
    budget: usize,
    discussion_spoken: Option<&HashSet<String>>,
) {
    for id in mentions.iter().rev().filter(|id| id.as_str() != speaker) {
        // Discussion gives the selected cohort a chance to speak before an
        // already-spoken pair can consume all remaining turns mentioning one
        // another. Mentioned/round-robin conversations remain freely directed.
        if discussion_spoken.is_some_and(|spoken| {
            spoken.contains(id) && pending.iter().any(|next| !spoken.contains(next))
        }) {
            continue;
        }
        if let Some(index) = pending.iter().position(|next| next == id) {
            pending.remove(index);
            pending.push_front(id.clone());
        } else if used + pending.len() < budget {
            pending.push_front(id.clone());
        }
    }
}
pub(super) fn routing_mode(state: &AppState, room: &Value) -> Result<String, String> {
    if let Some(mode) = room["routingMode"].as_str() {
        if matches!(mode, "discussion" | "round_robin" | "mentioned") {
            return Ok(mode.to_string());
        }
        return Err("응답 방식은 discussion, round_robin, mentioned 중 하나여야 합니다.".into());
    }
    let kernel = crate::engine::algorithms::choose_for_agent(
        state, "multiagent.roles", None, None,
    )
    .and_then(|algorithm| algorithm["implementation"].as_str().map(str::to_string))
    .unwrap_or_else(|| "discussion".into());
    Ok(match kernel.as_str() {
        "round-robin" => "round_robin".into(),
        "mentioned" => "mentioned".into(),
        _ => "discussion".into(),
    })
}
pub(super) fn id_list(value: &Value) -> Result<Vec<String>, String> {
    let mut seen = HashSet::new();
    let ids = id_list_with_repeats(value)?
        .into_iter()
        .filter(|id| seen.insert(id.clone()))
        .collect::<Vec<_>>();
    if ids.len() > MAX_PARTICIPANTS {
        return Err("대화방 참가자는 최대 32명입니다.".into());
    }
    Ok(ids)
}
pub(super) fn id_list_with_repeats(value: &Value) -> Result<Vec<String>, String> {
    value
        .as_array()
        .ok_or("참가 에이전트 ID 배열이 필요합니다.")?
        .iter()
        .map(|value| {
            value
                .as_str()
                .filter(|id| !id.trim().is_empty())
                .map(str::to_string)
                .ok_or_else(|| "유효하지 않은 에이전트 ID입니다.".into())
        })
        .collect()
}
pub(super) fn participants(room: &Value) -> Result<Vec<String>, String> {
    let ids = id_list(&room["agentIds"])?;
    if ids.is_empty() {
        return Err("대화방 참가자가 없습니다.".into());
    }
    Ok(ids)
}
pub(super) fn optional(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Mentions inside examples/code/quoted blocks are data, not routing commands.
pub(super) fn mention_text(input: &str) -> String {
    let mut fenced = false;
    let mut inline = false;
    let mut out = String::new();
    for line in input.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            out.push('\n');
            continue;
        }
        if fenced || trimmed.starts_with('>') {
            out.push('\n');
            continue;
        }
        let mut quoted:Option<char>=None;
        for ch in line.chars() {
            if ch == '`' && quoted.is_none() {
                inline = !inline;
                out.push(' ');
            } else if inline {
                out.push(' ');
            } else if let Some(close)=quoted {
                if ch==close {quoted=None;}
                out.push(' ');
            } else if let Some(close)=match ch {
                '\''=>Some('\''),'"'=>Some('"'),'‘'=>Some('’'),'“'=>Some('”'),
                '「'=>Some('」'),'『'=>Some('』'),_=>None
            } {
                quoted=Some(close);
                out.push(' ');
            } else {
                out.push(ch);
            }
        }
        inline = false;
        out.push('\n');
    }
    out
}
pub(super) fn mention_boundary(ch: Option<char>) -> bool {
    ch.is_none_or(|ch| !ch.is_alphanumeric() && !matches!(ch, '_' | '-' | '.'))
}
pub(super) fn bare_mention_follows(after: &str) -> bool {
    if mention_boundary(after.chars().next()) {
        return true;
    }
    const PARTICLES: &[&str] = &[
        "야", "아", "님", "씨", "에게", "한테", "께", "가", "이", "는", "은", "도", "랑",
        "와", "과", "의",
    ];
    PARTICLES.iter().any(|particle| after.starts_with(particle))
}
/// A bare name in the middle of an example or report is not a routing command.
/// Permit a direct vocative anywhere; ordinary grammatical mentions must
/// begin an addressed clause (including a list led by another participant).
pub(super) fn bare_name_is_address(before:&str,after:&str,names:&[String])->bool {
    if ["야","아","님","씨","에게","한테","께"].iter().any(|p|after.starts_with(p)){
        return true;
    }
    let lead=before.rsplit('\n').next().unwrap_or("").trim_start();
    if lead.is_empty(){return true;}
    names.iter().any(|name|{
        lead.strip_prefix(name).is_some_and(|rest| {
            let rest=rest.trim_start();
            rest.starts_with("와 ")||rest.starts_with("과 ")||rest.starts_with("랑 ")
                ||rest.starts_with(", ")||rest.starts_with(" 및 ")
        })
    })
}
/// Optional silence: a member may decline its turn instead of speaking.
pub(super) fn is_silence(content: &str) -> bool {
    let text = content.trim();
    text.is_empty()
        || text.eq_ignore_ascii_case("(pass)")
        || text.eq_ignore_ascii_case("(pass.)")
        || text.eq_ignore_ascii_case("pass")
        || text.eq_ignore_ascii_case("pass.")
}

pub(super) fn mentioned_agents(
    state: &AppState,
    roster: &[String],
    input: &str,
) -> Result<Vec<String>, String> {
    let text = mention_text(input).to_lowercase();
    let names=roster.iter().filter_map(|id|state.store.get(crate::kinds::agent::AGENT,id)
        .and_then(|agent|agent["name"].as_str().map(str::to_lowercase)))
        .collect::<Vec<_>>();
    let mut matches = Vec::new();
    for (order, id) in roster.iter().enumerate() {
        let agent = state
            .store
            .get(crate::kinds::agent::AGENT, id)
            .ok_or_else(|| format!("참가 에이전트를 찾을 수 없습니다: {id}"))?;
        let mut aliases = vec![id.to_lowercase()];
        if let Some(name) = agent["name"]
            .as_str()
            .filter(|name| !name.trim().is_empty())
        {
            aliases.push(name.to_lowercase());
        }
        aliases.sort();
        aliases.dedup();
        for alias in aliases {
            let marker = format!("@{alias}");
            for (position, _) in text.match_indices(&marker) {
                if mention_boundary(text[..position].chars().next_back())
                    && mention_boundary(text[position + marker.len()..].chars().next())
                {
                    matches.push((position, marker.len(), order, id.clone(), alias.clone()));
                }
            }
            // Owners often address a participant naturally ("샤르티아야",
            // "샤르티아에게") instead of typing an @mention. Treat a bare name
            // followed by a vocative/particle or a boundary as a direct target.
            if alias.chars().count() < 2 {
                continue;
            }
            for (position, _) in text.match_indices(&alias) {
                if text[..position].ends_with('@') {
                    continue;
                }
                if !mention_boundary(text[..position].chars().next_back()) {
                    continue;
                }
                let after = &text[position + alias.len()..];
                if bare_mention_follows(after)
                    && bare_name_is_address(&text[..position],after,&names) {
                    matches.push((position, alias.len(), order, id.clone(), alias.clone()));
                }
            }
        }
    }
    matches.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    for pair in matches.windows(2) {
        if pair[0].0 == pair[1].0 && pair[0].4 == pair[1].4 && pair[0].3 != pair[1].3 {
            return Err("같은 이름의 참가자가 있습니다. @에이전트ID로 지정하세요.".into());
        }
    }
    let mut seen = HashSet::new();
    Ok(matches
        .into_iter()
        .filter_map(|(_, _, _, id, _)| seen.insert(id.clone()).then_some(id))
        .collect())
}

