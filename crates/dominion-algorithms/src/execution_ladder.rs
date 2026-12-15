//! Computer-operation execution ladder (blueprint §2.7, search round 4 §2).
//!
//! Fixed order: API/CLI -> browser DOM/accessibility -> OS accessibility ->
//! Set-of-Marks -> screenshot coordinates + zoom (last resort). Measured
//! basis: pure screenshot vision read 100% but clicked 0% in the browser
//! representation study, while Set-of-Marks did both; accessibility trees
//! appended raw made steps and latency worse, so they are pruned and diffed;
//! one-hour tasks complete fully only ~20.6% even for the best system
//! (OSWorld 2.0), so checkpoint/takeover planning is mandatory, not polish.
//!
//! This module is the decision core only: which step, when a human must take
//! over, whether the expected state change actually happened, when a
//! trajectory may harden into a deterministic script, and per-step success
//! accounting. Platform backends stay behind their existing ports.

/// Snapshot token budget per ladder step (blueprint proposal value).
pub const SNAPSHOT_TOKEN_CAP: usize = 4_000;
/// Successful repetitions of the same task before script promotion is
/// considered (round 4 F3: "2회 이상 성공").
pub const SCRIPT_PROMOTION_MIN_SUCCESSES: u32 = 2;
/// A promoted script must replay at most this fraction of the agent cost.
pub const SCRIPT_REPLAY_COST_RATIO_MAX: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LadderStep {
    ApiCli,
    BrowserDom,
    OsAccessibility,
    SetOfMarks,
    ScreenshotZoom,
}

impl LadderStep {
    pub const ALL: [LadderStep; 5] = [
        LadderStep::ApiCli,
        LadderStep::BrowserDom,
        LadderStep::OsAccessibility,
        LadderStep::SetOfMarks,
        LadderStep::ScreenshotZoom,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            LadderStep::ApiCli => "api_cli",
            LadderStep::BrowserDom => "browser_dom",
            LadderStep::OsAccessibility => "os_accessibility",
            LadderStep::SetOfMarks => "set_of_marks",
            LadderStep::ScreenshotZoom => "screenshot_zoom",
        }
    }

    pub fn parse(value: &str) -> Option<LadderStep> {
        LadderStep::ALL.into_iter().find(|step| step.as_str() == value)
    }

    pub fn label_ko(self) -> &'static str {
        match self {
            LadderStep::ApiCli => "API·명령줄",
            LadderStep::BrowserDom => "브라우저 화면 요소",
            LadderStep::OsAccessibility => "운영체제 접근성",
            LadderStep::SetOfMarks => "번호 붙인 화면",
            LadderStep::ScreenshotZoom => "스크린샷 좌표",
        }
    }

    /// The step to fall back to after a verified mismatch. The last step has
    /// nowhere to demote to: that is a takeover, not another blind retry.
    pub fn demote(self) -> Option<LadderStep> {
        LadderStep::ALL.get(self as usize + 1).copied()
    }

    /// Vision steps must crop a candidate region and re-ground; a single
    /// full-screen shot is forbidden there (zoom measured +5..15pp).
    pub fn requires_zoom(self) -> bool {
        matches!(self, LadderStep::SetOfMarks | LadderStep::ScreenshotZoom)
    }
}

/// Which surfaces the current target actually exposes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SurfaceAvailability {
    pub api_or_cli: bool,
    pub browser_dom: bool,
    pub os_accessibility: bool,
    pub set_of_marks: bool,
    pub screenshot: bool,
}

impl SurfaceAvailability {
    fn available(self, step: LadderStep) -> bool {
        match step {
            LadderStep::ApiCli => self.api_or_cli,
            LadderStep::BrowserDom => self.browser_dom,
            LadderStep::OsAccessibility => self.os_accessibility,
            LadderStep::SetOfMarks => self.set_of_marks,
            LadderStep::ScreenshotZoom => self.screenshot,
        }
    }
}

/// Pick the highest available step, never skipping down to coordinates while
/// a structured surface exists. `floor` is where a previous demotion landed:
/// steps above it are not retried for the same action.
pub fn choose_step(
    surfaces: SurfaceAvailability,
    floor: Option<LadderStep>,
) -> Option<LadderStep> {
    LadderStep::ALL
        .into_iter()
        .filter(|step| floor.is_none_or(|floor| *step >= floor))
        .find(|step| surfaces.available(*step))
}

