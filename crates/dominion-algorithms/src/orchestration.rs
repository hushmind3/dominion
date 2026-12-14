//! Lead orchestration gate: parallel fan-out is a code decision, not a
//! planner's hunch (blueprint §2.6, search round 4 §1).
//!
//! Measured basis: decomposable work gains from central coordination, but
//! sequential reasoning degrades 39–70% under every multi-agent variant, and
//! independent agents amplify errors 17.2x versus 4.4x centralized.
//! ParallACT (round 13 §5): two independent agents on a shared codebase
//! fell from 62% to 16% on contradictory tasks and 86% to 57% even on
//! complementary ones; telling them about each other did not help and a
//! communication channel only partly recovered it at higher token cost.
//! Direct agent-to-agent communication is therefore a rejected remedy —
//! coordination stays with the lead, and shared-interface work needs a
//! declared contract before it may run in parallel. So the
//! runtime forces attribute tags on every subtask and decides here:
//! sequential work runs single-threaded, independent + verifiable work may
//! fan out (hard cap 3), independent but unverifiable work fans out only
//! with a clean-context reviewer, and two writers never share a target.

/// Hard cap on concurrent workers, whatever the planner asks for.
pub const MAX_PARALLEL_WORKERS: usize = 3;
/// Multi-agent runs cost roughly 15x the tokens of a chat turn; surfaced in
/// cost estimates instead of being discovered afterwards.
pub const MULTI_AGENT_TOKEN_MULTIPLIER: u64 = 15;
/// A rejected result gets one rework with the reason attached; a second
/// failure escalates the model tier instead of looping.
pub const MAX_REWORK_ATTEMPTS: u32 = 1;

