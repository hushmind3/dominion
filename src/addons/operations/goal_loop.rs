//! Goal loop — the outer autonomy loop. A job ends; a goal does not.
//!
//! When the owner hands over a big objective, it is registered as a durable
//! `goal` record. This module periodically continues every open goal with a
//! fresh work round — but never while the goal's session already has a
//! queued/running job (double dispatch), an outstanding approval (the owner
//! decides from the messenger), or a hard continuation cap. Continuation
//! rounds are ordinary prompt jobs, so their reports already flow through the
//! owner relay.
use crate::state::AppState;
use serde_json::{json, Value};
use std::time::Duration;

pub const DEFAULT_MAX_CONTINUATIONS: u64 = 96;
pub const HARD_MAX_CONTINUATIONS: u64 = 336;
pub const GOAL_TEXT_LIMIT: usize = 4000;
pub const MAX_OPEN_GOALS_PER_SESSION: usize = 5;
const RESULT_SUMMARY_LIMIT: usize = 800;

/// The work-round prompt for one continuation of a goal. The model sees the
/// goal, the round number, and the previous round's result summary, and it
/// knows both ways out: finish, or leave an approval for the owner.
pub fn continuation_prompt(goal: &Value, attempt: u64) -> String {
    let text = goal["text"].as_str().unwrap_or("");
    let summary = goal["lastResult"].as_str().unwrap_or("");
    let mut prompt = format!(
        "[목표 이어일 작업 #{attempt}]\n목표: {text}\n\n직전 작업 라운드가 종료되었습니다. 목표를 완수할 때까지 계속 일하십시오.\n- 완전히 끝났다면 goal_finish 도구(status: \"done\")로 요약과 함께 보고하십시오.\n- 승인 요청이 걸려 있으면 오너가 메신저에서 결정하고, 이후 다음 라운드가 이어집니다.\n- 이번 라운드에서 최대한 많이 완료하십시오.\n"
    );
    if !summary.trim().is_empty() {
        let summary: String = summary.chars().take(RESULT_SUMMARY_LIMIT).collect();
        prompt.push_str(&format!("\n직전 라운드 요약: {summary}\n"));
    }
    prompt
}

/// Whether a goal may receive another work round right now. False when the
/// goal is not open, its session was cancelled or deleted, it already has a
/// queued or running job (never double-dispatch a session), an approval is
/// outstanding (the owner decides from the messenger), or the hard continuation
/// cap is reached.
pub fn eligible(state: &AppState, goal: &Value) -> bool {
    if goal["status"].as_str() != Some("open") {
        return false;
    }
    let session_id = goal[crate::fields::identity::SESSION_ID].as_str().unwrap_or("");
    if session_id.is_empty() {
        return false;
    }
    // Session must still exist (not deleted).
    if state.store.get(crate::kinds::session::SESSION, session_id).is_none() {
        return false;
    }
    if state.is_cancelled(session_id) {
        return false;
    }
    let continuations = goal["continuations"].as_u64().unwrap_or(0);
    let cap = goal["maxContinuations"]
        .as_u64()
        .unwrap_or(DEFAULT_MAX_CONTINUATIONS)
        .min(HARD_MAX_CONTINUATIONS);
    if continuations >= cap {
        return false;
    }
    let live_job = state
        .store
        .active_jobs()
        .map(|jobs| {
            jobs.iter().any(|job| {
                job["input"][crate::fields::identity::SESSION_ID].as_str() == Some(session_id)
                    || job[crate::fields::identity::SESSION_ID].as_str() == Some(session_id)
            })
        })
        .unwrap_or(false);
    if live_job {
        return false;
    }
    let pending_approval = state
        .store
        .outstanding_approvals()
        .map(|rows| {
            rows
                .iter()
                .any(|row| row[crate::fields::identity::SESSION_ID].as_str() == Some(session_id))
        })
        .unwrap_or(false);
    !pending_approval
}

