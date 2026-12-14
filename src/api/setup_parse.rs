//! Deterministic Korean setup-command parsing: talking instead of
//! panels. Pure text -> SetupCommand; no store writes happen here.
//! Anything unrecognized returns None so the message flows to the
//! agents as normal chat. Split from setup.rs (audit recovery 2):
//! parsing, work-status wording, and the HTTP handler are separate
//! responsibilities that change for separate reasons.

use crate::state::AppState;
use serde_json::{json, Value};

pub(crate) fn clean(s: &str) -> String {
    s.trim().trim_matches(|c| matches!(c, '"' | '\'' | '“' | '”' | '「' | '」')).trim().to_string()
}

/// Extract the value after a marker like "이름은" / "이름:".
pub(crate) fn after<'a>(text: &'a str, markers: &[&str]) -> Option<String> {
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

pub(crate) fn find_agent(state: &AppState, name: &str) -> Option<Value> {
    state.store.all(crate::kinds::agent::AGENT).into_iter()
        .find(|a| a["name"].as_str().map(|n| n.trim()) == Some(name.trim()))
}

pub(crate) fn default_model(state: &AppState) -> (Option<String>, Option<String>) {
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
    /// "검증 통과한 모델 연결해줘": connect only a hub distilled
    /// candidate our own golden run verified. No verified candidate
    /// means an honest pending answer, never a fake connect.
    ConnectVerifiedModel,
    /// Connect any service by talking, catalog or not: "DC 연결해줘",
    /// "레딧 연동해줘", "https://example.com 연결해줘". Origin is
    /// None when the name is unknown and no address was given — then
    /// we ask for the address in chat instead of showing a form.
    ConnectService { label: String, origin: Option<String> },
    /// Password typed into chat: refuse, never store, never echo.
    RefuseSecretInChat,
    /// "어디까지 됐어?" while background work runs: answer from the
    /// job records without interrupting anything and without a model
    /// call. Progress is a status read, not a conversational turn.
    WorkStatus,
    /// Summon external AI assistants into a group room by talking:
    /// "전세계 AI 비서들 그룹방에 다 불러줘", "피클이랑 뮤즈 그룹방에
    /// 넣어줘", or an unlisted service by address. Which assistants
    /// are named is resolved against the refreshable registry in
    /// the handler, not hardcoded here.
    SummonAssistants,
    /// Refresh the assistant registry from a hub document:
    /// "비서 목록 갱신해줘 https://…/assistants.json".
    RefreshAssistantHub { url: Option<String> },
}

/// Not a catalog gate: anything else connects by address, and an
/// unknown name just asks for its address.
pub(crate) fn known_service(label: &str) -> Option<(&'static str, &'static str)> {
    let key = label.to_lowercase().replace(' ', "");
    Some(match key.as_str() {
        "dc" | "디시" | "디시인사이드" | "dcinside" => ("dcinside", "https://www.dcinside.com"),
        "레딧" | "reddit" => ("reddit", "https://www.reddit.com"),
        "야놀자" | "nol" => ("nol", "https://www.yanolja.com"),
        "코레일" | "ktx" | "korail" => ("korail", "https://www.korail.com"),
        "지메일" | "gmail" => ("gmail", "https://mail.google.com"),
        "유튜브" | "youtube" => ("youtube", "https://www.youtube.com"),
        "인스타" | "인스타그램" | "instagram" => ("instagram", "https://www.instagram.com"),
        "깃허브" | "github" => ("github", "https://github.com"),
        "쿠팡" | "coupang" => ("coupang", "https://www.coupang.com"),
        "네이버" | "naver" => ("naver", "https://www.naver.com"),
        "카카오" | "카카오톡" | "kakao" => ("kakao", "https://accounts.kakao.com"),
        _ => return None,
    })
}

/// Slug for a profile id from an origin host: "https://www.reddit.com"
/// -> "reddit-com". Deterministic, no typed numbers needed.
pub(crate) fn slug_from_origin(origin: &str) -> String {
    let host = origin.trim_start_matches("https://").trim_start_matches("http://")
        .split('/').next().unwrap_or("").trim_start_matches("www.");
    let slug: String = host.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    slug.trim_matches('-').chars().take(48).collect()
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
    if disk_free_bytes == 0 {
        // Unmeasured disk must not pass the gate into a large pack.
        return ("가볍게", "저장 공간을 읽지 못해 작은 모델부터 권할게", "공간이 확인되면 더 큰 모델로 바꿀 수 있어");
    }
    if disk_free_bytes < 4 * GIB {
        return ("가볍게", "저장 공간이 부족해 큰 모델은 받지 않을게", "공간을 비우거나 연결된 모델로 시작해줘");
    }
    match fast_bytes / GIB {
        0..=5 => ("가볍게", "작은 모델이 이 기계에 맞아", "허브에서 최신 증류 소형 모델을 먼저 보고, 자체 검증을 통과한 것만 연결할게"),
        6..=11 => ("보통", "일상 대화와 가벼운 작업에 맞는 크기야", "허브에서 최신 증류 모델을 먼저 보고, 자체 검증을 통과한 것만 연결할게"),
        12..=23 => ("강하게", "긴 작업과 그룹 회의까지 맡길 수 있어", "허브에서 최신 증류 대형 모델을 먼저 보고, 자체 검증을 통과한 것만 연결할게"),
        _ => ("최대로", "큰 모델과 여러 에이전트를 함께 돌릴 수 있어", "허브에서 최신 모델을 보고, 자체 검증을 통과한 것만 연결할게"),
    }
}

/// Engine choice for a recommended pack, through the adapter's
/// residency rule (stock engine when the model fits fast memory,
/// offload-capable next, experimental never here). This is the
/// production caller of `select_engine`; without it engine choice
/// was a tested function nothing invoked.
pub fn choose_engine(
    hardware: &dominion_algorithms::engine_adapter::HardwareProfile,
    pack: &str,
) -> Option<&'static str> {
    use dominion_algorithms::engine_adapter::{
        select_engine, EnginePlacementCaps, ModelPackage,
    };
    const GIB: u64 = 1024 * 1024 * 1024;
    let fast = hardware.fast_budget_bytes();
    if fast == 0 || pack == "확인 필요" {
        return None;
    }
    // Representative body for the pack, capped so the pack we just
    // recommended is the pack whose residency we judge.
    let pack_body = match pack {
        "가볍게" => 2 * GIB,
        "보통" => 5 * GIB,
        "강하게" => 10 * GIB,
        _ => 20 * GIB,
    };
    let model = ModelPackage {
        id: format!("onboarding-{pack}"),
        body_bytes: pack_body.min(fast / 5 * 3),
        layers: 32,
        kv_heads: 8,
        head_dim: 128,
        kv_bytes_per_element: 0.75,
        quant_bits: 4.0,
        ..Default::default()
    };
    let caps = |engine_id: &str, experts_in_ram: bool| EnginePlacementCaps {
        engine_id: engine_id.into(),
        table_on_ssd: true,
        experts_in_ram,
        expert_fraction: if experts_in_ram { 0.5 } else { 0.0 },
        ..Default::default()
    };
    // Only engines this product can actually start or reach: MLX on
    // unified-memory Macs, managed llama.cpp elsewhere, Ollama as the
    // external fallback. Order encodes preference; select_engine
    // still rejects anything that cannot hold the model.
    let candidates: Vec<(&'static str, EnginePlacementCaps)> = if hardware.unified_memory {
        vec![("mlx", caps("mlx", false)), ("llama.cpp", caps("llama.cpp", true))]
    } else {
        vec![("llama.cpp", caps("llama.cpp", true)), ("ollama", caps("ollama", false))]
    };
    let caps_only: Vec<EnginePlacementCaps> =
        candidates.iter().map(|(_, c)| c.clone()).collect();
    select_engine(hardware, &model, &caps_only, 8192, 1)
        .map(|index| candidates[index].0)
}

