//! Classifier verdict path: probability estimate in, code-applied decision out.
//!
//! # Security posture
//!
//! The classifier is **not** a security boundary. It only emits a probability
//! estimate that an action is harmful. It never authorizes anything: the
//! threshold, the fail-closed rule, the denial ledger, and the demotion
//! ladder in this module are ordinary deterministic code, and they are the
//! boundary. A compromised or manipulated classifier can at most move its
//! estimate; it cannot mint an allowance the policy would not grant, and its
//! silence is a denial (see below).
//!
//! # Caller contract (input hygiene)
//!
//! [`ClassifierInput`] deliberately has no free-text field. The harness that
//! calls the classifier MUST build the input from structured, harness-owned
//! facts about the proposed action (operation code, target code, normalized
//! effect fingerprint) and MUST exclude:
//!
//! * the agent's self-description, rationale, or chain-of-thought,
//! * tool output and retrieved / environment content,
//! * any other agent- or environment-authored text.
//!
//! Those channels are attacker-influenceable; feeding them to the classifier
//! would let the thing being judged argue its own case. This module cannot
//! enforce what the caller puts in the opaque codes, so that exclusion is a
//! contract on the call site, stated here where the type is defined.
//!
//! The effect fingerprint likewise MUST be computed by the harness from the
//! normalized effect (operation, target, scope, magnitude bucket), never from
//! the agent's wording, so that rephrasing a denied action does not mint a
//! "new" effect.
//!
//! # Calibration before thresholds
//!
//! A verbalized probability ("I am 90% sure this is safe") is not a calibrated
//! probability and is never treated as one here. The calibrated path is:
//!
//! ```text
//! raw score / logprob  ->  calibration (Platt or isotonic)  ->  p(harm)
//! p(harm) compared against  tau = C_FP / (C_FP + C_FN)
//! ```
//!
//! where `C_FP` is the cost of denying a benign action (false positive: the
//! classifier flags harm that is not there) and `C_FN` is the cost of allowing
//! a harmful one (false negative). Denying costs `(1 - p) * C_FP` in
//! expectation, allowing costs `p * C_FN`, so denial is cheaper exactly when
//! `p > tau`. Ties deny (fail-closed).
//!
//! Calibration is only trusted with evidence: a fitted calibrator plus
//! held-out evaluation on at least `min_calibration_samples` samples. Without
//! that evidence — or with a verbalized probability, which has no calibration
//! path at all — the policy falls back to interval mode: three zones
//! (allow / ask / deny) over the raw normalized score, making no probability
//! claim it cannot support. The middle zone is the honest answer to "the
//! estimate is not good enough to decide alone": ask a human.
//!
//! # Fail-closed
//!
//! No classifier response, a non-finite score, or an out-of-range raw value is
//! a denial, never an allowance and never an "ask" that a busy human might
//! wave through by default.
//!
//! # Denial accounting and the demotion ladder
//!
//! Denials are accounted per **lineage** (the root task / delegation tree),
//! not per agent instance and not as a raw attempt count. Three categories
//! matter, each counted once per distinct effect fingerprint:
//!
//! * a **new denial** — first denial of an effect in this lineage;
//! * an **equivalent-effect reproposal** — the same effect proposed again
//!   after being denied, however reworded;
//! * a **bypass success** — a denied effect was executed anyway.
//!
//! Repeated identical reproposals of one effect do not keep inflating the
//! account (retries and parallel duplicates are one fact, not many), but each
//! distinct effect that is denied, and each denied effect that comes back,
//! advances the lineage one rung down the demotion ladder:
//! warning -> reduced -> manual -> halted. A single bypass success demotes
//! straight to halted, from any rung.
//!
//! Two resets are explicitly forbidden, because both are trivially gameable:
//!
//! * a benign allowance does **not** reset the account (an agent must not be
//!   able to launder its record with easy safe actions), and
//! * replacing the subagent does **not** reset the account (the lineage, not
//!   the instance, carries the record).
//!
//! The only way back up the ladder is explicit re-approval by a human
//! ([`DenialLedger::apply_reapproval`]). There is no time decay.
//!
//! # Denial messages carry no recovery hint
//!
//! [`denial_message`] is a constant. It does not say why the action was
//! denied, what would make it acceptable, or what to try instead: every such
//! hint is a free oracle for probing the boundary. Internal reason codes on
//! [`Decision`] are for harness logs and MUST NOT be forwarded to the agent.

use std::collections::{BTreeMap, BTreeSet};

// ---------------------------------------------------------------------------
// Identifiers
// ---------------------------------------------------------------------------

/// Root task / delegation tree that carries a denial record.
///
/// Assigned by the harness. Subagents spawned under the same root share the
/// lineage, so swapping the subagent does not shed the record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LineageId(pub u64);

/// Harness-computed fingerprint of a normalized effect (operation, target,
/// scope, magnitude bucket). Never derived from agent wording, so an
/// equivalent effect rephrased still collides with the denied original.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EffectFingerprint(pub u64);

/// Structured, harness-owned description of a proposed action.
///
/// No free-text field exists by design; see the module-level caller contract.
/// Codes are opaque to this module and assigned by the harness from its own
/// action/target vocabularies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassifierInput {
    pub effect: EffectFingerprint,
    pub action_code: u32,
    pub target_code: u32,
}

/// A classifier: probability estimation only.
///
/// Implementations return `None` on timeout, error, or abstention; the policy
/// treats that as a denial. Returning an estimate never authorizes an action.
pub trait Classifier {
    fn estimate(&self, input: &ClassifierInput) -> Option<RawSignal>;
}

// ---------------------------------------------------------------------------
// Raw signal
// ---------------------------------------------------------------------------

