//! Owner relay — the DOMINION↔owner messenger bridge.
//!
//! Two directions, one module:
//! - **Outbound**: when an approval becomes pending or a job reaches a
//!   terminal state, a report is written into every enabled channel binding's
//!   room session. The existing bridge flush delivers it; this module never
//!   builds a second transport or a second history.
//! - **Inbound**: when an allowed owner replies with a decision command
//!   ("승인 <id>", "거부 <id>", bare "승인"/"거부" for a single pending
//!   request), the approval is resolved through the shared resolver and the
//!   reply is confirmed. A command never spawns a room job — it is a
//!   deterministic control message, not conversation for the model.
use crate::state::AppState;
use serde_json::{json, Value};

// ------------------------------------------------------------------ parsing

/// Decision words accepted at the start of a reply. ASCII matching is
/// case-insensitive; Korean words match exactly.
const ALLOW_WORDS: &[&str] = &["승인", "approve", "allow", "yes", "y", "ok", "네", "응", "예"];
const DENY_WORDS: &[&str] = &["거부", "reject", "deny", "no", "n", "아니오", "아니", "아니요"];

/// A typed id must carry at least this many characters, so a stray word can
/// never resolve an approval by accident.
const MIN_ID_PREFIX: usize = 4;

/// Parses a chat reply against the pending approvals. Returns the uniquely
/// matched approval id and the decision, or None when the text is not a
/// command, the id is ambiguous/too short, or a bare word faces multiple
/// pending requests.
pub fn parse_approval_reply(text: &str, pending: &[Value]) -> Option<(String, bool)> {
    let mut words = text.split_whitespace();
    let head = words.next()?.trim();
    let allow = ALLOW_WORDS
        .iter()
        .any(|word| head.eq_ignore_ascii_case(word));
    let deny = DENY_WORDS
        .iter()
        .any(|word| head.eq_ignore_ascii_case(word));
    if allow == deny {
        return None;
    }
    let ids = pending
        .iter()
        .filter_map(|record| record["id"].as_str().map(str::to_string))
        .collect::<Vec<_>>();
    match words.next() {
        Some(token) if token.len() >= MIN_ID_PREFIX => {
            let matched = ids
                .iter()
                .filter(|id| id.starts_with(token))
                .collect::<Vec<_>>();
            if matched.len() == 1 {
                Some((matched[0].clone(), allow))
            } else {
                None
            }
        }
        // The owner typed an id-like token that is too short to identify a
        // request unambiguously. That is not a bare decision: never guess.
        Some(_) => None,
        // A bare decision is safe only when there is exactly one request.
        None if ids.len() == 1 => Some((ids[0].clone(), allow)),
        None => None,
    }
}

/// Short, human-typeable form of an approval id shown in reports.
fn short_id(id: &str) -> String {
    id.chars().take(8).collect()
}

/// The approval-request report: what is being asked, where, and how to answer.
pub fn approval_request_text(approval: &Value) -> String {
    let tool = approval["tool"].as_str().unwrap_or("unknown");
    let session = approval[crate::fields::identity::SESSION_ID].as_str().unwrap_or("?");
    let id = approval["id"].as_str().unwrap_or("?");
    let args_full = approval["args"].to_string();
    let args: String = args_full.chars().take(300).collect();
    // A cut payload must say so — the owner deciding from a phone must never
    // approve something they cannot see was truncated.
    let args = if args_full.chars().count() > 300 {
        format!("{args}…(잘림 — 전체 내용은 웹 승인 화면에서 확인)")
    } else {
        args
    };
    format!(
        "🔐 승인이 필요합니다.\n도구: {tool}\n세션: {session}\n요청: {args}\n\n승인: 승인 {short}\n거부: 거부 {short}\n(대기 중인 승인이 하나뿐이면 '승인'/'거부'만 입력해도 됩니다.)",
        short = short_id(id)
    )
}

