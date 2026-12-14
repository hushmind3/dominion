//! Stage-G promotion adapter: batch review queue, pattern falsification,
//! rollback, and learning metrics over the record store. Gate decisions
//! live in `dominion_algorithms::learning_loop`; this module persists them.

use crate::db::Store;
use dominion_algorithms::learning_loop::{
    measure_instruction_length, BatchReview, InstructionSample, LearningLoop, PatternItem,
    PromotionDecision, PromotionStage,
};
use serde_json::{json, Value};

fn today() -> i64 {
    chrono::Utc::now().timestamp() / 86_400
}

fn is_self_authored(record: &Value) -> bool {
    matches!(record["source"].as_str(), Some("agent" | "learn"))
        || matches!(record["stage"].as_str(), Some("candidate" | "provisional"))
}

/// Draft self-authored skills awaiting batch review, each with the exact
/// reasons it cannot activate yet (empty evidence evaluation).
pub fn promotion_queue(store: &Store) -> Vec<Value> {
    store
        .all(crate::kinds::agent::SKILL)
        .into_iter()
        .filter(|skill| {
            skill["enabled"] == false
                && skill["status"] == "draft"
                && is_self_authored(skill)
        })
        .take(50)
        .map(|skill| {
            let decision = crate::addons::skills::evaluate_promotion(&skill, &json!({}));
            let mut blocked = decision.reasons().to_vec();
            blocked.extend(crate::engine::skill_manifest::record_blockers(&skill, false));
            json!({
                "id": skill["id"],
                "name": skill["name"],
                "description": skill["description"],
                "loop": skill["loop"].as_str().unwrap_or("procedure"),
                "stage": skill["stage"].as_str().unwrap_or("candidate"),
                "source": skill["source"],
                "trajectoryIds": skill["trajectoryIds"],
                "moduleCount": skill["moduleCount"],
                "blockedReasons": blocked,
                "createdAt": skill["createdAt"],
            })
        })
        .collect()
}

fn record_review(store: &Store, skill_id: &str, promoted: bool, basis: &str, reasons: &[String]) {
    store.put(
        crate::kinds::learning::LEARNING_FEEDBACK,
        &json!({
            "kind": "skill_promotion_review",
            "skillId": skill_id,
            "promoted": promoted,
            "basis": basis,
            "reasons": reasons,
            "reviewedAt": chrono::Utc::now().to_rfc3339(),
        }),
    );
}

/// Batch review from the memory screen. With evidence, the promotion gate
/// decides; without evidence, an explicit user batch approval is the
/// documented fallback (blueprint G1) and is recorded as its basis —
/// agents cannot use this path, it exists only on the user surface.
pub fn batch_review(store: &Store, ids: &[String], approve: bool, evidence: &Value) -> Value {
    let mut results = Vec::new();
    for id in ids {
        let Some(mut record) = store.get(crate::kinds::agent::SKILL, id) else {
            results.push(json!({"id": id, "ok": false, "error": "스킬을 찾지 못했습니다."}));
            continue;
        };
        if !approve {
            record["enabled"] = json!(false);
            record["status"] = json!("rejected");
            store.put(crate::kinds::agent::SKILL, &record);
            record_review(store, id, false, "user_batch_reject", &[]);
            results.push(json!({"id": id, "ok": true, "promoted": false, "status": "rejected"}));
            continue;
        }
        let has_evidence = evidence.is_object()
            && !evidence.as_object().is_some_and(|object| object.is_empty());
        // Evidence is bound to one skill: the same bundle must not promote
        // a whole batch, and a bundle naming another skill never applies.
        let evidence_bound = !has_evidence
            || (ids.len() == 1
                && evidence["skillId"]
                    .as_str()
                    .is_none_or(|skill_id| skill_id == id.as_str()));
        let (gate_promoted, basis, mut reasons) = if has_evidence && !evidence_bound {
            (
                false,
                "evidence_gate",
                vec!["증거가 이 스킬에 묶여 있지 않아 승격할 수 없습니다.".to_string()],
            )
        } else if has_evidence {
            let decision = crate::addons::skills::evaluate_promotion(&record, evidence);
            (
                decision.is_activate(),
                "evidence_gate",
                decision.reasons().to_vec(),
            )
        } else {
            (true, "user_batch_approval", Vec::new())
        };
        // Precondition declaration is not waivable by batch approval:
        // undeclared/unmet skills stay drafts with the reasons recorded.
        // Batch review is owner review, so the hash pin is refreshed
        // (stamp) rather than enforced against a pre-feature record.
        let manifest_blockers = crate::engine::skill_manifest::record_blockers(&record, false);
        let promoted = gate_promoted && manifest_blockers.is_empty();
        reasons.extend(manifest_blockers);
        record_review(store, id, promoted, basis, &reasons);
        if promoted {
            crate::engine::skill_manifest::stamp(&mut record);
            record["enabled"] = json!(true);
            record["status"] = json!("active");
            record["stage"] = json!("confirmed");
            record["loop"] = json!("procedure");
            record["promotedAt"] = json!(chrono::Utc::now().to_rfc3339());
            record["promotionBasis"] = json!(basis);
            store.put(crate::kinds::agent::SKILL, &record);
        }
        results.push(json!({
            "id": id, "ok": true, "promoted": promoted,
            "basis": basis, "reasons": reasons,
        }));
    }
    json!({"results": results, "review": review_stats(store)})
}

