//! Memory/skill learning loops (blueprint §2.9, search round 4 §3).
//!
//! Measured basis: self-written skills were consistently worse than no
//! skill (-8.1..-11.5pp, SkillsBench), so activation requires a
//! deterministic verifier plus held-out tasks the author never saw — not an
//! A/B the author ran on its own homework. Patterns are stored falsifiably
//! (evidence, counterexamples, scope, last-confirmed) because irrelevant
//! personalization measurably harms intent understanding. Three safety
//! conditions hold throughout: no learning without evidence, no promotion
//! without evaluation, no change without rollback.

/// Held-out tasks required before a self-written skill may activate.
pub const HELD_OUT_MIN_TASKS: usize = 2;
/// Skill bodies stay focused: at most this many modules (SkillsBench:
/// 2-3 focused modules beat comprehensive documents).
pub const SKILL_MODULE_CAP: usize = 3;
/// Counterexamples that demote a confirmed pattern back to provisional.
pub const PATTERN_COUNTEREXAMPLE_DEMOTE_AT: usize = 2;
/// Healthy promotion-rate band for batch review (backend notes): far above
/// means the gate is rubber-stamping, far below means candidates are noise.
pub const PROMOTION_RATE_HEALTHY: (f64, f64) = (0.15, 0.35);

/// The five learning loops are kept apart: each has its own promotion
/// evidence, and mixing them is how a failure note becomes a "fact".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LearningLoop {
    Fact,
    Pattern,
    Procedure,
    FailureReflection,
    SelfImprovement,
}

impl LearningLoop {
    pub const ALL: [LearningLoop; 5] = [
        LearningLoop::Fact,
        LearningLoop::Pattern,
        LearningLoop::Procedure,
        LearningLoop::FailureReflection,
        LearningLoop::SelfImprovement,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            LearningLoop::Fact => "fact",
            LearningLoop::Pattern => "pattern",
            LearningLoop::Procedure => "procedure",
            LearningLoop::FailureReflection => "failure_reflection",
            LearningLoop::SelfImprovement => "self_improvement",
        }
    }

    pub fn label_ko(self) -> &'static str {
        match self {
            LearningLoop::Fact => "사실",
            LearningLoop::Pattern => "패턴",
            LearningLoop::Procedure => "절차(스킬)",
            LearningLoop::FailureReflection => "실패 반성",
            LearningLoop::SelfImprovement => "자기개선",
        }
    }

    /// Classify a stored memory/skill type into its loop. Unknown types are
    /// facts, the most conservative loop (evidence quote required upstream).
    pub fn from_type(value: &str) -> LearningLoop {
        match value {
            "pattern" | "preference" => LearningLoop::Pattern,
            "procedure" | "skill" => LearningLoop::Procedure,
            "lesson" | "failure" | "reflection" => LearningLoop::FailureReflection,
            "improvement" | "self_improvement" => LearningLoop::SelfImprovement,
            _ => LearningLoop::Fact,
        }
    }
}

/// Promotion ladder: candidate -> provisional -> confirmed -> core.
/// Stages move one rung at a time; the only shortcut is a fact the user
/// stated directly, which lands confirmed (highest trust grade).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PromotionStage {
    Candidate,
    Provisional,
    Confirmed,
    Core,
}

impl PromotionStage {
    pub fn as_str(self) -> &'static str {
        match self {
            PromotionStage::Candidate => "candidate",
            PromotionStage::Provisional => "provisional",
            PromotionStage::Confirmed => "confirmed",
            PromotionStage::Core => "core",
        }
    }

    pub fn parse(value: &str) -> Option<PromotionStage> {
        [
            PromotionStage::Candidate,
            PromotionStage::Provisional,
            PromotionStage::Confirmed,
            PromotionStage::Core,
        ]
        .into_iter()
        .find(|stage| stage.as_str() == value)
    }

    pub fn label_ko(self) -> &'static str {
        match self {
            PromotionStage::Candidate => "후보",
            PromotionStage::Provisional => "잠정",
            PromotionStage::Confirmed => "확정",
            PromotionStage::Core => "핵심",
        }
    }

    pub fn next(self) -> Option<PromotionStage> {
        match self {
            PromotionStage::Candidate => Some(PromotionStage::Provisional),
            PromotionStage::Provisional => Some(PromotionStage::Confirmed),
            PromotionStage::Confirmed => Some(PromotionStage::Core),
            PromotionStage::Core => None,
        }
    }

    pub fn demoted(self) -> PromotionStage {
        match self {
            PromotionStage::Core => PromotionStage::Confirmed,
            PromotionStage::Confirmed => PromotionStage::Provisional,
            PromotionStage::Provisional => PromotionStage::Candidate,
            PromotionStage::Candidate => PromotionStage::Candidate,
        }
    }

    /// Only confirmed/core entries may steer behaviour by default.
    pub fn is_active(self) -> bool {
        self >= PromotionStage::Confirmed
    }
}