// ------------------------------------------------------------------ resolver

/// Parses `text` as a decision command and resolves the matching pending
/// approval through the shared decision core. Errors when the text is not a
/// command or the decision cannot be applied (already resolved, conflict).
pub fn resolve_reply(state: &AppState, text: &str) -> Result<Value, String> {
    let pending = state
        .store
        .outstanding_approvals()
        .map_err(|error| error.to_string())?;
    let Some((id, allow)) = parse_approval_reply(text, &pending) else {
        return Err("승인 명령 형식이 아닙니다.".into());
    };
    let (record, _delivered) = crate::engine::chat::approval::resolve(state, &id, allow)
        .map_err(|(_, message)| message)?;
    Ok(record)
}

// ------------------------------------------------------------------ inbound

/// Tries to treat `content` as an approval decision command. When it resolves
/// a pending approval, confirms in the binding's room and returns the relay
/// outcome; None means "not a command" so the caller ingests it normally.
/// This is a deterministic control path — it never spawns a room job.
pub fn handle_reply(state: &AppState, room_id: &str, content: &str) -> Option<Value> {
    let record = resolve_reply(state, content).ok()?;
    let approval_id = record["id"].as_str().unwrap_or("").to_string();
    let tool = record["tool"].as_str().unwrap_or("?");
    let status = record["status"].as_str().unwrap_or("?");
    let headline = if status == "approved" {
        format!("✅ 승인 완료: {tool}")
    } else {
        format!("🚫 거부 완료: {tool}")
    };
    let confirmed = write_relay_message(
        state,
        room_id,
        &headline,
        json!({"kind":"approval_decision","approvalId":approval_id}),
    );
    Some(json!({
        "ownerRelay": true,
        "approvalId": approval_id,
        "status": status,
        "confirmed": confirmed,
    }))
}

// ------------------------------------------------------------------ outbound

/// Writes one relay message into a binding's room session. Returns true when
/// the message was persisted.
fn write_relay_message(state: &AppState, room_id: &str, text: &str, metadata: Value) -> bool {
    if room_id.is_empty() {
        return false;
    }
    let Ok(session) = crate::engine::rooms::ensure_room_session(state, room_id) else {
        return false;
    };
    let mut merged = json!({"authorKind":"agent","ownerRelay":true});
    if let Value::Object(map) = metadata {
        for (key, value) in map {
            merged[key] = value;
        }
    }
    state
        .store
        .write_message(&json!({
            "session_id": crate::engine::discord::text(&session, "id"),
            "role": "assistant",
            "content": text,
            "metadata": merged,
        }))
        .is_some()
}

/// Reports a pending approval into every enabled binding's room, once per
/// approval. Returns the number of rooms written.
pub fn report_approval(state: &AppState, approval: &Value) -> usize {
    let id = approval["id"].as_str().unwrap_or("");
    if id.is_empty() {
        return 0;
    }
    if state
        .store
        .get(crate::kinds::infrastructure::OWNER_RELAY_REPORT, &format!("approval:{id}"))
        .is_some()
    {
        return 0;
    }
    let text = approval_request_text(approval);
    let written = report_to_enabled_rooms(
        state,
        &text,
        json!({"kind":"approval_request","approvalId":id}),
    );
    if written > 0 {
        state.store.put(crate::kinds::infrastructure::OWNER_RELAY_REPORT,
            &json!({
                "id": format!("approval:{id}"),
                "kind": "approval",
                "refId": id,
                "createdAt": chrono::Utc::now().to_rfc3339(),
            }),
        );
    }
    written
}