/// Roll back a promoted skill: deactivate and demote one rung, keeping the
/// record and its evidence so re-promotion starts from facts, not amnesia.
pub fn rollback_skill(store: &Store, id: &str) -> Result<Value, String> {
    let mut record = store
        .get(crate::kinds::agent::SKILL, id)
        .ok_or("스킬을 찾지 못했습니다.")?;
    let stage = PromotionStage::parse(record["stage"].as_str().unwrap_or("candidate"))
        .unwrap_or(PromotionStage::Candidate);
    record["enabled"] = json!(false);
    record["status"] = json!("draft");
    record["stage"] = json!(stage.demoted().as_str());
    // A rolled-back skill must not keep the promotion score bonus that
    // `promotedAt` grants in skill ranking.
    if let Some(object) = record.as_object_mut() {
        object.remove("promotedAt");
        object.remove("promotionBasis");
    }
    record["rolledBackAt"] = json!(chrono::Utc::now().to_rfc3339());
    let saved = store
        .put(crate::kinds::agent::SKILL, &record)
        .ok_or("롤백 저장 실패")?;
    store.put(
        crate::kinds::learning::LEARNING_FEEDBACK,
        &json!({
            "kind": "skill_rollback",
            "skillId": id,
            "fromStage": stage.as_str(),
            "toStage": stage.demoted().as_str(),
            "reviewedAt": chrono::Utc::now().to_rfc3339(),
        }),
    );
    Ok(json!({
        "id": saved["id"], "name": saved["name"], "enabled": false,
        "stage": saved["stage"], "rolledBack": true,
    }))
}

