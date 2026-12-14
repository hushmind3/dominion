//! Speaker planning for a room turn: who is called, in what
//! window, on which model pool. Split from rooms.rs (audit
//! recovery); addressing rules are in rooms_routing.rs and turn
//! execution stays in the parent.

use super::routing::{id_list, mentioned_agents, participants, routing_mode};
use crate::state::AppState;
use serde_json::Value;
use std::collections::HashSet;

pub(super) fn is_deep_request(input: &str) -> bool {
    let lower = input.to_lowercase();
    input.chars().count() > 240
        || [
            "분석", "설계", "구현", "검토", "조사", "테스트", "버그", "최적화", "리팩터",
            "원인", "해결", "비교", "계획", "문서", "아키텍처", "리뷰", "debug", "refactor",
            "design", "analyze", "investigate",
        ]
        .iter()
        .any(|term| lower.contains(term))
}

/// Chooses the smallest useful cohort for a discussion turn. The owner can
/// still force everyone with "다들/모두/전원"; mentions override this entirely.
pub(super) fn speaker_window(
    state: &AppState,
    room: &Value,
    input: &str,
    roster: &[String],
) -> Vec<String> {
    // Small rooms are cheap enough to keep everyone; trimming them loses more
    // perspective than it saves.
    if roster.len() <= 3 {
        return roster.to_vec();
    }
    // An explicit total cap of at least one turn per participant is the
    // owner's instruction that everyone should speak. Do not silently trim
    // that room down to two casual responders.
    if room["maxTurns"]
        .as_u64()
        .is_some_and(|turns| turns as usize >= roster.len())
    {
        return roster.to_vec();
    }
    let lower = input.to_lowercase();
    if [
        "다들", "다 같이", "다같이", "모두", "모든", "전원", "전부", "각자",
        "나머지", "나머지도", "아홉", "9명", "인사", "everyone", "all agents",
    ]
        .iter()
        .any(|term| lower.contains(term))
    {
        return roster.to_vec();
    }
    let count = if is_deep_request(input) {
        6.min(roster.len())
    } else if input.chars().count() <= 60 {
        2.min(roster.len())
    } else {
        3.min(roster.len())
    };
    if count >= roster.len() {
        return roster.to_vec();
    }
    let mut terms: Vec<String> = input
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| word.chars().count() >= 2)
        .map(|word| word.to_lowercase())
        .collect();
    if let Some(topic) = room["topic"].as_str() {
        terms.extend(
            topic
                .split(|ch: char| !ch.is_alphanumeric())
                .filter(|word| word.chars().count() >= 2)
                .map(|word| word.to_lowercase()),
        );
    }
    terms.sort();
    terms.dedup();
    let mut scored: Vec<(usize, usize, String)> = roster
        .iter()
        .enumerate()
        .map(|(index, id)| {
            let agent = state.store.get(crate::kinds::agent::AGENT, id).unwrap_or(Value::Null);
            let mut text = String::new();
            for key in ["name", "description", "role", "systemPrompt"] {
                if let Some(value) = agent[key].as_str() {
                    text.push_str(value);
                    text.push(' ');
                }
            }
            for alias in agent["aliases"].as_array().into_iter().flatten() {
                if let Some(alias) = alias.as_str() {
                    text.push_str(alias);
                    text.push(' ');
                }
            }
            let text = text.to_lowercase();
            let score = terms
                .iter()
                .filter(|term| text.contains(term.as_str()))
                .count();
            (score + usize::from(index == 0), index, id.clone())
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut selected: Vec<usize> = scored.into_iter().take(count).map(|row| row.1).collect();
    if !selected.contains(&0) {
        if let Some(last) = selected.last_mut() {
            *last = 0;
        }
    }
    selected.sort_unstable();
    selected.into_iter().map(|index| roster[index].clone()).collect()
}

/// Stable model assignment by participant order. Different participants get
/// different pool entries whenever the pool is large enough, and the same
/// participant keeps its entry for every turn of the room.
pub(super) fn pool_slot(roster: &[String], agent_id: &str, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    roster
        .iter()
        .position(|id| id == agent_id)
        .unwrap_or(0)
        % len
}

pub(super) fn auto_reasoning_effort(input: &str) -> String {
    if is_deep_request(input) {
        "medium".into()
    } else if input.chars().count() <= 60 {
        "none".into()
    } else {
        "low".into()
    }
}

pub fn plan_speakers(
    state: &AppState,
    room: &Value,
    input: &str,
    explicit: Option<&Value>,
) -> Result<Vec<String>, String> {
    let full_roster = participants(room)?;
    // Disabled participants (e.g. a summoned external assistant
    // still waiting for login/key/install) sit in the room
    // silently. They never speak through someone else's model,
    // and they never poison the whole turn for everyone else.
    let mut roster = Vec::new();
    for id in &full_roster {
        let agent = state
            .store
            .get(crate::kinds::agent::AGENT, id)
            .ok_or_else(|| format!("참가 에이전트를 찾을 수 없습니다: {id}"))?;
        if agent["enabled"].as_bool() != Some(false) {
            roster.push(id.clone());
        }
    }
    if roster.is_empty() {
        return Err("연결된 참가자가 없어. 로그인·키·설치가 끝나면 그때부터 말해.".into());
    }
    let mode = routing_mode(state, room)?;
    if let Some(value) = explicit {
        let selected = id_list(value)?;
        if selected.iter().any(|id| !full_roster.contains(id)) {
            return Err("응답자는 대화방 참가자 중에서 선택하세요.".into());
        }
        let selected: Vec<String> = selected.into_iter()
            .filter(|id| roster.contains(id)).collect();
        if selected.is_empty() {
            return Err("지정한 참가자가 아직 연결 안 됐어. 로그인·키·설치가 끝나면 그때부터 말해.".into());
        }
        return Ok(selected);
    }
    let mentioned = mentioned_agents(state, &roster, input)?;
    match mode.as_str() {
        "discussion" => {
            if !mentioned.is_empty() {
                return Ok(mentioned);
            }
            Ok(speaker_window(state, room, input, &roster))
        }
        "round_robin" => {
            if !mentioned.is_empty() {
                return Ok(mentioned);
            }
            let next = room["nextSpeakerIndex"].as_u64().unwrap_or(0) as usize % roster.len();
            Ok(vec![roster[next].clone()])
        }
        "mentioned" => Ok(mentioned),
        _ => unreachable!(),
    }
}

/// Each job responds to one actual owner message in the shared transcript.
/// Model instructions never create extra user messages or turn peer claims
/// into owner facts. Autonomous exchanges end at a finite turn budget.
/// Distinct provider/model pairs from the room's participants. This is
/// generic: any room size reuses the same pool and rotates per turn instead
/// of hardcoding named agents.
pub(super) fn model_pool(state: &crate::state::AppState, room: &Value) -> Vec<(String, String, Option<String>)> {
    let mut pool = Vec::new();
    let mut seen = std::collections::HashSet::new();
    // An explicit owner selection wins over agent defaults. This is how the
    // owner says "use these Fast FreeLLMAPI models, never anything else".
    for entry in room["models"].as_array().into_iter().flatten() {
        let provider = entry[crate::fields::identity::PROVIDER_ID].as_str().unwrap_or("");
        let model = entry["model"].as_str().unwrap_or("");
        let effort = entry["reasoningEffort"].as_str().filter(|value| !value.is_empty()).map(str::to_string);
        if provider.is_empty() || model.is_empty() {
            continue;
        }
        // A provider disabled or removed after the owner picked it must not
        // keep every turn on a dead route; participants' routes take over.
        if !state
            .store
            .get(crate::kinds::provider::PROVIDER, provider)
            .is_some_and(|record| record["enabled"].as_bool() != Some(false))
        {
            continue;
        }
        let key = format!("{provider}|{model}");
        if seen.insert(key) {
            pool.push((provider.to_string(), model.to_string(), effort));
        }
    }
    if !pool.is_empty() {
        return pool;
    }
    for id in room["agentIds"].as_array().into_iter().flatten() {
        let Some(agent) = id.as_str().and_then(|id| state.store.get(crate::kinds::agent::AGENT, id)) else {
            continue;
        };
        let provider = agent[crate::fields::identity::PROVIDER_ID].as_str().unwrap_or("");
        let model = agent["model"].as_str().unwrap_or("");
        if provider.is_empty() || model.is_empty() {
            continue;
        }
        let key = format!("{provider}|{model}");
        if seen.insert(key) {
            pool.push((provider.to_string(), model.to_string(), None));
        }
    }
    pool
}


#[cfg(test)]
mod silence_tests {
    use super::plan_speakers;
    use super::super::rooms_tests::tests::{room, test_state};
    use serde_json::json;

    #[test]
    fn disconnected_participant_sits_silent_without_poisoning_the_room() {
        let (state, dir) = test_state();
        // Summoned external assistant, not connected yet.
        state.store.put(crate::kinds::agent::AGENT,
            &json!({"id":"ext","name":"피클","enabled":false,
                    "externalAssistant":{"id":"pickle","status":"needs_login"}}));
        state.store.patch_if(crate::kinds::room::ROOM, "r", "id",
            &json!("r"), &json!({"agentIds":["a","ext"]}));
        let config = room(&state);
        // The connected speaker still talks; the disconnected one
        // is never selected, even when mentioned or explicit.
        assert_eq!(plan_speakers(&state, &config, "안녕", None).unwrap(),
            vec!["a"]);
        assert!(plan_speakers(&state, &config, "@피클 답해", None)
            .map(|v| !v.contains(&"ext".to_string())).unwrap_or(true));
        assert!(plan_speakers(&state, &config, "안녕",
            Some(&json!(["ext"]))).is_err());
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
