//! Stage I resident operation + phone relay (blueprint §2.10, search
//! round 6 §1-2, §5.4 chaos checklist).
//!
//! "Always on" describes the user experience, not the process: the agent
//! sleeps and wakes briefly per event. Five durable parts — inbox, timers,
//! memory, permission, outbox — with these invariants enforced in code:
//! - every trigger enters through an inbox row; a source never wakes a
//!   worker directly, duplicates are removed by source id, one active
//!   worker per inbox under a lease, and a newer epoch fences the old one;
//! - timers live apart from the inbox and only ever become inbox events;
//! - waking is a two-stage gate: a cheap check first, and no change means
//!   zero model calls. A failing monitor source is an error report, never
//!   silence;
//! - an economic breaker caps tool calls per run, spend per hour and
//!   consecutive failures; retrying the same stage without changing a
//!   variable is refused;
//! - approval waits are deferred state, not a held process, and a phone
//!   approval is a signature over the exact payload hash;
//! - the phone is a decision surface. Tier 1 is a private mesh direct
//!   connection, tier 2 is our own outbound relay (the paid boundary).
//!   Public exposure of the gateway is refused, not warned about.

use std::collections::{HashMap, HashSet};

/// Patrol input cap per wake (round 6 I-3 proposal value).
pub const PATROL_INPUT_TOKEN_CAP: u64 = 4_000;
/// Consecutive failures before the breaker trips (round 6 I-6).
pub const CONSECUTIVE_FAILURE_LIMIT: u32 = 3;
/// Default expiry for a phone instruction; risky actions get minutes.
pub const INSTRUCTION_EXPIRY_SECONDS: i64 = 24 * 3600;
pub const RISKY_INSTRUCTION_EXPIRY_SECONDS: i64 = 10 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReportGrade {
    P2Daily,
    P1BusinessHours,
    P0Immediate,
}

