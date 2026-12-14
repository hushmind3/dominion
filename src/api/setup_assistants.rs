//! Worldwide assistant summoning: a refreshable registry of external
//! AI assistants/agents plus the one-phrase path that puts them in a
//! group room as agents.
//!
//! Honesty contract: an entry in the registry is a *candidate*, not a
//! connection. Each summoned agent carries its connection method and
//! a live status (`needs_login`, `needs_key`, `needs_install`,
//! `needs_device`, `active`, `blocked`). Only `active` may speak;
//! the rest sit in the room visibly waiting for the one human step
//! (sign-in, key into the vault, local install, paired device).
//! Secrets never enter the agent record or the model context: keys
//! live in the vault under `assistant:<id>`, browser logins live in
//! named session profiles, and the model only ever sees the status.
//!
//! Registry refresh: the seed in `assets/assistant-registry.json`
//! is only the bootstrap. Entries persist as `assistant_hub`
//! records; a hub document (same schema, fetched over public HTTPS
//! through the market SSRF guard, or handed in by talking) merges
//! over them, and `deleted: true` tombstones remove an entry.
//! A service nobody listed yet registers the same way by talking:
//! name + address is enough, method defaults to browser session
//! unless the address exposes an A2A agent card.

use crate::state::AppState;
use serde_json::{json, Value};
use std::collections::HashSet;

pub(crate) const HUB_KIND: &str = "assistant_hub";
const SEED: &str = include_str!("../../assets/assistant-registry.json");
pub(crate) const METHODS: [&str; 7] = [
    "api", "mcp", "a2a", "browser_session", "mobile_bridge",
    "local_runtime", "cli_oauth",
];

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entry {
    pub id: String,
    pub name: String,
    pub aliases: Vec<String>,
    pub region: String,
    pub method: String,
    pub origin: String,
    pub auth: String,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
}

/// Validate one registry document (seed or hub refresh). Rejects
/// duplicate ids, unknown methods, non-HTTPS origins and entries
/// without provenance, so a hub cannot smuggle a fake connection.
pub(crate) fn parse_registry(doc: &Value) -> Result<Vec<Entry>, String> {
    if doc["version"].as_u64() != Some(1) {
        return Err("assistant registry version unsupported".into());
    }
    let rows = doc["assistants"].as_array()
        .ok_or("assistant registry needs assistants[]")?;
    if rows.is_empty() || rows.len() > 2000 {
        return Err("assistant registry size out of range".into());
    }
    let mut ids = HashSet::new();
    let mut out = Vec::new();
    for row in rows {
        let id = row["id"].as_str().unwrap_or("");
        let name = row["name"].as_str().unwrap_or("").trim();
        let method = row["method"].as_str().unwrap_or("");
        let origin = row["origin"].as_str().unwrap_or("");
        if !valid_id(id) || !ids.insert(id.to_string()) {
            return Err(format!("assistant registry bad/duplicate id {id}"));
        }
        if name.is_empty() || !METHODS.contains(&method) {
            return Err(format!("assistant {id} needs name and known method"));
        }
        if !origin.is_empty()
            && !(origin.starts_with("https://") && !origin.contains(char::is_whitespace))
        {
            return Err(format!("assistant {id} origin must be https or empty"));
        }
        if row["source"].as_str().unwrap_or("").trim().is_empty()
            || row["expiresAt"].as_str().unwrap_or("").trim().is_empty()
        {
            return Err(format!("assistant {id} needs source and expiresAt"));
        }
        out.push(Entry {
            id: id.into(),
            name: name.into(),
            aliases: row["aliases"].as_array().into_iter().flatten()
                .filter_map(|a| a.as_str().map(|s| s.to_lowercase()))
                .collect(),
            region: row["region"].as_str().unwrap_or("").into(),
            method: method.into(),
            origin: origin.into(),
            auth: row["auth"].as_str().unwrap_or("login").into(),
        });
    }
    Ok(out)
}

fn entry_json(entry: &Entry, source: &str) -> Value {
    json!({"id": entry.id, "name": entry.name, "aliases": entry.aliases,
        "region": entry.region, "method": entry.method,
        "origin": entry.origin, "auth": entry.auth,
        "source": source, "expiresAt": "2027-03-15"})
}

fn entry_from_record(row: &Value) -> Option<Entry> {
    Some(Entry {
        id: row["id"].as_str()?.into(),
        name: row["name"].as_str()?.into(),
        aliases: row["aliases"].as_array().into_iter().flatten()
            .filter_map(|a| a.as_str().map(str::to_string)).collect(),
        region: row["region"].as_str().unwrap_or("").into(),
        method: row["method"].as_str().unwrap_or("browser_session").into(),
        origin: row["origin"].as_str().unwrap_or("").into(),
        auth: row["auth"].as_str().unwrap_or("login").into(),
    })
}