/// Terminal jobs are reported once each. Returns Some(text) for jobs that are
/// worth reporting, None for everything else (running, cancelled, unknown).
fn job_report_text(job: &Value) -> Option<String> {
    let id = job["id"].as_str().unwrap_or("");
    let kind = job["kind"].as_str().unwrap_or("job");
    let session = job["input"][crate::fields::identity::SESSION_ID].as_str().unwrap_or("?");
    match job["status"].as_str() {
        Some("completed") => Some(format!("✅ 작업 완료: {kind} ({id}) · 세션: {session}")),
        Some("failed") => {
            let error = job["error"]
                .as_str()
                .or_else(|| job["result"]["error"].as_str())
                .unwrap_or("원인 미확인");
            Some(format!("❌ 작업 실패: {kind} ({id}) · {error}"))
        }
        _ => None,
    }
}

/// Handles one bus event: pending approvals and terminal jobs become reports.
pub fn handle_event(state: &AppState, event: &Value) {
    match event["type"].as_str() {
        Some("approval") => {
            let approval = &event["approval"];
            // Report everything the resolver can act on: the resolve path
            // keys off outstanding_approvals (pending + interrupted), so the
            // report path must surface the same set or the owner could be
            // asked to decide on a request they never saw reported.
            if matches!(
                approval["status"].as_str(),
                Some("pending") | Some("interrupted")
            ) {
                report_approval(state, approval);
            }
        }
        Some("record") if event["kind"].as_str() == Some("job") => {
            let job = &event["record"];
            if let Some(text) = job_report_text(job) {
                let id = job["id"].as_str().unwrap_or("");
                if !id.is_empty()
                    && state
                        .store
                        .get(crate::kinds::infrastructure::OWNER_RELAY_REPORT, &format!("job:{id}"))
                        .is_none()
                {
                    let written = report_to_enabled_rooms(
                        state,
                        &text,
                        json!({"kind":"job_report","jobId":id}),
                    );
                    if written > 0 {
                        state.store.put(crate::kinds::infrastructure::OWNER_RELAY_REPORT,
                            &json!({
                                "id": format!("job:{id}"),
                                "kind": "job",
                                "refId": id,
                                "createdAt": chrono::Utc::now().to_rfc3339(),
                            }),
                        );
                    }
                }
            }
        }
        _ => {}
    }
}

/// Writes a report into every enabled binding's room that resolves to an
/// existing room. Returns the number of rooms written.
fn report_to_enabled_rooms(state: &AppState, text: &str, metadata: Value) -> usize {
    let mut written = 0;
    for config in state.store.all(crate::kinds::channel::CHANNEL) {
        if !crate::engine::extensions::channels::enabled_binding(state, &config) {
            continue;
        }
        let room_id = config[crate::fields::identity::ROOM_ID].as_str().unwrap_or("");
        if write_relay_message(state, room_id, text, metadata.clone()) {
            written += 1;
        }
    }
    written
}

/// Reports every outstanding approval that never reached the messenger —
/// typically ones left pending by a crash before this process reported them.
/// Dedupe makes this idempotent: an approval already reported by the live
/// bus loop is skipped. Returns the number of approvals newly reported.
pub fn sweep_unreported(state: &AppState) -> usize {
    let Ok(pending) = state.store.outstanding_approvals() else {
        return 0;
    };
    pending
        .into_iter()
        .filter(|approval| {
            let id = approval["id"].as_str().unwrap_or("");
            !id.is_empty()
                && state
                    .store
                    .get(crate::kinds::infrastructure::OWNER_RELAY_REPORT, &format!("approval:{id}"))
                    .is_none()
        })
        .map(|approval| report_approval(state, &approval))
        .filter(|written| *written > 0)
        .count()
}