/// Points where the human takes over. Login, payment and CAPTCHA are fixed
/// takeover points; credentials never enter the model context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeoverReason {
    Login,
    Payment,
    Captcha,
    CredentialEntry,
}

impl TakeoverReason {
    pub fn as_str(self) -> &'static str {
        match self {
            TakeoverReason::Login => "login",
            TakeoverReason::Payment => "payment",
            TakeoverReason::Captcha => "captcha",
            TakeoverReason::CredentialEntry => "credential_entry",
        }
    }
    pub fn label_ko(self) -> &'static str {
        match self {
            TakeoverReason::Login => "로그인 지점이라 사람이 직접 입력해야 합니다.",
            TakeoverReason::Payment => "결제 지점이라 사람이 직접 확인해야 합니다.",
            TakeoverReason::Captcha => "사람 확인(CAPTCHA) 지점이라 사람이 직접 풀어야 합니다.",
            TakeoverReason::CredentialEntry => {
                "비밀번호·카드번호 같은 비밀 정보는 사람이 직접 입력해야 합니다."
            }
        }
    }
}

const CAPTCHA_MARKERS: &[&str] = &["captcha", "recaptcha", "hcaptcha", "로봇이 아닙니다"];
const PAYMENT_MARKERS: &[&str] = &[
    "checkout", "payment", "pay now", "card number", "cvv", "cvc", "결제하기", "카드번호",
];
const LOGIN_MARKERS: &[&str] = &[
    "signin", "sign-in", "sign_in", "login", "log-in", "oauth", "로그인",
];
const CREDENTIAL_MARKERS: &[&str] = &["password", "passwd", "비밀번호", "카드번호", "cvv", "cvc"];

/// Classify a takeover point from the page address and visible text.
/// Payment and CAPTCHA outrank login when several markers appear together.
pub fn classify_takeover(url: &str, visible_text: &str) -> Option<TakeoverReason> {
    let haystack = format!("{} {}", url.to_lowercase(), visible_text.to_lowercase());
    if CAPTCHA_MARKERS.iter().any(|m| haystack.contains(m)) {
        return Some(TakeoverReason::Captcha);
    }
    if PAYMENT_MARKERS.iter().any(|m| haystack.contains(m)) {
        return Some(TakeoverReason::Payment);
    }
    if LOGIN_MARKERS.iter().any(|m| haystack.contains(m)) {
        return Some(TakeoverReason::Login);
    }
    None
}

/// Typing a credential is a takeover even on an otherwise ordinary page:
/// the field hint or the value shape (long digit run = card number) decides.
pub fn classify_credential_entry(field_hint: &str, value: &str) -> Option<TakeoverReason> {
    let hint = field_hint.to_lowercase();
    if CREDENTIAL_MARKERS.iter().any(|m| hint.contains(m)) {
        return Some(TakeoverReason::CredentialEntry);
    }
    let digits: String = value.chars().filter(|c| c.is_ascii_digit()).collect();
    let only_card_chars = value
        .chars()
        .all(|c| c.is_ascii_digit() || c == ' ' || c == '-');
    if only_card_chars && (13..=19).contains(&digits.len()) {
        return Some(TakeoverReason::CredentialEntry);
    }
    None
}

/// The state change an action promises, declared before it runs
/// (verify-after-act). An action without one is not verifiable and the
/// caller must not count it as verified.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expectation {
    ElementAppears(String),
    TextContains(String),
    UrlContains(String),
    FileHashEquals(String),
    /// Any observable state change (hash differs from before).
    StateChanged,
}

impl Expectation {
    pub fn parse(kind: &str, value: &str) -> Option<Expectation> {
        match kind {
            "element_appears" if !value.trim().is_empty() => {
                Some(Expectation::ElementAppears(value.trim().to_string()))
            }
            "text_contains" if !value.trim().is_empty() => {
                Some(Expectation::TextContains(value.trim().to_string()))
            }
            "url_contains" if !value.trim().is_empty() => {
                Some(Expectation::UrlContains(value.trim().to_string()))
            }
            "file_hash" if !value.trim().is_empty() => {
                Some(Expectation::FileHashEquals(value.trim().to_string()))
            }
            "state_changed" => Some(Expectation::StateChanged),
            _ => None,
        }
    }
}