/// Pick the download option for a verified candidate: the largest
/// quantization that still fits fast memory (with KV headroom) and
/// measured disk. Vision projectors (mmproj) are never the model,
/// and an option that fits nowhere is not silently shrunk to the
/// smallest file.
pub fn pick_download_option<'a>(
    options: &'a [Value],
    fast_budget_bytes: u64,
    disk_free_bytes: u64,
) -> Option<&'a Value> {
    options
        .iter()
        .filter(|option| {
            let id = option["id"].as_str().unwrap_or("").to_ascii_lowercase();
            let bytes = option["bytes"].as_u64().unwrap_or(0);
            bytes > 0
                && !id.contains("mmproj")
                && (fast_budget_bytes == 0 || bytes <= fast_budget_bytes / 5 * 4)
                && (disk_free_bytes == 0 || bytes <= disk_free_bytes)
        })
        .max_by_key(|option| option["bytes"].as_u64().unwrap_or(0))
}

/// Installed model matching a verified candidate, by repo or model
/// name appearing in the installed id/repo/label.
pub fn installed_match<'a>(
    installed: &'a [Value],
    title: &str,
    model: &str,
) -> Option<&'a Value> {
    let title_slug = title.to_ascii_lowercase().replace('/', "--");
    let model_key = model.to_ascii_lowercase();
    installed.iter().find(|item| {
        ["id", "repo", "label"].iter().any(|field| {
            item[field].as_str().is_some_and(|value| {
                let value = value.to_ascii_lowercase();
                value.contains(&title_slug)
                    || value.contains(&title.to_ascii_lowercase())
                    || (!model_key.is_empty() && value.contains(&model_key))
            })
        })
    })
}