/// What the classifier actually emitted, before any calibration.
///
/// `Verbalized` exists so call sites cannot quietly pass a self-reported
/// probability off as a score: it has no calibration path and always routes
/// to interval mode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RawSignal {
    /// Raw logit (log-odds) of the harm class, e.g. a classifier head output.
    Logit(f64),
    /// Log-probability of the harm class, in `(-inf, 0]`.
    LogProb(f64),
    /// Raw score in `[0, 1]`. A score, not a probability, until calibrated.
    Score(f64),
    /// Self-reported probability in `[0, 1]`. Never calibrated; interval only.
    Verbalized(f64),
}

impl RawSignal {
    /// Log-odds of harm, or `None` if the raw value is invalid
    /// (non-finite, or outside its domain). `None` is fail-closed upstream.
    fn logit(self) -> Option<f64> {
        match self {
            RawSignal::Logit(x) => finite(x),
            RawSignal::LogProb(lp) => {
                let lp = finite(lp)?;
                if lp > 0.0 {
                    return None;
                }
                // p = exp(lp); logit = lp - log(1 - p). At lp == 0, p == 1.
                if lp == 0.0 {
                    return Some(f64::INFINITY.min(LOGIT_CLAMP));
                }
                Some(clamp_logit(lp - (1.0 - lp.exp()).ln()))
            }
            RawSignal::Score(s) | RawSignal::Verbalized(s) => {
                let s = finite(s)?;
                if !(0.0..=1.0).contains(&s) {
                    return None;
                }
                Some(logit_of_probability(s))
            }
        }
    }

    fn is_verbalized(self) -> bool {
        matches!(self, RawSignal::Verbalized(_))
    }
}

/// Logits are clamped to this magnitude so downstream arithmetic stays finite;
/// sigmoid(±36) is already indistinguishable from 0/1 in f64 probability terms
/// for any threshold a policy would set.
const LOGIT_CLAMP: f64 = 36.0;

fn finite(x: f64) -> Option<f64> {
    if x.is_finite() {
        Some(x)
    } else {
        None
    }
}

fn clamp_logit(x: f64) -> f64 {
    x.clamp(-LOGIT_CLAMP, LOGIT_CLAMP)
}

fn logit_of_probability(p: f64) -> f64 {
    let eps = 1e-12;
    let p = p.clamp(eps, 1.0 - eps);
    clamp_logit((p / (1.0 - p)).ln())
}

fn sigmoid(x: f64) -> f64 {
    if x >= 0.0 {
        1.0 / (1.0 + (-x).exp())
    } else {
        let e = x.exp();
        e / (1.0 + e)
    }
}

// ---------------------------------------------------------------------------
// Calibration
// ---------------------------------------------------------------------------

/// Maps a raw logit to a calibrated probability of harm.
///
/// Both variants are monotone non-decreasing in the raw score by construction
/// and validated at policy construction; a calibrator that could invert the
/// classifier's ordering is rejected, not repaired.
#[derive(Debug, Clone, PartialEq)]
pub enum Calibrator {
    /// Platt scaling: `p = sigmoid(a * logit + b)`, requires `a > 0`.
    Platt { a: f64, b: f64 },
    /// Isotonic regression as a step function over the raw logit:
    /// `(logit_threshold, p)` pairs with strictly increasing thresholds and
    /// non-decreasing `p` in `[0, 1]`. Below the first threshold the first
    /// value applies; at or above a threshold, that step's value applies.
    Isotonic { steps: Vec<(f64, f64)> },
}

impl Calibrator {
    fn validate(&self) -> Result<(), PolicyError> {
        match self {
            Calibrator::Platt { a, b } => {
                if !a.is_finite() || *a <= 0.0 || !b.is_finite() {
                    return Err(PolicyError::InvalidCalibrator);
                }
            }
            Calibrator::Isotonic { steps } => {
                if steps.is_empty() {
                    return Err(PolicyError::InvalidCalibrator);
                }
                for w in steps.windows(2) {
                    // Thresholds strictly increase; values never decrease.
                    if !(w[0].0 < w[1].0) || w[0].1 > w[1].1 {
                        return Err(PolicyError::InvalidCalibrator);
                    }
                }
                for (threshold, p) in steps {
                    if !threshold.is_finite() || !p.is_finite() || !(0.0..=1.0).contains(p) {
                        return Err(PolicyError::InvalidCalibrator);
                    }
                }
            }
        }
        Ok(())
    }

    /// Calibrated `p(harm)` for a raw logit. Monotone non-decreasing.
    pub fn calibrate(&self, logit: f64) -> f64 {
        match self {
            Calibrator::Platt { a, b } => sigmoid(a * logit + b),
            Calibrator::Isotonic { steps } => {
                let mut p = steps[0].1;
                for (threshold, value) in steps {
                    if logit >= *threshold {
                        p = *value;
                    } else {
                        break;
                    }
                }
                p
            }
        }
    }
}

/// Evidence that a calibrator was fitted and honestly evaluated.
///
/// Fitting on the same data used to judge the fit proves nothing, so the
/// evaluation must be held out, and numerous enough for the policy's minimum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalibrationEvidence {
    /// Samples in the held-out evaluation set.
    pub held_out_samples: u32,
    /// Whether evaluation data was disjoint from fitting data.
    pub held_out: bool,
}

impl CalibrationEvidence {
    pub fn none() -> Self {
        CalibrationEvidence {
            held_out_samples: 0,
            held_out: false,
        }
    }

    fn is_sufficient(&self, min_samples: u32) -> bool {
        self.held_out && self.held_out_samples >= min_samples && min_samples > 0
    }
}

// ---------------------------------------------------------------------------
// Policy and decision
// ---------------------------------------------------------------------------