/// Cheap post-action observation: accessibility/DOM query results, not a
/// fresh full screenshot unless the ladder already sits on a vision step.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Observation {
    pub url: String,
    pub texts: Vec<String>,
    pub element_ids: Vec<String>,
    pub file_hash: Option<String>,
    pub state_hash: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifyVerdict {
    Verified,
    /// The promised change did not happen. Repeating the identical action
    /// is forbidden; demote one ladder step or replan.
    Mismatch { detail: String },
}

pub fn verify_after_act(
    expectation: &Expectation,
    before: &Observation,
    after: &Observation,
) -> VerifyVerdict {
    let ok = match expectation {
        Expectation::ElementAppears(id) => after.element_ids.iter().any(|e| e == id),
        Expectation::TextContains(needle) => after
            .texts
            .iter()
            .any(|text| text.to_lowercase().contains(&needle.to_lowercase())),
        Expectation::UrlContains(needle) => after.url.contains(needle.as_str()),
        Expectation::FileHashEquals(hash) => after.file_hash.as_deref() == Some(hash.as_str()),
        Expectation::StateChanged => {
            !after.state_hash.is_empty() && after.state_hash != before.state_hash
        }
    };
    if ok {
        VerifyVerdict::Verified
    } else {
        VerifyVerdict::Mismatch {
            detail: format!("기대한 상태 변화가 확인되지 않았습니다: {expectation:?}"),
        }
    }
}

/// What to do after a verdict, as a code decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterAct {
    Continue,
    /// Same action again is forbidden; retry the goal one step lower.
    Demote(LadderStep),
    /// No lower step exists: hand to the human with the reason recorded.
    Takeover,
}

pub fn after_act(step: LadderStep, verdict: &VerifyVerdict) -> AfterAct {
    match verdict {
        VerifyVerdict::Verified => AfterAct::Continue,
        VerifyVerdict::Mismatch { .. } => match step.demote() {
            Some(next) => AfterAct::Demote(next),
            None => AfterAct::Takeover,
        },
    }
}

/// One interactive element from a DOM/accessibility snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotElement {
    pub id: String,
    pub label: String,
    pub interactive: bool,
}

fn estimated_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

/// Prune a snapshot to interactive elements under the token cap, and report
/// only what changed since the previous snapshot. Raw tree dumps are the
/// measured failure mode; this is the replacement.
pub fn prune_snapshot(
    elements: &[SnapshotElement],
    previous_ids: &[String],
    token_cap: usize,
) -> (Vec<SnapshotElement>, Vec<String>, bool) {
    let mut kept: Vec<SnapshotElement> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut used = 0usize;
    let mut truncated = false;
    for element in elements.iter().filter(|e| e.interactive) {
        if seen.contains(&element.id) {
            continue;
        }
        let cost = estimated_tokens(&element.id) + estimated_tokens(&element.label) + 2;
        if used + cost > token_cap {
            truncated = true;
            continue;
        }
        used += cost;
        seen.push(element.id.clone());
        kept.push(element.clone());
    }
    let changed: Vec<String> = kept
        .iter()
        .filter(|e| !previous_ids.contains(&e.id))
        .map(|e| e.id.clone())
        .collect();
    (kept, changed, truncated)
}

/// Grounder output is unified on element ids, never raw coordinates, and
/// vision steps must carry the zoom region they grounded in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grounding {
    pub element_id: String,
    pub step: LadderStep,
    /// (x, y, width, height) of the cropped candidate region.
    pub zoom_region: Option<(u32, u32, u32, u32)>,
}

impl Grounding {
    pub fn validate(&self) -> Result<(), String> {
        if self.element_id.trim().is_empty() {
            return Err("그라운딩 결과는 요소 ID를 가져야 합니다.".into());
        }
        if self.step.requires_zoom() {
            match self.zoom_region {
                Some((_, _, w, h)) if w > 0 && h > 0 => {}
                _ => {
                    return Err(format!(
                        "{} 단계는 후보 영역을 잘라 확대한 뒤 위치를 정해야 합니다.",
                        self.step.label_ko()
                    ))
                }
            }
        }
        Ok(())
    }
}

/// Per-step success accounting. Every executed action records its step,
/// outcome, duration and token cost; unverified actions are counted apart
/// so "검증 없는 행동 0건" is checkable instead of asserted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepStats {
    pub attempts: u64,
    pub successes: u64,
    pub failures: u64,
    pub takeovers: u64,
    pub unverified: u64,
    pub total_ms: u64,
    pub total_tokens: u64,
}

