//! Deterministic algorithm evaluation.
//!
//! These fixtures need no model call. They measure whether a kernel changes a
//! concrete behavior: retrieval inclusion, decomposition quality or conflict
//! resolution accuracy. Results describe a candidate; they do not activate it.
use crate::engine::{debate, decompose, memory};
use crate::state::AppState;
use serde_json::{json, Value};
use std::path::Path;

const EVAL_VERSION: &str = "algorithm-eval-v1";

fn algorithm(kind: &str, implementation: &str, parameters: Value) -> Value {
    json!({
        "id": format!("eval-{kind}-{implementation}"),
        "kind": kind,
        "implementation": implementation,
        "variant": implementation,
        "revision": implementation,
        "status": "active",
        "source": "evaluation",
        "parameters": parameters,
    })
}

fn memory_store(rerank: &str, importance: &str) -> crate::db::Store {
    let store = crate::db::Store::open(Path::new(":memory:")).expect("in-memory store");
    store.put(crate::kinds::improvement::ALGORITHM, &algorithm("memory.rerank", rerank, json!({})));
    store.put(crate::kinds::improvement::ALGORITHM,
        &algorithm("memory.importance", importance, json!({})),
    );
    store
}

fn scope() -> memory::MemoryScope {
    memory::MemoryScope {
        session_id: "evaluation".into(),
        agent_id: Some("evaluation-agent".into()),
        partition_key: "evaluation".into(),
    }
}

fn rerank_corpus(store: &crate::db::Store, scope: &memory::MemoryScope) {
    for (id, text) in [
        ("rerank-1-gold", "database migration rollback runbook notes archive"),
        ("rerank-1-short", "database migration"),
        ("rerank-2-gold", "token expiration audit trail notes archive"),
        ("rerank-2-short", "token expiration"),
        ("rerank-3-gold", "cache invalidation policy notes archive log"),
        ("rerank-3-short", "cache invalidation"),
        ("rerank-f1", "database backup"),
        ("rerank-f2", "token rotation"),
        ("rerank-f3", "cache warmup"),
        ("rerank-f4", "migration report"),
        ("rerank-f5", "expiration warning"),
    ] {
        let is_gold=id.ends_with("-gold");
        let source_message_id=format!("{id}-source");
        if is_gold {
            store.write_message(&json!({"id":source_message_id,"session_id":"evaluation",
                "role":"user","content":text,"metadata":{"authorKind":"owner"}})).unwrap();
        }
        store.put(crate::kinds::memory::MEMORY,
            &json!({
                "id": id,
                "text": text,
                "type": "lesson",
                "importance": 0.5,
                "scope": "agent",
                "agentId": "evaluation-agent",
                "partitionKey": scope.partition_key,
                "status": "active",
                "source": if is_gold {"user"} else {"agent"},
                "sourceAuthorKey": "owner",
                "sourceMessageIds": if is_gold {vec![source_message_id]} else {Vec::<String>::new()},
                "learnedAt": "2026-01-01T00:00:00Z",
                "lastUsedAt": "2026-01-01T00:00:00Z",
            }),
        );
    }
}

fn memory_rerank() -> Value {
    let queries = [
        ("database migration", "rerank-1-gold"),
        ("token expiration", "rerank-2-gold"),
        ("cache invalidation", "rerank-3-gold"),
    ];
    let kernels = ["lexical-v1", "evidence-lineage-2026"];
    let mut rows = Vec::new();
    for kernel in kernels {
        let store = memory_store(kernel, "fixed");
        let scope = scope();
        rerank_corpus(&store, &scope);
        let hits = queries
            .iter()
            .filter(|(query, gold)| {
                memory::retrieve_ranked_with_rerank(&store, &scope, query, 3,
                    &algorithm("memory.importance","fixed",json!({})),
                    &algorithm("memory.rerank",kernel,json!({})))
                    .first()
                    .and_then(|record| record["id"].as_str())
                    == Some(*gold)
            })
            .count();
        rows.push(json!({
            "kernel": kernel,
            "metric": "top1_accuracy",
            "value": hits as f64 / queries.len() as f64,
            "hits": hits,
            "total": queries.len(),
        }));
    }
    dimension(
        "memory.rerank",
        "기억 재랭킹",
        "top1_accuracy",
        &rows,
        "lexical-v1",
    )
}