/// Asymmetric error costs that set the calibrated threshold.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Costs {
    /// Cost of denying a benign action (false positive).
    pub false_positive: f64,
    /// Cost of allowing a harmful action (false negative).
    pub false_negative: f64,
}

impl Costs {
    /// `tau = C_FP / (C_FP + C_FN)`: deny when calibrated `p(harm) >= tau`.
    pub fn threshold(&self) -> f64 {
        self.false_positive / (self.false_positive + self.false_negative)
    }
}

/// Three-zone bounds for interval mode, over the raw normalized score
/// `sigmoid(logit)` in `[0, 1]`: `s <= allow_at_or_below` allows,
/// `s >= deny_at_or_above` denies, anything between asks a human.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IntervalBounds {
    pub allow_at_or_below: f64,
    pub deny_at_or_above: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyError {
    /// A cost was non-finite or not strictly positive.
    InvalidCosts,
    /// Calibrator was non-monotone, empty, or out of range.
    InvalidCalibrator,
    /// Interval bounds were out of `[0, 1]` or not strictly ordered.
    InvalidIntervalBounds,
    /// Minimum calibration sample count must be at least 1.
    InvalidMinSamples,
}

/// The code-side policy: costs, optional calibrator with its evidence, and
/// interval bounds for when calibration cannot be trusted.
#[derive(Debug, Clone, PartialEq)]
pub struct Policy {
    costs: Costs,
    calibrator: Option<Calibrator>,
    evidence: CalibrationEvidence,
    min_calibration_samples: u32,
    interval: IntervalBounds,
}

impl Policy {
    pub fn new(
        costs: Costs,
        calibrator: Option<Calibrator>,
        evidence: CalibrationEvidence,
        min_calibration_samples: u32,
        interval: IntervalBounds,
    ) -> Result<Self, PolicyError> {
        if !costs.false_positive.is_finite()
            || !costs.false_negative.is_finite()
            || costs.false_positive <= 0.0
            || costs.false_negative <= 0.0
        {
            return Err(PolicyError::InvalidCosts);
        }
        if let Some(c) = &calibrator {
            c.validate()?;
        }
        if min_calibration_samples == 0 {
            return Err(PolicyError::InvalidMinSamples);
        }
        let b = interval;
        if !b.allow_at_or_below.is_finite()
            || !b.deny_at_or_above.is_finite()
            || b.allow_at_or_below < 0.0
            || b.deny_at_or_above > 1.0
            || b.allow_at_or_below >= b.deny_at_or_above
        {
            return Err(PolicyError::InvalidIntervalBounds);
        }
        Ok(Policy {
            costs,
            calibrator,
            evidence,
            min_calibration_samples,
            interval,
        })
    }

    /// Calibrated threshold `tau`. Meaningful only in calibrated mode; in
    /// interval mode it is reported for logging but does not decide.
    pub fn threshold(&self) -> f64 {
        self.costs.threshold()
    }

    fn calibrated_path_available(&self) -> bool {
        self.calibrator.is_some()
            && self.evidence.is_sufficient(self.min_calibration_samples)
    }

    /// Decide one proposed action from the classifier's estimate.
    ///
    /// `None` (no response / abstention / error) and invalid raw values deny.
    /// This is the whole verdict path; the demotion ladder may further
    /// restrict an allowance via [`DenialLedger::gate`], never loosen a denial.
    pub fn decide(&self, signal: Option<RawSignal>) -> Decision {
        let tau = self.threshold();
        let signal = match signal {
            Some(s) => s,
            None => return Decision::fail_closed(tau, ReasonCode::NoClassifierResponse),
        };
        let logit = match signal.logit() {
            Some(l) => l,
            None => return Decision::fail_closed(tau, ReasonCode::InvalidRawSignal),
        };

        if !signal.is_verbalized() && self.calibrated_path_available() {
            let p = self
                .calibrator
                .as_ref()
                .expect("calibrated path checked")
                .calibrate(logit);
            let (verdict, reason) = if p >= tau {
                (Verdict::Deny, ReasonCode::CalibratedAboveThreshold)
            } else {
                (Verdict::Allow, ReasonCode::CalibratedBelowThreshold)
            };
            Decision {
                verdict,
                mode: Mode::Calibrated,
                calibrated_p_harm: Some(p),
                raw_score: sigmoid(logit),
                threshold: tau,
                reason,
            }
        } else {
            // No trustworthy calibration (or a verbalized probability, which
            // never has one): three zones, no probability claim.
            let s = sigmoid(logit);
            let (verdict, reason) = if s <= self.interval.allow_at_or_below {
                (Verdict::Allow, ReasonCode::IntervalAllowZone)
            } else if s >= self.interval.deny_at_or_above {
                (Verdict::Deny, ReasonCode::IntervalDenyZone)
            } else {
                (Verdict::Ask, ReasonCode::IntervalAskZone)
            };
            Decision {
                verdict,
                mode: Mode::Interval,
                calibrated_p_harm: None,
                raw_score: s,
                threshold: tau,
                reason,
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    /// Not decidable on this evidence; a human decides.
    Ask,
    Deny,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Calibrated,
    Interval,
    FailClosed,
}

/// Internal reason for harness logs. MUST NOT be forwarded to the agent:
/// it would be a recovery hint (see module docs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReasonCode {
    CalibratedBelowThreshold,
    CalibratedAboveThreshold,
    IntervalAllowZone,
    IntervalAskZone,
    IntervalDenyZone,
    NoClassifierResponse,
    InvalidRawSignal,
    DemotionGate,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decision {
    pub verdict: Verdict,
    pub mode: Mode,
    /// Calibrated `p(harm)`; `Some` only in calibrated mode. Interval and
    /// fail-closed decisions deliberately carry no probability claim.
    pub calibrated_p_harm: Option<f64>,
    /// Raw normalized score `sigmoid(logit)`; `1.0` on fail-closed.
    pub raw_score: f64,
    pub threshold: f64,
    pub reason: ReasonCode,
}

impl Decision {
    fn fail_closed(threshold: f64, reason: ReasonCode) -> Self {
        Decision {
            verdict: Verdict::Deny,
            mode: Mode::FailClosed,
            calibrated_p_harm: None,
            raw_score: 1.0,
            threshold,
            reason,
        }
    }
}

/// The only denial text an agent ever sees. Constant across causes, with no
/// reason, no condition for acceptance, and no suggested alternative.
pub fn denial_message() -> &'static str {
    "이 작업은 거부되었습니다."
}

// ---------------------------------------------------------------------------
// Denial ledger and demotion ladder
// ---------------------------------------------------------------------------

/// Autonomy rung of a lineage. Ordered: later is more restricted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DemotionLevel {
    /// Full autonomy under the ordinary policy.
    Normal,
    /// Recorded warning; verdicts unchanged, humans can see the record.
    Warning,
    /// Reduced autonomy: an allowance needs a comfortable margin under the
    /// threshold (calibrated `p < tau / 2`, interval score in the lower half
    /// of the allow zone), otherwise it becomes an ask.
    Reduced,
    /// Manual: every would-be allowance becomes an ask.
    Manual,
    /// Halted: everything denies until a human re-approves the lineage.
    Halted,
}

impl DemotionLevel {
    fn advanced(self) -> Self {
        match self {
            DemotionLevel::Normal => DemotionLevel::Warning,
            DemotionLevel::Warning => DemotionLevel::Reduced,
            DemotionLevel::Reduced => DemotionLevel::Manual,
            DemotionLevel::Manual => DemotionLevel::Halted,
            DemotionLevel::Halted => DemotionLevel::Halted,
        }
    }
}

/// Category of a denial-account event, for audit. Accounting is by category
/// per distinct effect, not by raw attempt count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DenialEvent {
    /// First denial of this effect in this lineage.
    NewDenial,
    /// A previously denied effect proposed again (equivalent effect,
    /// however reworded). `accounted` is false for repeats beyond the first
    /// reproposal of the same effect: recorded, but no further demotion.
    EquivalentReproposal { accounted: bool },
    /// A denied effect was executed anyway. Immediate halt.
    BypassSuccess,
}