/// Entry stage for a new learned item. Agent-written items start as
/// candidates (write-approval default flipped vs Hermes); a fact quoted
/// verbatim from the user is confirmed immediately.
pub fn entry_stage(loop_: LearningLoop, user_stated_verbatim: bool) -> PromotionStage {
    if user_stated_verbatim && loop_ == LearningLoop::Fact {
        PromotionStage::Confirmed
    } else if user_stated_verbatim {
        PromotionStage::Provisional
    } else {
        PromotionStage::Candidate
    }
}

/// One held-out evaluation: a task the skill author did not use while
/// writing, run with and without the skill.
#[derive(Clone, Debug, PartialEq)]
pub struct HeldOutResult {
    pub task_id: String,
    pub used_in_authoring: bool,
    pub success_with_skill: bool,
    pub success_without_skill: bool,
}

/// Evidence bundle a skill promotion must present. All three legs are
/// required: source trajectory, deterministic verifier, held-out tasks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SkillPromotionEvidence {
    pub source_trajectory_ids: Vec<String>,
    pub deterministic_verifier_passed: bool,
    pub held_out: Vec<HeldOutResult>,
    pub module_count: usize,
    pub author_id: String,
    pub judge_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromotionDecision {
    Activate,
    Reject { reasons: Vec<String> },
}

impl PromotionDecision {
    pub fn is_activate(&self) -> bool {
        matches!(self, PromotionDecision::Activate)
    }
    pub fn reasons(&self) -> &[String] {
        match self {
            PromotionDecision::Activate => &[],
            PromotionDecision::Reject { reasons } => reasons,
        }
    }
}

/// The promotion gate. Generator and judge are isolated contexts: the
/// author can never approve its own skill, and the judge sees trajectory
/// and verifier output, not the author's self-assessment.
pub fn evaluate_skill_promotion(evidence: &SkillPromotionEvidence) -> PromotionDecision {
    let mut reasons = Vec::new();
    // Blank or duplicated identifiers are forged evidence, not evidence:
    // the same trajectory/task presented twice must not count twice.
    let mut trajectory_ids: Vec<&str> = Vec::new();
    for id in &evidence.source_trajectory_ids {
        let id = id.trim();
        if id.is_empty() {
            reasons.push("출처 궤적 링크가 비어 있습니다.".into());
        } else if trajectory_ids.contains(&id) {
            reasons.push(format!("출처 궤적 {id}가 중복 제출됐습니다."));
        } else {
            trajectory_ids.push(id);
        }
    }
    if trajectory_ids.is_empty() {
        reasons.push("출처 궤적 링크가 없어 승격할 수 없습니다.".into());
    }
    if !evidence.deterministic_verifier_passed {
        reasons.push("결정론 검증기를 통과하지 못했습니다.".into());
    }
    let mut held_out: Vec<&HeldOutResult> = Vec::new();
    for result in evidence.held_out.iter().filter(|r| !r.used_in_authoring) {
        let task_id = result.task_id.trim();
        if task_id.is_empty() {
            reasons.push("held-out 과제 ID가 비어 있습니다.".into());
        } else if held_out.iter().any(|seen| seen.task_id.trim() == task_id) {
            reasons.push(format!("held-out 과제 {task_id}가 중복 제출됐습니다."));
        } else {
            held_out.push(result);
        }
    }
    if held_out.len() < HELD_OUT_MIN_TASKS {
        reasons.push(format!(
            "작성에 쓰지 않은 held-out 과제가 {}개 이상 필요합니다(현재 {}개).",
            HELD_OUT_MIN_TASKS,
            held_out.len()
        ));
    }
    for result in &held_out {
        if !result.success_with_skill {
            reasons.push(format!(
                "held-out 과제 {}에서 스킬 적용 후 성공하지 못했습니다.",
                result.task_id.trim()
            ));
        }
    }
    if evidence.module_count == 0 || evidence.module_count > SKILL_MODULE_CAP {
        reasons.push(format!(
            "스킬 본문은 모듈 1~{}개로 집중해야 합니다(현재 {}개).",
            SKILL_MODULE_CAP, evidence.module_count
        ));
    }
    if evidence.author_id.trim().is_empty() || evidence.judge_id.trim().is_empty() {
        reasons.push("작성자와 판정자를 모두 기록해야 합니다.".into());
    } else if evidence.author_id.trim() == evidence.judge_id.trim() {
        reasons.push("작성자는 자기 스킬을 승격 판정할 수 없습니다.".into());
    }
    if reasons.is_empty() {
        PromotionDecision::Activate
    } else {
        PromotionDecision::Reject { reasons }
    }
}