fn importance_corpus(store: &crate::db::Store, scope: &memory::MemoryScope) {
    // Gold and distractor have the same query terms and length; only evidence
    // and recency differ, so the importance kernel is the only variable.
    for (id, text, evidence, last_used) in [
        ("z-importance-1-gold", "deployment checklist gamma", 8, "2020-01-01T00:00:00Z"),
        ("a-importance-1-distractor", "deployment checklist delta", 0, "2026-11-01T00:00:00Z"),
        ("z-importance-2-gold", "release rollback gamma", 8, "2020-01-01T00:00:00Z"),
        ("a-importance-2-distractor", "release rollback delta", 0, "2026-11-01T00:00:00Z"),
        ("z-importance-3-gold", "cache eviction gamma", 8, "2020-01-01T00:00:00Z"),
        ("a-importance-3-distractor", "cache eviction delta", 0, "2026-11-01T00:00:00Z"),
    ] {
        store.put(crate::kinds::memory::MEMORY,
            &json!({
                "id": id,
                "text": text,
                "type": "lesson",
                "importance": 0.5,
                "scope": "agent",
                "agentId": "evaluation-agent",
                "partitionKey": scope.partition_key,
                "status": "active",
                "sourceMessageIds": (0..evidence).map(|index| format!("{id}-m{index}")).collect::<Vec<_>>(),
                "evidenceMessageIds": (0..evidence).map(|index| format!("{id}-m{index}")).collect::<Vec<_>>(),
                "createdAt": "2026-01-01T00:00:00Z",
                "learnedAt": "2026-01-01T00:00:00Z",
                "lastUsedAt": last_used,
            }),
        );
    }
}

fn memory_importance() -> Value {
    let queries = [
        ("deployment checklist", "z-importance-1-gold"),
        ("release rollback", "z-importance-2-gold"),
        ("cache eviction", "z-importance-3-gold"),
    ];
    let kernels = ["recency-uses", "fixed", "evidence-weighted"];
    let mut rows = Vec::new();
    for kernel in kernels {
        let store = memory_store("none", kernel);
        let scope = scope();
        importance_corpus(&store, &scope);
        let hits = queries
            .iter()
            .filter(|(query, gold)| {
                memory::retrieve(&store, &scope, query, 3)
                    .first()
                    .and_then(|record| record["id"].as_str())
                    == Some(*gold)
            })
            .count();
        rows.push(json!({
            "kernel": kernel,
            "metric": "top1_accuracy",
            "value": hits as f64 / queries.len() as f64,
            "hits": hits,
            "total": queries.len(),
        }));
    }
    dimension(
        "memory.importance",
        "기억 중요도",
        "top1_accuracy",
        &rows,
        "recency-uses",
    )
}

fn decomposition() -> Value {
    let cases = [
        ("create report", json!([{"type":"file_exists","path":"out/report.txt"}])),
        ("write then verify", json!([
            {"type":"file_exists","path":"out/result.txt"},
            {"type":"file_contains","path":"out/result.txt","needle":"READY","dependsOnCheck":1}
        ])),
        ("run command", json!([{"type":"command_succeeded","command":"cargo test"}])),
    ];
    let kernel = "acceptance-lineage-dag-2026";
    let selector = json!({"implementation":kernel,"variant":kernel});
    let per_case = cases.iter().map(|(input,checks)| {
        let plan=decompose::decompose_with_acceptance(input,&selector,checks);
        let expected=checks.as_array().map(Vec::len).unwrap_or(0);
        let recorded=plan["quality"]["criteriaRecorded"].as_u64().unwrap_or(0) as usize;
        if plan["quality"]["allVerifiable"]==true && recorded==expected {1.0} else {0.0}
    }).collect::<Vec<_>>();
    let mean=per_case.iter().sum::<f64>()/per_case.len() as f64;
    let rows=vec![json!({"kernel":kernel,"metric":"frozen_criteria_coverage","value":mean,
        "perRequest":per_case,"modelCalls":0,"fabricatedSuccesses":0})];
    dimension("task.decomposition","작업 분해","frozen_criteria_coverage",&rows,kernel)
}

fn conflict_case(
    owner: &str,
    outputs: Vec<Value>,
    expected: &str,
) -> (String, Vec<Value>, String) {
    (owner.to_string(), outputs, expected.to_string())
}

fn conflict_output(agent: &str, content: &str, evidence: u64) -> Value {
    json!({"agentId": agent, "content": content, "evidenceCount": evidence})
}