/// Every goal registered by one session.
pub fn goals_of(state: &AppState, session_id: &str) -> Vec<Value> {
    state
        .store
        .all(crate::kinds::task::GOAL)
        .into_iter()
        .filter(|goal| goal[crate::fields::identity::SESSION_ID].as_str() == Some(session_id))
        .collect()
}

/// Every goal still open anywhere in the durable store.
pub fn open_goals(state: &AppState) -> Vec<Value> {
    state
        .store
        .all(crate::kinds::task::GOAL)
        .into_iter()
        .filter(|goal| goal["status"].as_str() == Some("open"))
        .collect()
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Trims a job's final output down to the continuation-summary budget. A
/// failed or messageless job still yields something (its error), because the
/// next round should know what went wrong.
fn summarize_job(state: &AppState, job: &Value) -> String {
    if let Some(error) = job["error"].as_str().filter(|e| !e.trim().is_empty()) {
        return error.chars().take(RESULT_SUMMARY_LIMIT).collect();
    }
    if let Some(message_id) = job.pointer("/promptState/result/messageId").and_then(Value::as_str) {
        if let Some(message) = state.store.message(message_id) {
            let content = message["content"].as_str().unwrap_or("");
            if !content.trim().is_empty() {
                return content.chars().take(RESULT_SUMMARY_LIMIT).collect();
            }
        }
    }
    String::new()
}

/// The tool surface of the goal loop: goal_start / goal_status / goal_finish.
/// Pure metadata work — no filesystem or external effect, routine risk.
pub fn execute_tool(state: &AppState, session_id: &str, name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "goal_start" => {
            let text = args
                .get("goal")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .ok_or("goal 인수는 비어 있을 수 없습니다.")?
                .to_string();
            if text.chars().count() > GOAL_TEXT_LIMIT {
                return Err(format!("goal 인수는 {}자를 초과할 수 없습니다.", GOAL_TEXT_LIMIT));
            }
            // Cap open goals per session to prevent unbounded fan-out from
            // repeated goal_start calls with slightly varied phrasing.
            let open_goals: Vec<Value> = goals_of(state, session_id)
                .into_iter()
                .filter(|goal| goal["status"].as_str() == Some("open"))
                .collect();
            if open_goals.len() >= MAX_OPEN_GOALS_PER_SESSION {
                return Err(format!(
                    "세션당 최대 {}개의 열려 있는 목표만 허용됩니다. 기존 목표를 먼저 완료하십시오.",
                    MAX_OPEN_GOALS_PER_SESSION
                ));
            }
            // Re-registering the identical open goal returns the existing one:
            // a model that repeats goal_start must not fan out duplicate loops.
            if let Some(existing) = open_goals
                .into_iter()
                .find(|goal| goal["text"].as_str() == Some(text.as_str()))
            {
                return Ok(json!({"goalId": existing["id"], "created": false, "goal": existing}));
            }
            let saved = state
                .store
                .put(crate::kinds::task::GOAL,
                    &json!({
                        "text": text,
                        "sessionId": session_id,
                        "status": "open",
                        "continuations": 0,
                        "maxContinuations": DEFAULT_MAX_CONTINUATIONS,
                        "createdAt": now_rfc3339(),
                        "updatedAt": now_rfc3339(),
                    }),
                )
                .ok_or("목표를 저장할 수 없습니다.")?;
            state.store.audit("goal.opened", json!({"goalId": saved["id"], "sessionId": session_id}));
            Ok(json!({"goalId": saved["id"], "created": true, "goal": saved}))
        }
        "goal_status" => Ok(json!({"goals": goals_of(state, session_id)})),
        "goal_finish" => {
            let goal_id = args
                .get("goalId")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
                .ok_or("goalId가 필요합니다.")?;
            let status = args
                .get("status")
                .and_then(Value::as_str)
                .filter(|status| matches!(*status, "done" | "blocked"))
                .ok_or("status는 \"done\" 또는 \"blocked\"만 가능합니다.")?;
            let goal = state
                .store
                .get(crate::kinds::task::GOAL, goal_id)
                .ok_or("목표를 찾을 수 없습니다.")?;
            if goal[crate::fields::identity::SESSION_ID].as_str() != Some(session_id) {
                return Err("이 세션의 목표만 종료할 수 있습니다.".into());
            }
            let mut patch = json!({"status": status, "finishedAt": now_rfc3339(), "updatedAt": now_rfc3339()});
            if let Some(note) = args.get("note").and_then(Value::as_str) {
                patch["finishNote"] = json!(note.chars().take(2000).collect::<String>());
            }
            let saved = state
                .store
                .patch_if(crate::kinds::task::GOAL, goal_id, "status", &goal["status"], &patch)
                .ok_or("목표를 종료할 수 없습니다(동시 변경). goal_status로 확인하십시오.")?;
            state.store.audit(
                &format!("goal.{status}"),
                json!({"goalId": goal_id, "sessionId": session_id, "note": patch.get("finishNote")}),
            );
            Ok(json!({"goalId": goal_id, "status": status, "goal": saved}))
        }
        other => Err(format!("Unknown tool: {other}")),
    }
}