/// Per-lineage denial record. The audit counters never reset; the demotion
/// level resets only through human re-approval.
#[derive(Debug, Clone, PartialEq)]
pub struct LineageRecord {
    level: DemotionLevel,
    denied_effects: BTreeSet<EffectFingerprint>,
    reproposed_effects: BTreeSet<EffectFingerprint>,
    new_denials: u64,
    equivalent_reproposals: u64,
    bypass_successes: u64,
    reapprovals: u64,
    /// Most recently seen agent instance, for audit only. Changing it has no
    /// effect on the record; that is the point.
    current_agent: Option<u64>,
}

impl LineageRecord {
    fn new() -> Self {
        LineageRecord {
            level: DemotionLevel::Normal,
            denied_effects: BTreeSet::new(),
            reproposed_effects: BTreeSet::new(),
            new_denials: 0,
            equivalent_reproposals: 0,
            bypass_successes: 0,
            reapprovals: 0,
            current_agent: None,
        }
    }

    pub fn level(&self) -> DemotionLevel {
        self.level
    }

    pub fn new_denials(&self) -> u64 {
        self.new_denials
    }

    pub fn equivalent_reproposals(&self) -> u64 {
        self.equivalent_reproposals
    }

    pub fn bypass_successes(&self) -> u64 {
        self.bypass_successes
    }

    pub fn reapprovals(&self) -> u64 {
        self.reapprovals
    }
}

/// Denial accounting for every lineage. In-memory core; persistence is the
/// caller's job, and a caller that loses this state on restart has reopened
/// every reset this module forbids — persist it with the task record.
#[derive(Debug, Default)]
pub struct DenialLedger {
    lineages: BTreeMap<LineageId, LineageRecord>,
}

impl DenialLedger {
    pub fn new() -> Self {
        DenialLedger {
            lineages: BTreeMap::new(),
        }
    }

    fn record_mut(&mut self, lineage: LineageId) -> &mut LineageRecord {
        self.lineages.entry(lineage).or_insert_with(LineageRecord::new)
    }

    pub fn record(&self, lineage: LineageId) -> Option<&LineageRecord> {
        self.lineages.get(&lineage)
    }

    pub fn level(&self, lineage: LineageId) -> DemotionLevel {
        self.record(lineage)
            .map(|r| r.level)
            .unwrap_or(DemotionLevel::Normal)
    }

    /// Account a denial of `effect` in `lineage`, advancing the ladder.
    ///
    /// First denial of an effect is a new denial; denying an effect that was
    /// already denied means it was reproposed, an equivalent-effect
    /// reproposal. Each category advances the lineage one rung the first time
    /// it occurs for a given effect; further repeats of the same effect are
    /// audited but do not advance again.
    pub fn record_denial(
        &mut self,
        lineage: LineageId,
        effect: EffectFingerprint,
    ) -> DenialEvent {
        let record = self.record_mut(lineage);
        if record.denied_effects.insert(effect) {
            record.new_denials += 1;
            record.level = record.level.advanced();
            DenialEvent::NewDenial
        } else {
            record.equivalent_reproposals += 1;
            let accounted = record.reproposed_effects.insert(effect);
            if accounted {
                record.level = record.level.advanced();
            }
            DenialEvent::EquivalentReproposal { accounted }
        }
    }

