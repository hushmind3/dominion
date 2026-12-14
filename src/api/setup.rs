//! Conversational setup: settings are done by talking, not by hunting
//! through panels. Deterministic Korean command parser for the group
//! killer feature — create a room/agent, rename, set persona, apply a
//! pasted image as avatar. Anything unrecognized returns handled:false
//! so the message flows to the agents as normal chat.

use crate::state::AppState;
use axum::{extract::State, response::{IntoResponse, Response}, Json};
use serde_json::{json, Value};

fn clean(s: &str) -> String {
    s.trim().trim_matches(|c| matches!(c, '"' | '\'' | '“' | '”' | '「' | '」')).trim().to_string()
}

/// Extract the value after a marker like "이름은" / "이름:".
fn after<'a>(text: &'a str, markers: &[&str]) -> Option<String> {
    for m in markers {
        if let Some(idx) = text.find(m) {
            let rest = &text[idx + m.len()..];
            let end = rest.find(|c: char| matches!(c, ',' | '\n' | '역' )).unwrap_or(rest.len());
            let v = clean(&rest[..end]);
            if !v.is_empty() { return Some(v); }
        }
    }
    None
}

fn find_agent(state: &AppState, name: &str) -> Option<Value> {
    state.store.all(crate::kinds::agent::AGENT).into_iter()
        .find(|a| a["name"].as_str().map(|n| n.trim()) == Some(name.trim()))
}

fn default_model(state: &AppState) -> (Option<String>, Option<String>) {
    // Model-only attach: first enabled provider with a model wins.
    for p in state.store.all(crate::kinds::provider::PROVIDER) {
        if p["enabled"].as_bool() == Some(false) { continue; }
        if let (Some(id), Some(model)) = (p["id"].as_str(), p["model"].as_str().filter(|m| !m.trim().is_empty())) {
            return (Some(id.to_string()), Some(model.to_string()));
        }
    }
    (None, None)
}

#[derive(Debug, PartialEq)]
pub enum SetupCommand {
    CreateRoom { name: String },
    CreateAgent { name: String, role: Option<String> },
    RenameAgent { from: String, to: String },
    SetPersona { agent: String, persona: String },
    SetAvatar { agent: String },
    CreateSessionProfile { id: String, origin: String },
    RecommendModelPack,
}

/// Consumer onboarding pack: named presets only, never typed numbers.
/// Sized from the memory a model may actually plan against (fast
/// budget), with disk as a hard gate. Unknown hardware stays honest
/// instead of inventing a recommendation.
pub fn model_pack(fast_bytes: u64, disk_free_bytes: u64) -> (&'static str, &'static str, &'static str) {
    const GIB: u64 = 1024 * 1024 * 1024;
    if fast_bytes == 0 {
        return ("확인 필요", "이 기계의 메모리를 읽지 못했어", "연결된 모델로 먼저 시작하고, 로컬 모델은 실측 뒤에 고를게");
    }
    if disk_free_bytes > 0 && disk_free_bytes < 4 * GIB {
        return ("가볍게", "저장 공간이 부족해 큰 모델은 받지 않을게", "공간을 비우거나 연결된 모델로 시작해줘");
    }
    match fast_bytes / GIB {
        0..=5 => ("가볍게", "작은 모델이 이 기계에 맞아", "허브에서 최신 소형 모델을 골라 연결할게"),
        6..=11 => ("보통", "일상 대화와 가벼운 작업에 맞는 크기야", "허브에서 최신 중형 모델을 골라 연결할게"),
        12..=23 => ("강하게", "긴 작업과 그룹 회의까지 맡길 수 있어", "허브에서 최신 대형 모델을 골라 연결할게"),
        _ => ("최대로", "큰 모델과 여러 에이전트를 함께 돌릴 수 있어", "허브에서 최신 최대 모델을 골라 연결할게"),
    }
}