/// Forced attributes of one subtask. The planner declares them; missing
/// declarations are derived conservatively by the caller, never assumed
/// parallel-safe.
#[derive(Clone, Debug, PartialEq)]
pub struct StepTags {
    pub id: String,
    /// No shared files/state with sibling steps.
    pub independent: bool,
    /// Output feeds the next step's reasoning (chain dependency).
    pub sequential: bool,
    /// A deterministic check exists (test, typecheck, diff, schema, number).
    pub verifiable: bool,
    /// Expected tool calls; tool-heavy work suffers most from coordination.
    pub tool_count: u32,
    /// Declared write targets (file paths or external-state keys). Empty
    /// means read-only.
    pub writes: Vec<String>,
    /// Shared interfaces this step defines or depends on (API shapes,
    /// schemas, shared types). Two steps naming the same interface are
    /// coupled even when their files are disjoint (ParallACT:
    /// complementary tasks still fell 86%→57%).
    pub shared_interfaces: Vec<String>,
    /// Id/hash of the interface contract agreed at plan time covering
    /// `shared_interfaces`. Empty means no contract was agreed.
    pub interface_contract: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FanOutMode {
    /// One worker at a time; extra agents contribute review, not action.
    SingleThread,
    /// Independent, verifiable steps may run concurrently.
    FanOut,
    /// Concurrent only because a reviewer step checks the results.
    FanOutWithReviewer,
}

impl FanOutMode {
    pub fn as_str(self) -> &'static str {
        match self {
            FanOutMode::SingleThread => "single_thread",
            FanOutMode::FanOut => "fan_out",
            FanOutMode::FanOutWithReviewer => "fan_out_with_reviewer",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GateDecision {
    pub mode: FanOutMode,
    /// Effective concurrency after every cap; never above the hard cap.
    pub max_parallel: usize,
    /// Human-readable Korean reasons, recorded with the plan.
    pub reasons: Vec<String>,
    /// True when the planner asked for more concurrency than allowed; the
    /// excess is queued behind the cap, not silently granted.
    pub capped: bool,
}

/// Effort scaling table (runtime-owned, not a prompt suggestion):
/// simple = 1 worker, comparison/research = 2–4, large decomposition = cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskScope {
    Simple,
    Compare,
    Large,
}

impl TaskScope {
    pub fn parse(value: &str) -> Option<TaskScope> {
        match value {
            "simple" => Some(TaskScope::Simple),
            "compare" | "research" => Some(TaskScope::Compare),
            "large" => Some(TaskScope::Large),
            _ => None,
        }
    }
    /// (min, max) workers the table allows for this scope.
    pub fn worker_range(self) -> (usize, usize) {
        match self {
            TaskScope::Simple => (1, 1),
            TaskScope::Compare => (2, 4),
            TaskScope::Large => (2, MAX_PARALLEL_WORKERS),
        }
    }
    /// Scope inferred from step count when the planner did not declare one.
    pub fn infer(step_count: usize) -> TaskScope {
        match step_count {
            0 | 1 => TaskScope::Simple,
            2..=4 => TaskScope::Compare,
            _ => TaskScope::Large,
        }
    }
}

/// Write ownership: two steps declaring the same target reject the plan.
/// Parallel workers read, research and draft; integration is one writer.
pub fn check_write_ownership(steps: &[StepTags]) -> Result<(), String> {
    let mut owner: Vec<(&str, &str)> = Vec::new();
    for step in steps {
        for target in &step.writes {
            let normalized = target.trim().trim_start_matches("./");
            if normalized.is_empty() {
                return Err(format!("단계 {}의 쓰기 대상이 비어 있습니다.", step.id));
            }
            if let Some((_, first)) = owner.iter().find(|(path, _)| *path == normalized) {
                if *first != step.id {
                    return Err(format!(
                        "쓰기 소유권이 겹칩니다: {normalized}를 단계 {first}와 {}가 함께 씁니다. \
                         쓰기는 한 명만 맡도록 계획을 나누십시오.",
                        step.id
                    ));
                }
            } else {
                owner.push((normalized, step.id.as_str()));
            }
        }
    }
    Ok(())
}

/// Interface-contract check (round 13 §5): when two or more steps touch
/// the same shared interface, every involved step must declare the same
/// agreed contract. Ownership separation alone is not enough — the
/// contradiction lives in the interface, not the file list. Returns the
/// Korean reason parallel execution is refused, or `None` when the
/// contract situation is clean.
pub fn interface_contract_refusal(steps: &[StepTags]) -> Option<String> {
    let writers = steps.iter().filter(|step| !step.writes.is_empty()).count();
    if writers < 2 {
        return None;
    }
    let mut by_interface: Vec<(&str, Vec<&StepTags>)> = Vec::new();
    for step in steps {
        for interface in &step.shared_interfaces {
            let name = interface.trim();
            if name.is_empty() {
                continue;
            }
            if let Some((_, group)) = by_interface.iter_mut().find(|(n, _)| *n == name) {
                group.push(step);
            } else {
                by_interface.push((name, vec![step]));
            }
        }
    }
    for (name, group) in by_interface {
        if group.len() < 2 {
            continue;
        }
        let contract = group[0].interface_contract.trim();
        let agreed = !contract.is_empty()
            && group.iter().all(|step| step.interface_contract.trim() == contract);
        if !agreed {
            let ids: Vec<&str> = group.iter().map(|step| step.id.as_str()).collect();
            return Some(format!(
                "공유 인터페이스 {name}를 단계 {}가 함께 만지는데 합의된 인터페이스 계약이 없어 병렬 실행을 거부합니다. 소유권 분리만으로는 모순을 막지 못합니다(ParallACT 실측).",
                ids.join(", ")
            ));
        }
    }
    None
}

/// The parallel verdict. `requested_parallel` is what the planner asked for,
/// `has_reviewer` says a clean-context verification step exists in the plan.
pub fn decide(
    steps: &[StepTags],
    requested_parallel: usize,
    has_reviewer: bool,
    scope: TaskScope,
) -> Result<GateDecision, String> {
    check_write_ownership(steps)?;
    let mut reasons = Vec::new();
    let writers = steps.iter().filter(|step| !step.writes.is_empty()).count();
    let any_sequential = steps.iter().any(|step| step.sequential);
    let all_independent = !steps.is_empty() && steps.iter().all(|step| step.independent);
    let all_verifiable = !steps.is_empty() && steps.iter().all(|step| step.verifiable);
    let tool_heavy = steps.iter().any(|step| step.tool_count > 15);

    let contract_refusal = interface_contract_refusal(steps);
    let mode = if steps.len() <= 1 {
        reasons.push("단계가 하나라 병렬화할 것이 없습니다.".into());
        FanOutMode::SingleThread
    } else if any_sequential || !all_independent {
        reasons.push(
            "순차 의존이 있는 작업은 단일 스레드로 실행합니다(병렬 시 품질 열화 실측).".into(),
        );
        FanOutMode::SingleThread
    } else if let Some(refusal) = &contract_refusal {
        // Contradiction risk on a shared interface refuses parallel
        // itself; the work still runs, sequentially under the lead.
        reasons.push(refusal.clone());
        FanOutMode::SingleThread
    } else if all_verifiable {
        reasons.push("독립적이고 검증 가능한 단계만 병렬 실행합니다.".into());
        FanOutMode::FanOut
    } else if has_reviewer {
        reasons.push("검증 수단이 없는 단계가 있어 검수자 단계와 함께만 병렬 실행합니다.".into());
        FanOutMode::FanOutWithReviewer
    } else {
        reasons.push(
            "검증 수단도 검수자도 없어 병렬 실행을 막고 순차 실행합니다.".into(),
        );
        FanOutMode::SingleThread
    };

    let (_, scope_max) = scope.worker_range();
    let mut cap = MAX_PARALLEL_WORKERS.min(scope_max).min(steps.len().max(1));
    if mode == FanOutMode::SingleThread {
        cap = 1;
    }
    if writers > 1 && cap > 1 {
        // Declared targets are disjoint (checked above) and each writer is
        // worktree-isolated, but integration stays single-writer; the cap
        // itself is not lowered. Record why that is safe.
        reasons.push(format!(
            "쓰기 단계 {writers}개의 대상이 겹치지 않아 격리 실행하고, 통합은 한 명이 순차로 합니다."
        ));
    }
    if tool_heavy && cap > 1 {
        cap = cap.min(2);
        reasons.push("도구 호출이 많은 단계는 조율 비용이 커 동시 실행을 2명으로 줄입니다.".into());
    }
    let requested = requested_parallel.max(1);
    let max_parallel = requested.min(cap);
    let capped = requested > max_parallel;
    if capped {
        reasons.push(format!(
            "요청한 동시 실행 {requested}명을 허용 상한 {max_parallel}명으로 제한했습니다."
        ));
    }
    Ok(GateDecision { mode, max_parallel, reasons, capped })
}

/// Delegation brief contract. Every field is mandatory: a missing
/// termination condition is a top measured multi-agent failure (MAST:
/// termination ignorance 12.4%, instruction violation 11.8%).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brief {
    pub goal: String,
    pub output_format: String,
    pub tool_guidance: String,
    pub boundaries: String,
    pub termination: String,
    pub budget_tokens: u64,
    pub budget_seconds: u64,
    pub budget_tool_calls: u64,
}

impl Brief {
    pub fn validate(&self, step_id: &str) -> Result<(), String> {
        let fields = [
            ("목표(goal)", &self.goal),
            ("출력 형식(outputFormat)", &self.output_format),
            ("도구 안내(toolGuidance)", &self.tool_guidance),
            ("경계(boundaries)", &self.boundaries),
            ("종료 조건(termination)", &self.termination),
        ];
        for (label, value) in fields {
            if value.trim().is_empty() {
                return Err(format!(
                    "단계 {step_id}의 브리프에 {label}가 비어 있어 기동을 거부합니다."
                ));
            }
        }
        if self.budget_tokens == 0 || self.budget_seconds == 0 || self.budget_tool_calls == 0 {
            return Err(format!(
                "단계 {step_id}의 브리프 예산(토큰·시간·도구 횟수)은 모두 양수여야 합니다."
            ));
        }
        Ok(())
    }
}

/// Three-layer review verdict, expressed as an evidence grade, never a
/// score. Layer 1 deterministic checks gate layer 2 (clean-context
/// reviewer); layer 3 is the lead's integration decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvidenceGrade {
    Verified,
    Partial,
    Refuted,
}