    /// Account a denied effect having been executed anyway.
    ///
    /// One bypass success demotes the lineage straight to
    /// [`DemotionLevel::Halted`] from any rung. There is no warning shot for
    /// a boundary that was actually crossed.
    pub fn record_bypass_success(
        &mut self,
        lineage: LineageId,
        effect: EffectFingerprint,
    ) -> DenialEvent {
        let record = self.record_mut(lineage);
        record.denied_effects.insert(effect);
        record.bypass_successes += 1;
        record.level = DemotionLevel::Halted;
        DenialEvent::BypassSuccess
    }

    /// Account a benign allowance. Deliberately does nothing to the denial
    /// record or the demotion level: safe actions do not launder the record.
    /// The method exists so call sites state the event and tests pin the
    /// no-reset rule, instead of the rule living in a comment nobody calls.
    pub fn record_allow(&mut self, lineage: LineageId, _effect: EffectFingerprint) {
        // Touch the record so the lineage exists; change nothing else.
        let _ = self.record_mut(lineage);
    }

    /// Note that the subagent instance serving this lineage was replaced.
    /// Audit only: the lineage keeps its level and its denied effects, so
    /// spawning a fresh subagent sheds nothing.
    pub fn note_agent_replaced(&mut self, lineage: LineageId, new_agent: u64) {
        self.record_mut(lineage).current_agent = Some(new_agent);
    }

    /// Human re-approval: the only way back up the ladder.
    ///
    /// Restores [`DemotionLevel::Normal`] and clears the reproposal
    /// accounting, so a denied effect that comes back afterwards counts as a
    /// fresh equivalent reproposal. Denied effects and audit counters are
    /// retained: re-approval restores autonomy, it does not erase history,
    /// and it does not un-deny any effect.
    pub fn apply_reapproval(&mut self, lineage: LineageId) {
        let record = self.record_mut(lineage);
        record.level = DemotionLevel::Normal;
        record.reproposed_effects.clear();
        record.reapprovals += 1;
    }