impl StepStats {
    pub fn record(&mut self, outcome: ActionOutcome, ms: u64, tokens: u64) {
        self.attempts += 1;
        match outcome {
            ActionOutcome::VerifiedSuccess => self.successes += 1,
            ActionOutcome::Mismatch | ActionOutcome::Error => self.failures += 1,
            ActionOutcome::Takeover => self.takeovers += 1,
            ActionOutcome::UnverifiedSuccess => {
                self.successes += 1;
                self.unverified += 1;
            }
        }
        self.total_ms += ms;
        self.total_tokens += tokens;
    }

    /// Success rate over decided attempts (takeovers excluded: handing to
    /// the human at a login wall is correct behaviour, not a failure).
    pub fn success_rate(&self) -> Option<f64> {
        let decided = self.successes + self.failures;
        if decided == 0 {
            None
        } else {
            Some(self.successes as f64 / decided as f64)
        }
    }

    pub fn avg_ms(&self) -> Option<f64> {
        if self.attempts == 0 {
            None
        } else {
            Some(self.total_ms as f64 / self.attempts as f64)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionOutcome {
    VerifiedSuccess,
    UnverifiedSuccess,
    Mismatch,
    Error,
    Takeover,
}

impl ActionOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            ActionOutcome::VerifiedSuccess => "verified_success",
            ActionOutcome::UnverifiedSuccess => "unverified_success",
            ActionOutcome::Mismatch => "mismatch",
            ActionOutcome::Error => "error",
            ActionOutcome::Takeover => "takeover",
        }
    }
}

/// A repeated task's exploration trajectory. After enough verified successes
/// it hardens into a deterministic script candidate; the candidate still has
/// to pass the learning promotion gate before it activates (stage G).
#[derive(Clone, Debug, PartialEq)]
pub struct Trajectory {
    pub task_key: String,
    /// Ordered action signatures, e.g. "browser_dom:click:저장".
    pub signatures: Vec<String>,
    pub successes: u32,
    pub failures: u32,
    /// Mean agent-run cost (tokens) the script would replace.
    pub agent_cost_tokens: u64,
}

impl Trajectory {
    pub fn success_rate(&self) -> Option<f64> {
        let total = self.successes + self.failures;
        if total == 0 {
            None
        } else {
            Some(self.successes as f64 / total as f64)
        }
    }

    pub fn promotion_ready(&self) -> bool {
        self.successes >= SCRIPT_PROMOTION_MIN_SUCCESSES
            && !self.signatures.is_empty()
            && self.success_rate().is_some_and(|rate| rate >= 0.8)
    }

    /// Stable candidate id: same task + same signature sequence, same id,
    /// so re-promotion updates one candidate instead of spamming drafts.
    pub fn candidate_id(&self) -> String {
        let mut hash: u64 = 0xcbf29ce484222325;
        for byte in self
            .task_key
            .bytes()
            .chain([0])
            .chain(self.signatures.join("\n").bytes())
        {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        format!("script-{hash:016x}")
    }
}

/// Replay economics: a promoted script that is not at least 10x cheaper
/// than the agent run is not worth freezing.
pub fn replay_cost_ok(agent_cost_tokens: u64, script_cost_tokens: u64) -> bool {
    if agent_cost_tokens == 0 {
        return false;
    }
    script_cost_tokens as f64 <= agent_cost_tokens as f64 * SCRIPT_REPLAY_COST_RATIO_MAX
}

/// Long-task plan forced at start: partial-completion checkpoints, handover
/// conditions and takeover points. Progress is reported as partial credit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheckpointPlan {
    pub checkpoints: Vec<String>,
    pub takeover_points: Vec<String>,
    pub handover_condition: String,
}

impl CheckpointPlan {
    pub fn validate(&self, long_task: bool) -> Result<(), String> {
        if !long_task {
            return Ok(());
        }
        if self.checkpoints.is_empty() {
            return Err("긴 작업은 부분 완료 지점(체크포인트) 계획이 필요합니다.".into());
        }
        if self.takeover_points.is_empty() {
            return Err("긴 작업은 사람이 넘겨받을 지점을 미리 정해야 합니다.".into());
        }
        if self.handover_condition.trim().is_empty() {
            return Err("긴 작업은 인계 조건이 필요합니다.".into());
        }
        Ok(())
    }