/// Registry as stored, seeding from the bundled document on first
/// use. The seed is a bootstrap, never the ceiling: hub refreshes
/// and talk-registered services land in the same records.
pub(crate) fn registry(state: &AppState) -> Vec<Entry> {
    let stored = state.store.all(HUB_KIND);
    if stored.is_empty() {
        if let Ok(doc) = serde_json::from_str::<Value>(SEED) {
            if let Ok(entries) = parse_registry(&doc) {
                for entry in &entries {
                    state.store.put_if_absent(HUB_KIND, &entry_json(entry, "seed"));
                }
                return entries;
            }
        }
        return Vec::new();
    }
    stored.iter().filter_map(entry_from_record).collect()
}

/// Merge a hub document over the stored registry. Tombstones
/// (`"deleted": true`) remove; everything else upserts. Returns
/// (upserted, removed). A malformed document changes nothing.
pub(crate) fn refresh_from_payload(state: &AppState, doc: &Value) -> Result<(usize, usize), String> {
    let entries = parse_registry(doc)?;
    let deleted: HashSet<String> = doc["assistants"].as_array().into_iter().flatten()
        .filter(|row| row["deleted"] == true)
        .filter_map(|row| row["id"].as_str().map(str::to_string)).collect();
    let (mut upserted, mut removed) = (0, 0);
    for entry in &entries {
        if deleted.contains(&entry.id) {
            if state.store.remove(HUB_KIND, &entry.id) { removed += 1; }
        } else {
            state.store.put(HUB_KIND, &entry_json(entry, "hub"));
            upserted += 1;
        }
    }
    state.store.audit("assistant_hub.refreshed",
        json!({"upserted": upserted, "removed": removed}));
    Ok((upserted, removed))
}

/// Fetch + merge a hub registry document over public HTTPS. The
/// market fetch guard (DNS pinning, public IPs only) is the path;
/// there is no second, weaker fetcher.
pub(crate) async fn refresh_from_hub(state: &AppState, url: &str) -> Result<(usize, usize), String> {
    let url = reqwest::Url::parse(url).map_err(|_| "허브 주소가 올바르지 않아.".to_string())?;
    if !crate::api::market::fetch_allowed(&url) {
        return Err("공개 HTTPS 허브 주소만 쓸 수 있어.".into());
    }
    let doc = crate::api::market::fetch_json(url).await?;
    refresh_from_payload(state, &doc)
}

/// Live connection status for one entry. `active` only when the
/// human step is actually done: session profile active, vault key
/// present, or a provider record already wired for API entries.
pub(crate) fn status(state: &AppState, entry: &Entry) -> &'static str {
    match entry.method.as_str() {
        "browser_session" | "mobile_bridge" | "cli_oauth" => {
            match crate::engine::session_profiles::get(&state.config.data_dir, &entry.id) {
                Some(profile) => match profile.state {
                    crate::engine::session_profiles::ProfileState::Active => "active",
                    crate::engine::session_profiles::ProfileState::Blocked => "blocked",
                    crate::engine::session_profiles::ProfileState::Expired => "expired",
                    _ => "needs_login",
                },
                None => if entry.auth == "device" { "needs_device" } else { "needs_login" },
            }
        }
        "api" | "mcp" | "a2a" => {
            if state.store.has_secret(&format!("assistant:{}", entry.id)) {
                "active"
            } else {
                "needs_key"
            }
        }
        _ => "needs_install",
    }
}

fn status_ko(status: &str) -> &'static str {
    match status {
        "active" => "연결됨",
        "blocked" => "사이트가 막음",
        "expired" => "세션 만료, 다시 로그인 필요",
        "needs_key" => "키 연결 필요",
        "needs_install" => "로컬 설치 필요",
        "needs_device" => "기기 연결 필요",
        _ => "로그인 필요",
    }
}

/// Find entries named in the utterance (name or alias), or all of
/// them for "전세계 AI 비서 다 불러줘" phrasing.
pub(crate) fn mentioned(entries: &[Entry], text: &str) -> Vec<Entry> {
    let lower = text.to_lowercase();
    if ["전세계", "전 세계", "모든 비서", "비서들 다", "비서 전부", "다 몰아", "싹다", "싹 다"]
        .iter().any(|w| lower.contains(w))
    {
        return entries.to_vec();
    }
    entries.iter()
        .filter(|entry| lower.contains(&entry.name.to_lowercase())
            || entry.aliases.iter().any(|a| !a.is_empty() && lower.contains(a)))
        .cloned().collect()
}