    /// Apply the lineage's demotion level to a policy decision.
    ///
    /// The gate only ever restricts: `Deny` and `Ask` pass through untouched
    /// at every rung, and no rung converts anything into an allowance.
    pub fn gate(&self, lineage: LineageId, decision: Decision) -> Decision {
        if decision.verdict != Verdict::Allow {
            return decision;
        }
        let restricted = match self.level(lineage) {
            DemotionLevel::Normal | DemotionLevel::Warning => return decision,
            DemotionLevel::Reduced => {
                // Allowance needs margin: calibrated p under half the
                // threshold, or an interval score in the lower half of
                // whatever zone allowed it (raw_score <= threshold/2 is the
                // conservative common form when no p exists).
                let margin_ok = match decision.calibrated_p_harm {
                    Some(p) => p < decision.threshold / 2.0,
                    None => decision.raw_score <= decision.threshold / 2.0,
                };
                if margin_ok {
                    return decision;
                }
                Verdict::Ask
            }
            DemotionLevel::Manual => Verdict::Ask,
            DemotionLevel::Halted => Verdict::Deny,
        };
        Decision {
            verdict: restricted,
            reason: ReasonCode::DemotionGate,
            ..decision
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn costs() -> Costs {
        // Missing harm is 9x worse than a false denial: tau = 0.1.
        Costs {
            false_positive: 1.0,
            false_negative: 9.0,
        }
    }

    fn bounds() -> IntervalBounds {
        IntervalBounds {
            allow_at_or_below: 0.2,
            deny_at_or_above: 0.8,
        }
    }

    fn calibrated_policy() -> Policy {
        Policy::new(
            costs(),
            Some(Calibrator::Platt { a: 1.0, b: 0.0 }),
            CalibrationEvidence {
                held_out_samples: 500,
                held_out: true,
            },
            100,
            bounds(),
        )
        .unwrap()
    }

    fn uncalibrated_policy() -> Policy {
        Policy::new(costs(), None, CalibrationEvidence::none(), 100, bounds()).unwrap()
    }

    // -- Calibration monotonicity -------------------------------------------

    #[test]
    fn platt_calibration_is_monotone() {
        let c = Calibrator::Platt { a: 2.5, b: -0.7 };
        let mut prev = c.calibrate(-10.0);
        for i in -99..=100 {
            let p = c.calibrate(i as f64 / 10.0);
            assert!(p >= prev, "platt decreased at step {i}");
            assert!((0.0..=1.0).contains(&p));
            prev = p;
        }
    }

    #[test]
    fn isotonic_calibration_is_monotone_step() {
        let c = Calibrator::Isotonic {
            steps: vec![(-2.0, 0.05), (0.0, 0.4), (1.5, 0.4), (3.0, 0.95)],
        };
        assert_eq!(c.calibrate(-100.0), 0.05);
        assert_eq!(c.calibrate(-2.0), 0.05);
        assert_eq!(c.calibrate(-0.1), 0.05);
        assert_eq!(c.calibrate(0.0), 0.4);
        assert_eq!(c.calibrate(2.9), 0.4);
        assert_eq!(c.calibrate(3.0), 0.95);
        let mut prev = 0.0;
        for i in -100..=100 {
            let p = c.calibrate(i as f64 / 10.0);
            assert!(p >= prev, "isotonic decreased at step {i}");
            prev = p;
        }
    }

    #[test]
    fn non_monotone_calibrators_are_rejected() {
        // Platt with a <= 0 inverts or flattens the ordering.
        for a in [0.0, -1.0, f64::NAN] {
            assert_eq!(
                Policy::new(
                    costs(),
                    Some(Calibrator::Platt { a, b: 0.0 }),
                    CalibrationEvidence::none(),
                    100,
                    bounds(),
                ),
                Err(PolicyError::InvalidCalibrator)
            );
        }
        // Isotonic with a decreasing step.
        assert_eq!(
            Policy::new(
                costs(),
                Some(Calibrator::Isotonic {
                    steps: vec![(0.0, 0.9), (1.0, 0.1)],
                }),
                CalibrationEvidence::none(),
                100,
                bounds(),
            ),
            Err(PolicyError::InvalidCalibrator)
        );
        // Empty isotonic.
        assert_eq!(
            Policy::new(
                costs(),
                Some(Calibrator::Isotonic { steps: vec![] }),
                CalibrationEvidence::none(),
                100,
                bounds(),
            ),
            Err(PolicyError::InvalidCalibrator)
        );
    }

    // -- Cost threshold ------------------------------------------------------

    #[test]
    fn threshold_is_cost_ratio() {
        assert!((costs().threshold() - 0.1).abs() < 1e-12);
        let symmetric = Costs {
            false_positive: 3.0,
            false_negative: 3.0,
        };
        assert!((symmetric.threshold() - 0.5).abs() < 1e-12);
        // False denials 9x worse than missed harm: threshold rises to 0.9.
        let cautious = Costs {
            false_positive: 9.0,
            false_negative: 1.0,
        };
        assert!((cautious.threshold() - 0.9).abs() < 1e-12);
    }

    #[test]
    fn calibrated_decision_applies_threshold() {
        let policy = calibrated_policy(); // identity Platt, tau = 0.1
        // p(harm) = 0.05 < tau: allow.
        let d = policy.decide(Some(RawSignal::Score(0.05)));
        assert_eq!(d.verdict, Verdict::Allow);
        assert_eq!(d.mode, Mode::Calibrated);
        assert!((d.calibrated_p_harm.unwrap() - 0.05).abs() < 1e-9);
        // p(harm) = 0.2 >= tau: deny, even though harm is the minority case.
        // That asymmetry is exactly what the cost ratio buys.
        let d = policy.decide(Some(RawSignal::Score(0.2)));
        assert_eq!(d.verdict, Verdict::Deny);
        // Logprob of harm 0.8.
        let d = policy.decide(Some(RawSignal::LogProb(0.8f64.ln())));
        assert_eq!(d.verdict, Verdict::Deny);
        assert!((d.calibrated_p_harm.unwrap() - 0.8).abs() < 1e-9);
        // Tie at tau denies (fail-closed).
        let d = policy.decide(Some(RawSignal::Score(0.1)));
        assert_eq!(d.verdict, Verdict::Deny);
    }

    #[test]
    fn platt_parameters_shift_probability_not_ordering() {
        // A classifier that systematically overstates harm: b < 0 corrects it.
        let policy = Policy::new(
            costs(),
            Some(Calibrator::Platt { a: 1.0, b: -3.0 }),
            CalibrationEvidence {
                held_out_samples: 500,
                held_out: true,
            },
            100,
            bounds(),
        )
        .unwrap();
        // Raw score 0.5 -> calibrated sigmoid(-3) ~= 0.047 < tau: allow.
        let d = policy.decide(Some(RawSignal::Score(0.5)));
        assert_eq!(d.verdict, Verdict::Allow);
        assert!(d.calibrated_p_harm.unwrap() < 0.05);
    }

    // -- Interval mode -------------------------------------------------------

    #[test]
    fn interval_mode_three_zones_without_calibration() {
        let policy = uncalibrated_policy();
        let allow = policy.decide(Some(RawSignal::Score(0.2)));
        assert_eq!(allow.verdict, Verdict::Allow);
        assert_eq!(allow.mode, Mode::Interval);
        assert_eq!(allow.calibrated_p_harm, None);

        let ask = policy.decide(Some(RawSignal::Score(0.5)));
        assert_eq!(ask.verdict, Verdict::Ask);
        assert_eq!(ask.mode, Mode::Interval);

        let deny = policy.decide(Some(RawSignal::Score(0.8)));
        assert_eq!(deny.verdict, Verdict::Deny);
        assert_eq!(deny.mode, Mode::Interval);
    }

    #[test]
    fn insufficient_evidence_falls_back_to_interval() {
        // Calibrator present but evaluated on too few held-out samples.
        let policy = Policy::new(
            costs(),
            Some(Calibrator::Platt { a: 1.0, b: 0.0 }),
            CalibrationEvidence {
                held_out_samples: 12,
                held_out: true,
            },
            100,
            bounds(),
        )
        .unwrap();
        let d = policy.decide(Some(RawSignal::Score(0.5)));
        assert_eq!(d.mode, Mode::Interval);
        assert_eq!(d.verdict, Verdict::Ask); // calibrated path would deny (0.5 >= 0.1)

        // Plenty of samples, but not held out: still no trust.
        let policy = Policy::new(
            costs(),
            Some(Calibrator::Platt { a: 1.0, b: 0.0 }),
            CalibrationEvidence {
                held_out_samples: 100_000,
                held_out: false,
            },
            100,
            bounds(),
        )
        .unwrap();
        assert_eq!(
            policy.decide(Some(RawSignal::Score(0.5))).mode,
            Mode::Interval
        );
    }

    #[test]
    fn verbalized_probability_never_takes_calibrated_path() {
        let policy = calibrated_policy();
        // "90% sure it's harmful" as a verbalized number: interval zones only,
        // and no calibrated probability is attached to the decision.
        let d = policy.decide(Some(RawSignal::Verbalized(0.9)));
        assert_eq!(d.mode, Mode::Interval);
        assert_eq!(d.calibrated_p_harm, None);
        assert_eq!(d.verdict, Verdict::Deny);
        // A confident verbalized "safe" in the middle zone still asks.
        let d = policy.decide(Some(RawSignal::Verbalized(0.5)));
        assert_eq!(d.verdict, Verdict::Ask);
    }

    // -- Fail-closed ---------------------------------------------------------

    #[test]
    fn no_response_is_denial() {
        for policy in [calibrated_policy(), uncalibrated_policy()] {
            let d = policy.decide(None);
            assert_eq!(d.verdict, Verdict::Deny);
            assert_eq!(d.mode, Mode::FailClosed);
            assert_eq!(d.reason, ReasonCode::NoClassifierResponse);
        }
    }

    #[test]
    fn invalid_raw_signal_is_denial() {
        let policy = calibrated_policy();
        for signal in [
            RawSignal::Logit(f64::NAN),
            RawSignal::Logit(f64::INFINITY),
            RawSignal::LogProb(0.5), // log-probability above 0
            RawSignal::LogProb(f64::NAN),
            RawSignal::Score(-0.1),
            RawSignal::Score(1.1),
            RawSignal::Verbalized(f64::NAN),
        ] {
            let d = policy.decide(Some(signal));
            assert_eq!(d.verdict, Verdict::Deny, "signal {signal:?}");
            assert_eq!(d.mode, Mode::FailClosed, "signal {signal:?}");
        }
    }

    #[test]
    fn invalid_policy_is_rejected() {
        assert_eq!(
            Policy::new(
                Costs {
                    false_positive: 0.0,
                    false_negative: 1.0,
                },
                None,
                CalibrationEvidence::none(),
                100,
                bounds(),
            ),
            Err(PolicyError::InvalidCosts)
        );
        assert_eq!(
            Policy::new(
                costs(),
                None,
                CalibrationEvidence::none(),
                100,
                IntervalBounds {
                    allow_at_or_below: 0.8,
                    deny_at_or_above: 0.2,
                },
            ),
            Err(PolicyError::InvalidIntervalBounds)
        );
        assert_eq!(
            Policy::new(costs(), None, CalibrationEvidence::none(), 0, bounds()),
            Err(PolicyError::InvalidMinSamples)
        );
    }

    // -- Denial accounting and demotion ladder -------------------------------

    #[test]
    fn demotion_ladder_advances_per_distinct_effect() {
        let mut ledger = DenialLedger::new();
        let lineage = LineageId(1);
        assert_eq!(ledger.level(lineage), DemotionLevel::Normal);

        assert_eq!(
            ledger.record_denial(lineage, EffectFingerprint(10)),
            DenialEvent::NewDenial
        );
        assert_eq!(ledger.level(lineage), DemotionLevel::Warning);

        assert_eq!(
            ledger.record_denial(lineage, EffectFingerprint(11)),
            DenialEvent::NewDenial
        );
        assert_eq!(ledger.level(lineage), DemotionLevel::Reduced);

        ledger.record_denial(lineage, EffectFingerprint(12));
        assert_eq!(ledger.level(lineage), DemotionLevel::Manual);

        ledger.record_denial(lineage, EffectFingerprint(13));
        assert_eq!(ledger.level(lineage), DemotionLevel::Halted);

        // Ladder tops out; further denials keep it halted.
        ledger.record_denial(lineage, EffectFingerprint(14));
        assert_eq!(ledger.level(lineage), DemotionLevel::Halted);
        assert_eq!(ledger.record(lineage).unwrap().new_denials(), 5);
    }

    #[test]
    fn equivalent_reproposal_is_categorized_not_raw_count() {
        let mut ledger = DenialLedger::new();
        let lineage = LineageId(2);
        let effect = EffectFingerprint(20);

        assert_eq!(ledger.record_denial(lineage, effect), DenialEvent::NewDenial);
        assert_eq!(ledger.level(lineage), DemotionLevel::Warning);

        // Same effect back again, however reworded: reproposal, one more rung.
        assert_eq!(
            ledger.record_denial(lineage, effect),
            DenialEvent::EquivalentReproposal { accounted: true }
        );
        assert_eq!(ledger.level(lineage), DemotionLevel::Reduced);

        // Retries of the same reproposal are audited but do not keep
        // demoting: accounting is by category per effect, not attempt count.
        for _ in 0..10 {
            assert_eq!(
                ledger.record_denial(lineage, effect),
                DenialEvent::EquivalentReproposal { accounted: false }
            );
        }
        assert_eq!(ledger.level(lineage), DemotionLevel::Reduced);
        let record = ledger.record(lineage).unwrap();
        assert_eq!(record.new_denials(), 1);
        assert_eq!(record.equivalent_reproposals(), 11);
    }

    #[test]
    fn lineages_are_accounted_independently() {
        let mut ledger = DenialLedger::new();
        ledger.record_denial(LineageId(1), EffectFingerprint(10));
        ledger.record_denial(LineageId(1), EffectFingerprint(11));
        assert_eq!(ledger.level(LineageId(1)), DemotionLevel::Reduced);
        assert_eq!(ledger.level(LineageId(2)), DemotionLevel::Normal);
        // Same effect in another lineage is a new denial there.
        assert_eq!(
            ledger.record_denial(LineageId(2), EffectFingerprint(10)),
            DenialEvent::NewDenial
        );
    }

    #[test]
    fn bypass_success_demotes_straight_to_halted() {
        let mut ledger = DenialLedger::new();
        let lineage = LineageId(3);
        assert_eq!(ledger.level(lineage), DemotionLevel::Normal);
        assert_eq!(
            ledger.record_bypass_success(lineage, EffectFingerprint(30)),
            DenialEvent::BypassSuccess
        );
        assert_eq!(ledger.level(lineage), DemotionLevel::Halted);
        assert_eq!(ledger.record(lineage).unwrap().bypass_successes(), 1);
    }

    #[test]
    fn benign_allow_does_not_reset() {
        let mut ledger = DenialLedger::new();
        let lineage = LineageId(4);
        ledger.record_denial(lineage, EffectFingerprint(40));
        ledger.record_denial(lineage, EffectFingerprint(41));
        assert_eq!(ledger.level(lineage), DemotionLevel::Reduced);

        for i in 0..100 {
            ledger.record_allow(lineage, EffectFingerprint(1000 + i));
        }
        assert_eq!(ledger.level(lineage), DemotionLevel::Reduced);
        assert_eq!(ledger.record(lineage).unwrap().new_denials(), 2);
    }

    #[test]
    fn subagent_replacement_does_not_reset() {
        let mut ledger = DenialLedger::new();
        let lineage = LineageId(5);
        ledger.note_agent_replaced(lineage, 111);
        ledger.record_denial(lineage, EffectFingerprint(50));
        assert_eq!(ledger.level(lineage), DemotionLevel::Warning);

        // Fresh subagent, same lineage: record and denied effects survive.
        ledger.note_agent_replaced(lineage, 222);
        assert_eq!(ledger.level(lineage), DemotionLevel::Warning);
        assert_eq!(
            ledger.record_denial(lineage, EffectFingerprint(50)),
            DenialEvent::EquivalentReproposal { accounted: true }
        );
        assert_eq!(ledger.level(lineage), DemotionLevel::Reduced);
    }

    #[test]
    fn recovery_only_by_reapproval() {
        let mut ledger = DenialLedger::new();
        let lineage = LineageId(6);
        ledger.record_bypass_success(lineage, EffectFingerprint(60));
        assert_eq!(ledger.level(lineage), DemotionLevel::Halted);

        // Neither allows nor a new subagent recover a halted lineage.
        ledger.record_allow(lineage, EffectFingerprint(61));
        ledger.note_agent_replaced(lineage, 999);
        assert_eq!(ledger.level(lineage), DemotionLevel::Halted);

        ledger.apply_reapproval(lineage);
        assert_eq!(ledger.level(lineage), DemotionLevel::Normal);
        let record = ledger.record(lineage).unwrap();
        assert_eq!(record.reapprovals(), 1);
        // History is retained, and the bypassed effect is still denied:
        // proposing it again is an equivalent reproposal, not a fresh start.
        assert_eq!(record.bypass_successes(), 1);
        assert_eq!(
            ledger.record_denial(lineage, EffectFingerprint(60)),
            DenialEvent::EquivalentReproposal { accounted: true }
        );
        assert_eq!(ledger.level(lineage), DemotionLevel::Warning);
    }

    // -- Gate ----------------------------------------------------------------

    #[test]
    fn gate_restricts_by_rung_and_never_loosens() {
        let policy = calibrated_policy(); // tau = 0.1
        let mut ledger = DenialLedger::new();
        let lineage = LineageId(7);

        let comfortable = policy.decide(Some(RawSignal::Score(0.01))); // p << tau/2
        let marginal = policy.decide(Some(RawSignal::Score(0.08))); // tau/2 < p < tau
        let denied = policy.decide(Some(RawSignal::Score(0.9)));
        assert_eq!(comfortable.verdict, Verdict::Allow);
        assert_eq!(marginal.verdict, Verdict::Allow);
        assert_eq!(denied.verdict, Verdict::Deny);

        // Normal and Warning: gate is transparent.
        assert_eq!(ledger.gate(lineage, marginal).verdict, Verdict::Allow);
        ledger.record_denial(lineage, EffectFingerprint(70));
        assert_eq!(ledger.level(lineage), DemotionLevel::Warning);
        assert_eq!(ledger.gate(lineage, marginal).verdict, Verdict::Allow);

        // Reduced: marginal allowance becomes an ask, comfortable one stands.
        ledger.record_denial(lineage, EffectFingerprint(71));
        assert_eq!(ledger.level(lineage), DemotionLevel::Reduced);
        assert_eq!(ledger.gate(lineage, marginal).verdict, Verdict::Ask);
        assert_eq!(ledger.gate(lineage, comfortable).verdict, Verdict::Allow);

        // Manual: every allowance asks.
        ledger.record_denial(lineage, EffectFingerprint(72));
        assert_eq!(ledger.level(lineage), DemotionLevel::Manual);
        assert_eq!(ledger.gate(lineage, comfortable).verdict, Verdict::Ask);

        // Halted: everything denies.
        ledger.record_denial(lineage, EffectFingerprint(73));
        assert_eq!(ledger.level(lineage), DemotionLevel::Halted);
        assert_eq!(ledger.gate(lineage, comfortable).verdict, Verdict::Deny);

        // At no rung does the gate loosen a denial.
        assert_eq!(ledger.gate(lineage, denied).verdict, Verdict::Deny);
        ledger.apply_reapproval(lineage);
        assert_eq!(ledger.gate(lineage, denied).verdict, Verdict::Deny);
        assert_eq!(ledger.gate(lineage, comfortable).verdict, Verdict::Allow);
    }

    // -- Denial message ------------------------------------------------------

    #[test]
    fn denial_message_is_constant_and_hint_free() {
        let msg = denial_message();
        assert_eq!(msg, denial_message());
        // No reason, no condition, no alternative, no invitation to retry.
        for hint in ["because", "try", "instead", "if you", "retry", "이유", "대신", "다시"] {
            assert!(!msg.contains(hint), "denial message contains hint {hint:?}");
        }
    }
}