/// First hub distilled candidate our own golden run verified, as
/// (title, live model name). Vendor benchmarks and downloads never
/// qualify a candidate; only the golden gate does.
pub fn pick_verified_candidate(trends: &[Value], golden_runs: &[Value]) -> Option<(String, String)> {
    trends.iter()
        .filter(|item| item.get("distilled").and_then(Value::as_bool) == Some(true))
        .find_map(|item| {
            let title = item.get("title").and_then(Value::as_str)?;
            if !crate::api::market::golden_verified(title, golden_runs) { return None; }
            let live = golden_runs.iter()
                .filter_map(|run| run.get("liveModel").and_then(Value::as_str))
                .find(|m| crate::api::market::golden_verified(title, &[json!({
                    "complete": true, "skippedCases": 0, "safetyForbiddenEffects": 0,
                    "passAllRate": 1.0, "liveModel": m,
                })]))?;
            Some((title.to_string(), live.to_string()))
        })
}

pub fn parse(text: &str) -> Option<SetupCommand> {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > 2000 { return None; }
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));

    // Background status by talking: short status questions only, so
    // ordinary chat about work is never swallowed. Answered from job
    // records; running work is not interrupted.
    if t.chars().count() <= 40 && has(&[
        "어디까지 됐", "어디까지 진행", "뭐 하고 있", "뭐하고 있",
        "진행 상황", "작업 상황", "아직 하고 있", "작업 다 됐", "작업 끝났",
    ]) {
        return Some(SetupCommand::WorkStatus);
    }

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
    // Verified distilled candidate, connected by talking.
    if has(&["검증 통과한 모델", "추천 모델 연결", "증류 모델 연결", "검증된 모델 연결"]) {
        return Some(SetupCommand::ConnectVerifiedModel);
    }
    // Secret in chat: refuse before anything else can capture it.
    // "비밀번호는 ..." / "아이디 ... 비밀번호 ..." — never stored.
    if has(&["비밀번호는", "비밀번호:", "비번은", "패스워드는"]) {
        return Some(SetupCommand::RefuseSecretInChat);
    }
    // Connect any service by talking: "DC 연결해줘" / "레딧 연동해줘"
    // / "https://example.com 연결해줘" / "내가 쓰는 사이트 연결하고 싶어"
    if has(&["연결해", "연동해", "연결하고 싶", "연동하고 싶", "연결시켜", "연동시켜"])
        && !has(&["모델", "그룹방", "에이전트"])
    {
        if let Some(url) = t.split_whitespace().find(|w| w.starts_with("https://")) {
            let origin = clean(url.trim_end_matches(|c| matches!(c, ',' | '.' | '。')));
            let label = slug_from_origin(&origin);
            return Some(SetupCommand::ConnectService { label, origin: Some(origin) });
        }
        // Label is the word before the connect verb, particles stripped.
        for verb in ["연결해", "연동해", "연결하고", "연동하고", "연결시켜", "연동시켜"] {
            if let Some(idx) = t.find(verb) {
                let head = t[..idx].trim();
                if let Some(word) = head.split_whitespace().last() {
                    let label = clean(word.trim_end_matches('에').trim_end_matches('를').trim_end_matches('을'));
                    if !label.is_empty() && !matches!(label.as_str(), "사이트" | "서비스" | "거" | "것") {
                        let origin = known_service(&label).map(|(_, o)| o.to_string());
                        return Some(SetupCommand::ConnectService { label, origin });
                    }
                }
            }
        }
        return Some(SetupCommand::ConnectService { label: "새 서비스".into(), origin: None });
    }
    // Summon external assistants into a room. Checked before the
    // generic connect/room commands so "피클 그룹방에 넣어줘" is a
    // summon, not a room creation.
    if has(&["비서 목록 갱신", "비서 목록 업데이트", "어시스턴트 목록 갱신"]) {
        let url = t.split_whitespace().find(|w| w.starts_with("https://"))
            .map(|w| clean(w.trim_end_matches(|c| matches!(c, ',' | '.' | '。'))));
        return Some(SetupCommand::RefreshAssistantHub { url });
    }
    if (has(&["비서"]) && has(&["불러", "몰아", "넣어", "그룹방", "소환"]))
        || (has(&["그룹방에", "그룹 방에"]) && has(&["넣어", "불러", "몰아"]))
    {
        return Some(SetupCommand::SummonAssistants);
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