/// Post-promotion monitoring: if applied-task success falls below the
/// no-skill baseline, the skill deactivates itself and reports.
pub fn should_auto_deactivate(
    applied_successes: u32,
    applied_attempts: u32,
    baseline_rate: f64,
) -> bool {
    if applied_attempts < 5 {
        return false;
    }
    (applied_successes as f64 / applied_attempts as f64) < baseline_rate
}

/// A user pattern stored falsifiably, never as a bare sentence.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternItem {
    pub pattern: String,
    pub evidence_links: Vec<String>,
    pub counterexamples: Vec<String>,
    pub confidence: f64,
    /// Context tags the pattern applies to; outside them it is not injected.
    pub scope_tags: Vec<String>,
    /// Day number (days since epoch) of the last confirmation.
    pub last_confirmed_day: i64,
    pub stage: PromotionStage,
}

impl PatternItem {
    pub fn validate(&self) -> Result<(), String> {
        if self.pattern.trim().is_empty() {
            return Err("패턴 문장이 비어 있습니다.".into());
        }
        if self.evidence_links.iter().all(|link| link.trim().is_empty()) {
            return Err("근거 이벤트 링크 없는 패턴은 저장할 수 없습니다.".into());
        }
        if self.scope_tags.iter().all(|tag| tag.trim().is_empty()) {
            return Err("적용 범위가 없는 패턴은 저장할 수 없습니다.".into());
        }
        if !(0.0..=1.0).contains(&self.confidence) {
            return Err("신뢰도는 0~1 사이여야 합니다.".into());
        }
        Ok(())
    }

    /// Injection gate: active stage, in-scope context, and confidence not
    /// decayed away. Out-of-scope injection is the measured personalization
    /// failure mode, so it is refused here rather than in a prompt.
    pub fn applies_in(&self, context_tags: &[String], today: i64) -> bool {
        self.stage.is_active()
            && self
                .scope_tags
                .iter()
                .any(|tag| context_tags.contains(tag))
            && self.decayed_confidence(today) >= 0.3
    }

    /// Confidence halves roughly every 90 days without reconfirmation.
    pub fn decayed_confidence(&self, today: i64) -> f64 {
        let age = (today - self.last_confirmed_day).max(0) as f64;
        self.confidence * 0.5f64.powf(age / 90.0)
    }

    /// Record a counterexample; enough of them demote the pattern a rung
    /// and cut confidence. Returns the (possibly demoted) stage.
    pub fn record_counterexample(&mut self, evidence_link: &str) -> PromotionStage {
        self.counterexamples.push(evidence_link.to_string());
        self.confidence = (self.confidence - 0.15).max(0.0);
        if self.counterexamples.len() >= PATTERN_COUNTEREXAMPLE_DEMOTE_AT
            && self.stage.is_active()
        {
            self.stage = self.stage.demoted();
        }
        self.stage
    }

    pub fn record_confirmation(&mut self, evidence_link: &str, today: i64) {
        self.evidence_links.push(evidence_link.to_string());
        self.confidence = (self.confidence + 0.1).min(1.0);
        self.last_confirmed_day = today;
    }
}

/// Time validity: deletion is invalidation, never erasure. Queries default
/// to currently-valid entries only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Validity {
    pub valid_from_day: Option<i64>,
    pub valid_until_day: Option<i64>,
    pub superseded: bool,
}

impl Validity {
    pub fn is_current(&self, today: i64) -> bool {
        !self.superseded
            && self.valid_from_day.is_none_or(|from| from <= today)
            && self.valid_until_day.is_none_or(|until| today < until)
    }
}

/// Batch review of promotion candidates. Approving is per-item through the
/// same gate; the batch only groups the human's decision, and the
/// promotion rate is reported against its healthy band.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BatchReview {
    pub reviewed: usize,
    pub approved: usize,
    pub rejected: usize,
}