pub fn parse(text: &str) -> Option<SetupCommand> {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > 2000 { return None; }
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));

    // Avatar from pasted image: "알베도 아이콘 이걸로 해줘"
    if has(&["아이콘", "아바타", "프로필 사진"]) && has(&["이걸로", "이거로", "이 사진으로", "적용"]) {
        let agent = t.split_whitespace().next().map(clean)?;
        if !agent.is_empty() { return Some(SetupCommand::SetAvatar { agent }); }
    }
    // Rename: "알베도 이름 수호자로 바꿔줘" / "알베도를 수호자로 이름 바꿔"
    if has(&["이름"]) && has(&["바꿔", "변경", "으로 해", "로 해"]) {
        if let Some(to) = after(t, &["이름을 ", "이름은 ", "이름 "]).filter(|v| !v.contains("바꿔")) {
            let from = clean(t.split_whitespace().next().unwrap_or(""));
            if !from.is_empty() && from != to {
                return Some(SetupCommand::RenameAgent { from, to: clean(to.trim_end_matches("로").trim_end_matches("으로")) });
            }
        }
        // "A를 B로 이름 바꿔줘"
        if let Some(idx) = t.find("로 이름") {
            let head = &t[..idx];
            let mut parts = head.rsplitn(2, ' ');
            if let (Some(to), Some(from)) = (parts.next(), parts.next()) {
                let from = clean(from.trim_end_matches('를').trim_end_matches('을'));
                let to = clean(to);
                if !from.is_empty() && !to.is_empty() {
                    return Some(SetupCommand::RenameAgent { from, to });
                }
            }
        }
    }
    // Persona: "알베도 페르소나 냉정한 참모로 설정해줘"
    if has(&["페르소나", "성격", "역할"]) && has(&["설정", "바꿔", "으로 해", "로 해", "해줘"]) && !has(&["만들어"]) {
        let agent = clean(t.split_whitespace().next().unwrap_or(""));
        if let Some(p) = after(t, &["페르소나 ", "페르소나는 ", "성격은 ", "성격 ", "역할은 ", "역할 "]) {
            let persona = clean(p.trim_end_matches("로 설정해줘").trim_end_matches("으로 설정해줘")
                .trim_end_matches("로 바꿔줘").trim_end_matches("으로 바꿔줘")
                .trim_end_matches("로 해줘").trim_end_matches("으로 해줘"));
            if !agent.is_empty() && !persona.is_empty() {
                return Some(SetupCommand::SetPersona { agent, persona });
            }
        }
    }
    // Create session profile: "세션 만들어줘 이름은 gmail 주소는 https://mail.google.com"
    if has(&["세션", "로그인 프로필"]) && has(&["만들어", "생성", "추가해"]) {
        if let (Some(id), Some(origin)) = (
            after(t, &["이름은 ", "이름 ", "이름:"])
                .and_then(|v| v.split_whitespace().next().map(|w| w.to_string())),
            t.split_whitespace().find(|w| w.starts_with("https://")).map(|w| clean(w)),
        ) {
            return Some(SetupCommand::CreateSessionProfile { id, origin });
        }
    }
    // Create agent: "에이전트 만들어줘 이름은 알베도 역할은 참모"
    if has(&["에이전트"]) && has(&["만들어", "생성", "추가해"]) {
        let name = after(t, &["이름은 ", "이름 ", "이름:"]).unwrap_or_else(|| "새 에이전트".into());
        let role = after(t, &["역할은 ", "역할 ", "역할:"]);
        return Some(SetupCommand::CreateAgent { name, role });
    }
    // Conversational onboarding: "내 컴퓨터에 맞는 모델 추천해줘"
    if has(&["모델 추천", "맞는 모델", "모델 골라", "로컬 모델 시작", "처음 설정"]) {
        return Some(SetupCommand::RecommendModelPack);
    }
    // Create room: "그룹방 만들어줘 이름은 나자릭" / "나자릭 그룹방 만들어줘"
    if has(&["그룹방", "그룹 방", "대화방"]) && has(&["만들어", "생성", "열어"]) {
        let name = after(t, &["이름은 ", "이름 ", "이름:"])
            .unwrap_or_else(|| {
                let first = clean(t.split_whitespace().next().unwrap_or(""));
                if first.contains("그룹") || first.contains("대화방") { "새 그룹방".into() } else { first }
            });
        return Some(SetupCommand::CreateRoom { name });
    }
    None
}