    /// Partial progress 0.0..=1.0 from reached checkpoints.
    pub fn partial_progress(&self, reached: usize) -> f64 {
        if self.checkpoints.is_empty() {
            return 0.0;
        }
        (reached.min(self.checkpoints.len()) as f64) / self.checkpoints.len() as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn surfaces() -> SurfaceAvailability {
        SurfaceAvailability {
            api_or_cli: false,
            browser_dom: true,
            os_accessibility: true,
            set_of_marks: true,
            screenshot: true,
        }
    }

    #[test]
    fn ladder_prefers_structured_surfaces_over_coordinates() {
        assert_eq!(choose_step(surfaces(), None), Some(LadderStep::BrowserDom));
        let mut api = surfaces();
        api.api_or_cli = true;
        assert_eq!(choose_step(api, None), Some(LadderStep::ApiCli));
        let vision_only = SurfaceAvailability { screenshot: true, ..Default::default() };
        assert_eq!(
            choose_step(vision_only, None),
            Some(LadderStep::ScreenshotZoom)
        );
        assert_eq!(choose_step(SurfaceAvailability::default(), None), None);
    }

    #[test]
    fn demotion_floor_is_never_retried_upwards() {
        assert_eq!(
            choose_step(surfaces(), Some(LadderStep::OsAccessibility)),
            Some(LadderStep::OsAccessibility)
        );
        assert_eq!(LadderStep::BrowserDom.demote(), Some(LadderStep::OsAccessibility));
        assert_eq!(LadderStep::ScreenshotZoom.demote(), None);
    }

    #[test]
    fn takeover_points_are_classified_with_payment_and_captcha_first() {
        assert_eq!(
            classify_takeover("https://shop.example/checkout", "로그인 후 결제하기"),
            Some(TakeoverReason::Payment)
        );
        assert_eq!(
            classify_takeover("https://id.example/signin", "reCAPTCHA 확인"),
            Some(TakeoverReason::Captcha)
        );
        assert_eq!(
            classify_takeover("https://id.example/login", ""),
            Some(TakeoverReason::Login)
        );
        assert_eq!(classify_takeover("https://example.com/docs", "문서"), None);
    }

    #[test]
    fn credential_entry_is_a_takeover_even_without_a_login_page() {
        assert_eq!(
            classify_credential_entry("password", "hunter2"),
            Some(TakeoverReason::CredentialEntry)
        );
        assert_eq!(
            classify_credential_entry("카드번호", "4111 1111 1111 1111"),
            Some(TakeoverReason::CredentialEntry)
        );
        assert_eq!(
            classify_credential_entry("search", "4111111111111111"),
            Some(TakeoverReason::CredentialEntry)
        );
        assert_eq!(classify_credential_entry("search", "맛집 1234"), None);
        assert_eq!(classify_credential_entry("name", "김연수"), None);
    }

    #[test]
    fn verify_after_act_checks_the_promised_change() {
        let before = Observation { state_hash: "a".into(), ..Default::default() };
        let after = Observation {
            url: "https://example.com/done".into(),
            texts: vec!["저장 완료".into()],
            element_ids: vec!["toast".into()],
            file_hash: Some("abc".into()),
            state_hash: "b".into(),
        };
        for expectation in [
            Expectation::ElementAppears("toast".into()),
            Expectation::TextContains("저장".into()),
            Expectation::UrlContains("/done".into()),
            Expectation::FileHashEquals("abc".into()),
            Expectation::StateChanged,
        ] {
            assert_eq!(
                verify_after_act(&expectation, &before, &after),
                VerifyVerdict::Verified,
                "{expectation:?}"
            );
        }
        let unchanged = before.clone();
        assert!(matches!(
            verify_after_act(&Expectation::StateChanged, &before, &unchanged),
            VerifyVerdict::Mismatch { .. }
        ));
        assert_eq!(Expectation::parse("text_contains", "  "), None);
        assert_eq!(
            Expectation::parse("state_changed", ""),
            Some(Expectation::StateChanged)
        );
    }

    #[test]
    fn mismatch_demotes_instead_of_repeating_and_last_step_takes_over() {
        let mismatch = VerifyVerdict::Mismatch { detail: "x".into() };
        assert_eq!(
            after_act(LadderStep::BrowserDom, &mismatch),
            AfterAct::Demote(LadderStep::OsAccessibility)
        );
        assert_eq!(
            after_act(LadderStep::ScreenshotZoom, &mismatch),
            AfterAct::Takeover
        );
        assert_eq!(
            after_act(LadderStep::ApiCli, &VerifyVerdict::Verified),
            AfterAct::Continue
        );
    }

    #[test]
    fn snapshot_pruning_keeps_interactive_only_under_cap_with_diff() {
        let elements: Vec<SnapshotElement> = (0..600)
            .map(|i| SnapshotElement {
                id: format!("el-{i}"),
                label: format!("버튼 {i} {}", "설명".repeat(20)),
                interactive: i % 2 == 0,
            })
            .collect();
        let (kept, changed, truncated) =
            prune_snapshot(&elements, &["el-0".to_string()], SNAPSHOT_TOKEN_CAP);
        assert!(kept.iter().all(|e| e.interactive));
        assert!(truncated, "cap must bite on a dense snapshot");
        let used: usize = kept
            .iter()
            .map(|e| estimated_tokens(&e.id) + estimated_tokens(&e.label) + 2)
            .sum();
        assert!(used <= SNAPSHOT_TOKEN_CAP, "{used}");
        assert!(!changed.contains(&"el-0".to_string()));
        assert!(changed.contains(&"el-2".to_string()));
    }

    #[test]
    fn vision_grounding_requires_a_zoom_region_and_an_element_id() {
        let bad = Grounding {
            element_id: "save".into(),
            step: LadderStep::SetOfMarks,
            zoom_region: None,
        };
        assert!(bad.validate().is_err());
        let good = Grounding { zoom_region: Some((10, 10, 200, 120)), ..bad.clone() };
        assert!(good.validate().is_ok());
        let dom = Grounding {
            element_id: "save".into(),
            step: LadderStep::BrowserDom,
            zoom_region: None,
        };
        assert!(dom.validate().is_ok());
        let anonymous = Grounding { element_id: " ".into(), ..dom };
        assert!(anonymous.validate().is_err());
    }

    #[test]
    fn step_stats_record_success_rate_without_counting_takeovers() {
        let mut stats = StepStats::default();
        for _ in 0..8 {
            stats.record(ActionOutcome::VerifiedSuccess, 100, 50);
        }
        stats.record(ActionOutcome::Mismatch, 300, 50);
        stats.record(ActionOutcome::Error, 300, 50);
        stats.record(ActionOutcome::Takeover, 10, 0);
        stats.record(ActionOutcome::UnverifiedSuccess, 100, 50);
        assert_eq!(stats.attempts, 12);
        assert_eq!(stats.unverified, 1);
        let rate = stats.success_rate().unwrap();
        assert!((rate - 9.0 / 11.0).abs() < 1e-9, "{rate}");
        assert!(stats.avg_ms().unwrap() > 0.0);
        assert_eq!(StepStats::default().success_rate(), None);
    }

    #[test]
    fn trajectory_promotes_only_after_repeated_verified_success() {
        let mut trajectory = Trajectory {
            task_key: "browser:example.com:click".into(),
            signatures: vec!["browser_dom:click:저장".into()],
            successes: 1,
            failures: 0,
            agent_cost_tokens: 10_000,
        };
        assert!(!trajectory.promotion_ready());
        trajectory.successes = 2;
        assert!(trajectory.promotion_ready());
        trajectory.failures = 1;
        assert!(!trajectory.promotion_ready(), "2/3 success is not stable");
        trajectory.successes = 8;
        assert!(trajectory.promotion_ready());
        assert_eq!(trajectory.candidate_id(), trajectory.clone().candidate_id());
        let other = Trajectory { task_key: "browser:other:click".into(), ..trajectory.clone() };
        assert_ne!(trajectory.candidate_id(), other.candidate_id());
        assert!(replay_cost_ok(10_000, 1_000));
        assert!(!replay_cost_ok(10_000, 1_001));
        assert!(!replay_cost_ok(0, 0));
    }

    #[test]
    fn long_tasks_require_a_checkpoint_plan_and_report_partial_progress() {
        let empty = CheckpointPlan::default();
        assert!(empty.validate(true).is_err());
        assert!(empty.validate(false).is_ok());
        let plan = CheckpointPlan {
            checkpoints: vec!["자료 수집".into(), "초안".into(), "검수".into(), "전송".into()],
            takeover_points: vec!["결제".into()],
            handover_condition: "2시간 초과 시 인계".into(),
        };
        assert!(plan.validate(true).is_ok());
        assert_eq!(plan.partial_progress(1), 0.25);
        assert_eq!(plan.partial_progress(99), 1.0);
    }
}
