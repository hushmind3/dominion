//! App adapter for the execution ladder (blueprint §2.7): records per-step
//! success accounting, prunes browser snapshots to the token cap, turns
//! repeated verified trajectories into deterministic script candidates
//! (inactive drafts — activation still needs the stage-G promotion gate),
//! and exposes the numbers to the memory/learning overview.
//!
//! Decision logic lives in `dominion_algorithms::execution_ladder`; this
//! module only persists and translates.

use crate::db::Store;
use dominion_algorithms::execution_ladder::{
    prune_snapshot, ActionOutcome, LadderStep, Observation, SnapshotElement, StepStats,
    Trajectory, SNAPSHOT_TOKEN_CAP,
};
use serde_json::{json, Value};

/// Which ladder step a tool action runs on. Browser element actions are
/// DOM/accessibility (step 2); raw desktop coordinates are the last resort
/// (step 5) and are labelled as such instead of pretending otherwise.
pub fn step_for(tool: &str, action: &str) -> LadderStep {
    step_for_args(tool, action, &Value::Null)
}

/// Args-aware step: a `computer` action addressed by accessibility
/// snapshot/ref/label runs on OS accessibility (step 3) and only
/// demotes to coordinates (step 5) on failure — the result's own
/// `ladderStep` records which one actually ran.
pub fn step_for_args(tool: &str, action: &str, args: &Value) -> LadderStep {
    match (tool, action) {
        ("browser_control", "screenshot") => LadderStep::ScreenshotZoom,
        ("browser_control", _) => LadderStep::BrowserDom,
        ("computer", "snapshot") => LadderStep::OsAccessibility,
        // Consent bookkeeping touches no desktop surface.
        ("computer", "consent_status" | "consent_decide" | "consent_revoke") => {
            LadderStep::ApiCli
        }
        ("computer", "click" | "type")
            if args["ref"].as_str().is_some_and(|v| !v.trim().is_empty())
                || args["label"].as_str().is_some_and(|v| !v.trim().is_empty()) =>
        {
            LadderStep::OsAccessibility
        }
        ("computer", _) => LadderStep::ScreenshotZoom,
        ("shell_exec" | "terminal_exec" | "github_api", _) => LadderStep::ApiCli,
        _ => LadderStep::ApiCli,
    }
}

fn stats_id(step: LadderStep) -> String {
    format!("ladder:{}", step.as_str())
}

fn load_stats(store: &Store, step: LadderStep) -> StepStats {
    let record = store
        .get(crate::kinds::infrastructure::TOOL_STAT, &stats_id(step))
        .unwrap_or(Value::Null);
    let get = |key: &str| record[key].as_u64().unwrap_or(0);
    StepStats {
        attempts: get("attempts"),
        successes: get("successes"),
        failures: get("failures"),
        takeovers: get("takeovers"),
        unverified: get("unverified"),
        total_ms: get("totalMs"),
        total_tokens: get("totalTokens"),
    }
}

/// Record one executed action against its ladder step. This is the
/// 단계별 성공률 기록 the blueprint requires; unverified actions are
/// counted separately so the gap is visible, not hidden.
pub fn record_outcome(
    store: &Store,
    step: LadderStep,
    outcome: ActionOutcome,
    elapsed_ms: u64,
    result: &Value,
) {
    let mut stats = load_stats(store, step);
    let tokens = (result.to_string().chars().count() / 4) as u64;
    stats.record(outcome, elapsed_ms, tokens);
    store.put(
        crate::kinds::infrastructure::TOOL_STAT,
        &json!({
            "id": stats_id(step),
            "kind": "execution_ladder",
            "step": step.as_str(),
            "label": step.label_ko(),
            "attempts": stats.attempts,
            "successes": stats.successes,
            "failures": stats.failures,
            "takeovers": stats.takeovers,
            "unverified": stats.unverified,
            "totalMs": stats.total_ms,
            "totalTokens": stats.total_tokens,
            "successRate": stats.success_rate(),
            "avgMs": stats.avg_ms(),
            "lastOutcome": outcome.as_str(),
            "updatedAt": chrono::Utc::now().to_rfc3339(),
        }),
    );
}