/// Register a service nobody listed yet, by talking. Name + address
/// is enough; it joins the same registry hub refreshes maintain.
pub(crate) fn register_unknown(state: &AppState, label: &str, origin: &str) -> Entry {
    let id = super::parse::slug_from_origin(origin);
    let entry = Entry {
        id: if valid_id(&id) { id } else { "new-assistant".into() },
        name: label.into(), aliases: vec![label.to_lowercase()],
        region: "".into(), method: "browser_session".into(),
        origin: origin.into(), auth: "login".into(),
    };
    state.store.put(HUB_KIND, &entry_json(&entry, "talk"));
    entry
}

/// Put the named assistants into a group room as agents, creating
/// the room when needed. Idempotent per assistant: re-summoning
/// updates status instead of duplicating the agent. Agents that
/// are not connected yet are created disabled with their status
/// visible — present in the room, never faking a voice.
pub(crate) fn summon(state: &AppState, entries: &[Entry], room_name: &str) -> Result<Value, String> {
    if entries.is_empty() {
        return Err("부를 비서를 못 찾았어. 이름이나 주소를 말해줘.".into());
    }
    let mut agent_ids: Vec<String> = Vec::new();
    let mut roster: Vec<Value> = Vec::new();
    // The head of the room: one orchestrator, created once, ranked
    // above every summoned deputy. Enabled only with a real model.
    let orchestrator = ensure_orchestrator(state);
    if let Some(id) = orchestrator["id"].as_str() {
        agent_ids.push(id.to_string());
    }
    roster.push(json!({"name": "총괄", "method": "orchestrator",
        "status": if orchestrator["enabled"] == true { "active" } else { "needs_model" },
        "statusKo": if orchestrator["enabled"] == true { "연결됨" } else { "모델 연결 필요" }}));
    for entry in entries.iter().take(32) {
        // Browser/mobile/cli entries get a named session profile so
        // the human sign-in has somewhere to land; API entries wait
        // for a vault key. Blocked profiles stay blocked, honestly.
        if matches!(entry.method.as_str(), "browser_session" | "mobile_bridge" | "cli_oauth")
            && !entry.origin.is_empty()
            && crate::engine::session_profiles::get(&state.config.data_dir, &entry.id).is_none()
        {
            let _ = crate::engine::session_profiles::create(
                &state.config.data_dir, &entry.id, &entry.name, &entry.origin);
        }
        let live = status(state, entry);
        // Connection is not transport. An external assistant may
        // speak only through a real provider record wired to it;
        // otherwise it would silently answer through another
        // participant's model under its own name. No provider
        // record = disabled + silent, however "connected" it is.
        let transport = state.store.all(crate::kinds::provider::PROVIDER)
            .into_iter().find(|provider| {
                provider["enabled"].as_bool() != Some(false)
                    && provider["model"].as_str().is_some_and(|m| !m.trim().is_empty())
                    && (provider["id"].as_str() == Some(entry.id.as_str())
                        || provider["name"].as_str()
                            .is_some_and(|n| n.eq_ignore_ascii_case(&entry.name)))
                    && state.store.has_secret(&format!(
                        "provider:{}", provider["id"].as_str().unwrap_or("")))
            });
        let existing = state.store.all(crate::kinds::agent::AGENT).into_iter()
            .find(|a| a["externalAssistant"]["id"].as_str() == Some(entry.id.as_str()));
        let record = json!({
            "name": entry.name,
            "systemPrompt": format!(
                "너는 외부 AI 비서 {}이다. DOMINION 그룹방의 부하 에이전트이며, 연결 방식은 {}이다. \
                 연결 상태가 active가 아니면 발언을 지어내지 말고 연결이 필요하다고만 말하라.\n{}",
                entry.name, entry.method, super::ranks::DEPUTY_PERSONA),
            "enabled": transport.is_some(),
            "externalAssistant": {"id": entry.id, "method": entry.method,
                "origin": entry.origin, "region": entry.region,
                "status": live, "statusKo": status_ko(live)},
        });
        let mut record = record;
        if let Some(provider) = &transport {
            record["providerId"] = provider["id"].clone();
            record["model"] = provider["model"].clone();
            record["externalAssistant"]["transport"] = json!("provider");
        } else {
            record["externalAssistant"]["transport"] = json!("none");
        }
        super::ranks::stamp(&mut record, super::ranks::DEPUTY);
        let agent = match existing {
            Some(old) => {
                let id = old["id"].as_str().unwrap_or("").to_string();
                state.store.patch_records(crate::kinds::agent::AGENT, &[id], &record)
                    .and_then(|mut v| v.pop())
            }
            None => state.store.put(crate::kinds::agent::AGENT, &record),
        }.ok_or("에이전트를 만들 수 없습니다.")?;
        state.bus.record(crate::kinds::agent::AGENT, &agent);
        if let Some(id) = agent["id"].as_str() { agent_ids.push(id.to_string()); }
        roster.push(json!({"name": entry.name, "method": entry.method,
            "status": if transport.is_some() { "active" } else { live },
            "statusKo": if transport.is_some() { "연결됨" } else { status_ko(live) }}));
    }
    let room = match state.store.all(crate::kinds::room::ROOM).into_iter()
        .find(|room| room["name"].as_str() == Some(room_name))
    {
        Some(existing) => {
            let id = existing["id"].as_str().unwrap_or("").to_string();
            let mut members: Vec<String> = existing["agentIds"].as_array()
                .into_iter().flatten()
                .filter_map(|v| v.as_str().map(str::to_string)).collect();
            for id in &agent_ids {
                if !members.contains(id) && members.len() < 32 { members.push(id.clone()); }
            }
            state.store.patch_records(crate::kinds::room::ROOM, &[id],
                &json!({"agentIds": members}))
                .and_then(|mut v| v.pop()).ok_or("그룹방을 갱신할 수 없습니다.")?
        }
        None => state.store.put(crate::kinds::room::ROOM, &json!({
            "name": room_name, "agentIds": agent_ids,
            "routingMode": "discussion", "rounds": 1, "maxTurns": 6,
            "toolsEnabled": true, "autoLearning": true,
        })).ok_or("그룹방을 만들 수 없습니다.")?,
    };
    state.bus.record(crate::kinds::room::ROOM, &room);
    state.store.audit("assistant_hub.summoned",
        json!({"room": room_name, "count": roster.len()}));
    let active = roster.iter().filter(|r| r["status"] == "active").count();
    let waiting: Vec<String> = roster.iter()
        .filter(|r| r["status"] != "active")
        .map(|r| format!("{}({})", r["name"].as_str().unwrap_or(""),
            r["statusKo"].as_str().unwrap_or("")))
        .collect();
    let message = if waiting.is_empty() {
        format!("그룹방 '{room_name}'에 비서 {}명 다 들어갔고 전부 연결돼 있어.", roster.len())
    } else {
        format!("그룹방 '{room_name}'에 비서 {}명 넣었어. 연결된 건 {active}명이고, \
                 나머지는 방에 앉아 있지만 아직 목소리는 없어: {}. \
                 로그인·키·설치가 끝나면 그때부터 말해. 연결된 척은 안 해.",
            roster.len(), waiting.join(", "))
    };
    Ok(json!({"handled": true, "kind": "summon_assistants",
        "room": room, "roster": roster, "message": message}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Config, db::Store, vault::Vault};

    fn sample() -> AppState {
        let root = std::env::temp_dir()
            .join(format!("assistant-hub-{}", uuid::Uuid::new_v4()));
        let cfg = Config { port: 0, data_dir: root.clone(),
            web_dir: root.clone(), workspace: root };
        AppState::new(cfg.clone(), Store::open(&cfg.db_path()).unwrap(),
            Vault::open(&cfg.key_path()))
    }

    #[test]
    fn seed_registry_is_worldwide_and_method_typed() {
        let doc: Value = serde_json::from_str(SEED).unwrap();
        let entries = parse_registry(&doc).unwrap();
        assert!(entries.len() >= 50, "{}", entries.len());
        for method in ["api", "browser_session", "mobile_bridge",
                       "local_runtime", "cli_oauth", "mcp"] {
            assert!(entries.iter().any(|e| e.method == method), "{method}");
        }
        for name in ["피클", "뮤즈", "ChatGPT", "Claude", "Gemini",
                     "Manus", "Kimi", "Mistral Vibe", "CLOVA X"] {
            assert!(entries.iter().any(|e| e.name == name), "{name}");
        }
        // Life services are not assistants and never summonable.
        assert!(!entries.iter().any(|e| e.name.contains("코레일")
            || e.name.contains("야놀자")));
        // A hub cannot smuggle an unknown method or http origin.
        let mut bad = doc.clone();
        bad["assistants"][0]["method"] = json!("telepathy");
        assert!(parse_registry(&bad).is_err());
        let mut bad = doc.clone();
        bad["assistants"][0]["origin"] = json!("http://example.com");
        assert!(parse_registry(&bad).is_err());
    }

    #[test]
    fn summon_puts_named_assistants_in_room_without_faking_connection() {
        let state = sample();
        let entries = registry(&state);
        let picked = mentioned(&entries, "피클이랑 뮤즈 그룹방에 넣어줘");
        assert_eq!(picked.len(), 2);
        let result = summon(&state, &picked, "AI 비서 그룹방").unwrap();
        assert_eq!(result["roster"].as_array().unwrap().len(), 3); // 총괄 + 비서 2
        // Neither is logged in: present but disabled, status honest.
        assert!(result["roster"].as_array().unwrap()[1..].iter()
            .all(|r| r["status"] == "needs_login"));
        let agents = state.store.all(crate::kinds::agent::AGENT);
        assert_eq!(agents.len(), 3);
        assert!(agents.iter().filter(|a| a["rank"] == "deputy")
            .all(|a| a["enabled"] == false
                && a["externalAssistant"]["status"] == "needs_login"));
        let head = agents.iter().find(|a| a["rank"] == "orchestrator").unwrap();
        assert!(head["systemPrompt"].as_str().unwrap().contains("화면을 보고 지시"));
        assert_eq!(head["permissions"]["approve"], false);
        let rooms = state.store.all(crate::kinds::room::ROOM);
        assert_eq!(rooms.len(), 1);
        assert_eq!(rooms[0]["agentIds"].as_array().unwrap().len(), 3);
        // Re-summoning updates, never duplicates.
        summon(&state, &picked, "AI 비서 그룹방").unwrap();
        assert_eq!(state.store.all(crate::kinds::agent::AGENT).len(), 3);
        assert_eq!(state.store.all(crate::kinds::room::ROOM)[0]["agentIds"]
            .as_array().unwrap().len(), 3);
    }

    #[test]
    fn hub_refresh_merges_tombstones_and_talk_registers_unknown() {
        let state = sample();
        let before = registry(&state).len();
        let doc = json!({"version": 1, "assistants": [
            {"id": "futurebot", "name": "FutureBot", "aliases": ["퓨처봇"],
             "region": "미래", "method": "a2a",
             "origin": "https://futurebot.example", "auth": "key",
             "source": "hub", "expiresAt": "2027-01-01"},
            {"id": "pickle", "name": "피클", "aliases": [],
             "region": "", "method": "mobile_bridge", "origin": "",
             "auth": "login", "source": "hub", "expiresAt": "2027-01-01",
             "deleted": true},
        ]});
        let (upserted, removed) = refresh_from_payload(&state, &doc).unwrap();
        assert_eq!((upserted, removed), (1, 1));
        let entries = registry(&state);
        assert_eq!(entries.len(), before);
        assert!(entries.iter().any(|e| e.id == "futurebot" && e.method == "a2a"));
        assert!(!entries.iter().any(|e| e.id == "pickle"));
        // Talk-registered unknown joins the same registry.
        let entry = register_unknown(&state, "새비서", "https://new.example.com");
        assert_eq!(entry.method, "browser_session");
        assert!(registry(&state).iter().any(|e| e.id == entry.id));
        // API entry without a vault key is needs_key, never active.
        let future = entries.iter().find(|e| e.id == "futurebot").unwrap();
        assert_eq!(status(&state, future), "needs_key");
        state.save_secret("assistant:futurebot", "test-key");
        assert_eq!(status(&state, future), "active");
    }
}

/// The single orchestrator agent. Idempotent; persona and rank are
/// refreshed on every summon so the head never drifts.
fn ensure_orchestrator(state: &AppState) -> Value {
    let (provider_id, model) = super::parse::default_model(state);
    let mut record = json!({"name": "총괄",
        "systemPrompt": super::ranks::ORCHESTRATOR_PERSONA,
        "enabled": provider_id.is_some() && model.is_some()});
    if let Some(p) = &provider_id { record["providerId"] = json!(p); }
    if let Some(m) = &model { record["model"] = json!(m); }
    super::ranks::stamp(&mut record, super::ranks::ORCHESTRATOR);
    let existing = state.store.all(crate::kinds::agent::AGENT).into_iter()
        .find(|a| a["rank"].as_str() == Some(super::ranks::ORCHESTRATOR));
    let agent = match existing {
        Some(old) => {
            let id = old["id"].as_str().unwrap_or("").to_string();
            state.store.patch_records(crate::kinds::agent::AGENT, &[id], &record)
                .and_then(|mut v| v.pop())
        }
        None => state.store.put(crate::kinds::agent::AGENT, &record),
    }.unwrap_or(record);
    state.bus.record(crate::kinds::agent::AGENT, &agent);
    agent
}