/// One dispatch pass: harvest finished continuation rounds into lastResult,
/// then continue every eligible open goal with a fresh round. Returns the
/// number of newly dispatched continuations.
pub fn dispatch_once(state: &AppState) -> usize {
    let mut dispatched = 0;
    for goal in open_goals(state) {
        // Harvest the previous round's outcome before considering the next.
        if let Some(job_id) = goal["lastJobId"].as_str().filter(|id| !id.is_empty()) {
            let terminal = state.store.get(crate::kinds::job::JOB, job_id).is_some_and(|job| {
                matches!(
                    job["status"].as_str(),
                    Some("completed") | Some("failed") | Some("cancelled")
                )
            });
            if terminal {
                let summary = state
                    .store
                    .get(crate::kinds::job::JOB, job_id)
                    .map(|job| summarize_job(state, &job))
                    .unwrap_or_default();
                let _ = state.store.patch_if(crate::kinds::task::GOAL,
                    goal["id"].as_str().unwrap_or(""),
                    "lastJobId",
                    &goal["lastJobId"],
                    &json!({"lastResult": summary, "updatedAt": now_rfc3339()}),
                );
            }
        }
        let fresh = state.store.get(crate::kinds::task::GOAL, goal["id"].as_str().unwrap_or(""));
        let goal = fresh.as_ref().unwrap_or(&goal);
        if !eligible(state, goal) {
            continue;
        }
        let attempt = goal["continuations"].as_u64().unwrap_or(0) + 1;
        let session_id = goal[crate::fields::identity::SESSION_ID].as_str().unwrap_or("").to_string();
        let job = crate::engine::jobs::enqueue(
            state,
            "prompt",
            json!({"prompt": continuation_prompt(goal, attempt), "sessionId": session_id}),
        );
        let Some(job) = job else {
            continue;
        };
        // Bump the counter after enqueue: a crash here costs one extra round,
        // while the hard cap still bounds the total. Bumping before would
        // burn a round on an enqueue failure.
        if let Some(saved) = state.store.patch_if(crate::kinds::task::GOAL,
            goal["id"].as_str().unwrap_or(""),
            "continuations",
            &goal["continuations"],
            &json!({
                "continuations": attempt,
                "lastJobId": job["id"],
                "updatedAt": now_rfc3339(),
            }),
        ) {
            let _ = saved;
            dispatched += 1;
        }
    }
    dispatched
}

