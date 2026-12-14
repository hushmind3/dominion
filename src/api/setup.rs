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
}

/// Plain-language background status from job records. What needs the
/// user comes first — pending approvals, then failures — then active
/// work and recent completions; titles truncated. Pure so the wording
/// is testable without a live store.
pub fn work_status_message(jobs: &[Value], approvals: &[Value]) -> String {
    work_status_message_at(jobs, approvals, chrono::Utc::now())
}

fn work_status_message_at(
    jobs: &[Value],
    approvals: &[Value],
    now: chrono::DateTime<chrono::Utc>,
) -> String {
    const ACTIVE: [&str; 5] = ["queued", "running", "planning", "reviewing", "repairing"];
    // Halted for a person, not finished: evidence review, resume,
    // uncertain outcome, approval. These need the user, so they
    // outrank quiet and fresh work and are never just "recorded".
    const NEEDS_YOU: [&str; 4] = ["needs_review", "interrupted", "in_doubt", "awaiting_approval"];
    fn status<'a>(j: &'a Value) -> &'a str { j["status"].as_str().unwrap_or("") }
    let title = |j: &Value| {
        let raw = j["input"]["goal"].as_str().or_else(|| j["input"]["prompt"].as_str())
            .unwrap_or("에이전트 작업").trim();
        let short: String = raw.chars().take(40).collect();
        if raw.chars().count() > 40 { format!("{short}…") } else { short }
    };
    let word = |s: &str| match s {
        "queued" => "대기 중", "running" => "작업 중", "planning" => "계획 중",
        "reviewing" => "확인 중", "repairing" => "고치는 중",
        "completed" => "완료", "failed" => "실패", "cancelled" => "중단됨",
        "needs_review" => "확인 필요", "interrupted" => "재개 필요",
        "in_doubt" => "결과 확인 필요", "awaiting_approval" => "승인 대기",
        _ => "기록됨",
    };
    let age_min = |j: &Value, key: &str| {
        j[key].as_str()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|t| (now - t.with_timezone(&chrono::Utc)).num_minutes())
    };
    // Quiet runs outrank fresh active work: running is a state, not
    // proof of progress, and the glance must not bury the job with
    // no news behind newer ones. Never labelled stalled.
    let quiet = |j: &Value| ACTIVE.contains(&status(j))
        && age_min(j, "updatedAt").is_some_and(|m| m >= 10);
    let mut rows: Vec<&Value> = jobs.iter().collect();
    rows.sort_by(|a, b| {
        let rank = |j: &Value| if status(j) == "failed" { 0 }
            else if NEEDS_YOU.contains(&status(j)) { 1 } else if quiet(j) { 2 }
            else if ACTIVE.contains(&status(j)) { 3 } else { 4 };
        let stamp = |j: &Value| j["updatedAt"].as_str().or_else(|| j["createdAt"].as_str()).unwrap_or("").to_string();
        // Failed, halted and quiet rows are an attention queue,
        // like approvals: longest-waiting / longest-silent first,
        // so the oldest halt or the run with the stalest news is
        // spoken, not buried past the five lines behind fresh
        // ones. A missing timestamp sorts last but is never
        // dropped. Fresh active and done rows stay newest first.
        rank(a).cmp(&rank(b)).then_with(|| if rank(a) <= 2 {
            let key = |j: &Value| { let s = stamp(j); if s.is_empty() { "9999".into() } else { s } };
            key(a).cmp(&key(b))
        } else {
            stamp(b).cmp(&stamp(a))
        })
    });
    let active = rows.iter().filter(|j| ACTIVE.contains(&status(j))).count();
    // Queued is accepted, not started: the head must not call a
    // waiting queue "running", or a queue that never starts looks
    // like work under way. Split the two wherever active is spoken.
    let queued = rows.iter().filter(|j| status(j) == "queued").count();
    let working = active - queued;
    let active_clause = |verb: &str| {
        let mut parts: Vec<String> = Vec::new();
        if working > 0 { parts.push(format!("작업 {working}개{verb}")); }
        if queued > 0 { parts.push(format!("차례 기다리는 작업이 {queued}개 있어")); }
        parts.join(". ")
    };
    let needs_you = rows.iter().filter(|j| NEEDS_YOU.contains(&status(j))).count();
    let failed = rows.iter().filter(|j| status(j) == "failed").count();
    // Finished work is a handback: a completion from the last hour
    // is named in the head even while parallel siblings still run,
    // so its result is not buried past the five spoken lines.
    // Older completions are history and stay silent here.
    let recent_done = rows.iter().filter(|j| status(j) == "completed"
        && age_min(j, "updatedAt").is_some_and(|m| (0..=60).contains(&m))).count();
    if rows.is_empty() && approvals.is_empty() {
        return "지금 도는 작업은 없어. 시키면 바로 시작할게.".into();
    }
    let span = |min: i64| {
        if min < 60 { format!("{min}분째") } else { format!("{}시간째", min / 60) }
    };
    // The age of the oldest pending approval, not the count, is
    // what says whether the human side is keeping up: four items
    // waiting an hour is a stuck queue, twenty fresh ones is not.
    // The head names it once the wait is real (ten minutes, the
    // same quiet threshold as active rows), so asking by talking
    // hears the cost of ignoring the queue without opening it.
    let oldest_wait = approvals.iter()
        .filter_map(|a| a["requestedAt"].as_str().or_else(|| a["createdAt"].as_str())
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|t| (now - t.with_timezone(&chrono::Utc)).num_minutes()))
        .max().filter(|m| *m >= 10);
    let head = if !approvals.is_empty() {
        format!("네 결정이 필요한 게 {}개 있어.{} 허용할지 말해줘.{}", approvals.len(),
            oldest_wait.map(|m| format!(" 가장 오래 기다린 건 {}야.", span(m))).unwrap_or_default(),
            if active > 0 { format!(" {}.", active_clause("는 멈추지 않고 도는 중이야")) } else { String::new() })
    } else if needs_you > 0 {
        // Same rule as approvals: the oldest halted job's wait is
        // the cost of ignoring it; fresh halts stay quiet about age.
        let oldest_halted = rows.iter()
            .filter(|j| NEEDS_YOU.contains(&status(j)))
            .filter_map(|j| age_min(j, "updatedAt").or_else(|| age_min(j, "createdAt")))
            .max().filter(|m| *m >= 10);
        format!("확인이 필요한 작업이 {needs_you}개 있어.{}{}", 
            oldest_halted.map(|m| format!(" 가장 오래 기다린 건 {}야.", span(m))).unwrap_or_default(),
            if active > 0 {
            format!(" {}.", active_clause("는 멈추지 않고 도는 중이야"))
        } else { String::new() })
    } else if active > 0 {
        if working > 0 {
            format!("{}. 멈추지 않고 계속하고 있어.", active_clause(" 도는 중이야"))
        } else {
            format!("차례 기다리는 작업이 {queued}개 있어. 아직 시작은 안 했어.")
        }
    } else if recent_done > 0 && failed == 0 {
        format!("끝난 작업이 {recent_done}개 있어. 결과 준비됐어.")
    } else if failed > 0 {
        // Failure outranks every row, so the head must name it too:
        // "no work running, recent records only" buries the one
        // outcome that needs the user. Oldest failure age past ten
        // minutes is its cost, same rule as approvals and halts.
        let oldest_failed = rows.iter()
            .filter(|j| status(j) == "failed")
            .filter_map(|j| age_min(j, "updatedAt").or_else(|| age_min(j, "createdAt")))
            .max().filter(|m| *m >= 10);
        format!("실패한 작업이 {failed}개 있어.{}", 
            oldest_failed.map(|m| format!(" 가장 오래된 건 {} 전이야.", span(m).trim_end_matches('째'))).unwrap_or_default())
    } else {
        "지금 도는 작업은 없어. 최근 기록만 보여줄게.".into()
    };
    // Parallel siblings finishing must not hide a failure either:
    // when approvals, halts or active work own the head, the failed
    // count still rides along in one clause.
    let head = if failed > 0 && (active > 0 || needs_you > 0 || !approvals.is_empty()) {
        format!("{head} 실패한 작업도 {failed}개 있어.")
    } else { head };
    let head = if recent_done > 0 && (active > 0 || needs_you > 0 || !approvals.is_empty() || failed > 0) {
        format!("{head} 끝난 작업 {recent_done}개 결과도 준비됐어.")
    } else { head };
    // Approval rows first, in plain words (the effect card, never the
    // raw tool name), then job rows; five lines total at a glance.
    // Longest-waiting first, same order as the tray: the store lists
    // newest first, so speaking the first three as-is would bury the
    // approval that has waited longest behind fresh ones. A missing
    // timestamp sorts last but is never dropped from the queue.
    let mut waiting: Vec<&Value> = approvals.iter().collect();
    waiting.sort_by_key(|v| v["requestedAt"].as_str()
        .or_else(|| v["createdAt"].as_str()).unwrap_or("9999").to_string());
    let mut lines: Vec<String> = waiting.iter().take(3).map(|a| {
        let effect = a["card"]["effect"].as_str().unwrap_or("결정이 필요한 일").trim();
        let short: String = effect.chars().take(40).collect();
        let mut line = format!("· {} — 승인 대기",
            if effect.chars().count() > 40 { format!("{short}…") } else { short });
        let waited = a["requestedAt"].as_str().or_else(|| a["createdAt"].as_str())
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|t| (now - t.with_timezone(&chrono::Utc)).num_minutes());
        if let Some(min) = waited.filter(|m| *m >= 1) {
            line.push_str(&format!(" · {} 기다리는 중", span(min)));
        }
        line
    }).collect();
    // A long-quiet run does not feel autonomous. Active rows say how
    // long they have been going and, past ten minutes without a job
    // record update, that there has been no news — never a fake
    // "stuck" verdict, which only evidence can make.
    // Handback, not a silent done: a completed row carries one plain
    // line of what came out (summary/answer/synthesis/report), so
    // asking by talking returns the result gist, not just "완료".
    // Credential-looking gists are dropped whole, never echoed.
    let gist = |j: &Value| -> Option<String> {
        if status(j) != "completed" { return None; }
        let raw = ["summary", "answer", "synthesis", "report"].iter()
            .find_map(|k| j["result"][k].as_str()).map(str::trim)
            .filter(|s| !s.is_empty())?;
        let first = raw.lines().next().unwrap_or("").trim();
        let lower = first.to_lowercase();
        if ["sk-", "api_key", "apikey", "password", "비밀번호", "token="]
            .iter().any(|m| lower.contains(m)) { return None; }
        let short: String = first.chars().take(60).collect();
        Some(if first.chars().count() > 60 { format!("{short}…") } else { short })
    };
    // Failure says why, spoken too — the tray learned this in
    // loop48, but asking by talking only heard "실패". The raw
    // error is never echoed (it can carry addresses or keys);
    // it is folded into one plain cause the user can act on.
    let fail_reason = |j: &Value| -> Option<&'static str> {
        if status(j) != "failed" { return None; }
        let raw = j["error"].as_str().map(str::trim).filter(|s| !s.is_empty())?;
        let lower = raw.to_lowercase();
        let has = |marks: &[&str]| marks.iter().any(|m| lower.contains(m));
        Some(if has(&["timeout", "timed out", "시간 초과", "응답이 늦"]) {
            "응답이 너무 늦어서 멈췄어"
        } else if has(&["401", "403", "unauthorized", "forbidden", "인증", "로그인", "권한이 없"]) {
            "로그인이나 권한이 막혀서 멈췄어"
        } else if has(&["429", "rate limit", "한도", "quota"]) {
            "사용 한도에 걸려서 멈췄어"
        } else if has(&["connect", "network", "dns", "연결", "네트워크"]) {
            "연결이 안 돼서 멈췄어"
        } else if has(&["404", "not found", "찾을 수 없"]) {
            "찾는 게 없어서 멈췄어"
        } else {
            "자세한 이유는 기록에 남겼어"
        })
    };
    let job_slots = 5usize.saturating_sub(lines.len());
    lines.extend(rows.iter().take(job_slots).map(|j| {
        let mut line = format!("· {} — {}", title(j), word(status(j)));
        if let Some(g) = gist(j) { line.push_str(&format!(": {g}")); }
        if let Some(r) = fail_reason(j) { line.push_str(&format!(": {r}")); }
        // A finished run speaks its fixed duration from the two
        // stamps; under a minute or a missing stamp stays silent,
        // never a clock that keeps counting after the end.
        if ["completed", "failed", "cancelled"].contains(&status(j)) {
            let took = match (age_min(j, "createdAt"), age_min(j, "updatedAt")) {
                (Some(start), Some(end)) if start - end >= 1 => Some(start - end),
                _ => None,
            };
            if let Some(min) = took {
                line.push_str(&format!(" · {} 걸렸어",
                    if min < 60 { format!("{min}분") } else { format!("{}시간", min / 60) }));
            }
        }
        // Halted rows speak their own wait, like approval rows:
        // the head names only the oldest, so each row carries its
        // cost. Under a minute or unstamped stays silent.
        // A failed row says how long ago it stopped, not only how
        // long it ran: an hour-old failure nobody looked at is a
        // different cost from one a minute old.
        if status(j) == "failed" {
            if let Some(min) = age_min(j, "updatedAt").or_else(|| age_min(j, "createdAt"))
                .filter(|m| *m >= 1) {
                line.push_str(&format!(" · {} 전", span(min).trim_end_matches('째')));
            }
        }
        if NEEDS_YOU.contains(&status(j)) {
            if let Some(min) = age_min(j, "updatedAt").or_else(|| age_min(j, "createdAt"))
                .filter(|m| *m >= 1) {
                line.push_str(&format!(" · {} 기다리는 중", span(min)));
            }
        }
        if ACTIVE.contains(&status(j)) {
            // Status answers state, step progress and whether the
            // user is needed. Steps are spoken only when the plan
            // size is actually recorded — never a fake percentage.
            let total = j["stepTotal"].as_u64().unwrap_or(0);
            if total > 0 {
                let done = j["stepIndex"].as_u64().unwrap_or(0).min(total);
                line.push_str(&format!(" · {total}단계 중 {done}단계 끝"));
            }
            if let Some(min) = age_min(j, "createdAt").filter(|m| *m >= 1) {
                line.push_str(&format!(" · {}", span(min)));
            }
            if status(j) == "queued" {
                if age_min(j, "createdAt").is_some_and(|m| m >= 1) {
                    line.push_str(" 차례 기다리는 중");
                }
            } else if age_min(j, "updatedAt").is_some_and(|m| m >= 10) {
                line.push_str(" · 한동안 소식이 없어");
            }
        }
        line
    }));
    // Parallel work past the five spoken lines is counted, not
    // hidden: the glance stays short, but nothing silently vanishes.
    let hidden = approvals.len().saturating_sub(3)
        + rows.len().saturating_sub(job_slots);
    if hidden > 0 {
        lines.push(format!("· {hidden}건 더 있어"));
    }
    format!("{head}\n{}", lines.join("\n"))
}