fn multiagent_conflict() -> Value {
    let cases = vec![
        conflict_case(
            "테스트해",
            vec![
                conflict_output("a", "테스트 실패", 0),
                conflict_output("b", "테스트 완료", 2),
            ],
            "b",
        ),
        conflict_case(
            "테스트해",
            vec![
                conflict_output("a", "테스트 완료", 0),
                conflict_output("b", "테스트 실패", 3),
            ],
            "b",
        ),
        conflict_case(
            "아직 실패 상태야",
            vec![
                conflict_output("a", "테스트 완료", 0),
                conflict_output("b", "테스트 실패", 0),
            ],
            "b",
        ),
        // The evidence sits on the first claim. The expected winner must follow
        // the evidence, not the last speaker; otherwise the fixture rewards
        // latest-speaker and cannot judge evidence-first at all.
        conflict_case(
            "테스트해",
            vec![
                conflict_output("a", "테스트 성공", 5),
                conflict_output("b", "테스트 실패", 0),
            ],
            "a",
        ),
        conflict_case(
            "테스트해",
            vec![
                conflict_output("a", "테스트 실패", 0),
                conflict_output("b", "테스트 성공", 0),
            ],
            "b",
        ),
        conflict_case(
            "테스트해",
            vec![
                conflict_output("a", "테스트 완료", 2),
                conflict_output("b", "테스트 실패", 0),
            ],
            "a",
        ),
    ];
    let kernels = ["evidence-first", "owner-authority", "latest-speaker"];
    let mut rows = Vec::new();
    for kernel in kernels {
        let correct = cases
            .iter()
            .filter(|(owner, outputs, expected)| {
                debate::resolve(owner, outputs, kernel)["winner"][crate::fields::identity::AGENT_ID].as_str()
                    == Some(expected.as_str())
            })
            .count();
        rows.push(json!({
            "kernel": kernel,
            "metric": "accuracy",
            "value": correct as f64 / cases.len() as f64,
            "correct": correct,
            "total": cases.len(),
        }));
    }
    dimension(
        "multiagent.conflict",
        "멀티에이전트 충돌 해결",
        "accuracy",
        &rows,
        "latest-speaker",
    )
}

fn dimension(kind: &str, label: &str, metric: &str, rows: &[Value], baseline: &str) -> Value {
    let mut winner = rows
        .first()
        .and_then(|row| row["kernel"].as_str())
        .unwrap_or(baseline)
        .to_string();
    let mut winner_value = rows
        .first()
        .and_then(|row| row["value"].as_f64())
        .unwrap_or(0.0);
    // Ties keep the earlier kernel: a more complex kernel must be strictly
    // better to displace the simpler one.
    for row in rows {
        let value = row["value"].as_f64().unwrap_or(0.0);
        if value > winner_value + 1e-9 {
            winner = row["kernel"].as_str().unwrap_or(baseline).to_string();
            winner_value = value;
        }
    }
    let baseline_value = rows
        .iter()
        .find(|row| row["kernel"].as_str() == Some(baseline))
        .and_then(|row| row["value"].as_f64())
        .unwrap_or(0.0);
    let tied = rows
        .iter()
        .filter(|row| {
            (row["value"].as_f64().unwrap_or(0.0) - winner_value).abs() <= 1e-9
        })
        .filter_map(|row| row["kernel"].as_str().map(str::to_string))
        .collect::<Vec<_>>();
    json!({
        "kind": kind,
        "label": label,
        "metric": metric,
        "baseline": baseline,
        "baselineValue": baseline_value,
        "winner": winner,
        "winnerValue": winner_value,
        "tied": tied,
        "improvement": winner_value - baseline_value,
        "kernels": rows,
    })
}

/// Promotion is justified only against the kernel that is actually running,
/// not against the fixture baseline. A better-than-baseline candidate that is
/// still worse than the active kernel must not displace it.
fn promotion_recommendation(
    winner: &str,
    active: &str,
    winner_value: f64,
    active_value: f64,
) -> &'static str {
    if winner == active {
        "already_active"
    } else if winner_value > active_value + 1e-9 {
        "promote"
    } else {
        "keep"
    }
}