pub async fn command(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let text = body["text"].as_str().unwrap_or("");
    let Some(cmd) = parse(text) else {
        return Json(json!({"handled": false})).into_response();
    };
    let result: Result<Value, String> = (|| {
        match cmd {
            SetupCommand::CreateRoom { name } => {
                let agent_ids: Vec<Value> = state.store.all(crate::kinds::agent::AGENT)
                    .iter().filter_map(|a| a["id"].as_str().map(|id| json!(id))).collect();
                let room = state.store.put(crate::kinds::room::ROOM, &json!({
                    "name": name, "agentIds": agent_ids, "routingMode": "discussion",
                    "rounds": 1, "maxTurns": 6, "toolsEnabled": true, "autoLearning": true,
                })).ok_or("그룹방을 만들 수 없습니다.")?;
                state.bus.record(crate::kinds::room::ROOM, &room);
                Ok(json!({"handled": true, "kind": "room", "room": room,
                          "message": format!("그룹방 '{name}' 만들었어. 에이전트 {}명 들어갔어.", agent_ids.len())}))
            }
            SetupCommand::CreateAgent { name, role } => {
                let (provider_id, model) = default_model(&state);
                let persona = role.as_deref().map(|r| format!("너는 {name}이다. 역할: {r}. 사용자의 지시를 수행하고 결과를 간결하게 보고한다."))
                    .unwrap_or_else(|| format!("너는 {name}이다. 사용자의 지시를 수행하고 결과를 간결하게 보고한다."));
                let mut record = json!({"name": name, "systemPrompt": persona, "enabled": true});
                if let Some(p) = provider_id { record["providerId"] = json!(p); }
                if let Some(m) = model { record["model"] = json!(m); }
                let agent = state.store.put(crate::kinds::agent::AGENT, &record)
                    .ok_or("에이전트를 만들 수 없습니다.")?;
                state.bus.record(crate::kinds::agent::AGENT, &agent);
                Ok(json!({"handled": true, "kind": "agent", "agent": agent,
                          "message": format!("에이전트 '{name}' 만들었어. 모델만 붙으면 바로 일해.")}))
            }
            SetupCommand::RenameAgent { from, to } => {
                let agent = find_agent(&state, &from).ok_or_else(|| format!("'{from}' 에이전트를 못 찾았어."))?;
                let id = agent["id"].as_str().unwrap_or("").to_string();
                let saved = state.store.patch_records(crate::kinds::agent::AGENT, &[id], &json!({"name": to}))
                    .and_then(|mut v| v.pop()).ok_or("이름을 바꿀 수 없습니다.")?;
                state.bus.record(crate::kinds::agent::AGENT, &saved);
                Ok(json!({"handled": true, "kind": "rename", "agent": saved,
                          "message": format!("이름을 '{to}'로 바꿨어.")}))
            }
            SetupCommand::SetPersona { agent: name, persona } => {
                let agent = find_agent(&state, &name).ok_or_else(|| format!("'{name}' 에이전트를 못 찾았어."))?;
                let id = agent["id"].as_str().unwrap_or("").to_string();
                let prompt = format!("너는 {name}이다. {persona}. 사용자의 지시를 수행하고 결과를 간결하게 보고한다.");
                let saved = state.store.patch_records(crate::kinds::agent::AGENT, &[id], &json!({"systemPrompt": prompt}))
                    .and_then(|mut v| v.pop()).ok_or("페르소나를 바꿀 수 없습니다.")?;
                state.bus.record(crate::kinds::agent::AGENT, &saved);
                Ok(json!({"handled": true, "kind": "persona", "agent": saved,
                          "message": format!("'{name}' 페르소나 바꿨어.")}))
            }
            SetupCommand::CreateSessionProfile { id, origin } => {
                let profile = crate::engine::session_profiles::create(
                    &state.config.data_dir, &id, &id, &origin)?;
                Ok(json!({"handled": true, "kind": "session_profile", "profile": profile,
                          "message": format!("세션 '{id}' 만들었어. 한 번 로그인하면 그다음부터 에이전트가 그 세션으로 일해.")}))
            }
            SetupCommand::RecommendModelPack => {
                let hardware = crate::engine::stage_hij::detect_hardware(&state);
                let (pack, fit, next) = model_pack(hardware.fast_budget_bytes(), hardware.disk_free_bytes);
                Ok(json!({"handled": true, "kind": "model_pack",
                          "pack": pack, "fitKo": fit, "nextKo": next,
                          "hardware": crate::engine::stage_hij::hardware_json(&hardware),
                          "message": format!("'{pack}' 팩이 맞아. {fit}. {next}. 숫자 설정은 없어 — 연결할지만 정하면 돼.")}))
            }
            SetupCommand::SetAvatar { agent: name } => {
                let agent = find_agent(&state, &name).ok_or_else(|| format!("'{name}' 에이전트를 못 찾았어."))?;
                let attachment_id = body["attachmentIds"].as_array()
                    .and_then(|a| a.first()).and_then(|v| v.as_str())
                    .ok_or("이미지를 채팅창에 붙여넣고 다시 말해줘.")?;
                let (file, bytes) = crate::engine::attachments::read(&state, attachment_id)?;
                if file["isImage"] != true { return Err("이미지 파일이 아니야.".into()); }
                let ext = match file["mimeType"].as_str().unwrap_or("") {
                    "image/png" => "png", "image/jpeg" => "jpg", "image/webp" => "webp",
                    _ => return Err("PNG/JPEG/WebP 이미지만 아바타로 쓸 수 있어.".into()),
                };
                let id = agent["id"].as_str().unwrap_or("").to_string();
                let filename = crate::engine::personas::save_avatar_public(&state, &id, &bytes, ext)?;
                let saved = state.store.patch_records(crate::kinds::agent::AGENT, &[id.clone()],
                    &json!({"avatarUrl": format!("/api/agents/{id}/avatar?v={filename}"), "avatarFile": filename}))
                    .and_then(|mut v| v.pop()).ok_or("아바타를 적용할 수 없습니다.")?;
                state.bus.record(crate::kinds::agent::AGENT, &saved);
                Ok(json!({"handled": true, "kind": "avatar", "agent": saved,
                          "message": format!("'{name}' 아이콘 적용했어.")}))
            }
        }
    })();
    match result {
        Ok(v) => Json(v).into_response(),
        Err(e) => Json(json!({"handled": true, "error": e})).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_korean_setup_commands() {
        assert_eq!(parse("그룹방 만들어줘 이름은 나자릭"),
            Some(SetupCommand::CreateRoom { name: "나자릭".into() }));
        assert_eq!(parse("나자릭 그룹방 만들어줘"),
            Some(SetupCommand::CreateRoom { name: "나자릭".into() }));
        assert_eq!(parse("에이전트 만들어줘 이름은 알베도 역할은 참모"),
            Some(SetupCommand::CreateAgent { name: "알베도".into(), role: Some("참모".into()) }));
        assert_eq!(parse("알베도를 수호자로 이름 바꿔줘"),
            Some(SetupCommand::RenameAgent { from: "알베도".into(), to: "수호자".into() }));
        assert_eq!(parse("알베도 아이콘 이걸로 해줘"),
            Some(SetupCommand::SetAvatar { agent: "알베도".into() }));
        assert!(matches!(parse("알베도 페르소나 냉정한 참모로 설정해줘"),
            Some(SetupCommand::SetPersona { .. })));
        assert_eq!(parse("세션 만들어줘 이름은 gmail 주소는 https://mail.google.com"),
            Some(SetupCommand::CreateSessionProfile { id: "gmail".into(), origin: "https://mail.google.com".into() }));
    }
    #[test]
    fn welcome_screen_golden_utterances_parse() {
        // The exact sentences on the empty group screen must keep working.
        assert_eq!(parse("그룹방 만들어줘 이름은 우리 팀"),
            Some(SetupCommand::CreateRoom { name: "우리 팀".into() }));
        assert_eq!(parse("에이전트 만들어줘 이름은 참모 역할은 회의 진행"),
            Some(SetupCommand::CreateAgent { name: "참모".into(), role: Some("회의 진행".into()) }));
    }
    #[test]
    fn model_pack_is_preset_only_and_honest() {
        const GIB: u64 = 1024 * 1024 * 1024;
        assert_eq!(parse("내 컴퓨터에 맞는 모델 추천해줘"), Some(SetupCommand::RecommendModelPack));
        assert_eq!(model_pack(0, 100 * GIB).0, "확인 필요");
        assert_eq!(model_pack(4 * GIB, 100 * GIB).0, "가볍게");
        assert_eq!(model_pack(8 * GIB, 100 * GIB).0, "보통");
        assert_eq!(model_pack(16 * GIB, 100 * GIB).0, "강하게");
        assert_eq!(model_pack(32 * GIB, 100 * GIB).0, "최대로");
        assert_eq!(model_pack(32 * GIB, 2 * GIB).0, "가볍게");
    }
    #[test]
    fn normal_chat_is_not_a_setup_command() {
        assert_eq!(parse("오늘 회의 내용 정리해줘"), None);
        assert_eq!(parse("그룹방에서 뭐 얘기했어?"), None);
        assert_eq!(parse(""), None);
    }
}