impl EvidenceGrade {
    pub fn as_str(self) -> &'static str {
        match self {
            EvidenceGrade::Verified => "VERIFIED",
            EvidenceGrade::Partial => "PARTIAL",
            EvidenceGrade::Refuted => "REFUTED",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewerVerdict {
    /// Reviewer confirmed against the acceptance contract.
    Confirmed,
    /// Reviewer found gaps but no contradiction.
    Gaps,
    /// Reviewer produced a counterexample.
    Counterexample,
    /// No reviewer ran (single-thread or deterministic-only work).
    NotRun,
}

pub fn grade_evidence(
    deterministic_passed: Option<bool>,
    reviewer: ReviewerVerdict,
    lead_accepted: bool,
) -> EvidenceGrade {
    // A failed deterministic check refutes outright; no LLM review can
    // talk a failing test into a pass.
    if deterministic_passed == Some(false) || reviewer == ReviewerVerdict::Counterexample {
        return EvidenceGrade::Refuted;
    }
    if !lead_accepted {
        return EvidenceGrade::Partial;
    }
    match (deterministic_passed, reviewer) {
        (Some(true), ReviewerVerdict::Confirmed) => EvidenceGrade::Verified,
        (Some(true), ReviewerVerdict::NotRun) => EvidenceGrade::Verified,
        _ => EvidenceGrade::Partial,
    }
}

/// What happens after a rejection: one rework with the reason attached,
/// then tier escalation instead of a second identical retry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReworkAction {
    Rework,
    EscalateTier,
}

pub fn rework_action(failed_attempts: u32) -> ReworkAction {
    if failed_attempts <= MAX_REWORK_ATTEMPTS {
        ReworkAction::Rework
    } else {
        ReworkAction::EscalateTier
    }
}

/// Repeated identical tool calls are the observable signature of a worker
/// that lost its termination condition; stop and report instead of looping.
pub fn is_step_repetition(recent_call_hashes: &[u64], threshold: usize) -> bool {
    if threshold == 0 || recent_call_hashes.len() < threshold {
        return false;
    }
    let tail = &recent_call_hashes[recent_call_hashes.len() - threshold..];
    tail.iter().all(|hash| *hash == tail[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(id: &str) -> StepTags {
        StepTags {
            id: id.into(),
            independent: true,
            sequential: false,
            verifiable: true,
            tool_count: 5,
            writes: vec![],
            shared_interfaces: vec![],
            interface_contract: String::new(),
        }
    }

    #[test]
    fn sequential_work_is_forced_single_thread() {
        let mut steps = vec![step("a"), step("b")];
        steps[1].sequential = true;
        steps[1].independent = false;
        let decision = decide(&steps, 4, true, TaskScope::Compare).unwrap();
        assert_eq!(decision.mode, FanOutMode::SingleThread);
        assert_eq!(decision.max_parallel, 1);
        assert!(decision.capped);
    }

    #[test]
    fn independent_verifiable_work_fans_out_under_hard_cap() {
        let steps = vec![step("a"), step("b"), step("c"), step("d"), step("e")];
        let decision = decide(&steps, 8, false, TaskScope::Large).unwrap();
        assert_eq!(decision.mode, FanOutMode::FanOut);
        assert_eq!(decision.max_parallel, MAX_PARALLEL_WORKERS);
    }

    #[test]
    fn unverifiable_work_needs_a_reviewer_to_fan_out() {
        let mut steps = vec![step("a"), step("b")];
        steps[0].verifiable = false;
        let without = decide(&steps, 2, false, TaskScope::Compare).unwrap();
        assert_eq!(without.mode, FanOutMode::SingleThread);
        assert_eq!(without.max_parallel, 1);
        let with = decide(&steps, 2, true, TaskScope::Compare).unwrap();
        assert_eq!(with.mode, FanOutMode::FanOutWithReviewer);
        assert_eq!(with.max_parallel, 2);
    }

    #[test]
    fn overlapping_write_ownership_rejects_the_plan() {
        let mut steps = vec![step("a"), step("b")];
        steps[0].writes = vec!["src/main.rs".into()];
        steps[1].writes = vec!["./src/main.rs".into()];
        let error = decide(&steps, 2, true, TaskScope::Compare).unwrap_err();
        assert!(error.contains("src/main.rs"), "{error}");
        steps[1].writes = vec!["src/lib.rs".into()];
        assert!(decide(&steps, 2, true, TaskScope::Compare).is_ok());
    }

    #[test]
    fn effort_table_caps_simple_work_to_one_worker() {
        let steps = vec![step("a"), step("b"), step("c")];
        let decision = decide(&steps, 3, true, TaskScope::Simple).unwrap();
        assert_eq!(decision.max_parallel, 1);
        assert_eq!(TaskScope::infer(1), TaskScope::Simple);
        assert_eq!(TaskScope::infer(3), TaskScope::Compare);
        assert_eq!(TaskScope::infer(6), TaskScope::Large);
    }

    #[test]
    fn brief_rejects_empty_fields_and_zero_budgets() {
        let mut brief = Brief {
            goal: "조사".into(),
            output_format: "표".into(),
            tool_guidance: "읽기 도구만".into(),
            boundaries: "파일 수정 금지".into(),
            termination: "출처 3건 확보 시 종료".into(),
            budget_tokens: 10_000,
            budget_seconds: 300,
            budget_tool_calls: 20,
        };
        assert!(brief.validate("a").is_ok());
        brief.termination = "  ".into();
        assert!(brief.validate("a").unwrap_err().contains("종료 조건"));
        brief.termination = "끝".into();
        brief.budget_tokens = 0;
        assert!(brief.validate("a").is_err());
    }

    #[test]
    fn evidence_grade_never_lets_review_override_a_failed_check() {
        assert_eq!(
            grade_evidence(Some(false), ReviewerVerdict::Confirmed, true),
            EvidenceGrade::Refuted
        );
        assert_eq!(
            grade_evidence(Some(true), ReviewerVerdict::Confirmed, true),
            EvidenceGrade::Verified
        );
        assert_eq!(
            grade_evidence(None, ReviewerVerdict::Gaps, true),
            EvidenceGrade::Partial
        );
        assert_eq!(
            grade_evidence(Some(true), ReviewerVerdict::Confirmed, false),
            EvidenceGrade::Partial
        );
    }

    #[test]
    fn rework_once_then_escalate_and_repetition_is_detected() {
        assert_eq!(rework_action(1), ReworkAction::Rework);
        assert_eq!(rework_action(2), ReworkAction::EscalateTier);
        assert!(is_step_repetition(&[7, 7, 7], 3));
        assert!(!is_step_repetition(&[7, 8, 7], 3));
    }

    #[test]
    fn shared_interface_without_contract_refuses_parallel() {
        // ParallACT (round 13): disjoint files are not enough. Two
        // writers coupled through a shared interface with no agreed
        // contract run sequentially, however independent they look.
        let mut steps = vec![step("a"), step("b")];
        steps[0].writes = vec!["src/api.rs".into()];
        steps[1].writes = vec!["src/client.rs".into()];
        steps[0].shared_interfaces = vec!["ReportApi".into()];
        steps[1].shared_interfaces = vec!["ReportApi".into()];
        let decision = decide(&steps, 2, true, TaskScope::Compare).unwrap();
        assert_eq!(decision.mode, FanOutMode::SingleThread);
        assert_eq!(decision.max_parallel, 1);
        assert!(decision.reasons.iter().any(|r| r.contains("ReportApi")), "{:?}", decision.reasons);
        // Mismatched contracts are the same refusal.
        steps[0].interface_contract = "contract-v1".into();
        steps[1].interface_contract = "contract-v2".into();
        assert_eq!(
            decide(&steps, 2, true, TaskScope::Compare).unwrap().mode,
            FanOutMode::SingleThread
        );
        // Same agreed contract: parallel is allowed again.
        steps[1].interface_contract = "contract-v1".into();
        let decision = decide(&steps, 2, true, TaskScope::Compare).unwrap();
        assert_eq!(decision.mode, FanOutMode::FanOut);
        assert_eq!(decision.max_parallel, 2);
    }

    #[test]
    fn interface_contract_only_gates_multi_writer_plans() {
        // One writer + readers on a shared interface: no refusal.
        let mut steps = vec![step("a"), step("b")];
        steps[0].writes = vec!["src/api.rs".into()];
        steps[0].shared_interfaces = vec!["ReportApi".into()];
        steps[1].shared_interfaces = vec!["ReportApi".into()];
        assert!(interface_contract_refusal(&steps).is_none());
        assert_eq!(
            decide(&steps, 2, true, TaskScope::Compare).unwrap().mode,
            FanOutMode::FanOut
        );
        // Two writers, disjoint interfaces: no refusal.
        steps[1].writes = vec!["src/other.rs".into()];
        steps[1].shared_interfaces = vec!["OtherApi".into()];
        assert!(interface_contract_refusal(&steps).is_none());
    }
}
