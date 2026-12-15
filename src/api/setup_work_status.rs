//! Plain-language background status wording from job records.
//! Pure functions so the wording is testable without a live store.
//! Split from setup.rs (audit recovery 2).

use serde_json::Value;

/// Plain-language background status from job records. What needs the
/// user comes first — pending approvals, then failures — then active
/// work and recent completions; titles truncated. Pure so the wording
/// is testable without a live store.
pub fn work_status_message(jobs: &[Value], approvals: &[Value]) -> String {
    work_status_message_at(jobs, approvals, chrono::Utc::now())
}

pub(crate) fn work_status_message_at(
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