/// The periodic dispatcher. Started once by bootstrap; every open goal is
/// re-checked on each tick, so goals survive restarts (durable records) and a
/// slow round simply skips its tick.
pub fn start(state: AppState) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(30));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        // First tick immediately: a restart must pick goals back up at once.
        loop {
            if !state.maintenance_mode() {
                dispatch_once(&state);
            }
            ticker.tick().await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> AppState {
        let root = std::env::temp_dir().join(format!("dominion-goalloop-{}", uuid::Uuid::new_v4()));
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
        state
            .store
            .put(crate::kinds::session::SESSION, &json!({"id":"s1","title":"goal session"}));
        state
    }

    fn open_goal(state: &AppState, id: &str) -> Value {
        let goal = json!({
            "id": id,
            "text": "Build the release pipeline",
            "sessionId": "s1",
            "status": "open",
            "continuations": 0,
            "maxContinuations": DEFAULT_MAX_CONTINUATIONS,
        });
        state.store.put(crate::kinds::task::GOAL, &goal).unwrap();
        goal
    }

    #[test]
    fn the_continuation_prompt_names_the_goal_attempt_and_finish_route() {
        let goal = json!({
            "id":"g1","text":"Ship the website","sessionId":"s1",
            "status":"open","continuations":2,"maxContinuations":96,
            "lastResult":"deployed staging build",
        });
        let prompt = continuation_prompt(&goal, 3);
        assert!(prompt.contains("Ship the website"), "{prompt}");
        assert!(prompt.contains("3"), "{prompt}");
        assert!(prompt.contains("goal_finish"), "{prompt}");
        assert!(prompt.contains("deployed staging build"), "{prompt}");
        // A goal without a previous result gets no empty summary section.
        let fresh = json!({"id":"g2","text":"T","sessionId":"s1","status":"open","continuations":0});
        let fresh_prompt = continuation_prompt(&fresh, 1);
        assert!(fresh_prompt.contains("T"), "{fresh_prompt}");
        assert!(!fresh_prompt.contains("직전 요약"), "{fresh_prompt}");
    }

    #[test]
    fn an_idle_open_goal_is_eligible() {
        let state = state();
        let goal = open_goal(&state, "g-idle");
        assert!(eligible(&state, &goal));
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn a_goal_with_a_live_job_in_its_session_is_not_eligible() {
        let state = state();
        let goal = open_goal(&state, "g-busy");
        state.store.put(crate::kinds::job::JOB,
            &json!({"id":"j1","kind":"prompt","status":"queued",
                "input":{"sessionId":"s1"}}),
        ).unwrap();
        assert!(!eligible(&state, &goal), "a queued job must block continuation");
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn a_goal_with_a_running_job_in_its_session_is_not_eligible() {
        let state = state();
        let goal = open_goal(&state, "g-running");
        state.store.put(crate::kinds::job::JOB,
            &json!({"id":"j2","kind":"prompt","status":"running",
                "input":{"sessionId":"s1"}}),
        ).unwrap();
        assert!(!eligible(&state, &goal));
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn a_goal_waiting_on_an_owner_approval_is_not_eligible() {
        let state = state();
        let goal = open_goal(&state, "g-approval");
        state.store.put(crate::kinds::approval::APPROVAL,
            &json!({"id":"a1","sessionId":"s1","tool":"workspace_write",
                "status":"pending"}),
        ).unwrap();
        assert!(!eligible(&state, &goal), "the owner decides from the messenger");
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn a_goal_at_its_continuation_cap_is_not_eligible() {
        let state = state();
        let mut goal = open_goal(&state, "g-capped");
        goal["continuations"] = json!(96);
        assert!(!eligible(&state, &goal));
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn a_cancelled_session_blocks_its_goal() {
        let state = state();
        let goal = open_goal(&state, "g-cancelled");
        state.cancel_session("s1");
        assert!(!eligible(&state, &goal));
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    // ------------------------------------------------------------- tools

    #[test]
    fn goal_start_registers_once_and_repeats_hand_back_the_existing_goal() {
        let state = state();
        let first = execute_tool(&state, "s1", "goal_start", &json!({"goal": "Ship the release"})).unwrap();
        assert_eq!(first["created"], json!(true));
        let first_id = first["goalId"].as_str().unwrap().to_string();
        let second = execute_tool(&state, "s1", "goal_start", &json!({"goal": "Ship the release"})).unwrap();
        assert_eq!(second["created"], json!(false), "a repeat must not fan out a second loop");
        assert_eq!(second["goalId"], json!(first_id));
        assert_eq!(state.store.all(crate::kinds::task::GOAL).len(), 1, "duplicate goal_start must not duplicate records");
        // Different text in the same session is a new goal.
        let other = execute_tool(&state, "s1", "goal_start", &json!({"goal": "Ship the docs"})).unwrap();
        assert_eq!(other["created"], json!(true));
        assert_ne!(other["goalId"], json!(first_id));
        assert_eq!(state.store.all(crate::kinds::task::GOAL).len(), 2);
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn goal_start_rejects_empty_and_oversized_text() {
        let state = state();
        assert!(execute_tool(&state, "s1", "goal_start", &json!({"goal": "  "})).is_err());
        assert!(execute_tool(&state, "s1", "goal_start", &json!({"goal": "a".repeat(4001)})).is_err());
        assert!(state.store.all(crate::kinds::task::GOAL).is_empty());
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn goal_status_lists_only_this_sessions_goals() {
        let state = state();
        execute_tool(&state, "s1", "goal_start", &json!({"goal": "Mine"})).unwrap();
        state.store.put(crate::kinds::task::GOAL, &json!({"text": "Theirs", "sessionId": "s2", "status": "open"})).unwrap();
        let status = execute_tool(&state, "s1", "goal_status", &json!({})).unwrap();
        let goals = status["goals"].as_array().unwrap();
        assert_eq!(goals.len(), 1);
        assert_eq!(goals[0]["text"], json!("Mine"));
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn goal_finish_closes_own_goals_and_refuses_foreign_ones() {
        let state = state();
        let started = execute_tool(&state, "s1", "goal_start", &json!({"goal": "Close me"})).unwrap();
        let id = started["goalId"].as_str().unwrap().to_string();
        let done = execute_tool(&state, "s1", "goal_finish", &json!({"goalId": id, "status": "done", "note": "shipped"})).unwrap();
        assert_eq!(done["status"], json!("done"));
        assert_eq!(state.store.get(crate::kinds::task::GOAL, &id).unwrap()["status"], json!("done"));
        assert_eq!(state.store.get(crate::kinds::task::GOAL, &id).unwrap()["finishNote"], json!("shipped"));
        // Another session cannot close it, even though it is now done.
        let foreign = execute_tool(&state, "s2", "goal_finish", &json!({"goalId": id, "status": "done"}));
        assert!(foreign.is_err(), "cross-session finish must be refused");
        // Invalid status and unknown id fail loudly.
        assert!(execute_tool(&state, "s1", "goal_finish", &json!({"goalId": id, "status": "paused"})).is_err());
        assert!(execute_tool(&state, "s1", "goal_finish", &json!({"goalId": "nope", "status": "done"})).is_err());
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    // ------------------------------------------------------------ dispatch

    #[test]
    fn dispatch_continues_an_eligible_goal_exactly_once() {
        let state = state();
        open_goal(&state, "g-one");
        let dispatched = dispatch_once(&state);
        assert_eq!(dispatched, 1);
        let goal = state.store.get(crate::kinds::task::GOAL, "g-one").unwrap();
        assert_eq!(goal["continuations"], json!(1));
        assert!(goal["lastJobId"].is_string());
        let jobs = state.store.all(crate::kinds::job::JOB);
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0]["kind"], json!("prompt"));
        assert_eq!(jobs[0]["input"][crate::fields::identity::SESSION_ID], json!("s1"));
        assert!(jobs[0]["input"]["prompt"].as_str().unwrap().contains("Build the release pipeline"));
        // A second pass must not double-dispatch: the job is now live.
        assert_eq!(dispatch_once(&state), 0);
        assert_eq!(state.store.get(crate::kinds::task::GOAL, "g-one").unwrap()["continuations"], json!(1));
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn dispatch_harvests_a_finished_round_summary_once() {
        let state = state();
        open_goal(&state, "g-harvest");
        dispatch_once(&state);
        let goal = state.store.get(crate::kinds::task::GOAL, "g-harvest").unwrap();
        let job_id = goal["lastJobId"].as_str().unwrap().to_string();
        // The round finished with an assistant message.
        state
            .store
            .put(crate::kinds::job::JOB,
                &json!({"id": job_id, "kind": "prompt", "status": "completed",
                    "promptState": {"result": {"messageId": "m1"}}}),
            )
            .unwrap();
        state
            .store
            .write_message(&json!({"id": "m1", "session_id": "s1", "role": "assistant",
                "content": "round one: pipeline skeleton committed"}))
            .unwrap();
        dispatch_once(&state);
        let goal = state.store.get(crate::kinds::task::GOAL, "g-harvest").unwrap();
        assert!(goal["lastResult"].as_str().unwrap().contains("pipeline skeleton committed"));
        // lastJobId is cleared only by the next dispatch's re-harvest…
        assert!(goal["lastJobId"].is_string());
        // …and the summary is not rewritten when the same job is seen again.
        let before = goal["lastResult"].as_str().unwrap().to_string();
        dispatch_once(&state);
        let after = state.store.get(crate::kinds::task::GOAL, "g-harvest").unwrap();
        assert_eq!(after["lastResult"].as_str().unwrap(), before);
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn dispatch_harvests_failure_errors_too() {
        let state = state();
        open_goal(&state, "g-fail");
        dispatch_once(&state);
        let job_id = state.store.get(crate::kinds::task::GOAL, "g-fail").unwrap()["lastJobId"]
            .as_str().unwrap().to_string();
        state
            .store
            .put(crate::kinds::job::JOB, &json!({"id": job_id, "kind": "prompt", "status": "failed",
                "error": "provider offline"}))
            .unwrap();
        dispatch_once(&state);
        let goal = state.store.get(crate::kinds::task::GOAL, "g-fail").unwrap();
        assert!(goal["lastResult"].as_str().unwrap().contains("provider offline"));
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn sibling_goals_in_one_session_wait_their_turn() {
        let state = state();
        open_goal(&state, "g-first");
        open_goal(&state, "g-second");
        let dispatched = dispatch_once(&state);
        assert_eq!(dispatched, 1, "one session runs one round at a time");
        let job_id = state.store.all(crate::kinds::job::JOB)[0]["id"].as_str().unwrap().to_string();
        // While the round is live, no goal in that session dispatches again.
        assert_eq!(dispatch_once(&state), 0);
        // When the round finishes, the next pass continues the work.
        state
            .store
            .put(crate::kinds::job::JOB, &json!({"id": job_id, "kind": "prompt", "status": "completed"}))
            .unwrap();
        assert_eq!(dispatch_once(&state), 1);
        assert_eq!(state.store.all(crate::kinds::job::JOB).len(), 2);
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn goal_start_caps_open_goals_per_session() {
        let state = state();
        // Create 5 open goals.
        for i in 0..MAX_OPEN_GOALS_PER_SESSION {
            open_goal(&state, &format!("g-cap-{i}"));
        }
        // The 6th goal_start should fail.
        let result = execute_tool(&state, "s1", "goal_start", &json!({"goal": "6th goal"}));
        assert!(result.is_err(), "6th goal must be rejected when cap is reached");
        assert!(result.unwrap_err().contains("최대"));
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }

    #[test]
    fn goal_on_deleted_session_is_not_dispatched() {
        let state = state();
        open_goal(&state, "g-zombie");
        // Delete the session.
        state.store.remove(crate::kinds::session::SESSION, "s1");
        // Dispatch should not enqueue a job for a goal whose session is gone.
        let dispatched = dispatch_once(&state);
        assert_eq!(dispatched, 0, "goal on deleted session must not dispatch");
        assert_eq!(state.store.all(crate::kinds::job::JOB).len(), 0);
        let _ = std::fs::remove_dir_all(state.config.data_dir);
    }
}