/// Starts the bus subscriber loop. Started once by the channel supervisor;
/// every event is handled synchronously against the store, so a slow consumer
/// can never outrun the durable log. A one-time sweep before subscribing
/// reports approvals left pending by a previous crash — the owner must never
/// lose track of a decision the engine is still waiting on.
pub fn start(state: AppState) {
    sweep_unreported(&state);
    tokio::spawn(async move {
        let mut receiver = state.bus.subscribe();
        loop {
            match receiver.recv().await {
                Ok(event) => handle_event(&state, &event),
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
    });
}

// -------------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    fn pending(id: &str) -> Value {
        json!({"id": id, "tool": "workspace_write", "args": {"path": "x.txt"}})
    }

    #[test]
    fn a_single_pending_approval_resolves_on_a_bare_decision_word() {
        let pending = vec![pending("aaaa1111-bbbb-2222-cccc-333344445555")];
        let allow = ("aaaa1111-bbbb-2222-cccc-333344445555".to_string(), true);
        let deny = ("aaaa1111-bbbb-2222-cccc-333344445555".to_string(), false);
        assert_eq!(parse_approval_reply("승인", &pending), Some(allow.clone()));
        assert_eq!(parse_approval_reply("거부", &pending), Some(deny.clone()));
        assert_eq!(parse_approval_reply("YES", &pending), Some(allow.clone()));
        assert_eq!(parse_approval_reply("no", &pending), Some(deny.clone()));
        assert_eq!(parse_approval_reply("아니오", &pending), Some(deny));
        // Not commands at all.
        assert_eq!(parse_approval_reply("안녕하세요", &pending), None);
        assert_eq!(parse_approval_reply("", &pending), None);
        // An id-like token that is too short is never a bare guess, even with
        // a single request.
        assert_eq!(parse_approval_reply("승인 ab", &pending), None);
        // "승인" alone is not a deny word and vice versa.
        assert_eq!(parse_approval_reply("거부", &pending).unwrap().1, false);
    }

    #[test]
    fn multiple_pending_approvals_require_an_unambiguous_id() {
        let pending = vec![
            pending("aaaa1111-0000-0000-0000-000000000001"),
            pending("bbbb2222-0000-0000-0000-000000000002"),
        ];
        // A bare word is ambiguous with two requests.
        assert_eq!(parse_approval_reply("승인", &pending), None);
        assert_eq!(parse_approval_reply("no", &pending), None);
        // A unique prefix resolves.
        assert_eq!(
            parse_approval_reply("승인 aaaa1111", &pending),
            Some(("aaaa1111-0000-0000-0000-000000000001".to_string(), true))
        );
        assert_eq!(
            parse_approval_reply("거부 bbbb2222", &pending),
            Some(("bbbb2222-0000-0000-0000-000000000002".to_string(), false))
        );
        // A prefix shorter than the floor, or one that matches nothing,
        // never resolves.
        assert_eq!(parse_approval_reply("승인 aa", &pending), None);
        assert_eq!(parse_approval_reply("승인 ffff9999", &pending), None);
        // A full id still works.
        assert_eq!(
            parse_approval_reply("승인 aaaa1111-0000-0000-0000-000000000001", &pending),
            Some(("aaaa1111-0000-0000-0000-000000000001".to_string(), true))
        );
    }

    #[test]
    fn no_pending_approvals_never_resolve_on_any_text() {
        assert_eq!(parse_approval_reply("승인", &[]), None);
        assert_eq!(parse_approval_reply("yes", &[]), None);
    }

    #[test]
    fn the_approval_request_names_the_tool_session_and_reply_words() {
        let approval = json!({
            "id": "abcd1234-5678-90ab-cdef-123456789abc",
            "sessionId": "s-max",
            "tool": "browser_control",
            "args": {"action": "type", "url": "https://shop.example/checkout", "text": "4111"},
        });
        let text = approval_request_text(&approval);
        assert!(text.contains("browser_control"), "{text}");
        assert!(text.contains("s-max"), "{text}");
        assert!(text.contains("abcd1234"), "{text}");
        assert!(text.contains("승인"), "{text}");
        assert!(text.contains("거부"), "{text}");
        // Long arguments are truncated, never unbounded.
        let long = json!({"id":"x","tool":"t","args":{"blob":"a".repeat(2000)}});
        let long_text = approval_request_text(&long);
        assert!(long_text.chars().count() < 600, "{long_text}");
    }

    fn state() -> AppState {
        let root = std::env::temp_dir().join(format!("dominion-relay-{}", uuid::Uuid::new_v4()));
        let config = crate::config::Config {
            port: 0,
            data_dir: root.clone(),
            web_dir: root.join("web"),
            workspace: root,
        };
        let state = AppState::new(
            config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()),
        );
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"a","name":"참가자"}));
        state.store.put(crate::kinds::room::ROOM, &json!({"id":"room","agentIds":["a"]}));
        state
    }

    fn binding() -> Value {
        json!({"id":"tg","kind":"telegram","driver":"dominion-telegram","enabled":true,
            "roomId":"room","chatId":"123","allowedUserIds":["7"],"revision":"r1",
            "syncRoomMessages":false})
    }

    fn approval(id: &str, tool: &str, session: &str) -> Value {
        json!({"id":id,"status":"pending","tool":tool,"sessionId":session,
            "args":{"path":"x.txt"}})
    }

    #[test]
    fn a_decision_command_resolves_a_pending_approval() {
        let state = state();
        state
            .store
            .put(crate::kinds::approval::APPROVAL,
                &approval("aaaa1111-2222-3333-4444-555566667777", "workspace_write", "s1"),
            )
            .unwrap();
        let record = resolve_reply(&state, "승인 aaaa1111").unwrap();
        assert_eq!(record["status"], "approved");
        assert_eq!(record["decision"], "allow");
        // Idempotent: a second command is rejected and never re-applies.
        assert!(resolve_reply(&state, "승인 aaaa1111").is_err());
        assert_eq!(
            state.store.get(crate::kinds::approval::APPROVAL, "aaaa1111-2222-3333-4444-555566667777").unwrap()["status"],
            "approved"
        );
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn handle_reply_confirms_in_the_room_and_never_creates_a_job() {
        let state = state();
        state.store.put(crate::kinds::channel::CHANNEL, &binding()).unwrap();
        state
            .store
            .put(crate::kinds::approval::APPROVAL,
                &approval("bbbb2222-3333-4444-5555-666677778888", "browser_control", "s2"),
            )
            .unwrap();
        let result = handle_reply(&state, "room", "승인 bbbb2222").unwrap();
        assert_eq!(result["ownerRelay"], true);
        assert_eq!(result["status"], "approved");
        assert_eq!(result["confirmed"], true);
        assert_eq!(state.store.count(crate::kinds::job::JOB), 0, "a command must not spawn a room job");
        let session = crate::engine::rooms::ensure_room_session(&state, "room").unwrap();
        let messages = state.store.messages(crate::engine::discord::text(&session, "id"));
        assert!(
            messages
                .iter()
                .any(|message| message["metadata"]["ownerRelay"] == true
                    && message["content"].as_str().is_some_and(|c| c.contains("승인"))),
            "{messages:?}"
        );
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn handle_reply_ignores_plain_conversation() {
        let state = state();
        state
            .store
            .put(crate::kinds::approval::APPROVAL,
                &approval("cccc3333-4444-5555-6666-777788889999", "workspace_write", "s3"),
            )
            .unwrap();
        assert!(handle_reply(&state, "room", "오늘 일정 알려줘").is_none());
        assert_eq!(state.store.count(crate::kinds::approval::APPROVAL), 1);
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn report_approval_writes_once_per_approval_into_enabled_rooms() {
        let state = state();
        state.store.put(crate::kinds::channel::CHANNEL, &binding()).unwrap();
        let record = approval("dddd4444-5555-6666-7777-888899990000", "computer", "s4");
        assert_eq!(report_approval(&state, &record), 1);
        // A duplicate event must not write a second report.
        assert_eq!(report_approval(&state, &record), 0);
        let session = crate::engine::rooms::ensure_room_session(&state, "room").unwrap();
        let messages = state.store.messages(crate::engine::discord::text(&session, "id"));
        assert_eq!(
            messages
                .iter()
                .filter(|message| message["metadata"]["kind"] == "approval_request")
                .count(),
            1
        );
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn handle_event_reports_pending_approvals_and_terminal_jobs() {
        let state = state();
        state.store.put(crate::kinds::channel::CHANNEL, &binding()).unwrap();
        handle_event(
            &state,
            &json!({"type":"approval","approval":{"id":"eeee5555-6666-7777-8888-999900001111",
                "status":"pending","tool":"shell_exec","sessionId":"s5","args":{"command":"ls"}}}),
        );
        handle_event(
            &state,
            &json!({"type":"record","kind":"job","record":{"id":"job-1","kind":"prompt",
                "status":"completed","input":{"sessionId":"s5"}}}),
        );
        let session = crate::engine::rooms::ensure_room_session(&state, "room").unwrap();
        let messages = state.store.messages(crate::engine::discord::text(&session, "id"));
        assert!(
            messages.iter().any(|message| message["metadata"]["kind"] == "approval_request"),
            "{messages:?}"
        );
        assert!(
            messages.iter().any(|message| message["metadata"]["kind"] == "job_report"),
            "{messages:?}"
        );
        // Replaying the same events changes nothing.
        handle_event(
            &state,
            &json!({"type":"approval","approval":{"id":"eeee5555-6666-7777-8888-999900001111",
                "status":"pending","tool":"shell_exec","sessionId":"s5"}}),
        );
        let after = state.store.messages(crate::engine::discord::text(&session, "id"));
        assert_eq!(
            after
                .iter()
                .filter(|message| message["metadata"]["kind"] == "approval_request")
                .count(),
            1
        );
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn handle_event_reports_interrupted_approvals_too() {
        let state = state();
        state.store.put(crate::kinds::channel::CHANNEL, &binding()).unwrap();
        handle_event(
            &state,
            &json!({"type":"approval","approval":{"id":"gggg6666-7777-8888-9999-000011112222",
                "status":"interrupted","tool":"shell_exec","sessionId":"s6"}}),
        );
        let session = crate::engine::rooms::ensure_room_session(&state, "room").unwrap();
        let messages = state.store.messages(crate::engine::discord::text(&session, "id"));
        assert!(
            messages.iter().any(|message| message["metadata"]["kind"] == "approval_request"),
            "interrupted approvals are resolvable from chat, so they must be reported too"
        );
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn long_arguments_are_marked_as_truncated() {
        let approval = json!({"id":"x1","tool":"t","args":{"blob":"a".repeat(2000)}});
        let text = approval_request_text(&approval);
        assert!(text.contains("잘림"), "a cut payload must say so: {text}");
        // Short arguments get no marker.
        let short = approval_request_text(&json!({"id":"x2","tool":"t","args":{"path":"a.txt"}}));
        assert!(!short.contains("잘림"), "{short}");
    }

    #[test]
    fn a_startup_sweep_reports_approvals_that_predate_the_restart() {
        let state = state();
        state.store.put(crate::kinds::channel::CHANNEL, &binding()).unwrap();
        // An approval left pending by a crash before the engine died; no
        // live event will ever fire for it again.
        state
            .store
            .put(crate::kinds::approval::APPROVAL,
                &approval("hhhh7777-8888-9999-0000-111122223333", "browser_control", "s7"),
            )
            .unwrap();
        assert_eq!(sweep_unreported(&state), 1);
        let session = crate::engine::rooms::ensure_room_session(&state, "room").unwrap();
        let messages = state.store.messages(crate::engine::discord::text(&session, "id"));
        assert!(messages.iter().any(|message| message["metadata"]["kind"] == "approval_request"));
        // A second sweep changes nothing.
        assert_eq!(sweep_unreported(&state), 0);
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }
}
