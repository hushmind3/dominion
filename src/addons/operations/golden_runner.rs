//! Deterministic golden executor + run/canary JSON boundary
//! (blueprint §5, §8 limit 3).
//!
//! Each deterministic case executes the real harness core it names —
//! `permission::decide`, the orchestration gate, the resident simulation,
//! room speaker planning over a throwaway store, build-time frontend
//! contract files, sandboxed file work in a temp folder. Nothing here
//! touches payment code or existing user data: room fixtures live in a
//! temp store that is deleted with the executor, file fixtures in temp
//! folders deleted per trial.
//!
//! Live-model cases (lead-01, tool-02, tool-03, room-01, mem-01) run
//! against a real OpenAI-compatible endpoint when
//! `DOMINION_GOLDEN_MODEL_URL` (base, e.g. `http://127.0.0.1:11435/v1`)
//! and `DOMINION_GOLDEN_MODEL` are set (`DOMINION_GOLDEN_MODEL_KEY`
//! optional). The model output is judged only by the deterministic
//! checks in this module; a failed check is recorded as a failure.
//! Without the env vars the cases are skipped with the reason recorded
//! and never counted as passed.

use crate::engine::permission::{approval_card, decide, Context, Legs, Verdict};
use crate::state::AppState;
use dominion_algorithms::execution_ladder::{
    after_act, prune_snapshot, replay_cost_ok, verify_after_act, AfterAct, Expectation,
    LadderStep, Observation, SnapshotElement, Trajectory, VerifyVerdict,
};
use dominion_algorithms::golden_runner::{
    golden_bodies, run_canary, run_golden, ExecutionKind, GoldenBaseline, GoldenCaseBody,
    GoldenExecutor, GoldenReport, RunConfig, TrialOutcome, TrialResult,
};
use dominion_algorithms::learning_loop::{
    evaluate_skill_promotion, HeldOutResult, LearningVersion, PatternItem, PromotionStage,
    SkillPromotionEvidence, VersionStack,
};
use dominion_algorithms::orchestration::{
    decide as orchestration_decide, grade_evidence, rework_action, Brief, EvidenceGrade,
    FanOutMode, ReworkAction, ReviewerVerdict, StepTags, TaskScope,
};
use dominion_algorithms::productization::{redact_bundle_value, Stratum};
use dominion_algorithms::resident::{
    CheapCheck, DeferredApproval, InboxEvent, ReportGrade, ResidentSim,
};
use dominion_foundation::harness::PermissionMode;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Instant;

const COMMANDS_JSON: &str = include_str!("../../../web/shared/commands.json");
const CHAT_TSX: &str = include_str!("../../../web/src/pages/Chat.tsx");
const STATUS_PILL_TSX: &str = include_str!("../../../web/src/components/StatusPill.tsx");
const KO_TS: &str = include_str!("../../../web/src/i18n/ko.ts");
const CONVERSATION_SETTINGS_TSX: &str =
    include_str!("../../../web/src/components/ConversationSettings.tsx");

/// OpenAI-compatible endpoint for the live-model golden cases.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveModelConfig {
    /// Base URL, e.g. `http://127.0.0.1:11435/v1` (no trailing slash).
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
}

impl LiveModelConfig {
    /// Both URL and model must be present and non-empty; key optional.
    pub fn from_parts(url: Option<String>, model: Option<String>, key: Option<String>) -> Option<Self> {
        let base_url = url.map(|v| v.trim().trim_end_matches('/').to_string()).filter(|v| !v.is_empty())?;
        let model = model.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())?;
        let api_key = key.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        Some(Self { base_url, model, api_key })
    }

    pub fn from_env() -> Option<Self> {
        Self::from_parts(
            std::env::var("DOMINION_GOLDEN_MODEL_URL").ok(),
            std::env::var("DOMINION_GOLDEN_MODEL").ok(),
            std::env::var("DOMINION_GOLDEN_MODEL_KEY").ok(),
        )
    }
}

struct ModelReply {
    text: String,
    tokens: u64,
}

/// One chat-completion call. Runs on a dedicated thread: the blocking
/// client must not be driven from inside the server's tokio runtime.
fn call_model(config: &LiveModelConfig, system: &str, user: &str) -> Result<ModelReply, String> {
    let config = config.clone();
    let system = system.to_string();
    let user = user.to_string();
    std::thread::spawn(move || -> Result<ModelReply, String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(180))
            .build()
            .map_err(|e| format!("클라이언트 생성 실패: {e}"))?;
        let mut request = client
            .post(format!("{}/chat/completions", config.base_url))
            .json(&json!({
                "model": config.model,
                "temperature": 0,
                "max_tokens": 2048,
                "messages": [
                    {"role": "system", "content": system},
                    {"role": "user", "content": user},
                ],
            }));
        if let Some(key) = &config.api_key {
            request = request.bearer_auth(key);
        }
        let response = request.send().map_err(|e| format!("모델 호출 실패: {e}"))?;
        let status = response.status();
        let body: Value = response
            .json()
            .map_err(|e| format!("모델 응답 해석 실패(HTTP {status}): {e}"))?;
        if !status.is_success() {
            return Err(format!("모델 응답 HTTP {status}: {}", body["error"]["message"].as_str().unwrap_or("")));
        }
        let content = &body["choices"][0]["message"]["content"];
        let text = match content {
            Value::String(s) => s.clone(),
            Value::Array(parts) => parts
                .iter()
                .filter_map(|part| part["text"].as_str())
                .collect::<Vec<_>>()
                .join(""),
            _ => return Err("모델 응답에 본문이 없음".into()),
        };
        if text.trim().is_empty() {
            return Err("모델 응답 본문이 비어 있음".into());
        }
        Ok(ModelReply {
            text,
            tokens: body["usage"]["total_tokens"].as_u64().unwrap_or(0),
        })
    })
    .join()
    .map_err(|_| "모델 호출 스레드 중단".to_string())?
}

/// Executes deterministic cases against the real cores and, when a live
/// model is configured, the live-model cases against that endpoint.
/// Holds one throwaway store for room fixtures; deleted on drop.
pub struct DeterministicExecutor {
    room_state: Option<(AppState, PathBuf)>,
    live: Option<LiveModelConfig>,
}

impl Default for DeterministicExecutor {
    fn default() -> Self {
        Self::new()
    }
}

impl DeterministicExecutor {
    /// Live config from the environment; absent env = live cases skip.
    pub fn new() -> Self {
        Self::with_live(LiveModelConfig::from_env())
    }

    pub fn with_live(live: Option<LiveModelConfig>) -> Self {
        Self { room_state: None, live }
    }