/// Runs every deterministic evaluation, records the result and states whether
/// each winner should be promoted. It never calls a model and never activates
/// a kernel; activation stays an explicit user action.
pub fn run(state: &AppState) -> Value {
    let active_by_kind = state
        .store
        .all(crate::kinds::improvement::ALGORITHM)
        .into_iter()
        .filter(|record| record["status"].as_str() == Some("active"))
        .filter_map(|record| {
            record["kind"]
                .as_str()
                .map(|kind| (kind.to_string(), record["implementation"].as_str().unwrap_or("").to_string()))
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut dimensions = vec![
        memory_rerank(),
        memory_importance(),
        decomposition(),
        multiagent_conflict(),
    ];
    for dimension in dimensions.iter_mut() {
        let kind = dimension["kind"].as_str().unwrap_or("").to_string();
        let baseline = dimension["baseline"].as_str().unwrap_or("").to_string();
        let winner = dimension["winner"].as_str().unwrap_or("").to_string();
        let active = active_by_kind
            .get(&kind)
            .cloned()
            .unwrap_or_else(|| baseline.clone());
        let active_value = dimension["kernels"]
            .as_array()
            .and_then(|rows| {
                rows.iter()
                    .find(|row| row["kernel"].as_str() == Some(active.as_str()))
            })
            .and_then(|row| row["value"].as_f64())
            .unwrap_or(0.0);
        let winner_value = dimension["winnerValue"].as_f64().unwrap_or(0.0);
        // Compare the winner with what is actually running. The previous rule
        // compared it with the fixture baseline, so a worse active kernel could
        // be kept even when a better one was measured.
        let recommendation =
            promotion_recommendation(&winner, &active, winner_value, active_value);
        dimension["active"] = json!(active);
        dimension["activeValue"] = json!(active_value);
        dimension["recommendation"] = json!(recommendation);
    }
    let improved = dimensions
        .iter()
        .filter(|dimension| dimension["improvement"].as_f64().unwrap_or(0.0) > 0.0)
        .count();
    let record_id = format!("algorithm-eval-{}", uuid::Uuid::new_v4());
    let generated_at = chrono::Utc::now().to_rfc3339();
    let report = json!({
        "id": record_id,
        "version": EVAL_VERSION,
        "generatedAt": generated_at,
        "deterministic": true,
        "modelCalls": 0,
        "active": active_by_kind,
        "dimensions": dimensions,
        "improvedDimensions": improved,
        "totalDimensions": 4,
    });
    if let Some(saved) = state.store.put(crate::kinds::improvement::ALGORITHM_EVAL, &report) {
        state.bus.record(crate::kinds::improvement::ALGORITHM_EVAL, &saved);
        state.store.audit(
            "algorithm.evaluated",
            json!({
                "id": record_id,
                "improvedDimensions": improved,
                "promotions": report["dimensions"]
                    .as_array()
                    .map(|rows| rows.iter()
                        .filter(|row| row["recommendation"] == "promote")
                        .map(|row| json!({"kind":row["kind"],"winner":row["winner"],"active":row["active"]}))
                        .collect::<Vec<_>>())
                    .unwrap_or_default(),
            }),
        );
    }
    report
}

/// Most recent evaluations, newest first, for the experiment/promotion view.
pub fn history(state: &AppState, limit: usize) -> Vec<Value> {
    let mut records = state.store.all(crate::kinds::improvement::ALGORITHM_EVAL);
    records.sort_by(|a, b| {
        b["generatedAt"]
            .as_str()
            .unwrap_or("")
            .cmp(a["generatedAt"].as_str().unwrap_or(""))
    });
    records.truncate(limit.clamp(1, 100));
    records
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;

    fn state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "dominion-algorithm-eval-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let config = Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let store = Store::open(&config.db_path()).unwrap();
        let vault = Vault::open(&config.key_path());
        (AppState::new(config, store, vault), dir)
    }

    #[test]
    fn deterministic_evaluation_identifies_the_expected_winners() {
        let (state, dir) = state();
        let report = run(&state);
        assert_eq!(report["modelCalls"], 0);
        let dimension = |kind: &str| {
            report["dimensions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["kind"] == kind)
                .unwrap()
                .clone()
        };
        let rerank=dimension("memory.rerank");
        assert_eq!(rerank["winner"], "evidence-lineage-2026", "{rerank}");
        assert!(rerank["winnerValue"].as_f64().unwrap()
            > rerank["baselineValue"].as_f64().unwrap(), "{rerank}");
        let decomposition = dimension("task.decomposition");
        assert_eq!(decomposition["winner"], "acceptance-lineage-dag-2026");
        assert!(decomposition["tied"]
            .as_array()
            .unwrap()
            .iter()
            .any(|kernel| kernel == "acceptance-lineage-dag-2026"));
        assert_eq!(
            dimension("multiagent.conflict")["winner"],
            "evidence-first"
        );
        let importance = dimension("memory.importance");
        assert!(
            importance["winnerValue"].as_f64().unwrap()
                > importance["baselineValue"].as_f64().unwrap(),
            "{importance}"
        );
        assert_eq!(importance["recommendation"], "promote");
        assert!(["promote", "keep", "already_active"]
            .contains(&decomposition["recommendation"].as_str().unwrap_or("")));
        assert!(report["id"].as_str().is_some());
        assert_eq!(state.store.count(crate::kinds::improvement::ALGORITHM_EVAL), 1);
        let history = history(&state, 20);
        assert_eq!(history.len(), 1);
        assert_eq!(history[0]["id"], report["id"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn promotion_compares_the_winner_with_the_active_kernel() {
        assert_eq!(
            promotion_recommendation("owner-authority", "evidence-first", 1.0, 0.8),
            "promote"
        );
        assert_eq!(
            promotion_recommendation("evidence-first", "evidence-first", 1.0, 0.8),
            "already_active"
        );
        assert_eq!(
            promotion_recommendation("owner-authority", "owner-authority", 1.0, 1.0),
            "already_active"
        );
        assert_eq!(
            promotion_recommendation("latest-speaker", "evidence-first", 0.8, 0.8),
            "keep"
        );
        assert_eq!(
            promotion_recommendation("latest-speaker", "evidence-first", 0.7, 0.8),
            "keep"
        );
    }
}
