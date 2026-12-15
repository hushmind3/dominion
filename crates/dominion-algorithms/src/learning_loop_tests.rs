use super::*;

fn passing_evidence() -> SkillPromotionEvidence {
    SkillPromotionEvidence {
        source_trajectory_ids: vec!["traj-1".into()],
        deterministic_verifier_passed: true,
        held_out: vec![
            HeldOutResult {
                task_id: "h1".into(),
                used_in_authoring: false,
                success_with_skill: true,
                success_without_skill: false,
            },
            HeldOutResult {
                task_id: "h2".into(),
                used_in_authoring: false,
                success_with_skill: true,
                success_without_skill: true,
            },
        ],
        module_count: 2,
        author_id: "agent-a".into(),
        judge_id: "agent-b".into(),
    }
}

#[test]
fn five_loops_are_separated_and_classified() {
    assert_eq!(LearningLoop::ALL.len(), 5);
    assert_eq!(LearningLoop::from_type("preference"), LearningLoop::Pattern);
    assert_eq!(LearningLoop::from_type("procedure"), LearningLoop::Procedure);
    assert_eq!(LearningLoop::from_type("lesson"), LearningLoop::FailureReflection);
    assert_eq!(LearningLoop::from_type("fact"), LearningLoop::Fact);
}

#[test]
fn entry_stage_flips_the_write_approval_default() {
    assert_eq!(
        entry_stage(LearningLoop::Procedure, false),
        PromotionStage::Candidate
    );
    assert_eq!(
        entry_stage(LearningLoop::Fact, true),
        PromotionStage::Confirmed
    );
    assert_eq!(
        entry_stage(LearningLoop::Pattern, true),
        PromotionStage::Provisional
    );
    assert_eq!(
        PromotionStage::Candidate.next(),
        Some(PromotionStage::Provisional)
    );
    assert_eq!(PromotionStage::Core.next(), None);
    assert!(!PromotionStage::Provisional.is_active());
    assert!(PromotionStage::Confirmed.is_active());
}

#[test]
fn skill_promotion_requires_trajectory_verifier_and_held_out() {
    assert!(evaluate_skill_promotion(&passing_evidence()).is_activate());

    let mut no_trajectory = passing_evidence();
    no_trajectory.source_trajectory_ids.clear();
    assert!(!evaluate_skill_promotion(&no_trajectory).is_activate());

    let mut no_verifier = passing_evidence();
    no_verifier.deterministic_verifier_passed = false;
    assert!(!evaluate_skill_promotion(&no_verifier).is_activate());

    // Authoring tasks do not count as held-out.
    let mut homework = passing_evidence();
    homework.held_out[1].used_in_authoring = true;
    let decision = evaluate_skill_promotion(&homework);
    assert!(!decision.is_activate());
    assert!(decision.reasons().iter().any(|r| r.contains("held-out")));
}

#[test]
fn skill_promotion_rejects_regression_bloat_and_self_approval() {
    let mut regression = passing_evidence();
    regression.held_out[0].success_with_skill = false;
    regression.held_out[0].success_without_skill = true;
    assert!(!evaluate_skill_promotion(&regression).is_activate());

    let mut bloated = passing_evidence();
    bloated.module_count = 6;
    assert!(!evaluate_skill_promotion(&bloated).is_activate());

    let mut self_approved = passing_evidence();
    self_approved.judge_id = self_approved.author_id.clone();
    let decision = evaluate_skill_promotion(&self_approved);
    assert!(!decision.is_activate());
    assert!(decision.reasons().iter().any(|r| r.contains("자기 스킬")));
}

#[test]
fn skill_promotion_rejects_forged_minimal_evidence() {
    // Same held-out task twice is one task, not two.
    let mut duplicate = passing_evidence();
    duplicate.held_out[1].task_id = "h1".into();
    assert!(!evaluate_skill_promotion(&duplicate).is_activate());

    // Blank task/trajectory ids never count.
    let mut blank = passing_evidence();
    blank.held_out[0].task_id = "  ".into();
    blank.held_out[1].task_id = "".into();
    assert!(!evaluate_skill_promotion(&blank).is_activate());
    let mut blank_trajectory = passing_evidence();
    blank_trajectory.source_trajectory_ids = vec![" ".into(), "".into()];
    assert!(!evaluate_skill_promotion(&blank_trajectory).is_activate());

    // Failing with and without the skill is not held-out success.
    let mut both_fail = passing_evidence();
    for result in &mut both_fail.held_out {
        result.success_with_skill = false;
        result.success_without_skill = false;
    }
    assert!(!evaluate_skill_promotion(&both_fail).is_activate());

    // Whitespace does not turn the author into a different judge.
    let mut padded = passing_evidence();
    padded.judge_id = " agent-a ".into();
    assert!(!evaluate_skill_promotion(&padded).is_activate());
}