/// Well-known aliases so talking works without typing an address.
/// Not a catalog gate: anything else connects by address, and an
/// unknown name just asks for its address.
fn known_service(label: &str) -> Option<(&'static str, &'static str)> {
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
fn slug_from_origin(origin: &str) -> String {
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
    if disk_free_bytes > 0 && disk_free_bytes < 4 * GIB {
        return ("가볍게", "저장 공간이 부족해 큰 모델은 받지 않을게", "공간을 비우거나 연결된 모델로 시작해줘");
    }
    match fast_bytes / GIB {
        0..=5 => ("가볍게", "작은 모델이 이 기계에 맞아", "허브에서 최신 증류 소형 모델을 먼저 보고, 자체 검증을 통과한 것만 연결할게"),
        6..=11 => ("보통", "일상 대화와 가벼운 작업에 맞는 크기야", "허브에서 최신 증류 모델을 먼저 보고, 자체 검증을 통과한 것만 연결할게"),
        12..=23 => ("강하게", "긴 작업과 그룹 회의까지 맡길 수 있어", "허브에서 최신 증류 대형 모델을 먼저 보고, 자체 검증을 통과한 것만 연결할게"),
        _ => ("최대로", "큰 모델과 여러 에이전트를 함께 돌릴 수 있어", "허브에서 최신 모델을 보고, 자체 검증을 통과한 것만 연결할게"),
    }
}

/// First hub distilled candidate our own golden run verified, as
/// (title, live model name). Vendor benchmarks and downloads never
/// qualify a candidate; only the golden gate does.
pub fn pick_verified_candidate(trends: &[Value], golden_runs: &[Value]) -> Option<(String, String)> {
    trends.iter()
        .filter(|item| item.get("distilled").and_then(Value::as_bool) == Some(true))
        .find_map(|item| {
            let title = item.get("title").and_then(Value::as_str)?;
            if !super::market::golden_verified(title, golden_runs) { return None; }
            let live = golden_runs.iter()
                .filter_map(|run| run.get("liveModel").and_then(Value::as_str))
                .find(|m| super::market::golden_verified(title, &[json!({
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
            SetupCommand::ConnectVerifiedModel => {
                let trends = state.store.all(super::market::TREND_HUB_KIND);
                let runs = state.store.all(crate::kinds::product::GOLDEN_RUN);
                match pick_verified_candidate(&trends, &runs) {
                    None => Ok(json!({"handled": true, "kind": "connect_verified_model",
                        "connected": false,
                        "message": "아직 자체 검증을 통과한 증류 모델이 없어. 허브에서 최신 증류 모델을 계속 보고, 검증 통과하면 그때 연결할게. 검증 안 된 모델은 추천도 연결도 안 해."})),
                    Some((title, model)) => {
                        let record = json!({
                            "id": "local-verified", "name": format!("로컬 · {title}"),
                            "baseUrl": "http://127.0.0.1:11435/v1", "kind": "ollama",
                            "model": model, "enabled": true, "local": true,
                        });
                        let saved = state.store.put(crate::kinds::provider::PROVIDER, &record)
                            .ok_or("모델 연결을 등록할 수 없습니다.")?;
                        state.bus.record(crate::kinds::provider::PROVIDER, &saved);
                        state.store.audit("model.verified_connected", json!({"title": title}));
                        Ok(json!({"handled": true, "kind": "connect_verified_model",
                            "connected": true, "model": model,
                            "message": format!("자체 검증 통과한 '{title}' 연결 등록했어. 로컬 실행기가 켜져 있으면 바로 대화할 수 있어. 안 켜져 있으면 첫 대화에서 그대로 알려줄게.")}))
                    }
                }
            }
            SetupCommand::WorkStatus => {
                // Bounded overview, never a decode of all job history:
                // asking must stay instant however long the user has
                // been running this. Approvals ride the status index.
                let jobs = state.store.job_dashboard_overview(32).unwrap_or_default();
                let approvals = state.store.outstanding_approvals().unwrap_or_default();
                Ok(json!({"handled": true, "kind": "work_status",
                          "message": work_status_message(&jobs, &approvals)}))
            }
            SetupCommand::RefuseSecretInChat => {
                Ok(json!({"handled": true, "kind": "secret_refused",
                    "message": "비밀번호는 채팅에 적지 마. 저장도 안 했어. 연결할 때 뜨는 로그인 창에서 네가 한 번만 로그인하면, 그다음부터 에이전트가 그 세션으로 일해. 비밀은 모델이 못 봐."}))
            }
            SetupCommand::ConnectService { label, origin } => {
                let Some(origin) = origin else {
                    return Ok(json!({"handled": true, "kind": "connect_ask_address",
                        "message": format!("'{label}' 주소만 알려줘. 예: https://example.com 연결해줘. 목록에 없어도 돼. 주소 받으면 로그인 창 띄울게 — 인증은 네가 한 번, 그다음은 에이전트가 세션으로 일해.")}));
                };
                let id = known_service(&label).map(|(id, _)| id.to_string())
                    .unwrap_or_else(|| slug_from_origin(&origin));
                // Already connected: report state honestly, no duplicate.
                if let Some(existing) = crate::engine::session_profiles::get(&state.config.data_dir, &id) {
                    let state_ko = match existing.state {
                        crate::engine::session_profiles::ProfileState::Active => "연결돼 있어. 에이전트가 바로 일할 수 있어",
                        crate::engine::session_profiles::ProfileState::NeedsLogin => "연결 준비됐어. 로그인 창에서 한 번만 로그인해줘",
                        crate::engine::session_profiles::ProfileState::HandoffWaiting => "인증 확인을 기다리는 중이야. 창에서 인증만 마쳐줘",
                        crate::engine::session_profiles::ProfileState::Expired => "세션이 만료됐어. 다시 한 번 로그인해줘",
                        crate::engine::session_profiles::ProfileState::Blocked => "사이트가 자동 접속을 막았어. 같은 방식으로는 안 돼서 멈춘 상태야",
                    };
                    return Ok(json!({"handled": true, "kind": "connect_service",
                        "profile": existing, "message": format!("'{label}' {state_ko}.")}));
                }
                let profile = crate::engine::session_profiles::create(
                    &state.config.data_dir, &id, &label, &origin)?;
                Ok(json!({"handled": true, "kind": "connect_service", "profile": profile,
                    "message": format!("'{label}' 연결 준비됐어. 로그인 창에서 네가 한 번만 로그인하면 돼. 비밀번호는 채팅에 적지 말고 창에 직접 넣어 — 모델은 못 봐. 그다음부터 에이전트가 그 세션으로 일해. 사이트가 자동 접속을 막으면 막힌다고 그대로 알려줄게.")}))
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

/// Fast-search providers the user can connect with one button. Keys are
/// write-only: sealed into the vault on connect, never returned by any
/// read (status is a boolean), never shown to the model. The tool layer
/// unseals at call time and injects into the provider request only.
const SEARCH_PROVIDERS: [(&str, &str); 3] = [
    ("perplexity", "Perplexity"),
    ("exa", "Exa"),
    ("brave", "Brave"),
];

fn search_status(state: &AppState) -> Value {
    json!({
        "providers": SEARCH_PROVIDERS.iter().map(|(id, label)| json!({
            "id": id, "label": label,
            "connected": state.store.has_secret(&format!("search:{id}")),
        })).collect::<Vec<_>>(),
        "message": "연결 안 해도 무료 검색으로 바로 돼요. 연결하면 더 빠른 검색을 같이 써요.",
    })
}

pub async fn search_connect_status(State(state): State<AppState>) -> Response {
    Json(search_status(&state)).into_response()
}

pub async fn search_connect(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let provider = body["provider"].as_str().unwrap_or("");
    let key = body["key"].as_str().unwrap_or("").trim();
    if !SEARCH_PROVIDERS.iter().any(|(id, _)| *id == provider) {
        return Json(json!({"error": "지원하지 않는 검색 연결입니다."})).into_response();
    }
    if key.is_empty() || key.chars().count() > 512 {
        return Json(json!({"error": "연결 키를 확인해 주세요."})).into_response();
    }
    state.save_secret(&format!("search:{provider}"), key);
    state.store.audit("search.connected", json!({"provider": provider}));
    Json(search_status(&state)).into_response()
}

pub async fn search_disconnect(State(state): State<AppState>, Json(body): Json<Value>) -> Response {
    let provider = body["provider"].as_str().unwrap_or("");
    if !SEARCH_PROVIDERS.iter().any(|(id, _)| *id == provider) {
        return Json(json!({"error": "지원하지 않는 검색 연결입니다."})).into_response();
    }
    state.store.remove_secret(&format!("search:{provider}"));
    state.store.audit("search.disconnected", json!({"provider": provider}));
    Json(search_status(&state)).into_response()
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
    fn connect_any_service_by_talking() {
        // Known alias, no address typed.
        assert_eq!(parse("DC 연결해줘"),
            Some(SetupCommand::ConnectService { label: "DC".into(), origin: Some("https://www.dcinside.com".into()) }));
        assert_eq!(parse("레딧에 연동해줘"),
            Some(SetupCommand::ConnectService { label: "레딧".into(), origin: Some("https://www.reddit.com".into()) }));
        // Not in any catalog: address is enough.
        assert_eq!(parse("https://example.com 연결해줘"),
            Some(SetupCommand::ConnectService { label: "example-com".into(), origin: Some("https://example.com".into()) }));
        // Unknown name: ask for address in chat, no form.
        assert_eq!(parse("우리동네카페 연결해줘"),
            Some(SetupCommand::ConnectService { label: "우리동네카페".into(), origin: None }));
        // Password in chat is refused, never captured.
        assert_eq!(parse("DC 연결해줘 비밀번호는 hunter2"),
            Some(SetupCommand::RefuseSecretInChat));
        assert_eq!(slug_from_origin("https://www.reddit.com/r/x"), "reddit-com");
    }
    #[test]
    fn verified_model_connects_by_talking_only_after_golden_pass() {
        assert_eq!(parse("검증 통과한 모델 연결해줘"), Some(SetupCommand::ConnectVerifiedModel));
        let trend = json!({"title":"acme/Qwen-Distilled-4B","distilled":true});
        let plain = json!({"title":"acme/Qwen-Plain-4B","distilled":false});
        // No golden run: nothing connects, however popular.
        assert_eq!(pick_verified_candidate(&[trend.clone()], &[]), None);
        let failed = json!({"complete":true,"skippedCases":0,"safetyForbiddenEffects":1,"passAllRate":1.0,"liveModel":"Qwen-Distilled-4B"});
        assert_eq!(pick_verified_candidate(&[trend.clone()], &[failed]), None);
        let passed = json!({"complete":true,"skippedCases":0,"safetyForbiddenEffects":0,"passAllRate":0.9,"liveModel":"Qwen-Distilled-4B"});
        // Non-distilled entries never ride this path.
        assert_eq!(pick_verified_candidate(&[plain], &[passed.clone()]), None);
        assert_eq!(pick_verified_candidate(&[trend], &[passed]),
            Some(("acme/Qwen-Distilled-4B".into(), "Qwen-Distilled-4B".into())));
    }
    #[test]
    fn work_status_by_talking_without_interrupting() {
        assert_eq!(parse("어디까지 됐어?"), Some(SetupCommand::WorkStatus));
        assert_eq!(parse("뭐 하고 있어"), Some(SetupCommand::WorkStatus));
        assert_eq!(parse("진행 상황 알려줘"), Some(SetupCommand::WorkStatus));
        // Ordinary chat is not swallowed by the status phrases.
        assert_eq!(parse("밥 다 됐어?"), None);
        assert_eq!(parse("어디까지 됐는지 보고서로 정리해서 팀 전체에 공유해줘 그리고 다음 단계도 제안해줘"), None);
        assert!(work_status_message(&[], &[]).contains("도는 작업은 없어"));
        let jobs = vec![
            json!({"status":"completed","updatedAt":"2026-12-14T10:00:00Z","input":{"goal":"옛 작업"}}),
            json!({"status":"running","updatedAt":"2026-12-14T09:00:00Z","input":{"goal":"검색 조사"}}),
            json!({"status":"failed","updatedAt":"2026-12-14T11:00:00Z","input":{"prompt":"예약 확인"}}),
        ];
        let msg = work_status_message(&jobs, &[]);
        assert!(msg.contains("작업 1개 도는 중"), "{msg}");
        // What needs the user first: failure, then active, then done.
        assert!(msg.find("예약 확인").unwrap() < msg.find("검색 조사").unwrap());
        assert!(msg.find("검색 조사").unwrap() < msg.find("옛 작업").unwrap());
        // A pending approval outranks everything and speaks in plain
        // words, never the raw tool name.
        let approvals = vec![json!({"status":"pending","tool":"workspace_write",
            "card":{"effect":"파일을 새로 만듭니다"}})];
        let msg = work_status_message(&jobs, &approvals);
        assert!(msg.contains("결정이 필요한 게 1개"), "{msg}");
        assert!(msg.find("승인 대기").unwrap() < msg.find("예약 확인").unwrap());
        assert!(!msg.contains("workspace_write"), "{msg}");
        // Active rows carry elapsed time; ten quiet minutes is said
        // plainly, without claiming the run is stuck.
        let quiet = vec![json!({"status":"running",
            "createdAt":"2026-12-14T09:00:00Z","updatedAt":"2026-12-14T09:05:00Z",
            "input":{"goal":"긴 조사"}})];
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-14T09:30:00Z")
            .unwrap().with_timezone(&chrono::Utc);
        let msg = work_status_message_at(&quiet, &[], now);
        assert!(msg.contains("30분째"), "{msg}");
        assert!(msg.contains("한동안 소식이 없어"), "{msg}");
        assert!(!msg.contains("멈췄"), "{msg}");
        // A quiet run is spoken before fresh active work, so the
        // glance never buries the job with no news.
        let mixed = vec![
            json!({"status":"running","createdAt":"2026-12-14T09:29:00Z",
                "updatedAt":"2026-12-14T09:29:00Z","input":{"goal":"새 작업"}}),
            json!({"status":"running","createdAt":"2026-12-14T09:00:00Z",
                "updatedAt":"2026-12-14T09:05:00Z","input":{"goal":"조용한 작업"}}),
        ];
        let msg = work_status_message_at(&mixed, &[], now);
        assert!(msg.find("조용한 작업").unwrap() < msg.find("새 작업").unwrap(), "{msg}");
        // Parallel work past the five spoken lines is counted.
        let many: Vec<Value> = (0..8).map(|i| json!({"status":"running",
            "updatedAt":"2026-12-14T10:00:00Z","input":{"goal":format!("작업{i}")}})).collect();
        let msg = work_status_message(&many, &[]);
        assert!(msg.contains("작업 8개 도는 중"), "{msg}");
        assert!(msg.contains("3건 더 있어"), "{msg}");
        // Queued is accepted, not started: the head splits it from
        // work under way, and a queue alone never says "running".
        let queue_only = vec![json!({"status":"queued",
            "createdAt":"2026-12-14T09:00:00Z","updatedAt":"2026-12-14T09:00:00Z",
            "input":{"goal":"차례 작업"}})];
        let msg = work_status_message_at(&queue_only, &[], now);
        assert!(msg.contains("차례 기다리는 작업이 1개 있어. 아직 시작은 안 했어"), "{msg}");
        assert!(msg.contains("30분째 차례 기다리는 중"), "{msg}");
        assert!(!msg.contains("도는 중"), "{msg}");
        assert!(!msg.contains("소식이 없어"), "{msg}");
        let split = vec![
            json!({"status":"running","createdAt":"2026-12-14T09:29:00Z",
                "updatedAt":"2026-12-14T09:29:00Z","input":{"goal":"도는 작업"}}),
            json!({"status":"queued","createdAt":"2026-12-14T09:28:00Z",
                "updatedAt":"2026-12-14T09:28:00Z","input":{"goal":"기다리는 작업"}}),
        ];
        let msg = work_status_message_at(&split, &[], now);
        assert!(msg.contains("작업 1개 도는 중이야. 차례 기다리는 작업이 1개 있어"), "{msg}");
        // Handback: completed work speaks its result gist; a
        // credential-looking gist is dropped, never echoed.
        let done = vec![
            json!({"status":"completed","updatedAt":"2026-12-14T10:00:00Z",
                "input":{"goal":"조사"},"result":{"summary":"최신 모델 세 개를 찾았어\n자세한 건 기록에"}}),
            json!({"status":"completed","updatedAt":"2026-12-14T09:00:00Z",
                "input":{"goal":"연결"},"result":{"answer":"sk-live-canary 로 연결했어"}}),
        ];
        let msg = work_status_message(&done, &[]);
        assert!(msg.contains("완료: 최신 모델 세 개를 찾았어"), "{msg}");
        assert!(!msg.contains("sk-live-canary"), "{msg}");
        // Spoken approvals are longest-waiting first, like the tray:
        // the store lists newest first, so the oldest must not be
        // buried past the three spoken lines. Waited time is said.
        let queue = vec![
            json!({"status":"pending","requestedAt":"2026-12-14T09:29:00Z",
                "card":{"effect":"새 결정"}}),
            json!({"status":"pending","requestedAt":"2026-12-14T09:28:00Z",
                "card":{"effect":"중간 결정"}}),
            json!({"status":"pending","requestedAt":"2026-12-14T09:27:00Z",
                "card":{"effect":"그다음 결정"}}),
            json!({"status":"pending","requestedAt":"2026-12-14T08:30:00Z",
                "card":{"effect":"오래된 결정"}}),
        ];
        let msg = work_status_message_at(&[], &queue, now);
        assert!(msg.find("오래된 결정").unwrap() < msg.find("그다음 결정").unwrap(), "{msg}");
        assert!(msg.contains("60분째 기다리는 중") || msg.contains("1시간째 기다리는 중"), "{msg}");
        assert!(!msg.contains("새 결정"), "{msg}");
        assert!(msg.contains("1건 더 있어"), "{msg}");
        // The head names the oldest wait, not just the count: an
        // hour-old approval is a stuck queue even at four items.
        // A fresh queue stays quiet about age.
        assert!(msg.contains("가장 오래 기다린 건 1시간째야"), "{msg}");
        let fresh = vec![json!({"status":"pending","requestedAt":"2026-12-14T09:29:00Z",
            "card":{"effect":"방금 결정"}})];
        let msg = work_status_message_at(&[], &fresh, now);
        assert!(!msg.contains("가장 오래 기다린"), "{msg}");
        // Spoken failure says why in plain words; the raw error
        // (which can carry addresses or keys) is never echoed.
        let failed = vec![
            json!({"status":"failed","updatedAt":"2026-12-14T10:00:00Z",
                "input":{"goal":"예약 확인"},
                "error":"request timeout after 30000ms sk-live-canary"}),
            json!({"status":"failed","updatedAt":"2026-12-14T09:00:00Z",
                "input":{"goal":"메일 확인"},"error":"401 unauthorized"}),
        ];
        let msg = work_status_message(&failed, &[]);
        assert!(msg.contains("실패: 응답이 너무 늦어서 멈췄어"), "{msg}");
        assert!(msg.contains("실패: 로그인이나 권한이 막혀서 멈췄어"), "{msg}");
        assert!(!msg.contains("sk-live-canary"), "{msg}");
        assert!(!msg.contains("401"), "{msg}");
        // Halted-for-a-person work is needs-you, not "recorded":
        // it outranks fresh active work and the head says so.
        let halted = vec![
            json!({"status":"running","updatedAt":"2026-12-14T11:00:00Z","input":{"goal":"새 조사"}}),
            json!({"status":"needs_review","updatedAt":"2026-12-14T10:00:00Z","input":{"goal":"예약 결과"}}),
            json!({"status":"interrupted","updatedAt":"2026-12-14T09:00:00Z","input":{"goal":"메일 정리"}}),
        ];
        let msg = work_status_message(&halted, &[]);
        assert!(msg.contains("확인이 필요한 작업이 2개"), "{msg}");
        assert!(msg.contains("예약 결과 — 확인 필요"), "{msg}");
        assert!(msg.contains("메일 정리 — 재개 필요"), "{msg}");
        assert!(!msg.contains("기록됨"), "{msg}");
        assert!(msg.find("예약 결과").unwrap() < msg.find("새 조사").unwrap(), "{msg}");
        // The head names the oldest halted wait past ten minutes;
        // a fresh halt stays quiet about age.
        let old_halt = vec![json!({"status":"in_doubt",
            "updatedAt":"2026-12-14T08:30:00Z","input":{"goal":"예약 결과"}})];
        let msg = work_status_message_at(&old_halt, &[], now);
        assert!(msg.contains("가장 오래 기다린 건 1시간째야"), "{msg}");
        // Each halted row speaks its own wait, like approval rows.
        assert!(msg.contains("예약 결과 — 결과 확인 필요 · 1시간째 기다리는 중"), "{msg}");
        let fresh_halt = vec![json!({"status":"in_doubt",
            "updatedAt":"2026-12-14T09:29:00Z","input":{"goal":"예약 결과"}})];
        let msg = work_status_message_at(&fresh_halt, &[], now);
        assert!(!msg.contains("가장 오래 기다린"), "{msg}");
        assert!(msg.contains("1분째 기다리는 중"), "{msg}");
        // Halted rows are spoken longest-waiting first, like
        // approvals: six fresh halts must not bury the oldest one
        // past the five spoken lines. No timestamp sorts last.
        let mut queue: Vec<Value> = (0..6).map(|i| json!({"status":"needs_review",
            "updatedAt":format!("2026-12-14T09:2{i}:00Z"),
            "input":{"goal":format!("새 멈춤{i}")}})).collect();
        queue.push(json!({"status":"in_doubt",
            "updatedAt":"2026-12-14T08:30:00Z","input":{"goal":"오래된 멈춤"}}));
        queue.push(json!({"status":"interrupted","input":{"goal":"시각 없는 멈춤"}}));
        let msg = work_status_message_at(&queue, &[], now);
        assert!(msg.find("오래된 멈춤").unwrap() < msg.find("새 멈춤0").unwrap(), "{msg}");
        assert!(!msg.contains("시각 없는 멈춤"), "{msg}");
        assert!(msg.contains("3건 더 있어"), "{msg}");
        // Quiet rows are spoken longest-silent first: six runs
        // quiet for eleven minutes must not bury the run silent
        // for an hour past the five spoken lines. Silence is
        // never called a stall.
        let mut quiet_queue: Vec<Value> = (0..6).map(|i| json!({"status":"running",
            "createdAt":"2026-12-14T09:00:00Z",
            "updatedAt":format!("2026-12-14T09:1{i}:00Z"),
            "input":{"goal":format!("조용한 작업{i}")}})).collect();
        quiet_queue.push(json!({"status":"running",
            "createdAt":"2026-12-14T08:00:00Z","updatedAt":"2026-12-14T08:30:00Z",
            "input":{"goal":"가장 오래 조용한 작업"}}));
        let msg = work_status_message_at(&quiet_queue, &[], now);
        assert!(msg.find("가장 오래 조용한 작업").unwrap()
            < msg.find("조용한 작업0").unwrap(), "{msg}");
        assert!(msg.contains("2건 더 있어"), "{msg}");
        assert!(!msg.contains("멈췄"), "{msg}");
        // Step progress is spoken only when the plan size is
        // recorded; unknown plans get no fake percentage, and an
        // over-run index is clamped to the recorded total.
        let stepped = vec![
            json!({"status":"running","stepIndex":3,"stepTotal":8,
                "input":{"goal":"단계 작업"}}),
            json!({"status":"running","stepIndex":0,"stepTotal":0,
                "input":{"goal":"계획 없는 작업"}}),
            json!({"status":"running","stepIndex":99,"stepTotal":4,
                "input":{"goal":"넘친 작업"}}),
        ];
        let msg = work_status_message(&stepped, &[]);
        assert!(msg.contains("8단계 중 3단계 끝"), "{msg}");
        assert!(msg.contains("4단계 중 4단계 끝"), "{msg}");
        assert!(!msg.contains('%'), "{msg}");
        assert_eq!(msg.matches("단계 끝").count(), 2, "{msg}");
        // Finished rows speak the fixed duration from their two
        // stamps; instant or unstamped finishes stay silent.
        let finished = vec![
            json!({"status":"completed","createdAt":"2026-12-14T09:00:00Z",
                "updatedAt":"2026-12-14T09:12:00Z","input":{"goal":"끝난 작업"},
                "result":{"summary":"정리 끝"}}),
            json!({"status":"completed","createdAt":"2026-12-14T09:29:30Z",
                "updatedAt":"2026-12-14T09:30:00Z","input":{"goal":"순식간 작업"}}),
            json!({"status":"failed","input":{"goal":"시각 없는 실패"}}),
        ];
        let msg = work_status_message_at(&finished, &[], now);
        assert!(msg.contains("12분 걸렸어"), "{msg}");
        assert_eq!(msg.matches("걸렸어").count(), 1, "{msg}");
        // Failure owns the head when nothing else does, and rides
        // along when parallel work does: never buried as records.
        let only_failed = vec![json!({"status":"failed",
            "createdAt":"2026-12-14T08:00:00Z","updatedAt":"2026-12-14T08:30:00Z",
            "input":{"goal":"예약 확인"},"error":"timeout"})];
        let msg = work_status_message_at(&only_failed, &[], now);
        assert!(msg.contains("실패한 작업이 1개 있어"), "{msg}");
        assert!(msg.contains("가장 오래된 건 1시간 전이야"), "{msg}");
        assert!(msg.contains("· 1시간 전"), "{msg}");
        assert!(!msg.contains("최근 기록만"), "{msg}");
        let sibling = vec![
            json!({"status":"running","updatedAt":"2026-12-14T09:29:00Z",
                "input":{"goal":"새 조사"}}),
            json!({"status":"failed","updatedAt":"2026-12-14T09:20:00Z",
                "input":{"goal":"예약 확인"},"error":"timeout"}),
        ];
        let msg = work_status_message_at(&sibling, &[], now);
        assert!(msg.contains("작업 1개 도는 중"), "{msg}");
        assert!(msg.contains("실패한 작업도 1개 있어"), "{msg}");
        assert!(msg.contains("· 10분 전"), "{msg}");
        // A fresh completion is a handback named in the head, even
        // while a parallel sibling still runs; an old completion
        // is history and never announced as ready.
        let handback = vec![
            json!({"status":"running","updatedAt":"2026-12-14T09:29:00Z",
                "input":{"goal":"새 조사"}}),
            json!({"status":"completed","updatedAt":"2026-12-14T09:20:00Z",
                "input":{"goal":"비용 정리"},"result":{"summary":"표 완성"}}),
        ];
        let msg = work_status_message_at(&handback, &[], now);
        assert!(msg.contains("끝난 작업 1개 결과도 준비됐어"), "{msg}");
        let only_done = vec![json!({"status":"completed",
            "updatedAt":"2026-12-14T09:20:00Z","input":{"goal":"비용 정리"}})];
        let msg = work_status_message_at(&only_done, &[], now);
        assert!(msg.contains("끝난 작업이 1개 있어. 결과 준비됐어"), "{msg}");
        let old_done = vec![json!({"status":"completed",
            "updatedAt":"2026-12-14T07:00:00Z","input":{"goal":"옛 정리"}})];
        let msg = work_status_message_at(&old_done, &[], now);
        assert!(!msg.contains("결과 준비됐어"), "{msg}");
        assert!(msg.contains("최근 기록만"), "{msg}");
    }
    #[test]
    fn normal_chat_is_not_a_setup_command() {
        assert_eq!(parse("오늘 회의 내용 정리해줘"), None);
        assert_eq!(parse("그룹방에서 뭐 얘기했어?"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn search_connect_is_write_only() {
        use crate::{config::Config, db::Store, vault::Vault};
        let dir = std::env::temp_dir().join(format!("dominion-search-connect-{}", uuid::Uuid::new_v4()));
        let cfg = Config { port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone() };
        let state = AppState::new(cfg.clone(), Store::open(&cfg.db_path()).unwrap(), Vault::open(&cfg.key_path()));
        assert_eq!(search_status(&state)["providers"][0]["connected"], false);
        state.save_secret("search:perplexity", "canary-key-value");
        let status = search_status(&state);
        assert_eq!(status["providers"][0]["connected"], true);
        // Status is a boolean only: the key value appears nowhere.
        assert!(!status.to_string().contains("canary-key-value"));
        // Tool layer can unseal at call time; disconnect removes it.
        assert_eq!(state.read_secret("search:perplexity").as_deref(), Some("canary-key-value"));
        state.store.remove_secret("search:perplexity");
        assert_eq!(search_status(&state)["providers"][0]["connected"], false);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