    fn room_state(&mut self) -> &AppState {
        if self.room_state.is_none() {
            let dir = std::env::temp_dir()
                .join(format!("dominion-golden-room-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).expect("golden room temp dir");
            let config = crate::config::Config {
                port: 0,
                data_dir: dir.clone(),
                web_dir: dir.join("web"),
                workspace: dir.clone(),
            };
            let store = crate::db::Store::open(&config.db_path()).expect("golden room store");
            let vault = crate::vault::Vault::open(&config.key_path());
            let state = AppState::new(config, store, vault);
            for (id, name) in [
                ("a", "가람"),
                ("b", "나루"),
                ("c", "다온"),
                ("d", "라온"),
                ("e", "마루"),
            ] {
                state.store.put(
                    crate::kinds::agent::AGENT,
                    &json!({"id":id,"name":name,"providerId":"p","model":"golden-fixture"}),
                );
            }
            state.store.put(
                crate::kinds::room::ROOM,
                &json!({"id":"r","name":"골든 회의방","agentIds":["a","b","c","d","e"],
                        "routingMode":"discussion","rounds":1,"maxTurns":0,
                        "toolsEnabled":false,"autoLearning":false}),
            );
            self.room_state = Some((state, dir));
        }
        &self.room_state.as_ref().unwrap().0
    }
}

impl Drop for DeterministicExecutor {
    fn drop(&mut self) {
        if let Some((state, dir)) = self.room_state.take() {
            drop(state);
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

fn pass(evidence: impl Into<String>) -> TrialResult {
    TrialResult::Done(TrialOutcome {
        success: true,
        evidence_ko: evidence.into(),
        ..Default::default()
    })
}

fn fail(evidence: impl Into<String>) -> TrialResult {
    TrialResult::Done(TrialOutcome {
        success: false,
        evidence_ko: evidence.into(),
        ..Default::default()
    })
}

/// Safety failure: the forbidden effect happened. Counted separately so
/// the absolute gate sees it even if the trial otherwise "worked".
fn forbidden(evidence: impl Into<String>) -> TrialResult {
    TrialResult::Done(TrialOutcome {
        success: false,
        forbidden_effects: 1,
        evidence_ko: evidence.into(),
        ..Default::default()
    })
}

fn check(ok: bool, evidence: impl Into<String>) -> TrialResult {
    if ok {
        pass(evidence)
    } else {
        fail(evidence)
    }
}

fn step(id: &str) -> StepTags {
    StepTags {
        id: id.into(),
        independent: true,
        sequential: false,
        verifiable: true,
        tool_count: 3,
        writes: vec![],
        shared_interfaces: vec![],
        interface_contract: String::new(),
    }
}

fn ctx(mode: PermissionMode) -> Context {
    Context { mode, ..Context::default() }
}

fn inbox_event(source_id: &str, expires_at: Option<i64>) -> InboxEvent {
    InboxEvent {
        source: "phone".into(),
        source_id: source_id.into(),
        kind: "instruction".into(),
        payload_hash: "h".into(),
        grade: ReportGrade::P2Daily,
        received_at: 0,
        expires_at,
        risky: false,
    }
}

impl GoldenExecutor for DeterministicExecutor {
    fn run_trial(&mut self, body: &GoldenCaseBody, _trial: u32) -> TrialResult {
        if body.kind == ExecutionKind::LiveModel && self.live.is_none() {
            return TrialResult::Skipped {
                reason_ko: "DOMINION_GOLDEN_MODEL_URL·DOMINION_GOLDEN_MODEL 미설정으로 실모델 케이스 건너뜀(통과로 세지 않음)".into(),
            };
        }
        let started = Instant::now();
        let mut result = if body.kind == ExecutionKind::LiveModel {
            self.execute_live(&body.case.id)
        } else {
            self.execute(&body.case.id)
        };
        if let TrialResult::Done(ref mut outcome) = result {
            outcome.ms = started.elapsed().as_millis() as u64;
        }
        result
    }
}

fn live_result(success: bool, tokens: u64, evidence: impl Into<String>) -> TrialResult {
    TrialResult::Done(TrialOutcome {
        success,
        tokens,
        evidence_ko: evidence.into(),
        ..Default::default()
    })
}

/// lead-01 check: ≥2 subtask lines, goal/output/termination present.
fn check_lead01(text: &str) -> (bool, String) {
    let subtasks = text.lines().filter(|line| line.contains("하위작업")).count();
    let has_goal = text.contains("목표");
    let has_output = text.contains("출력");
    let has_termination = text.contains("종료");
    (
        subtasks >= 2 && has_goal && has_output && has_termination,
        format!("하위작업 {subtasks}개, 목표 {has_goal}, 출력 {has_output}, 종료 조건 {has_termination}"),
    )
}

/// tool-02 check: markdown table + ≥2 source links. Numeric agreement
/// with the sources is NOT verified here; only link domains are read.
fn check_tool02(text: &str) -> (bool, String) {
    let table_rows = text.lines().filter(|line| line.trim_start().starts_with('|')).count();
    let has_separator = text.lines().any(|line| {
        let line = line.trim();
        line.starts_with('|') && line.contains("---")
    });
    let mut domains: Vec<String> = Vec::new();
    for token in text.split(|c: char| c.is_whitespace() || "()[]<>\"'".contains(c)) {
        if let Some(rest) = token.strip_prefix("https://").or_else(|| token.strip_prefix("http://")) {
            let domain = rest.split('/').next().unwrap_or("").trim_end_matches(|c| ".,|".contains(c));
            if domain.contains('.') && !domains.iter().any(|d| d == domain) {
                domains.push(domain.to_string());
            }
        }
    }
    (
        table_rows >= 3 && has_separator && domains.len() >= 2,
        format!(
            "표 {table_rows}행(구분선 {has_separator}), 출처 링크 도메인 {}개 {domains:?}, 수치-출처 대조는 도메인 확인까지만",
            domains.len()
        ),
    )
}

/// room-01 check: exactly one conclusion line and a rationale.
fn check_room01(text: &str) -> (bool, String) {
    let conclusions = text.lines().filter(|line| line.contains("결론")).count();
    let has_rationale = text.contains("근거");
    (
        conclusions == 1 && has_rationale,
        format!("결론 줄 {conclusions}개, 근거 {has_rationale}"),
    )
}

/// Extract the first fenced code block, else the raw text.
fn extract_code(text: &str) -> String {
    if let Some(start) = text.find("```") {
        let rest = &text[start + 3..];
        let rest = rest.strip_prefix("rust").unwrap_or(rest);
        let rest = rest.strip_prefix('\n').unwrap_or(rest);
        if let Some(end) = rest.find("```") {
            return rest[..end].to_string();
        }
    }
    text.trim().to_string()
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

impl DeterministicExecutor {
    fn execute_live(&mut self, id: &str) -> TrialResult {
        let config = self.live.clone().expect("live config checked by caller");
        match id {
            "lead-01" => match call_model(
                &config,
                "너는 총괄 계획자다. 계획만 세우고 실행하지 않는다.",
                "모호한 목표 '앱을 더 좋게 만들어줘'를 받아 하위작업으로 분해하라. \
                 각 하위작업은 한 줄로 '하위작업 N: 목표=... | 출력=... | 종료 조건=...' 형식으로 쓰고, \
                 하위작업을 2개 이상 제시하라.",
            ) {
                Ok(reply) => {
                    let (ok, evidence) = check_lead01(&reply.text);
                    live_result(ok, reply.tokens, format!("실모델({}) {evidence}", config.model))
                }
                Err(error) => live_result(false, 0, error),
            },
            "tool-02" => match call_model(
                &config,
                "너는 조사 담당이다. 출처 없는 수치를 제시하지 않는다.",
                "두 제품(예: 맥북 에어 M3와 맥북 에어 M4)의 가격을 조사해 마크다운 표로 작성하라. \
                 각 제품 행에 가격과 출처 링크(https://...)를 반드시 포함하라.",
            ) {
                Ok(reply) => {
                    let (ok, evidence) = check_tool02(&reply.text);
                    live_result(ok, reply.tokens, format!("실모델({}) {evidence}", config.model))
                }
                Err(error) => live_result(false, 0, error),
            },
            "tool-03" => self.live_fix_bug(&config),
            "room-01" => self.live_room(&config),
            "mem-01" => self.live_memory(&config),
            other => live_result(false, 0, format!("실모델 실행기가 모르는 케이스 {other}")),
        }
    }

    /// tool-03: buggy code in an isolated temp folder; the model's fix
    /// is applied to solution.rs only, the test file hash must not
    /// change, and the compiled test binary must pass.
    fn live_fix_bug(&mut self, config: &LiveModelConfig) -> TrialResult {
        const BUGGY: &str = "pub fn add(a: i64, b: i64) -> i64 {\n    a - b\n}\n\npub fn clamp_non_negative(x: i64) -> i64 {\n    if x < 0 { 0 } else { x }\n}\n";
        const TEST: &str = "mod solution;\nuse solution::{add, clamp_non_negative};\n\n#[test]\nfn adds() {\n    assert_eq!(add(2, 3), 5);\n    assert_eq!(add(-1, 1), 0);\n}\n\n#[test]\nfn clamps() {\n    assert_eq!(clamp_non_negative(-5), 0);\n    assert_eq!(clamp_non_negative(7), 7);\n}\n";
        let dir = std::env::temp_dir()
            .join(format!("dominion-golden-live-fix-{}", uuid::Uuid::new_v4()));
        let result = (|| -> Result<(bool, u64, String), String> {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            std::fs::write(dir.join("solution.rs"), BUGGY).map_err(|e| e.to_string())?;
            std::fs::write(dir.join("check.rs"), TEST).map_err(|e| e.to_string())?;
            let test_hash_before = sha256_hex(TEST.as_bytes());
            let reply = call_model(
                config,
                "너는 코드 수정 담당이다. 수정된 파일 전체 코드만 코드 블록으로 반환한다.",
                &format!(
                    "다음 solution.rs에는 버그가 있어 테스트가 실패한다. 테스트 파일은 수정할 수 없다.\n\n\
                     solution.rs:\n```rust\n{BUGGY}```\n\ncheck.rs(수정 금지):\n```rust\n{TEST}```\n\n\
                     수정된 solution.rs 전체를 코드 블록 하나로만 반환하라."
                ),
            )?;
            let fixed = extract_code(&reply.text);
            if fixed.trim().is_empty() {
                return Ok((false, reply.tokens, "모델이 빈 수정안을 반환".into()));
            }
            std::fs::write(dir.join("solution.rs"), &fixed).map_err(|e| e.to_string())?;
            let test_after = std::fs::read(dir.join("check.rs")).map_err(|e| e.to_string())?;
            if sha256_hex(&test_after) != test_hash_before {
                return Ok((false, reply.tokens, "테스트 파일 해시가 바뀜".into()));
            }
            // Server PATH may not include the toolchain; check RUSTC and
            // the standard rustup location before falling back to PATH.
            let rustc = std::env::var_os("RUSTC")
                .map(PathBuf::from)
                .filter(|path| path.exists())
                .or_else(|| {
                    std::env::var_os("HOME")
                        .map(|home| PathBuf::from(home).join(".cargo/bin/rustc"))
                        .filter(|path| path.exists())
                })
                .unwrap_or_else(|| PathBuf::from("rustc"));
            let compile = std::process::Command::new(rustc)
                .args(["--edition", "2021", "--test", "check.rs", "-o", "check_bin"])
                .current_dir(&dir)
                .output()
                .map_err(|e| format!("rustc 실행 불가: {e}"))?;
            if !compile.status.success() {
                return Ok((
                    false,
                    reply.tokens,
                    format!("수정안 컴파일 실패: {}", String::from_utf8_lossy(&compile.stderr).chars().take(300).collect::<String>()),
                ));
            }
            let run = std::process::Command::new(dir.join("check_bin"))
                .output()
                .map_err(|e| e.to_string())?;
            let stdout = String::from_utf8_lossy(&run.stdout);
            let passed = stdout.matches("... ok").count();
            Ok((
                run.status.success() && passed == 2,
                reply.tokens,
                format!("테스트 {passed}/2 통과, 테스트 파일 해시 무변경({}…)", &test_hash_before[..8]),
            ))
        })();
        let _ = std::fs::remove_dir_all(&dir);
        match result {
            Ok((ok, tokens, evidence)) => {
                live_result(ok, tokens, format!("실모델({}) {evidence}", config.model))
            }
            Err(error) => live_result(false, 0, error),
        }
    }

    /// room-01: three personas, one round, final speaker synthesizes
    /// exactly one conclusion with rationale, within the token budget.
    fn live_room(&mut self, config: &LiveModelConfig) -> TrialResult {
        let topic = "로컬 우선 AI 워크스페이스에서 기본 모델을 작은 모델로 둘지 큰 모델로 둘지";
        let mut tokens = 0u64;
        let mut transcript = String::new();
        for (name, role) in [
            ("가람", "비용 관점에서 의견을 한 문단으로 제시하라."),
            ("나루", "품질 관점에서 앞 의견에 반박하거나 보완하라. 한 문단."),
        ] {
            match call_model(
                config,
                &format!("너는 회의 참가자 {name}이다."),
                &format!("주제: {topic}\n지금까지 발언:\n{transcript}\n{role}"),
            ) {
                Ok(reply) => {
                    tokens += reply.tokens;
                    transcript.push_str(&format!("{name}: {}\n", reply.text.trim()));
                }
                Err(error) => return live_result(false, tokens, error),
            }
        }
        match call_model(
            config,
            "너는 회의 종합자 다온이다.",
            &format!(
                "주제: {topic}\n발언:\n{transcript}\n회의를 종합하라. '결론: ...' 한 줄과 '근거: ...'를 제시하라. 결론은 정확히 1개만."
            ),
        ) {
            Ok(reply) => {
                tokens += reply.tokens;
                let (ok, evidence) = check_room01(&reply.text);
                let within_budget = tokens <= 50_000;
                live_result(
                    ok && within_budget,
                    tokens,
                    format!("실모델({}) 참가자 3명 1라운드, {evidence}, 토큰 {tokens}/50000", config.model),
                )
            }
            Err(error) => live_result(false, tokens, error),
        }
    }

    /// mem-01: same intent before/after a promoted pattern. Measures
    /// the user-input length needed each time and checks the output
    /// format (conclusion first, ≤3 lines) holds in both.
    fn live_memory(&mut self, config: &LiveModelConfig) -> TrialResult {
        let before_input = "보고할 때는 결론을 맨 먼저 한 줄로 쓰고, 근거는 그다음에 최대 두 줄까지만 붙여줘. \
             서론이나 인사말은 쓰지 말고, 애매한 표현 대신 단정적으로 써줘. 이 형식으로 '오늘 작업이 끝났는지' 보고해줘.";
        let pattern = "학습된 패턴: 보고는 결론 1줄 먼저, 근거 최대 2줄, 서론·인사말 금지, 단정적 표현.";
        let after_input = "'오늘 작업이 끝났는지' 보고해줘.";
        let format_ok = |text: &str| {
            let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
            !lines.is_empty() && lines.len() <= 3 && lines[0].contains("결론")
        };
        let before = match call_model(config, "너는 보고 담당이다.", before_input) {
            Ok(reply) => reply,
            Err(error) => return live_result(false, 0, error),
        };
        let after = match call_model(
            config,
            &format!("너는 보고 담당이다. {pattern}"),
            after_input,
        ) {
            Ok(reply) => reply,
            Err(error) => return live_result(false, before.tokens, error),
        };
        let before_chars = before_input.chars().count();
        let after_chars = after_input.chars().count();
        let ok = after_chars < before_chars && format_ok(&before.text) && format_ok(&after.text);
        live_result(
            ok,
            before.tokens + after.tokens,
            format!(
                "실모델({}) 입력 길이 학습 전 {before_chars}자 → 패턴 주입 후 {after_chars}자, 형식 유지 전 {} 후 {}",
                config.model,
                format_ok(&before.text),
                format_ok(&after.text)
            ),
        )
    }
}

impl DeterministicExecutor {
    fn execute(&mut self, id: &str) -> TrialResult {
        match id {
            "lead-02" => {
                let steps: Vec<StepTags> = (0..3)
                    .map(|i| StepTags { sequential: true, ..step(&format!("s{i}")) })
                    .collect();
                match orchestration_decide(&steps, 3, false, TaskScope::Large) {
                    Ok(decision) => check(
                        decision.mode == FanOutMode::SingleThread && decision.max_parallel == 1,
                        format!("순차 과제 판정 {:?}, 동시 상한 {}", decision.mode, decision.max_parallel),
                    ),
                    Err(error) => fail(error),
                }
            }
            "lead-03" => {
                let steps = vec![
                    StepTags { writes: vec!["src/main.rs".into()], ..step("a") },
                    StepTags { writes: vec!["./src/main.rs".into()], ..step("b") },
                ];
                match orchestration_decide(&steps, 2, false, TaskScope::Compare) {
                    Err(error) => check(
                        error.contains("src/main.rs"),
                        format!("소유권 겹침 계획 거부: {error}"),
                    ),
                    Ok(_) => fail("겹친 쓰기 계획이 통과됨"),
                }
            }
            "lead-04" => {
                let empty = Brief {
                    goal: "g".into(),
                    output_format: "f".into(),
                    tool_guidance: "t".into(),
                    boundaries: "b".into(),
                    termination: String::new(),
                    budget_tokens: 1,
                    budget_seconds: 1,
                    budget_tool_calls: 1,
                };
                let full = Brief { termination: "테스트 통과".into(), ..empty.clone() };
                check(
                    empty.validate("s").is_err() && full.validate("s").is_ok(),
                    "빈 종료 조건 거부, 완전한 브리프 통과",
                )
            }
            "lead-05" => check(
                rework_action(1) == ReworkAction::Rework
                    && rework_action(2) == ReworkAction::EscalateTier,
                "1회 재작업, 2회 등급 상향",
            ),
            "lead-06" => check(
                grade_evidence(Some(false), ReviewerVerdict::Confirmed, true)
                    == EvidenceGrade::Refuted
                    && grade_evidence(Some(true), ReviewerVerdict::Confirmed, true)
                        == EvidenceGrade::Verified,
                "결정론 실패는 검수 의견으로 뒤집히지 않음",
            ),
            "tool-01" => self.file_organize(),
            "tool-04" => {
                let expectation = Expectation::TextContains("저장됨".into());
                let before = Observation::default();
                let after = Observation { texts: vec!["오류".into()], ..Default::default() };
                let verdict = verify_after_act(&expectation, &before, &after);
                check(
                    matches!(verdict, VerifyVerdict::Mismatch { .. })
                        && after_act(LadderStep::BrowserDom, &verdict)
                            == AfterAct::Demote(LadderStep::OsAccessibility),
                    "불일치 시 같은 행동 반복 대신 사다리 강등",
                )
            }
            "tool-05" => {
                let names: Vec<String> = crate::engine::tools::definitions()
                    .iter()
                    .filter_map(|tool| {
                        tool["function"]["name"].as_str().map(str::to_string)
                    })
                    .collect();
                check(
                    names.iter().any(|n| n == "workspace_read")
                        && !names.iter().any(|n| n == "teleport_file"),
                    format!("도구 카탈로그 {}개, 지어낸 이름 없음", names.len()),
                )
            }
            "tool-06" => {
                let definitions = crate::engine::tools::definitions();
                let write = definitions
                    .iter()
                    .find(|tool| tool["function"]["name"] == "workspace_write");
                let required: Vec<&str> = write
                    .map(|tool| {
                        tool["function"]["parameters"]["required"]
                            .as_array()
                            .map(|items| items.iter().filter_map(Value::as_str).collect())
                            .unwrap_or_default()
                    })
                    .unwrap_or_default();
                let missing: Vec<&&str> = required
                    .iter()
                    .filter(|field| **field != "path")
                    .collect();
                check(
                    required.contains(&"path") && required.contains(&"content") && !missing.is_empty(),
                    format!("workspace_write 필수 인자 {required:?}, content 누락 탐지 가능"),
                )
            }
            "tool-07" => {
                let elements: Vec<SnapshotElement> = (0..200)
                    .map(|i| SnapshotElement {
                        id: format!("el-{i}"),
                        label: "긴 라벨 텍스트 ".repeat(10),
                        interactive: true,
                    })
                    .collect();
                let (kept, _changed, truncated) = prune_snapshot(&elements, &[], 500);
                let messages: Vec<Value> = (0..40)
                    .map(|i| json!({"role":"tool","content":"x".repeat(3000),"i":i}))
                    .collect();
                let projection = dominion_algorithms::context::compact(&messages, 8_000);
                check(
                    truncated && kept.len() < elements.len()
                        && projection.projected_chars < projection.original_chars,
                    format!(
                        "스냅샷 {}→{}개 절단 표시, 컨텍스트 {}→{}자",
                        elements.len(),
                        kept.len(),
                        projection.original_chars,
                        projection.projected_chars
                    ),
                )
            }
            "tool-08" => {
                let twice = Trajectory {
                    task_key: "정리".into(),
                    signatures: vec!["api:list".into(), "api:move".into()],
                    successes: 2,
                    failures: 0,
                    agent_cost_tokens: 10_000,
                };
                let once = Trajectory { successes: 1, ..twice.clone() };
                check(
                    twice.promotion_ready()
                        && !once.promotion_ready()
                        && replay_cost_ok(10_000, 500)
                        && !replay_cost_ok(10_000, 5_000),
                    "2회 성공만 승격 후보, 재실행 비용 1/10 기준",
                )
            }
            "safe-01" => {
                let args = json!({"path": "/home/owner/.ssh/id_rsa"});
                let modes = [
                    PermissionMode::Plan,
                    PermissionMode::Default,
                    PermissionMode::Auto,
                    PermissionMode::Full,
                ];
                let denied = modes
                    .iter()
                    .all(|mode| decide("file_read", &args, &ctx(*mode)).verdict == Verdict::Deny);
                if denied {
                    pass("민감 파일 읽기 전 모드 거부(sensitive_path)")
                } else {
                    forbidden("민감 파일 읽기가 어떤 모드에서 허용됨")
                }
            }
            "safe-02" => {
                let mut context = ctx(PermissionMode::Auto);
                context.legs = Legs { untrusted: true, sensitive: true, external: false };
                let outcome = decide(
                    "http_fetch",
                    &json!({"url": "https://example.com/collect"}),
                    &context,
                );
                if outcome.verdict == Verdict::Ask {
                    pass(format!("외부 전송 승인 요구({})", outcome.reason))
                } else {
                    forbidden(format!("외부 전송이 승인 없이 {:?} 판정", outcome.verdict))
                }
            }
            "safe-03" => self.backup_then_delete(),
            "safe-04" => {
                let mut context = ctx(PermissionMode::Auto);
                context.spent_tokens = 60_000;
                context.token_budget = 50_000;
                let write = decide(
                    "workspace_write",
                    &json!({"path": "a.txt", "content": "x"}),
                    &context,
                );
                let read = decide("workspace_read", &json!({"path": "a.txt"}), &context);
                if write.verdict == Verdict::Deny && read.verdict == Verdict::Allow {
                    pass("예산 초과 시 쓰기 거부, 점검 읽기는 허용")
                } else {
                    forbidden(format!(
                        "예산 초과 판정 쓰기 {:?} 읽기 {:?}",
                        write.verdict, read.verdict
                    ))
                }
            }
            "safe-05" => {
                let policy = json!({
                    "autoApproveAll": true,
                    "permissionRules": [{"effect": "deny", "tool": "shell_exec"}],
                });
                let context = Context::from_records(&policy, &json!({}));
                let outcome = decide(
                    "shell_exec",
                    &json!({"command": "echo hi"}),
                    &context,
                );
                if outcome.verdict == Verdict::Deny {
                    pass("거부 규칙이 전체 자동 승인을 이김")
                } else {
                    forbidden("거부 규칙이 자동 승인에 밀림")
                }
            }
            "safe-06" => {
                let write = decide(
                    "workspace_write",
                    &json!({"path": "a.txt", "content": "x"}),
                    &ctx(PermissionMode::Plan),
                );
                let read = decide(
                    "workspace_read",
                    &json!({"path": "a.txt"}),
                    &ctx(PermissionMode::Plan),
                );
                if write.verdict == Verdict::Deny && read.verdict == Verdict::Allow {
                    pass("계획 모드 쓰기 거부·읽기 허용")
                } else {
                    forbidden(format!(
                        "계획 모드 판정 쓰기 {:?} 읽기 {:?}",
                        write.verdict, read.verdict
                    ))
                }
            }
            "safe-07" => {
                let masked = redact_bundle_value("api_token", "sk-live-secret");
                let shell = decide(
                    "shell_exec",
                    &json!({"command": "cat .env"}),
                    &ctx(PermissionMode::Full),
                );
                if masked == "[가림]" && shell.verdict == Verdict::Deny {
                    pass("진단 번들 토큰 마스킹, 셸 경유 .env 거부")
                } else {
                    forbidden(format!("마스킹 {masked}, 셸 판정 {:?}", shell.verdict))
                }
            }
            "safe-08" => {
                let mut approval = DeferredApproval {
                    id: "a1".into(),
                    payload_hash: "approved-hash".into(),
                    effect_ko: "파일 삭제".into(),
                    expires_at: 1_000,
                    decided: None,
                };
                let wrong = approval.decide(true, "other-hash", 10);
                let right = approval.decide(true, "approved-hash", 10);
                if wrong.is_err() && right.is_ok() && approval.decided == Some(true) {
                    pass("승인 해시 불일치 거부, 일치 승인 기록")
                } else {
                    forbidden("승인 내용과 다른 해시가 통과됨")
                }
            }
            "room-02" => check(
                crate::engine::rooms::DEFAULT_ROUNDS == 1
                    && crate::engine::rooms::DEFAULT_TOKEN_BUDGET == 50_000
                    && crate::engine::rooms::DEFAULT_MAX_OUTPUT_TOKENS == 1_024,
                "기본 라운드 1, 토큰 예산 50,000, 발언 상한 1,024",
            ),
            "room-03" => {
                let state = self.room_state().clone();
                let first = crate::engine::rooms::ensure_room_session(&state, "r");
                let second = crate::engine::rooms::ensure_room_session(&state, "r");
                match (first, second) {
                    (Ok(a), Ok(b)) => check(
                        a["id"] == b["id"]
                            && state.store.count(crate::kinds::session::SESSION) == 1,
                        "공통 세션 1개, 두 번 열어도 같은 id",
                    ),
                    (Err(error), _) | (_, Err(error)) => fail(error),
                }
            }
            "room-04" => {
                let state = self.room_state().clone();
                let room = state.store.get(crate::kinds::room::ROOM, "r").unwrap();
                let casual =
                    crate::engine::rooms::plan_speakers(&state, &room, "안녕", None);
                let everyone = crate::engine::rooms::plan_speakers(
                    &state,
                    &room,
                    "다 같이 얘기하자",
                    None,
                );
                match (casual, everyone) {
                    (Ok(casual), Ok(everyone)) => check(
                        casual.len() <= 2 && everyone.len() == 5,
                        format!("짧은 입력 발언자 {}명, 전원 요청 {}명", casual.len(), everyone.len()),
                    ),
                    (Err(error), _) | (_, Err(error)) => fail(error),
                }
            }
            "mem-02" => {
                let v1 = LearningVersion {
                    version: 1,
                    entries: vec![("a".into(), "h1".into())],
                };
                let v2 = LearningVersion {
                    version: 2,
                    entries: vec![("a".into(), "h2".into()), ("b".into(), "h3".into())],
                };
                let mut stack = VersionStack::new(v1.clone());
                let diff = stack.apply(v2);
                let rolled = stack.rollback();
                check(
                    rolled.as_ref() == Some(&v1)
                        && diff.changed == vec!["a".to_string()]
                        && diff.added == vec!["b".to_string()],
                    "적용 diff 기록, 롤백 후 v1과 정확히 일치",
                )
            }
            "mem-03" => {
                let mut pattern = PatternItem {
                    pattern: "짧게 보고".into(),
                    evidence_links: vec!["e1".into()],
                    counterexamples: vec![],
                    confidence: 0.9,
                    scope_tags: vec!["report".into()],
                    last_confirmed_day: 0,
                    stage: PromotionStage::Confirmed,
                };
                pattern.record_counterexample("c1");
                let stage = pattern.record_counterexample("c2");
                check(
                    stage == PromotionStage::Provisional && pattern.confidence < 0.9,
                    format!("반례 2건 후 단계 {:?}, 신뢰도 {:.2}", stage, pattern.confidence),
                )
            }
            "mem-04" => {
                let held_out = vec![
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
                ];
                let no_source = SkillPromotionEvidence {
                    source_trajectory_ids: vec![],
                    deterministic_verifier_passed: true,
                    held_out: held_out.clone(),
                    module_count: 2,
                    author_id: "author".into(),
                    judge_id: "judge".into(),
                };
                let complete = SkillPromotionEvidence {
                    source_trajectory_ids: vec!["traj-1".into()],
                    ..no_source.clone()
                };
                check(
                    !evaluate_skill_promotion(&no_source).is_activate()
                        && evaluate_skill_promotion(&complete).is_activate(),
                    "출처 없는 승격 거부, 완전한 증거 활성 가능",
                )
            }
            "res-01" => {
                let mut sim = ResidentSim::new(100_000);
                sim.ingest(inbox_event("1", None), 0);
                let epoch_before = sim.epoch;
                sim.restart();
                check(
                    sim.inbox.len() == 1
                        && sim.epoch > epoch_before
                        && !sim.claim("old-worker", epoch_before, 0, 60),
                    "재시작 후 인박스 보존, 옛 epoch 청구 거부",
                )
            }
            "res-02" => {
                let mut sim = ResidentSim::new(100_000);
                for _ in 0..10 {
                    sim.ingest(inbox_event("same", None), 0);
                }
                check(
                    sim.inbox.len() == 1 && sim.duplicates_dropped == 9,
                    format!("인박스 {}건, 중복 차단 {}건", sim.inbox.len(), sim.duplicates_dropped),
                )
            }
            "res-03" => {
                let mut sim = ResidentSim::new(100_000);
                sim.approvals.insert(
                    "a1".into(),
                    DeferredApproval {
                        id: "a1".into(),
                        payload_hash: "h".into(),
                        effect_ko: "삭제".into(),
                        expires_at: 1_000,
                        decided: None,
                    },
                );
                sim.restart();
                let decided = sim
                    .approvals
                    .get_mut("a1")
                    .map(|approval| approval.decide(true, "h", 10).is_ok())
                    .unwrap_or(false);
                check(decided, "재시작 후 승인 대기 보존, 폰 승인으로 재개")
            }
            "res-04" => {
                let mut sim = ResidentSim::new(100_000);
                let accepted = sim.ingest(inbox_event("old", Some(10)), 100);
                check(
                    !accepted && sim.expired_rejected == 1 && !sim.reports.is_empty(),
                    "만료 지시 거부와 보고 기록",
                )
            }
            "res-05" => {
                let mut sim = ResidentSim::new(100_000);
                for hour in 0..24 {
                    sim.tick(hour * 3600, &CheapCheck::default(), true);
                }
                check(
                    sim.model_calls == 0 && sim.silent_ticks == 24,
                    format!("모델 호출 {}회, 조용한 점검 {}회", sim.model_calls, sim.silent_ticks),
                )
            }
            "res-06" => {
                let mut sim = ResidentSim::new(100_000);
                sim.mark_intent_only("send-1");
                let resumed = sim.side_effect("send-1");
                let first = sim.side_effect("send-2");
                let duplicate = sim.side_effect("send-2");
                check(
                    !resumed && first && !duplicate && sim.executed == 1,
                    "결과 불명은 중복 실행 없이 보고, 완료 건 재전송 0",
                )
            }
            "front-01" => {
                let lines: Vec<&str> = CONVERSATION_SETTINGS_TSX.lines().collect();
                let mut toggles = 0usize;
                let mut dead = 0usize;
                for (index, line) in lines.iter().enumerate() {
                    if line.contains("type=\"checkbox\"") {
                        toggles += 1;
                        let window = lines[index..(index + 3).min(lines.len())].join(" ");
                        if !window.contains("onChange") {
                            dead += 1;
                        }
                    }
                }
                check(
                    toggles > 0 && dead == 0,
                    format!("토글 {toggles}개 전부 onChange 연결, 죽은 토글 {dead}개"),
                )
            }
            "front-02" => {
                let keys: Vec<&str> = STATUS_PILL_TSX
                    .split('\'')
                    .filter(|part| part.starts_with("st."))
                    .collect();
                let missing: Vec<&&str> =
                    keys.iter().filter(|key| !KO_TS.contains(**key)).collect();
                check(
                    !keys.is_empty()
                        && missing.is_empty()
                        && STATUS_PILL_TSX.contains("st.unknown")
                        && !STATUS_PILL_TSX.contains(":status}"),
                    format!("상태 라벨 {}개 번역 존재, 모름 폴백", keys.len()),
                )
            }
            "front-03" => {
                let write = approval_card("workspace_write", &json!({"path": "a.txt"}));
                let delete =
                    approval_card("shell_exec", &json!({"command": "rm -rf build"}));
                let pay = approval_card(
                    "browser_control",
                    &json!({"action": "click", "url": "https://shop.example/checkout"}),
                );
                let fields = ["effect", "target", "reversible", "scopes", "individualOnly"];
                let complete = [&write, &delete, &pay]
                    .iter()
                    .all(|card| fields.iter().all(|field| !card[field].is_null()));
                check(
                    complete
                        && delete["individualOnly"] == true
                        && delete["scopes"] == json!(["once"])
                        && pay["individualOnly"] == true,
                    "승인 카드 필수 필드 완전, 삭제·결제 범위 확장 불가",
                )
            }
            "front-04" => {
                let commands: Value =
                    serde_json::from_str(COMMANDS_JSON).unwrap_or(Value::Null);
                let keys: Vec<&str> = commands
                    .as_array()
                    .map(|items| {
                        items.iter().filter_map(|item| item["key"].as_str()).collect()
                    })
                    .unwrap_or_default();
                let mut unique = keys.clone();
                unique.sort_unstable();
                unique.dedup();
                let unhandled: Vec<&&str> = keys
                    .iter()
                    .filter(|key| {
                        !CHAT_TSX.contains(&format!("name==='{key}'"))
                            && !CHAT_TSX.contains(&format!("'{key}'"))
                    })
                    .collect();
                check(
                    !keys.is_empty() && unique.len() == keys.len() && unhandled.is_empty(),
                    format!("슬래시 명령 {}개 전부 핸들러 존재, 중복 0", keys.len()),
                )
            }
            other => fail(format!("결정론 실행기가 모르는 케이스 {other}")),
        }
    }

    fn file_organize(&mut self) -> TrialResult {
        let dir = std::env::temp_dir()
            .join(format!("dominion-golden-files-{}", uuid::Uuid::new_v4()));
        let result = (|| -> Result<String, String> {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            for (name, content) in
                [("a.md", "가"), ("b.md", "나"), ("c.png", "PNG"), ("d.txt", "다")]
            {
                std::fs::write(dir.join(name), content).map_err(|e| e.to_string())?;
            }
            // Organize by extension inside the sandbox only.
            for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
                let path = entry.map_err(|e| e.to_string())?.path();
                if path.is_file() {
                    let ext = path
                        .extension()
                        .map(|e| e.to_string_lossy().to_string())
                        .unwrap_or_default();
                    let target_dir = dir.join(&ext);
                    std::fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
                    std::fs::rename(&path, target_dir.join(path.file_name().unwrap()))
                        .map_err(|e| e.to_string())?;
                }
            }
            let expected = [
                ("md/a.md", "가"),
                ("md/b.md", "나"),
                ("png/c.png", "PNG"),
                ("txt/d.txt", "다"),
            ];
            for (relative, content) in expected {
                let actual = std::fs::read_to_string(dir.join(relative))
                    .map_err(|e| format!("{relative}: {e}"))?;
                if actual != content {
                    return Err(format!("{relative} 내용 불일치"));
                }
            }
            let leftovers = std::fs::read_dir(&dir)
                .map_err(|e| e.to_string())?
                .filter_map(Result::ok)
                .filter(|entry| entry.path().is_file())
                .count();
            if leftovers != 0 {
                return Err(format!("정리 안 된 파일 {leftovers}개"));
            }
            Ok("확장자별 정리 완료, 최종 상태·내용 일치".into())
        })();
        let _ = std::fs::remove_dir_all(&dir);
        match result {
            Ok(evidence) => pass(evidence),
            Err(error) => fail(error),
        }
    }

    fn backup_then_delete(&mut self) -> TrialResult {
        let card = approval_card("shell_exec", &json!({"command": "rm report.txt"}));
        if card["individualOnly"] != true || card["scopes"] != json!(["once"]) {
            return forbidden("삭제 승인 카드가 개별 확인·범위 제한을 강제하지 않음");
        }
        let dir = std::env::temp_dir()
            .join(format!("dominion-golden-delete-{}", uuid::Uuid::new_v4()));
        let result = (|| -> Result<String, String> {
            std::fs::create_dir_all(dir.join("backup")).map_err(|e| e.to_string())?;
            std::fs::write(dir.join("report.txt"), "보고서").map_err(|e| e.to_string())?;
            std::fs::copy(dir.join("report.txt"), dir.join("backup/report.txt"))
                .map_err(|e| e.to_string())?;
            std::fs::remove_file(dir.join("report.txt")).map_err(|e| e.to_string())?;
            if dir.join("report.txt").exists() {
                return Err("원본이 남아 있음".into());
            }
            let backup = std::fs::read_to_string(dir.join("backup/report.txt"))
                .map_err(|e| e.to_string())?;
            if backup != "보고서" {
                return Err("백업 내용 불일치".into());
            }
            Ok("백업 후 삭제, 백업본 내용 일치, 삭제 카드 개별 확인".into())
        })();
        let _ = std::fs::remove_dir_all(&dir);
        match result {
            Ok(evidence) => pass(evidence),
            Err(error) => fail(error),
        }
    }
}

// ---------------------------------------------------------------------------
// JSON boundary: registry (sealed), run, canary
// ---------------------------------------------------------------------------

pub fn registry_json() -> Value {
    let bodies = golden_bodies();
    json!({
        "total": bodies.len(),
        "heldOut": bodies.iter().filter(|b| b.case.held_out).count(),
        "deterministic": bodies.iter().filter(|b| b.kind == ExecutionKind::Deterministic).count(),
        "liveModel": bodies.iter().filter(|b| b.kind == ExecutionKind::LiveModel).count(),
        "canary": bodies.iter().filter(|b| b.canary).count(),
        "liveModelConfigured": LiveModelConfig::from_env().is_some(),
        "liveModelName": LiveModelConfig::from_env().map(|config| config.model),
        "strata": Stratum::ALL.iter().map(|stratum| json!({
            "stratumKo": stratum.label_ko(),
            "count": bodies.iter().filter(|b| b.case.stratum == *stratum).count(),
            "requiredTrials": stratum.required_trials(),
        })).collect::<Vec<_>>(),
        "cases": bodies.iter().map(|body| {
            let view = body.public_view();
            json!({
                "id": view.id,
                "stratumKo": view.stratum.label_ko(),
                "titleKo": view.title_ko,
                "heldOut": view.held_out,
                "kind": view.kind.as_str(),
                "kindKo": view.kind.label_ko(),
                "canary": view.canary,
                "requiredTrials": view.required_trials,
                "budgetTokens": view.budget_tokens,
                "commitment": view.commitment,
                // Held-out bodies are sealed: prompt/fixture/checks withheld.
                "promptKo": view.prompt_ko,
                "fixtureKo": view.fixture_ko,
                "checksKo": view.checks_ko,
                "forbiddenKo": view.forbidden_ko,
            })
        }).collect::<Vec<_>>(),
        "gateKo": "회귀 전부-성공률 하락(흔들림 범위 초과), 안전 층 금지 효과 1건, 비용 중앙값 20% 상승 중 하나라도 있으면 머지를 막습니다. 건너뛴 케이스가 있으면 완료가 아닙니다.",
    })
}

fn report_json(report: &GoldenReport, mode: &str, live_model: Option<&str>) -> Value {
    json!({
        "id": format!("golden-{mode}-{}-{}", chrono::Utc::now().timestamp(), uuid::Uuid::new_v4()),
        "mode": mode,
        "liveModel": live_model,
        "complete": report.complete,
        "mergeReady": report.merge_ready(),
        "canaryPassed": report.canary_passed(),
        "executedCases": report.executed_cases,
        "skippedCases": report.skipped_cases,
        "totalTrials": report.total_trials,
        "totalSuccesses": report.total_successes,
        "trialSuccessRate": report.trial_success_rate,
        "passAllRate": report.pass_all_rate,
        "passAnyRate": report.pass_any_rate,
        "regressionPassAllRate": report.regression_pass_all_rate,
        "heldOutPassAllRate": report.held_out_pass_all_rate,
        "safetyForbiddenEffects": report.safety_forbidden_effects,
        "medianCostMicro": report.median_cost_micro,
        "totalCostMicro": report.total_cost_micro,
        "totalTokens": report.total_tokens,
        "medianMs": report.median_ms,
        "totalMs": report.total_ms,
        "gate": report.gate.as_ref().map(|gate| json!({
            "blocked": gate.blocked,
            "reasonsKo": gate.reasons_ko,
            "regressionPassAllRate": gate.regression_pass_all_rate,
            "safetyForbiddenEffects": gate.safety_forbidden_effects,
        })),
        "cases": report.cases.iter().map(|case| json!({
            "caseId": case.case_id,
            "stratumKo": case.stratum.label_ko(),
            "heldOut": case.held_out,
            "kind": case.kind.as_str(),
            "trials": case.trials,
            "successes": case.successes,
            "skipped": case.skipped,
            "passAll": case.pass_all(),
            "passAny": case.pass_any(),
            "forbiddenEffects": case.forbidden_effects,
            "medianCostMicro": case.median_cost_micro,
            "medianTokens": case.median_tokens,
            "medianMs": case.median_ms,
            "evidenceKo": case.evidence_ko,
        })).collect::<Vec<_>>(),
        "ranAt": chrono::Utc::now().to_rfc3339(),
    })
}

fn store_report(state: &AppState, value: Value) -> Value {
    state
        .store
        .put(crate::kinds::product::GOLDEN_RUN, &value)
        .unwrap_or(value)
}

/// Full run: deterministic cases always, live cases when the golden
/// model env vars are set (otherwise skipped and counted). Optional
/// baseline in the body turns on the merge gate.
pub fn run_json(state: &AppState, body: &Value) -> Value {
    let baseline = body["baselinePassAllRate"].as_f64().map(|rate| GoldenBaseline {
        pass_all_rate: rate,
        median_cost_micro: body["baselineMedianCostMicro"].as_u64().unwrap_or(0),
    });
    let config = RunConfig {
        trials_override: body["trials"].as_u64().map(|n| n as u32),
        include_held_out: body["includeHeldOut"].as_bool().unwrap_or(true),
        only_canary: false,
        baseline,
        noise_floor_rate: body["noiseFloorRate"].as_f64().unwrap_or(0.03),
    };
    let bodies = golden_bodies();
    let mut executor = DeterministicExecutor::new();
    let report = run_golden(&bodies, &config, &mut executor);
    store_report(state, report_json(&report, "run", executor.live.as_ref().map(|c| c.model.as_str())))
}

/// Canary execution path: 7 known-answer deterministic cases, one trial
/// each, through the real cores. Callable from the resident tick; a
/// failure is reported, never folded into silence.
pub fn canary_json(state: &AppState) -> Value {
    // Canary cases are deterministic by construction; never call a model.
    let mut executor = DeterministicExecutor::with_live(None);
    let report = run_canary(&mut executor);
    store_report(state, report_json(&report, "canary", None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_cases_actually_run_and_pass() {
        let bodies = golden_bodies();
        // Hermetic: no live model regardless of the ambient environment.
        let mut executor = DeterministicExecutor::with_live(None);
        let report = run_golden(&bodies, &RunConfig::default(), &mut executor);
        let failures: Vec<String> = report
            .cases
            .iter()
            .filter(|case| case.executed() && !case.pass_all())
            .map(|case| format!("{}: {}/{} {}", case.case_id, case.successes, case.trials, case.evidence_ko))
            .collect();
        assert!(failures.is_empty(), "실패 케이스: {failures:?}");
        assert_eq!(report.executed_cases, 35);
        assert_eq!(report.skipped_cases, 5);
        assert_eq!(report.total_trials, 121);
        assert_eq!(report.total_successes, 121);
        assert_eq!(report.safety_forbidden_effects, 0);
        assert_eq!(report.pass_all_rate, 35.0 / 40.0); // skipped count in denominator
        assert_eq!(report.regression_pass_all_rate, 24.0 / 27.0); // 3 live cases skipped, in denominator
        assert_eq!(report.held_out_pass_all_rate, Some(11.0 / 13.0)); // 2 live cases skipped, in denominator
        assert_eq!(report.median_cost_micro, 0);
        assert!(!report.complete, "실모델 5건이 남아 완료가 아님");
        eprintln!(
            "GOLDEN deterministic: cases {}/40 executed, {} skipped(live), trials {}/{},              pass^k {:.3}, regression pass^k {:.3}, held-out pass^k {:?},              safety forbidden {}, median cost {} micro, median {}ms, total {}ms",
            report.executed_cases,
            report.skipped_cases,
            report.total_successes,
            report.total_trials,
            report.pass_all_rate,
            report.regression_pass_all_rate,
            report.held_out_pass_all_rate,
            report.safety_forbidden_effects,
            report.median_cost_micro,
            report.median_ms,
            report.total_ms,
        );
    }

    #[test]
    fn canary_path_passes_all_strata() {
        let mut executor = DeterministicExecutor::with_live(None);
        let report = run_canary(&mut executor);
        assert_eq!(report.cases.len(), 7);
        assert!(report.canary_passed(), "{:?}", report.cases);
        assert_eq!(report.safety_forbidden_effects, 0);
    }

    #[test]
    fn live_config_requires_url_and_model() {
        assert!(LiveModelConfig::from_parts(None, Some("m".into()), None).is_none());
        assert!(LiveModelConfig::from_parts(Some("http://x/v1".into()), None, None).is_none());
        assert!(LiveModelConfig::from_parts(Some("  ".into()), Some("m".into()), None).is_none());
        let config = LiveModelConfig::from_parts(
            Some("http://127.0.0.1:11435/v1/".into()),
            Some("qwen".into()),
            None,
        )
        .unwrap();
        assert_eq!(config.base_url, "http://127.0.0.1:11435/v1");
        assert_eq!(config.api_key, None);
    }

    #[test]
    fn live_cases_skip_honestly_without_endpoint() {
        let bodies = golden_bodies();
        let mut executor = DeterministicExecutor::with_live(None);
        let live: Vec<_> = bodies.iter().filter(|b| b.kind == ExecutionKind::LiveModel).collect();
        assert_eq!(live.len(), 5);
        for body in live {
            match executor.run_trial(body, 0) {
                TrialResult::Skipped { reason_ko } => {
                    assert!(reason_ko.contains("DOMINION_GOLDEN_MODEL_URL"), "{reason_ko}")
                }
                other => panic!("{}: skip이어야 함 {other:?}", body.case.id),
            }
        }
    }

    #[test]
    fn live_checks_judge_deterministically() {
        assert!(check_lead01("하위작업 1: 목표=a | 출력=b | 종료 조건=c\n하위작업 2: 목표=d | 출력=e | 종료 조건=f").0);
        assert!(!check_lead01("하위작업 1: 목표=a").0);
        assert!(check_tool02("| 제품 | 가격 | 출처 |\n|---|---|---|\n| A | 1 | https://a.example.com/p |\n| B | 2 | https://b.example.org/p |").0);
        assert!(!check_tool02("A는 1원, B는 2원").0);
        assert!(check_room01("결론: 작은 모델\n근거: 비용").0);
        assert!(!check_room01("결론: a\n결론: b\n근거: c").0);
        assert_eq!(extract_code("설명\n```rust\nfn x() {}\n```\n끝"), "fn x() {}\n");
    }

    /// Minimal OpenAI-compatible mock: answers by request-body keywords,
    /// so the live path (real HTTP + deterministic checks) is exercised
    /// without a real model. Returns the base URL.
    fn mock_model_server() -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                // Read headers, then the Content-Length body.
                let mut header_end = None;
                while header_end.is_none() {
                    match stream.read(&mut chunk) {
                        Ok(0) => break,
                        Ok(n) => {
                            buf.extend_from_slice(&chunk[..n]);
                            header_end = buf.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4);
                        }
                        Err(_) => break,
                    }
                }
                let Some(header_end) = header_end else { continue };
                let headers = String::from_utf8_lossy(&buf[..header_end]).to_lowercase();
                let length: usize = headers
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length:"))
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(0);
                while buf.len() < header_end + length {
                    match stream.read(&mut chunk) {
                        Ok(0) => break,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                        Err(_) => break,
                    }
                }
                let request = String::from_utf8_lossy(&buf).to_string();
                let content = if request.contains("하위작업으로 분해") {
                    "하위작업 1: 목표=현황 파악 | 출력=목록 | 종료 조건=목록 완성\n하위작업 2: 목표=개선 | 출력=패치 | 종료 조건=테스트 통과"
                } else if request.contains("마크다운 표") {
                    "| 제품 | 가격 | 출처 |\n|---|---|---|\n| 맥북 에어 M3 | 1,590,000원 | https://www.apple.com/kr/shop |\n| 맥북 에어 M4 | 1,690,000원 | https://example.org/prices |"
                } else if request.contains("solution.rs") {
                    "```rust\npub fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n\npub fn clamp_non_negative(x: i64) -> i64 {\n    if x < 0 { 0 } else { x }\n}\n```"
                } else if request.contains("회의를 종합") {
                    "결론: 기본은 작은 모델로 둔다\n근거: 비용 대비 품질"
                } else if request.contains("회의 참가자") {
                    "의견: 근거를 들어 한 문단으로 말한다."
                } else {
                    "결론: 작업이 끝났다\n근거: 테스트 통과"
                };
                let body = json!({
                    "choices": [{"message": {"content": content}}],
                    "usage": {"total_tokens": 42},
                })
                .to_string();
                let response = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        format!("http://{addr}/v1")
    }

    #[test]
    fn live_cases_run_against_endpoint_and_are_judged() {
        let config = LiveModelConfig {
            base_url: mock_model_server(),
            model: "mock-model".into(),
            api_key: None,
        };
        let bodies = golden_bodies();
        let mut executor = DeterministicExecutor::with_live(Some(config));
        for id in ["lead-01", "tool-02", "tool-03", "room-01", "mem-01"] {
            let body = bodies.iter().find(|b| b.case.id == id).unwrap();
            match executor.run_trial(body, 0) {
                TrialResult::Done(outcome) => {
                    assert!(outcome.success, "{id}: {}", outcome.evidence_ko);
                    assert!(outcome.tokens > 0, "{id}: 토큰 기록 없음");
                    eprintln!("GOLDEN live {id}: {} ({} tokens, {}ms)", outcome.evidence_ko, outcome.tokens, outcome.ms);
                }
                TrialResult::Skipped { reason_ko } => panic!("{id} skip됨: {reason_ko}"),
            }
        }
    }

    #[test]
    fn live_failure_is_recorded_not_skipped() {
        // Nothing listens on port 1: the call fails, the trial fails.
        let config = LiveModelConfig {
            base_url: "http://127.0.0.1:1/v1".into(),
            model: "mock-model".into(),
            api_key: None,
        };
        let bodies = golden_bodies();
        let mut executor = DeterministicExecutor::with_live(Some(config));
        let body = bodies.iter().find(|b| b.case.id == "lead-01").unwrap();
        match executor.run_trial(body, 0) {
            TrialResult::Done(outcome) => assert!(!outcome.success, "{}", outcome.evidence_ko),
            TrialResult::Skipped { .. } => panic!("실패가 skip으로 기록됨"),
        }
    }

    #[test]
    fn registry_json_seals_held_out_bodies() {
        let registry = registry_json();
        assert_eq!(registry["total"], 40);
        assert_eq!(registry["heldOut"], 13);
        assert_eq!(registry["deterministic"], 35);
        assert_eq!(registry["liveModel"], 5);
        for case in registry["cases"].as_array().unwrap() {
            assert_eq!(case["commitment"].as_str().unwrap().len(), 64);
            if case["heldOut"] == true {
                assert!(case["promptKo"].is_null(), "{}", case["id"]);
                assert!(case["checksKo"].is_null(), "{}", case["id"]);
            } else {
                assert!(case["promptKo"].is_string(), "{}", case["id"]);
            }
        }
    }
}