/// All five steps with their recorded numbers (zero-filled before first use
/// so the UI never renders a missing step as a dead toggle).
pub fn stats_overview(store: &Store) -> Value {
    Value::Array(
        LadderStep::ALL
            .into_iter()
            .map(|step| {
                let stats = load_stats(store, step);
                json!({
                    "step": step.as_str(),
                    "label": step.label_ko(),
                    "attempts": stats.attempts,
                    "successes": stats.successes,
                    "failures": stats.failures,
                    "takeovers": stats.takeovers,
                    "unverified": stats.unverified,
                    "successRate": stats.success_rate(),
                    "avgMs": stats.avg_ms(),
                    "totalTokens": stats.total_tokens,
                })
            })
            .collect(),
    )
}

/// Build a cheap observation from a browser snapshot for verify-after-act.
pub fn observation_from_snapshot(snapshot: &Value) -> Observation {
    let elements = snapshot["elements"].as_array().cloned().unwrap_or_default();
    let element_ids: Vec<String> = elements
        .iter()
        .filter_map(|element| {
            let label = element["label"].as_str().unwrap_or("");
            let text = element["text"].as_str().unwrap_or("");
            let name = if !label.is_empty() { label } else { text };
            if name.is_empty() {
                element["index"].as_u64().map(|index| index.to_string())
            } else {
                Some(name.to_string())
            }
        })
        .collect();
    let mut texts = vec![snapshot["text"].as_str().unwrap_or("").to_string()];
    texts.extend(
        elements
            .iter()
            .filter_map(|element| element["text"].as_str().map(str::to_string)),
    );
    // State hash over url + visible text + element labels: any real change
    // flips it, a no-op click does not.
    let mut hash: u64 = 0xcbf29ce484222325;
    for part in std::iter::once(snapshot["url"].as_str().unwrap_or(""))
        .chain(texts.iter().map(String::as_str))
        .chain(element_ids.iter().map(String::as_str))
    {
        for byte in part.bytes().chain([0]) {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    Observation {
        url: snapshot["url"].as_str().unwrap_or("").to_string(),
        texts,
        element_ids,
        file_hash: None,
        state_hash: format!("{hash:016x}"),
    }
}

/// Prune an observe snapshot to interactive elements under the token cap.
/// Element indices of kept elements stay valid; dropped ones are counted
/// and flagged instead of silently vanishing.
pub fn prune_browser_snapshot(mut snapshot: Value) -> Value {
    let Some(elements) = snapshot["elements"].as_array().cloned() else {
        return snapshot;
    };
    let candidates: Vec<SnapshotElement> = elements
        .iter()
        .map(|element| SnapshotElement {
            id: element["index"].as_u64().unwrap_or(0).to_string(),
            label: format!(
                "{} {}",
                element["label"].as_str().unwrap_or(""),
                element["text"].as_str().unwrap_or("")
            ),
            interactive: element["disabled"].as_bool() != Some(true),
        })
        .collect();
    let (kept, _changed, truncated) = prune_snapshot(&candidates, &[], SNAPSHOT_TOKEN_CAP);
    if !truncated && kept.len() == elements.len() {
        return snapshot;
    }
    let kept_ids: Vec<String> = kept.into_iter().map(|element| element.id).collect();
    let pruned = elements.len() - kept_ids.len();
    let retained: Vec<Value> = elements
        .into_iter()
        .filter(|element| {
            kept_ids.contains(&element["index"].as_u64().unwrap_or(0).to_string())
        })
        .collect();
    snapshot["elementCount"] = json!(retained.len());
    snapshot["elements"] = Value::Array(retained);
    snapshot["truncated"] = json!(true);
    snapshot["prunedElements"] = json!(pruned);
    snapshot["snapshotTokenCap"] = json!(SNAPSHOT_TOKEN_CAP);
    snapshot
}

fn host_of(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or(url)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_string()
}

/// Record a verified browser trajectory step. When the same task succeeds
/// repeatedly, a deterministic script candidate is filed as an inactive
/// draft skill; it activates only through the stage-G promotion gate.
/// Returns the candidate id when one was filed or already existed.
pub fn record_trajectory(
    store: &Store,
    action: &str,
    label: &str,
    url: &str,
    verified_success: bool,
    agent_cost_tokens: u64,
) -> Option<String> {
    let host = host_of(url);
    if host.is_empty() || label.trim().is_empty() {
        return None;
    }
    let task_key = format!("browser:{host}:{action}:{}", label.trim());
    let signature = format!("browser_dom:{action}:{}", label.trim());
    let trajectory = Trajectory {
        task_key: task_key.clone(),
        signatures: vec![signature.clone()],
        successes: 0,
        failures: 0,
        agent_cost_tokens,
    };
    let record_id = format!("trajectory:{}", trajectory.candidate_id());
    let existing = store
        .get(crate::kinds::infrastructure::TOOL_STAT, &record_id)
        .unwrap_or(Value::Null);
    let mut successes = existing["successes"].as_u64().unwrap_or(0) as u32;
    let mut failures = existing["failures"].as_u64().unwrap_or(0) as u32;
    if verified_success {
        successes += 1;
    } else {
        failures += 1;
    }
    let trajectory = Trajectory { successes, failures, ..trajectory };
    store.put(
        crate::kinds::infrastructure::TOOL_STAT,
        &json!({
            "id": record_id,
            "kind": "ladder_trajectory",
            "taskKey": task_key,
            "signatures": trajectory.signatures,
            "successes": successes,
            "failures": failures,
            "successRate": trajectory.success_rate(),
            "promotionReady": trajectory.promotion_ready(),
            "updatedAt": chrono::Utc::now().to_rfc3339(),
        }),
    );
    if !trajectory.promotion_ready() {
        return None;
    }
    let candidate_id = trajectory.candidate_id();
    if store.get(crate::kinds::agent::SKILL, &candidate_id).is_none() {
        store.put(
            crate::kinds::agent::SKILL,
            &json!({
                "id": candidate_id,
                "name": format!("자동 스크립트 후보: {host} {action} {}", label.trim()),
                "description": "반복 성공한 탐색 궤적을 결정론 스크립트로 굳힌 후보입니다. 승격 검증을 통과하기 전에는 비활성입니다.",
                "instructions": format!(
                    "결정론 스크립트 후보 (탐색 궤적에서 승격 대기)\n- 작업: {task_key}\n- 단계: {}\n- 성공 {successes}회 / 실패 {failures}회\n- 반복 실행은 이 스크립트로 하고, 실패하면 에이전트 재탐색으로 돌아갑니다.",
                    trajectory.signatures.join("\n- ")
                ),
                "enabled": false,
                "status": "draft",
                "source": "learn",
                "loop": "procedure",
                "stage": "candidate",
                "moduleCount": 1,
                "trajectoryIds": [task_key],
                "agentCostTokens": agent_cost_tokens,
                "createdAt": chrono::Utc::now().to_rfc3339(),
            }),
        );
    }
    Some(candidate_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        Store::open(std::path::Path::new(":memory:")).unwrap()
    }

    #[test]
    fn tool_actions_map_to_ladder_steps() {
        assert_eq!(step_for("browser_control", "click"), LadderStep::BrowserDom);
        assert_eq!(
            step_for("browser_control", "screenshot"),
            LadderStep::ScreenshotZoom
        );
        assert_eq!(step_for("computer", "click"), LadderStep::ScreenshotZoom);
        assert_eq!(
            step_for_args("computer", "snapshot", &json!({})),
            LadderStep::OsAccessibility
        );
        assert_eq!(
            step_for_args("computer", "click", &json!({"ref": "g1:e0"})),
            LadderStep::OsAccessibility
        );
        assert_eq!(
            step_for_args("computer", "type", &json!({"label": "제목", "text": "x"})),
            LadderStep::OsAccessibility
        );
        assert_eq!(
            step_for_args("computer", "click", &json!({"x": 1, "y": 2})),
            LadderStep::ScreenshotZoom
        );
        assert_eq!(step_for("shell_exec", ""), LadderStep::ApiCli);
    }

    #[test]
    fn outcomes_accumulate_into_per_step_success_rates() {
        let db = store();
        for _ in 0..3 {
            record_outcome(
                &db,
                LadderStep::BrowserDom,
                ActionOutcome::VerifiedSuccess,
                100,
                &json!({"ok": true}),
            );
        }
        record_outcome(
            &db,
            LadderStep::BrowserDom,
            ActionOutcome::Mismatch,
            200,
            &json!({"ok": false}),
        );
        record_outcome(
            &db,
            LadderStep::BrowserDom,
            ActionOutcome::Takeover,
            10,
            &json!({"takeover": true}),
        );
        let overview = stats_overview(&db);
        let browser = &overview[1];
        assert_eq!(browser["step"], "browser_dom");
        assert_eq!(browser["attempts"], 5);
        assert_eq!(browser["successRate"], 0.75);
        assert_eq!(browser["takeovers"], 1);
        assert_eq!(overview.as_array().unwrap().len(), 5);
        assert_eq!(overview[0]["attempts"], 0);
    }

    #[test]
    fn snapshot_pruning_caps_dense_pages_and_keeps_indices() {
        let elements: Vec<Value> = (0..400)
            .map(|i| {
                json!({"index": i, "label": format!("버튼 {i} {}", "설명".repeat(30)),
                       "text": "", "disabled": i % 10 == 0})
            })
            .collect();
        let snapshot = json!({"url": "https://example.com", "text": "본문", "elements": elements});
        let pruned = prune_browser_snapshot(snapshot);
        assert_eq!(pruned["truncated"], true);
        assert!(pruned["prunedElements"].as_u64().unwrap() > 0);
        let kept = pruned["elements"].as_array().unwrap();
        assert!(kept.len() < 400);
        assert!(kept.iter().all(|e| e["disabled"] != true));
        // Small snapshots pass through untouched.
        let small = json!({"elements": [{"index": 0, "label": "저장", "text": "", "disabled": false}]});
        assert_eq!(prune_browser_snapshot(small.clone()), small);
    }

    #[test]
    fn observation_hash_flips_only_on_real_change() {
        let snapshot = json!({
            "url": "https://example.com/form", "text": "입력 중",
            "elements": [{"index": 0, "label": "저장", "text": "저장"}]
        });
        let before = observation_from_snapshot(&snapshot);
        assert_eq!(before.state_hash, observation_from_snapshot(&snapshot).state_hash);
        let mut after = snapshot.clone();
        after["text"] = json!("저장 완료");
        assert_ne!(before.state_hash, observation_from_snapshot(&after).state_hash);
        assert_eq!(before.element_ids, vec!["저장".to_string()]);
    }

    #[test]
    fn repeated_verified_success_files_an_inactive_script_candidate() {
        let db = store();
        let first = record_trajectory(
            &db, "click", "저장", "https://example.com/form", true, 8_000,
        );
        assert!(first.is_none(), "one success is not a script yet");
        let second = record_trajectory(
            &db, "click", "저장", "https://example.com/form", true, 8_000,
        );
        let candidate_id = second.expect("second success files the candidate");
        let draft = db.get(crate::kinds::agent::SKILL, &candidate_id).unwrap();
        assert_eq!(draft["enabled"], false);
        assert_eq!(draft["status"], "draft");
        assert_eq!(draft["loop"], "procedure");
        assert_eq!(draft["stage"], "candidate");
        // Filing again updates the same candidate instead of duplicating.
        let third = record_trajectory(
            &db, "click", "저장", "https://example.com/form", true, 8_000,
        );
        assert_eq!(third.as_deref(), Some(candidate_id.as_str()));
        assert_eq!(
            db.all(crate::kinds::agent::SKILL)
                .iter()
                .filter(|skill| skill["id"] == candidate_id)
                .count(),
            1
        );
    }
}