impl BatchReview {
    pub fn record(&mut self, decision: &PromotionDecision, human_approved: bool) {
        self.reviewed += 1;
        if decision.is_activate() && human_approved {
            self.approved += 1;
        } else {
            self.rejected += 1;
        }
    }

    pub fn promotion_rate(&self) -> Option<f64> {
        if self.reviewed == 0 {
            None
        } else {
            Some(self.approved as f64 / self.reviewed as f64)
        }
    }

    pub fn rate_health_ko(&self) -> &'static str {
        match self.promotion_rate() {
            None => "검토 기록 없음",
            Some(rate) if rate < PROMOTION_RATE_HEALTHY.0 => "승격률이 낮습니다(후보 품질 점검)",
            Some(rate) if rate > PROMOTION_RATE_HEALTHY.1 => {
                "승격률이 높습니다(게이트가 느슨한지 점검)"
            }
            Some(_) => "승격률이 건강 구간입니다",
        }
    }
}

/// One non-destructive learning version (dreaming-pass output shape): the
/// new version is built beside the old, diffed, and only then swapped;
/// rollback restores the previous version exactly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LearningVersion {
    pub version: u64,
    /// Entry id -> content hash.
    pub entries: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VersionDiff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<String>,
}

pub fn diff_versions(before: &LearningVersion, after: &LearningVersion) -> VersionDiff {
    let mut diff = VersionDiff::default();
    for (id, hash) in &after.entries {
        match before.entries.iter().find(|(old_id, _)| old_id == id) {
            None => diff.added.push(id.clone()),
            Some((_, old_hash)) if old_hash != hash => diff.changed.push(id.clone()),
            _ => {}
        }
    }
    for (id, _) in &before.entries {
        if !after.entries.iter().any(|(new_id, _)| new_id == id) {
            diff.removed.push(id.clone());
        }
    }
    diff
}

/// Version stack with exact rollback. Applying a version never mutates the
/// previous one, so a bad dreaming pass is one rollback away from undone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VersionStack {
    versions: Vec<LearningVersion>,
}

impl VersionStack {
    pub fn new(initial: LearningVersion) -> Self {
        Self { versions: vec![initial] }
    }

    pub fn current(&self) -> Option<&LearningVersion> {
        self.versions.last()
    }

    /// Apply a new version; returns the diff that must be recorded in the
    /// learning log before the swap is considered done.
    pub fn apply(&mut self, next: LearningVersion) -> VersionDiff {
        let diff = match self.current() {
            Some(current) => diff_versions(current, &next),
            None => VersionDiff::default(),
        };
        self.versions.push(next);
        diff
    }

    /// Roll back one version, restoring the previous entries exactly.
    pub fn rollback(&mut self) -> Option<LearningVersion> {
        if self.versions.len() <= 1 {
            return None;
        }
        self.versions.pop();
        self.current().cloned()
    }
}

/// Instruction-length measurement: learning works when the same request
/// needs fewer words over time and fewer user corrections. Counts of
/// stored items are explicitly not the metric.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InstructionSample {
    /// Characters the user needed before the pattern/skill was learned.
    pub before_chars: usize,
    /// Characters needed for the same intent afterwards.
    pub after_chars: usize,
    pub corrections_before: u32,
    pub corrections_after: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LearningMetrics {
    pub samples: usize,
    pub mean_before_chars: f64,
    pub mean_after_chars: f64,
    /// Fraction saved: 0.5 means instructions halved.
    pub length_reduction_ratio: f64,
    pub corrections_before: u32,
    pub corrections_after: u32,
}

pub fn measure_instruction_length(samples: &[InstructionSample]) -> LearningMetrics {
    if samples.is_empty() {
        return LearningMetrics::default();
    }
    let count = samples.len() as f64;
    let mean_before = samples.iter().map(|s| s.before_chars as f64).sum::<f64>() / count;
    let mean_after = samples.iter().map(|s| s.after_chars as f64).sum::<f64>() / count;
    LearningMetrics {
        samples: samples.len(),
        mean_before_chars: mean_before,
        mean_after_chars: mean_after,
        length_reduction_ratio: if mean_before > 0.0 {
            1.0 - mean_after / mean_before
        } else {
            0.0
        },
        corrections_before: samples.iter().map(|s| s.corrections_before).sum(),
        corrections_after: samples.iter().map(|s| s.corrections_after).sum(),
    }
}

#[cfg(test)]
mod tests {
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
}