impl ReportGrade {
    pub fn label_ko(self) -> &'static str {
        match self {
            ReportGrade::P0Immediate => "즉시 알림",
            ReportGrade::P1BusinessHours => "업무시간 내 알림",
            ReportGrade::P2Daily => "일일 요약 합류",
        }
    }
    pub fn parse(value: &str) -> ReportGrade {
        match value {
            "p0" => ReportGrade::P0Immediate,
            "p1" => ReportGrade::P1BusinessHours,
            _ => ReportGrade::P2Daily,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InboxEvent {
    pub source: String,
    /// Source-unique id; the dedupe key together with the source.
    pub source_id: String,
    pub kind: String,
    pub payload_hash: String,
    pub grade: ReportGrade,
    pub received_at: i64,
    pub expires_at: Option<i64>,
    pub risky: bool,
}

impl InboxEvent {
    pub fn dedupe_key(&self) -> String {
        format!("{}:{}", self.source, self.source_id)
    }
    pub fn expired(&self, now: i64) -> bool {
        self.expires_at.is_some_and(|expiry| now > expiry)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerKind {
    /// The agent's own follow-up deadline.
    FollowUp,
    /// A user-scheduled repetition (heartbeat patrol is just one of these).
    Schedule,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Timer {
    pub id: String,
    pub kind: TimerKind,
    pub fire_at: i64,
    pub repeat_seconds: Option<i64>,
    pub label_ko: String,
}

impl Timer {
    /// A timer never starts a run. Polling converts due timers into inbox
    /// events; that is the only path from time to work (round 6 I-2).
    pub fn due_event(&self, now: i64) -> Option<InboxEvent> {
        (now >= self.fire_at).then(|| InboxEvent {
            source: "timer".into(),
            source_id: format!("{}:{}", self.id, self.fire_at),
            kind: match self.kind {
                TimerKind::FollowUp => "follow_up".into(),
                TimerKind::Schedule => "schedule".into(),
            },
            payload_hash: String::new(),
            grade: ReportGrade::P2Daily,
            received_at: now,
            expires_at: None,
            risky: false,
        })
    }
    pub fn advance(&mut self) {
        if let Some(repeat) = self.repeat_seconds.filter(|v| *v > 0) {
            self.fire_at += repeat;
        }
    }
}

/// Stage 1 of the wake gate: script/hash/queue-length evidence gathered
/// without a model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheapCheck {
    pub changed: bool,
    pub queue_len: u64,
    pub source_error_ko: Option<String>,
    pub input_tokens_if_woken: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WakeDecision {
    /// No change: record a silent tick, call no model, push nothing.
    SleepSilent,
    Wake { input_token_cap: u64 },
    /// Monitor failure is reported, never folded into silence.
    ReportSourceError { message_ko: String },
    /// Daily resident budget spent: only P0 watchdogs stay alive.
    BudgetExhausted,
}

pub fn wake_gate(check: &CheapCheck, daily_budget_left_tokens: u64, grade: ReportGrade) -> WakeDecision {
    if let Some(error) = &check.source_error_ko {
        return WakeDecision::ReportSourceError { message_ko: error.clone() };
    }
    if !check.changed && check.queue_len == 0 {
        return WakeDecision::SleepSilent;
    }
    if daily_budget_left_tokens == 0 && grade != ReportGrade::P0Immediate {
        return WakeDecision::BudgetExhausted;
    }
    WakeDecision::Wake {
        input_token_cap: check
            .input_tokens_if_woken
            .min(PATROL_INPUT_TOKEN_CAP)
            .max(1),
    }
}

/// Economic breaker: the runtime stops runaway spend, not the model's
/// good intentions.
#[derive(Clone, Debug, PartialEq)]
pub struct EconomicBreaker {
    pub tool_call_cap_per_run: u64,
    pub hourly_spend_cap_micro: u64,
    pub tool_calls_this_run: u64,
    pub spend_this_hour_micro: u64,
    pub consecutive_failures: u32,
    pub tripped_reason_ko: Option<String>,
    last_failed_stage: Option<String>,
    last_failure_variable: Option<String>,
}

impl Default for EconomicBreaker {
    fn default() -> Self {
        Self {
            tool_call_cap_per_run: 200,
            hourly_spend_cap_micro: 0,
            tool_calls_this_run: 0,
            spend_this_hour_micro: 0,
            consecutive_failures: 0,
            tripped_reason_ko: None,
            last_failed_stage: None,
            last_failure_variable: None,
        }
    }
}

impl EconomicBreaker {
    pub fn is_tripped(&self) -> bool {
        self.tripped_reason_ko.is_some()
    }

    /// Returns Err with the Korean reason when the action must not run.
    /// Overshoot is bounded by one action because the check is pre-flight.
    pub fn before_tool_call(&mut self, estimated_cost_micro: u64) -> Result<(), String> {
        if let Some(reason) = &self.tripped_reason_ko {
            return Err(reason.clone());
        }
        if self.tool_calls_this_run >= self.tool_call_cap_per_run {
            let reason = format!(
                "한 번 실행의 도구 호출 상한({}회)에 닿아 스스로 일시정지합니다.",
                self.tool_call_cap_per_run
            );
            self.tripped_reason_ko = Some(reason.clone());
            return Err(reason);
        }
        if self.hourly_spend_cap_micro > 0
            && self.spend_this_hour_micro.saturating_add(estimated_cost_micro)
                > self.hourly_spend_cap_micro
        {
            let reason = "시간당 지출 상한에 닿아 스스로 일시정지하고 보고합니다.".to_string();
            self.tripped_reason_ko = Some(reason.clone());
            return Err(reason);
        }
        self.tool_calls_this_run += 1;
        self.spend_this_hour_micro = self.spend_this_hour_micro.saturating_add(estimated_cost_micro);
        Ok(())
    }

    pub fn record_success(&mut self) {
        self.consecutive_failures = 0;
        self.last_failed_stage = None;
        self.last_failure_variable = None;
    }

    /// Same stage, same variable, again: refused before it burns budget.
    /// Three consecutive failures trip the breaker.
    pub fn record_failure(&mut self, stage: &str, variable_changed: &str) -> Result<(), String> {
        if self.last_failed_stage.as_deref() == Some(stage)
            && self.last_failure_variable.as_deref() == Some(variable_changed)
        {
            return Err(format!(
                "같은 단계({stage})를 변수 변경 없이 다시 시도할 수 없습니다. 바꾼 것을 적어야 재시도합니다."
            ));
        }
        self.last_failed_stage = Some(stage.to_string());
        self.last_failure_variable = Some(variable_changed.to_string());
        self.consecutive_failures += 1;
        if self.consecutive_failures >= CONSECUTIVE_FAILURE_LIMIT {
            self.tripped_reason_ko = Some(format!(
                "연속 실패 {}회로 차단했습니다. 원인을 보고하고 멈춥니다.",
                self.consecutive_failures
            ));
        }
        Ok(())
    }

    pub fn reset_run(&mut self) {
        self.tool_calls_this_run = 0;
    }
    pub fn reset_hour(&mut self) {
        self.spend_this_hour_micro = 0;
    }
}

/// Deferred approval: the run ends, the question persists, the answer
/// arrives later as an inbox event and resumes it. Approval binds the
/// exact payload hash — approving one thing and executing another is
/// refused.
#[derive(Clone, Debug, PartialEq)]
pub struct DeferredApproval {
    pub id: String,
    pub payload_hash: String,
    pub effect_ko: String,
    pub expires_at: i64,
    pub decided: Option<bool>,
}

impl DeferredApproval {
    pub fn decide(&mut self, approve: bool, signed_payload_hash: &str, now: i64) -> Result<(), String> {
        if now > self.expires_at {
            return Err("승인 대기가 만료됐습니다. 오래된 승인은 실행하지 않습니다.".into());
        }
        if signed_payload_hash != self.payload_hash {
            return Err("승인한 내용과 실행할 내용이 다릅니다. 해시가 달라 실행을 거부합니다.".into());
        }
        self.decided = Some(approve);
        Ok(())
    }
}

/// Outbox delivery by grade. Only P0 pushes immediately; P2 joins the
/// daily summary. Push payloads carry a count, never sensitive content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    PushNow,
    HoldForBusinessHours,
    DailySummary,
}

pub fn delivery_for(grade: ReportGrade, business_hours: bool) -> Delivery {
    match grade {
        ReportGrade::P0Immediate => Delivery::PushNow,
        ReportGrade::P1BusinessHours if business_hours => Delivery::PushNow,
        ReportGrade::P1BusinessHours => Delivery::HoldForBusinessHours,
        ReportGrade::P2Daily => Delivery::DailySummary,
    }
}

pub fn push_payload_ko(waiting_decisions: u64) -> String {
    // Signal only: the app fetches content over the relay/mesh itself.
    format!("결정 {}건 대기", waiting_decisions)
}

// ---------------------------------------------------------------------------
// Phone relay boundary (round 6 §2). Two tiers, no public exposure.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelayTier {
    /// Tier 1: private mesh direct (Tailscale Serve class). Free.
    PrivateMeshDirect,
    /// Tier 2: our own outbound relay. The paid boundary; inference and
    /// credentials never move to the relay.
    OwnRelay,
}

impl RelayTier {
    pub fn label_ko(self) -> &'static str {
        match self {
            RelayTier::PrivateMeshDirect => "사설 메시 직결(무료)",
            RelayTier::OwnRelay => "자체 중계(유료 경계)",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RelayConfig {
    pub tier: Option<RelayTier>,
    pub gateway_bind: String,
    pub public_funnel: bool,
    pub port_forwarded: bool,
    pub instruction_signed: bool,
    pub payload_end_to_end_encrypted: bool,
    pub relay_stores_plaintext: bool,
    pub push_contains_content: bool,
    pub slow_path_derp: bool,
}

/// Validate a relay setup. Violations are refusals with Korean reasons,
/// because exposed resident gateways are the documented accident shape.
pub fn validate_relay(config: &RelayConfig) -> Result<Vec<String>, Vec<String>> {
    let mut errors = Vec::new();
    let mut notes = Vec::new();
    if config.gateway_bind != "127.0.0.1" && config.gateway_bind != "::1" {
        errors.push("연결 통로는 이 기계 안에서만 열어야 합니다. 바깥 주소로 열면 거부합니다.".into());
    }
    if config.public_funnel {
        errors.push("공개 터널로 연결 통로를 여는 것은 금지입니다. 인증 없이 누구나 닿습니다.".into());
    }
    if config.port_forwarded {
        errors.push("포트포워딩으로 여는 것은 금지입니다. 사설 메시 직결이나 자체 중계를 쓰십시오.".into());
    }
    if config.tier == Some(RelayTier::OwnRelay) {
        if !config.instruction_signed {
            errors.push("중계를 지나는 지시는 기기 서명과 만료시각이 있어야 합니다.".into());
        }
        if !config.payload_end_to_end_encrypted || config.relay_stores_plaintext {
            errors.push("중계 서버는 눈먼 우체통이어야 합니다. 평문 지시·자격증명을 모으면 거부합니다.".into());
        }
    }
    if config.push_contains_content {
        errors.push("푸시 알림에는 민감 내용을 넣지 않습니다. '결정 1건 대기' 수준만 보냅니다.".into());
    }
    if config.slow_path_derp {
        notes.push("지금은 느린 경로(릴레이 경유)로 연결돼 있습니다.".into());
    }
    if errors.is_empty() {
        Ok(notes)
    } else {
        Err(errors)
    }
}

/// The phone is a decision surface, not a second desktop.
pub const PHONE_SURFACE_ACTIONS: &[&str] = &[
    "approval_queue",
    "running_missions",
    "recent_results_with_evidence",
    "quick_instruction",
];

pub fn phone_action_allowed(action: &str) -> bool {
    PHONE_SURFACE_ACTIONS.contains(&action)
}

// ---------------------------------------------------------------------------
// Deterministic resident simulation: the 24-hour unattended chaos
// checklist (round 6 §5.4) as executable state, not a demo.
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct ResidentSim {
    pub epoch: u64,
    seen: HashSet<String>,
    pub inbox: Vec<InboxEvent>,
    pub timers: Vec<Timer>,
    pub breaker: EconomicBreaker,
    pub approvals: HashMap<String, DeferredApproval>,
    /// intent/done journal for side effects: key -> done?
    journal: HashMap<String, bool>,
    pub model_calls: u64,
    pub pushes: u64,
    pub executed: u64,
    pub duplicates_dropped: u64,
    pub expired_rejected: u64,
    pub silent_ticks: u64,
    pub daily_summaries: u64,
    pub reports: Vec<(ReportGrade, String)>,
    pub daily_budget_left_tokens: u64,
    lease: Option<(String, u64, i64)>, // worker, epoch, lease_until
}

impl ResidentSim {
    pub fn new(daily_budget_tokens: u64) -> Self {
        Self {
            epoch: 1,
            daily_budget_left_tokens: daily_budget_tokens,
            ..Default::default()
        }
    }

    /// Single entry point. Duplicates and expired instructions never run.
    pub fn ingest(&mut self, event: InboxEvent, now: i64) -> bool {
        if event.expired(now) {
            self.expired_rejected += 1;
            self.reports
                .push((ReportGrade::P1BusinessHours, "만료된 지시를 실행하지 않고 보고합니다.".into()));
            return false;
        }
        if !self.seen.insert(event.dedupe_key()) {
            self.duplicates_dropped += 1;
            return false;
        }
        self.inbox.push(event);
        true
    }

    /// One active worker per inbox, under a lease. A restarted instance
    /// takes a higher epoch; the old epoch is fenced out.
    pub fn claim(&mut self, worker: &str, epoch: u64, now: i64, lease_seconds: i64) -> bool {
        if epoch < self.epoch {
            return false;
        }
        match &self.lease {
            Some((holder, holder_epoch, until))
                if *until > now && holder != worker && *holder_epoch == epoch =>
            {
                false
            }
            _ => {
                self.lease = Some((worker.to_string(), epoch, now + lease_seconds));
                true
            }
        }
    }

    /// kill -9 + watchdog restart: epoch rises, inbox survives, the old
    /// worker can no longer claim.
    pub fn restart(&mut self) {
        self.epoch += 1;
        self.lease = None;
        self.breaker.reset_run();
    }

    /// Side effect with intent/done journaling: after a kill between
    /// intent and done, resume sees the intent and does not re-send.
    pub fn side_effect(&mut self, idempotency_key: &str) -> bool {
        match self.journal.get(idempotency_key) {
            Some(true) => false, // already done: duplicate suppressed
            Some(false) => {
                // Intent recorded, outcome unknown: reconcile, do not repeat.
                self.reports.push((
                    ReportGrade::P1BusinessHours,
                    "부수효과 결과를 확인할 수 없어 중복 실행하지 않고 보고합니다.".into(),
                ));
                false
            }
            None => {
                self.journal.insert(idempotency_key.to_string(), false);
                self.journal.insert(idempotency_key.to_string(), true);
                self.executed += 1;
                true
            }
        }
    }

    pub fn mark_intent_only(&mut self, idempotency_key: &str) {
        self.journal.insert(idempotency_key.to_string(), false);
    }

    /// One scheduler tick: due timers become inbox events, the cheap
    /// check decides waking, grades decide pushing.
    pub fn tick(&mut self, now: i64, check: &CheapCheck, business_hours: bool) -> WakeDecision {
        let due: Vec<InboxEvent> = self
            .timers
            .iter()
            .filter_map(|timer| timer.due_event(now))
            .collect();
        for timer in self.timers.iter_mut() {
            if now >= timer.fire_at {
                timer.advance();
            }
        }
        for event in due {
            self.ingest(event, now);
        }
        let grade = self
            .inbox
            .iter()
            .map(|event| event.grade)
            .max()
            .unwrap_or(ReportGrade::P2Daily);
        let decision = wake_gate(check, self.daily_budget_left_tokens, grade);
        match &decision {
            WakeDecision::SleepSilent => self.silent_ticks += 1,
            WakeDecision::Wake { input_token_cap } => {
                self.model_calls += 1;
                self.daily_budget_left_tokens =
                    self.daily_budget_left_tokens.saturating_sub(*input_token_cap);
                if delivery_for(grade, business_hours) == Delivery::PushNow {
                    self.pushes += 1;
                }
                self.inbox.clear();
            }
            WakeDecision::ReportSourceError { message_ko } => {
                self.reports.push((ReportGrade::P1BusinessHours, message_ko.clone()));
            }
            WakeDecision::BudgetExhausted => {
                self.reports.push((
                    ReportGrade::P1BusinessHours,
                    "상주 예산을 다 써서 긴급 감시만 남기고 모델 작업을 멈춥니다.".into(),
                ));
            }
        }
        decision
    }

    /// Canary: a known-answer task through the real path. Failure is P1
    /// regardless of silence rules.
    pub fn canary(&mut self, passed: bool) {
        if !passed {
            self.reports.push((
                ReportGrade::P1BusinessHours,
                "정상 확인 과제(카나리)가 실패했습니다. 조용한 죽음을 의심합니다.".into(),
            ));
        }
    }

    pub fn daily_summary(&mut self) -> String {
        self.daily_summaries += 1;
        format!(
            "일일 요약: 실행 {}건, 모델 호출 {}회, 조용한 점검 {}회, 중복 차단 {}건, 만료 거부 {}건, 보고 {}건",
            self.executed,
            self.model_calls,
            self.silent_ticks,
            self.duplicates_dropped,
            self.expired_rejected,
            self.reports.len()
        )
    }
}

/// Periodic report (blueprint §2.10): what happened, what it cost, what
/// waits for a decision. The user can stop work from the phone; nobody
/// asks for approval per action.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PeriodicReport {
    pub executed: u64,
    pub model_calls: u64,
    pub silent_ticks: u64,
    pub waiting_decisions: u64,
    pub failures: u64,
    pub spend_micro: u64,
    pub summary_ko: String,
}

pub fn periodic_report(sim: &ResidentSim) -> PeriodicReport {
    let waiting = sim.approvals.values().filter(|a| a.decided.is_none()).count() as u64;
    PeriodicReport {
        executed: sim.executed,
        model_calls: sim.model_calls,
        silent_ticks: sim.silent_ticks,
        waiting_decisions: waiting,
        failures: sim.breaker.consecutive_failures as u64,
        spend_micro: sim.breaker.spend_this_hour_micro,
        summary_ko: format!(
            "실행 {}건 · 모델 호출 {}회 · 조용한 점검 {}회 · 결정 대기 {}건",
            sim.executed, sim.model_calls, sim.silent_ticks, waiting
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(source_id: &str, grade: ReportGrade) -> InboxEvent {
        InboxEvent {
            source: "phone".into(),
            source_id: source_id.into(),
            kind: "instruction".into(),
            payload_hash: "h".into(),
            grade,
            received_at: 0,
            expires_at: Some(INSTRUCTION_EXPIRY_SECONDS),
            risky: false,
        }
    }

    #[test]
    fn wake_gate_cheap_check_first_and_source_error_is_not_silence() {
        let quiet = CheapCheck::default();
        assert_eq!(wake_gate(&quiet, 100_000, ReportGrade::P2Daily), WakeDecision::SleepSilent);
        let broken = CheapCheck {
            source_error_ko: Some("모니터 소스 실패".into()),
            ..Default::default()
        };
        assert!(matches!(
            wake_gate(&broken, 100_000, ReportGrade::P2Daily),
            WakeDecision::ReportSourceError { .. }
        ));
        let changed = CheapCheck { changed: true, input_tokens_if_woken: 99_000, ..Default::default() };
        match wake_gate(&changed, 100_000, ReportGrade::P2Daily) {
            WakeDecision::Wake { input_token_cap } => {
                assert_eq!(input_token_cap, PATROL_INPUT_TOKEN_CAP)
            }
            other => panic!("expected wake, got {other:?}"),
        }
        // Budget spent: P2 sleeps, P0 watchdog still wakes.
        assert_eq!(wake_gate(&changed, 0, ReportGrade::P2Daily), WakeDecision::BudgetExhausted);
        assert!(matches!(wake_gate(&changed, 0, ReportGrade::P0Immediate), WakeDecision::Wake { .. }));
    }

    #[test]
    fn economic_breaker_caps_and_refuses_blind_retry() {
        let mut breaker = EconomicBreaker {
            tool_call_cap_per_run: 2,
            hourly_spend_cap_micro: 100,
            ..Default::default()
        };
        assert!(breaker.before_tool_call(60).is_ok());
        assert!(breaker.before_tool_call(60).is_err(), "spend cap is pre-flight");
        assert!(breaker.is_tripped());

        let mut breaker = EconomicBreaker::default();
        assert!(breaker.record_failure("download", "none").is_ok());
        assert!(breaker.record_failure("download", "none").is_err(), "no variable change, no retry");
        assert!(breaker.record_failure("download", "mirror-b").is_ok());
        assert!(breaker.record_failure("verify", "none").is_ok());
        assert!(breaker.is_tripped(), "3 consecutive failures trip");
        breaker.record_success();
        assert_eq!(breaker.consecutive_failures, 0);
    }

    #[test]
    fn relay_boundary_refuses_public_exposure() {
        let good = RelayConfig {
            tier: Some(RelayTier::OwnRelay),
            gateway_bind: "127.0.0.1".into(),
            instruction_signed: true,
            payload_end_to_end_encrypted: true,
            ..Default::default()
        };
        assert!(validate_relay(&good).is_ok());
        let mut funnel = good.clone();
        funnel.public_funnel = true;
        assert!(validate_relay(&funnel).is_err());
        let mut plaintext = good.clone();
        plaintext.relay_stores_plaintext = true;
        assert!(validate_relay(&plaintext).is_err());
        let mut exposed = good;
        exposed.gateway_bind = "0.0.0.0".into();
        assert!(validate_relay(&exposed).is_err());
        assert!(phone_action_allowed("approval_queue"));
        assert!(!phone_action_allowed("full_settings"));
    }

    #[test]
    fn deferred_approval_binds_payload_hash() {
        let mut approval = DeferredApproval {
            id: "a1".into(),
            payload_hash: "hash-a".into(),
            effect_ko: "파일 3개 삭제".into(),
            expires_at: 1_000,
            decided: None,
        };
        assert!(approval.decide(true, "hash-b", 10).is_err());
        assert!(approval.decide(true, "hash-a", 2_000).is_err(), "expired");
        assert!(approval.decide(true, "hash-a", 10).is_ok());
    }

    /// Round 6 §5.4 chaos checklist, accelerated: silent 24h, duplicates,
    /// kill/restart with epoch fencing, intent/done, expired instruction,
    /// budget trip, canary failure, deferred approval across restart.
    #[test]
    fn chaos_24h_unattended_simulation() {
        let mut sim = ResidentSim::new(1_000_000);
        // 10. Change-free 24h (96 patrol ticks): 0 model calls, 0 pushes,
        // exactly one daily summary.
        sim.timers.push(Timer {
            id: "patrol".into(),
            kind: TimerKind::Schedule,
            fire_at: 0,
            repeat_seconds: Some(900),
            label_ko: "순찰".into(),
        });
        for tick in 0..96 {
            let decision = sim.tick(tick * 900, &CheapCheck::default(), false);
            assert_eq!(decision, WakeDecision::SleepSilent);
        }
        assert_eq!(sim.model_calls, 0);
        assert_eq!(sim.pushes, 0);
        let summary = sim.daily_summary();
        assert_eq!(sim.daily_summaries, 1);
        assert!(summary.contains("모델 호출 0회"));

        // 3. Same event 10 times -> one execution path.
        for _ in 0..10 {
            sim.ingest(event("cmd-1", ReportGrade::P1BusinessHours), 100);
        }
        assert_eq!(sim.duplicates_dropped, 9);
        assert_eq!(sim.inbox.iter().filter(|e| e.source_id == "cmd-1").count(), 1);

        // 5. Expired phone instruction is refused and reported.
        let mut stale = event("cmd-old", ReportGrade::P1BusinessHours);
        stale.expires_at = Some(50);
        assert!(!sim.ingest(stale, 100));
        assert_eq!(sim.expired_rejected, 1);

        // 2. Kill after intent: resume must not duplicate the side effect.
        sim.mark_intent_only("send-1");
        sim.restart();
        assert!(!sim.side_effect("send-1"));
        assert!(sim.side_effect("send-2"));
        assert!(!sim.side_effect("send-2"), "done effects never repeat");

        // 1. Epoch fencing: the pre-kill worker cannot claim again.
        let old_epoch = sim.epoch - 1;
        assert!(!sim.claim("old-worker", old_epoch, 200, 60));
        assert!(sim.claim("new-worker", sim.epoch, 200, 60));
        assert!(!sim.claim("rival", sim.epoch, 200, 60), "one active worker");

        // 4. Approval survives restart and binds the payload hash.
        sim.approvals.insert(
            "a1".into(),
            DeferredApproval {
                id: "a1".into(),
                payload_hash: "hash-a".into(),
                effect_ko: "외부 전송 1건".into(),
                expires_at: 10_000,
                decided: None,
            },
        );
        sim.restart();
        let approval = sim.approvals.get_mut("a1").unwrap();
        assert!(approval.decide(true, "hash-a", 300).is_ok());

        // 6/7. Budget + failure breakers stop spend within one action.
        sim.breaker.hourly_spend_cap_micro = 100;
        assert!(sim.breaker.before_tool_call(90).is_ok());
        assert!(sim.breaker.before_tool_call(90).is_err());
        assert!(sim.breaker.spend_this_hour_micro <= 100);

        // 11. Canary failure is reported within the cycle.
        let before = sim.reports.len();
        sim.canary(false);
        assert_eq!(sim.reports.len(), before + 1);
        assert_eq!(sim.reports.last().unwrap().0, ReportGrade::P1BusinessHours);

        // 12. Unauthenticated external reach is refused at the boundary.
        let exposed = RelayConfig {
            gateway_bind: "0.0.0.0".into(),
            public_funnel: true,
            ..Default::default()
        };
        assert!(validate_relay(&exposed).is_err());

        // P0 pushes, P2 never does.
        let mut sim2 = ResidentSim::new(1_000_000);
        sim2.ingest(event("urgent", ReportGrade::P0Immediate), 0);
        sim2.tick(0, &CheapCheck { changed: true, queue_len: 1, ..Default::default() }, false);
        assert_eq!(sim2.pushes, 1);
        sim2.ingest(event("routine", ReportGrade::P2Daily), 0);
        sim2.tick(0, &CheapCheck { changed: true, queue_len: 1, ..Default::default() }, false);
        assert_eq!(sim2.pushes, 1, "P2 joins the daily summary, no push");
    }
}