fn pattern_from(record: &Value) -> PatternItem {
    let strings = |key: &str| -> Vec<String> {
        record[key]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    PatternItem {
        pattern: record["text"].as_str().unwrap_or("").to_string(),
        evidence_links: strings("evidenceLinks"),
        counterexamples: strings("counterexamples"),
        confidence: record["confidence"].as_f64().unwrap_or(0.5),
        scope_tags: strings("scopeTags"),
        last_confirmed_day: today(),
        stage: PromotionStage::parse(record["stage"].as_str().unwrap_or("provisional"))
            .unwrap_or(PromotionStage::Provisional),
    }
}

/// Record a counterexample against a pattern; enough of them demote it.
pub fn pattern_counterexample(
    store: &Store,
    id: &str,
    evidence_link: &str,
) -> Result<Value, String> {
    let mut record = store
        .get(crate::kinds::memory::MEMORY, id)
        .ok_or("기억 항목을 찾지 못했습니다.")?;
    let mut pattern = pattern_from(&record);
    let stage = pattern.record_counterexample(evidence_link);
    record["counterexamples"] = json!(pattern.counterexamples);
    record["confidence"] = json!(pattern.confidence);
    record["stage"] = json!(stage.as_str());
    let saved = store
        .put(crate::kinds::memory::MEMORY, &record)
        .ok_or("반례 저장 실패")?;
    Ok(json!({
        "id": saved["id"], "stage": saved["stage"],
        "confidence": saved["confidence"],
        "counterexamples": saved["counterexamples"],
    }))
}

/// Reconfirm a pattern: confidence recovers, freshness resets, and a
/// provisional pattern with fresh evidence rises to confirmed.
pub fn pattern_confirm(store: &Store, id: &str, evidence_link: &str) -> Result<Value, String> {
    let mut record = store
        .get(crate::kinds::memory::MEMORY, id)
        .ok_or("기억 항목을 찾지 못했습니다.")?;
    let mut pattern = pattern_from(&record);
    pattern.record_confirmation(evidence_link, today());
    if pattern.stage == PromotionStage::Provisional && pattern.counterexamples.is_empty() {
        pattern.stage = PromotionStage::Confirmed;
    }
    record["evidenceLinks"] = json!(pattern.evidence_links);
    record["confidence"] = json!(pattern.confidence);
    record["stage"] = json!(pattern.stage.as_str());
    record["lastConfirmedAt"] = json!(chrono::Utc::now().to_rfc3339());
    let saved = store
        .put(crate::kinds::memory::MEMORY, &record)
        .ok_or("재확인 저장 실패")?;
    Ok(json!({
        "id": saved["id"], "stage": saved["stage"],
        "confidence": saved["confidence"],
        "lastConfirmedAt": saved["lastConfirmedAt"],
    }))
}

/// Promotion-review accounting against the healthy rate band.
pub fn review_stats(store: &Store) -> Value {
    let mut review = BatchReview::default();
    for entry in store.all(crate::kinds::learning::LEARNING_FEEDBACK) {
        if entry["kind"] == "skill_promotion_review" {
            let decision = if entry["promoted"] == true {
                PromotionDecision::Activate
            } else {
                PromotionDecision::Reject { reasons: vec![] }
            };
            review.record(&decision, true);
        }
    }
    json!({
        "reviewed": review.reviewed,
        "approved": review.approved,
        "rejected": review.rejected,
        "promotionRate": review.promotion_rate(),
        "health": review.rate_health_ko(),
    })
}

/// Learning overview: five-loop counts, stage counts, review rate,
/// instruction-length metrics, and resident (core) token weight. Counts
/// alone are not the metric; length reduction and corrections are.
pub fn learning_overview(store: &Store) -> Value {
    let memories = store.all(crate::kinds::memory::MEMORY);
    let skills = store.all(crate::kinds::agent::SKILL);
    let mut by_loop = serde_json::Map::new();
    for loop_ in LearningLoop::ALL {
        by_loop.insert(loop_.as_str().to_string(), json!(0));
    }
    let mut by_stage = serde_json::Map::new();
    let mut resident_chars = 0usize;
    for record in memories.iter().chain(skills.iter()) {
        let loop_key = record["loop"]
            .as_str()
            .unwrap_or_else(|| LearningLoop::from_type(record["type"].as_str().unwrap_or("fact")).as_str())
            .to_string();
        let entry = by_loop.entry(loop_key).or_insert_with(|| json!(0));
        *entry = json!(entry.as_u64().unwrap_or(0) + 1);
        let stage_key = record["stage"].as_str().unwrap_or("confirmed").to_string();
        let entry = by_stage.entry(stage_key).or_insert_with(|| json!(0));
        *entry = json!(entry.as_u64().unwrap_or(0) + 1);
        if record["stage"].as_str() == Some("core") {
            resident_chars += record["text"]
                .as_str()
                .unwrap_or_else(|| record["instructions"].as_str().unwrap_or(""))
                .chars()
                .count();
        }
    }
    let samples: Vec<InstructionSample> = store
        .all(crate::kinds::learning::LEARNING_FEEDBACK)
        .into_iter()
        .filter(|entry| entry["kind"] == "instruction_sample")
        .map(|entry| InstructionSample {
            before_chars: entry["beforeChars"].as_u64().unwrap_or(0) as usize,
            after_chars: entry["afterChars"].as_u64().unwrap_or(0) as usize,
            corrections_before: entry["correctionsBefore"].as_u64().unwrap_or(0) as u32,
            corrections_after: entry["correctionsAfter"].as_u64().unwrap_or(0) as u32,
        })
        .collect();
    let metrics = measure_instruction_length(&samples);
    json!({
        "byLoop": by_loop,
        "byStage": by_stage,
        "review": review_stats(store),
        "promotionQueue": promotion_queue(store),
        "instructionMetrics": {
            "samples": metrics.samples,
            "meanBeforeChars": metrics.mean_before_chars,
            "meanAfterChars": metrics.mean_after_chars,
            "lengthReductionRatio": metrics.length_reduction_ratio,
            "correctionsBefore": metrics.corrections_before,
            "correctionsAfter": metrics.corrections_after,
        },
        "residentTokens": resident_chars / 4,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        Store::open(std::path::Path::new(":memory:")).unwrap()
    }

    fn draft_skill(db: &Store, id: &str) {
        db.put(
            crate::kinds::agent::SKILL,
            &json!({
                "id": id, "name": "자가 스킬", "description": "설명",
                "instructions": "---\nname: self\ndominion:\n  requires:\n    tools: []\n    bins: []\n    env: []\n    platforms: []\n  permissions:\n    network: false\n    shell: false\n    filesystem: none\n  forbids:\n    tools: []\n  provenance:\n    source: agent-a\n    version: 0.1.0\n---\n절차",
                "enabled": false, "status": "draft",
                "source": "agent", "loop": "procedure", "stage": "candidate",
                "authorId": "agent-a", "moduleCount": 2,
                "trajectoryIds": ["traj-1"],
            }),
        );
    }

    #[test]
    fn queue_shows_blocked_reasons_for_draft_skills() {
        let db = store();
        draft_skill(&db, "s1");
        db.put(
            crate::kinds::agent::SKILL,
            &json!({"id": "curated", "name": "가져온 스킬", "enabled": true,
                    "status": "active", "source": "https://example.com/repo"}),
        );
        let queue = promotion_queue(&db);
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0]["id"], "s1");
        assert!(!queue[0]["blockedReasons"].as_array().unwrap().is_empty());
    }

    #[test]
    fn batch_review_with_evidence_uses_the_gate() {
        let db = store();
        draft_skill(&db, "s1");
        let weak = batch_review(&db, &["s1".to_string()], true, &json!({"judgeId": "agent-b"}));
        assert_eq!(weak["results"][0]["promoted"], false);
        assert_eq!(db.get(crate::kinds::agent::SKILL, "s1").unwrap()["enabled"], false);

        let strong = batch_review(
            &db,
            &["s1".to_string()],
            true,
            &json!({
                "verifierPassed": true,
                "judgeId": "agent-b",
                "heldOut": [
                    {"taskId": "h1", "usedInAuthoring": false,
                     "successWithSkill": true, "successWithoutSkill": false},
                    {"taskId": "h2", "usedInAuthoring": false,
                     "successWithSkill": true, "successWithoutSkill": true}
                ]
            }),
        );
        assert_eq!(strong["results"][0]["promoted"], true);
        let saved = db.get(crate::kinds::agent::SKILL, "s1").unwrap();
        assert_eq!(saved["enabled"], true);
        assert_eq!(saved["stage"], "confirmed");
        assert_eq!(strong["review"]["reviewed"], 2);
        assert_eq!(strong["review"]["approved"], 1);
    }

    #[test]
    fn evidence_bundle_cannot_promote_a_whole_batch_or_another_skill() {
        let db = store();
        draft_skill(&db, "s1");
        draft_skill(&db, "s2");
        let strong = json!({
            "verifierPassed": true,
            "judgeId": "agent-b",
            "heldOut": [
                {"taskId": "h1", "usedInAuthoring": false,
                 "successWithSkill": true, "successWithoutSkill": false},
                {"taskId": "h2", "usedInAuthoring": false,
                 "successWithSkill": true, "successWithoutSkill": true}
            ]
        });
        let batch = batch_review(&db, &["s1".to_string(), "s2".to_string()], true, &strong);
        assert_eq!(batch["results"][0]["promoted"], false);
        assert_eq!(batch["results"][1]["promoted"], false);

        let mut foreign = strong.clone();
        foreign["skillId"] = json!("someone-else");
        let result = batch_review(&db, &["s1".to_string()], true, &foreign);
        assert_eq!(result["results"][0]["promoted"], false);
        assert_eq!(db.get(crate::kinds::agent::SKILL, "s1").unwrap()["enabled"], false);

        let mut bound = strong;
        bound["skillId"] = json!("s1");
        let result = batch_review(&db, &["s1".to_string()], true, &bound);
        assert_eq!(result["results"][0]["promoted"], true);
    }

    #[test]
    fn user_batch_approval_is_recorded_and_reject_closes_the_candidate() {
        let db = store();
        draft_skill(&db, "s1");
        draft_skill(&db, "s2");
        let approved = batch_review(&db, &["s1".to_string()], true, &Value::Null);
        assert_eq!(approved["results"][0]["basis"], "user_batch_approval");
        let rejected = batch_review(&db, &["s2".to_string()], false, &Value::Null);
        assert_eq!(rejected["results"][0]["status"], "rejected");
        assert!(promotion_queue(&db).is_empty());
    }

    #[test]
    fn undeclared_skill_cannot_batch_promote() {
        let db = store();
        db.put(
            crate::kinds::agent::SKILL,
            &json!({
                "id": "raw", "name": "선언 없음", "instructions": "절차",
                "enabled": false, "status": "draft", "source": "agent",
                "stage": "candidate", "authorId": "agent-a",
            }),
        );
        let result = batch_review(&db, &["raw".to_string()], true, &Value::Null);
        assert_eq!(result["results"][0]["promoted"], false);
        assert!(result["results"][0]["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason == "skill_precondition_undeclared"));
        assert_eq!(db.get(crate::kinds::agent::SKILL, "raw").unwrap()["enabled"], false);
    }

    #[test]
    fn rollback_deactivates_and_demotes_a_promoted_skill() {
        let db = store();
        draft_skill(&db, "s1");
        batch_review(&db, &["s1".to_string()], true, &Value::Null);
        let rolled = rollback_skill(&db, "s1").unwrap();
        assert_eq!(rolled["enabled"], false);
        assert_eq!(rolled["stage"], "provisional");
        let saved = db.get(crate::kinds::agent::SKILL, "s1").unwrap();
        assert_eq!(saved["status"], "draft");
        assert!(saved.get("promotedAt").is_none(), "rollback clears promotion bonus");
        assert!(saved.get("promotionBasis").is_none());
    }

    #[test]
    fn pattern_counterexamples_demote_and_confirmation_restores() {
        let db = store();
        db.put(
            crate::kinds::memory::MEMORY,
            &json!({
                "id": "p1", "text": "보고는 결론부터", "type": "preference",
                "loop": "pattern", "stage": "confirmed", "confidence": 0.8,
                "evidenceLinks": ["e1"], "counterexamples": [],
                "scopeTags": ["preference"], "status": "active",
            }),
        );
        let first = pattern_counterexample(&db, "p1", "e2").unwrap();
        assert_eq!(first["stage"], "confirmed");
        let second = pattern_counterexample(&db, "p1", "e3").unwrap();
        assert_eq!(second["stage"], "provisional");
        assert!(second["confidence"].as_f64().unwrap() < 0.8);
        // With counterexamples on record, confirmation alone does not
        // silently re-promote.
        let confirmed = pattern_confirm(&db, "p1", "e4").unwrap();
        assert_eq!(confirmed["stage"], "provisional");
    }

    #[test]
    fn overview_counts_loops_and_measures_instruction_length() {
        let db = store();
        draft_skill(&db, "s1");
        db.put(
            crate::kinds::memory::MEMORY,
            &json!({"id": "m1", "text": "사실", "type": "fact",
                    "loop": "fact", "stage": "core", "status": "active"}),
        );
        db.put(
            crate::kinds::learning::LEARNING_FEEDBACK,
            &json!({"kind": "instruction_sample", "beforeChars": 200,
                    "afterChars": 50, "correctionsBefore": 2, "correctionsAfter": 0}),
        );
        let overview = learning_overview(&db);
        assert_eq!(overview["byLoop"]["procedure"], 1);
        assert_eq!(overview["byLoop"]["fact"], 1);
        assert_eq!(overview["instructionMetrics"]["lengthReductionRatio"], 0.75);
        assert_eq!(overview["promotionQueue"].as_array().unwrap().len(), 1);
    }
}