#[test]
fn promoted_skill_auto_deactivates_below_baseline() {
    assert!(!should_auto_deactivate(0, 4, 0.8), "too few samples");
    assert!(should_auto_deactivate(2, 10, 0.8));
    assert!(!should_auto_deactivate(9, 10, 0.8));
}

fn pattern() -> PatternItem {
    PatternItem {
        pattern: "보고는 결론부터 짧게".into(),
        evidence_links: vec!["event-1".into()],
        counterexamples: vec![],
        confidence: 0.8,
        scope_tags: vec!["보고".into()],
        last_confirmed_day: 100,
        stage: PromotionStage::Confirmed,
    }
}

#[test]
fn patterns_are_falsifiable_scoped_and_decay() {
    let mut item = pattern();
    assert!(item.validate().is_ok());
    assert!(item.applies_in(&["보고".to_string()], 110));
    assert!(!item.applies_in(&["코딩".to_string()], 110), "out of scope");
    assert!(!item.applies_in(&["보고".to_string()], 100 + 365), "decayed");
    let mut bare = pattern();
    bare.evidence_links.clear();
    assert!(bare.validate().is_err());
    bare = pattern();
    bare.scope_tags.clear();
    assert!(bare.validate().is_err());

    item.record_counterexample("event-2");
    assert_eq!(item.stage, PromotionStage::Confirmed);
    let stage = item.record_counterexample("event-3");
    assert_eq!(stage, PromotionStage::Provisional);
    assert!(!item.applies_in(&["보고".to_string()], 110));
    item.record_confirmation("event-4", 120);
    assert_eq!(item.last_confirmed_day, 120);
}

#[test]
fn validity_defaults_to_current_only() {
    let current = Validity { valid_from_day: Some(10), valid_until_day: Some(20), superseded: false };
    assert!(current.is_current(15));
    assert!(!current.is_current(20));
    assert!(!current.is_current(9));
    let replaced = Validity { superseded: true, ..current };
    assert!(!replaced.is_current(15));
}

#[test]
fn batch_review_reports_promotion_rate_health() {
    let mut review = BatchReview::default();
    for _ in 0..2 {
        review.record(&PromotionDecision::Activate, true);
    }
    for _ in 0..8 {
        review.record(
            &PromotionDecision::Reject { reasons: vec!["x".into()] },
            true,
        );
    }
    assert_eq!(review.promotion_rate(), Some(0.2));
    assert!(review.rate_health_ko().contains("건강 구간"));
    // A gate-passing candidate the human rejects is not an approval.
    let mut strict = BatchReview::default();
    strict.record(&PromotionDecision::Activate, false);
    assert_eq!(strict.approved, 0);
    assert_eq!(BatchReview::default().promotion_rate(), None);
}

#[test]
fn rollback_restores_the_previous_version_exactly() {
    let v1 = LearningVersion {
        version: 1,
        entries: vec![("a".into(), "h1".into()), ("b".into(), "h2".into())],
    };
    let v2 = LearningVersion {
        version: 2,
        entries: vec![("a".into(), "h1x".into()), ("c".into(), "h3".into())],
    };
    let mut stack = VersionStack::new(v1.clone());
    let diff = stack.apply(v2);
    assert_eq!(diff.added, vec!["c".to_string()]);
    assert_eq!(diff.removed, vec!["b".to_string()]);
    assert_eq!(diff.changed, vec!["a".to_string()]);
    let restored = stack.rollback().unwrap();
    assert_eq!(restored, v1);
    assert_eq!(stack.current(), Some(&v1));
    assert!(stack.rollback().is_none(), "cannot roll past the first version");
}

#[test]
fn instruction_length_reduction_is_measured_not_counted() {
    let samples = vec![
        InstructionSample {
            before_chars: 200,
            after_chars: 50,
            corrections_before: 3,
            corrections_after: 0,
        },
        InstructionSample {
            before_chars: 100,
            after_chars: 50,
            corrections_before: 1,
            corrections_after: 1,
        },
    ];
    let metrics = measure_instruction_length(&samples);
    assert_eq!(metrics.samples, 2);
    assert_eq!(metrics.mean_before_chars, 150.0);
    assert_eq!(metrics.mean_after_chars, 50.0);
    assert!((metrics.length_reduction_ratio - (2.0 / 3.0)).abs() < 1e-9);
    assert_eq!(metrics.corrections_before, 4);
    assert_eq!(metrics.corrections_after, 1);
    assert_eq!(measure_instruction_length(&[]).samples, 0);
}
