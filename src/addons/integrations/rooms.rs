use crate::engine::jobs::JobContext;
use crate::engine::{chat::TurnRequest, run_room_quiet};
use crate::state::AppState;
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};

pub const MAX_PARTICIPANTS: usize = 32;
/// Room turn defaults. One round, a hard token ceiling and a per-speaker
/// output cap: a single owner message must not multiply into
/// speakers x rounds full-price turns by default.
pub const DEFAULT_ROUNDS: u64 = 1;
pub const DEFAULT_TOKEN_BUDGET: u64 = 50_000;
pub const DEFAULT_MAX_OUTPUT_TOKENS: u64 = 1_024;
/// Safety ceiling only. The room's own rounds/maxTurns decide the budget;
/// operators can raise this without a code change.
fn max_turns_ceiling() -> usize {
    std::env::var("DOMINION_MAX_ROOM_TURNS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(100_000)
}

/// Live budget ledger for one room turn. Speakers run sequentially on this
/// task, so the ledger is turn-local and needs no lock. Each speaker call is
/// admitted by a hold (output cap + input estimate, capped at what remains)
/// and settled with the actual session-usage delta afterwards; the older
/// post-hoc `used >= token_budget` checks stay as a safety net for usage the
/// ledger cannot see. A failed hold means the budget is exhausted and the
/// caller ends the turn on the same `token_budget` path as those checks.
struct RoomTurnBudget {
    ledger: dominion_foundation::budget_ledger::BudgetLedger,
    account: dominion_foundation::budget_ledger::AccountId,
    /// Idempotency key -> (hold, estimate). The capped hold amount depends
    /// on the balance at reserve time, so a retry cannot recompute it from
    /// the estimate alone; remember it here instead.
    holds: std::collections::HashMap<
        String,
        (dominion_foundation::budget_ledger::HoldId, u64),
    >,
}

impl RoomTurnBudget {
    fn open(token_budget: u64) -> Option<Self> {
        let mut ledger = dominion_foundation::budget_ledger::BudgetLedger::new();
        let account = ledger.open_root(token_budget).ok()?;
        Some(Self { ledger, account, holds: Default::default() })
    }

    /// Reserve the expected upper bound for one speaker call. The amount is
    /// capped at the remaining balance so a small leftover still admits one
    /// last speaker (matching the pre-ledger gate); it only fails when
    /// nothing remains. `step` must be unique per attempt within the turn:
    /// it is part of the idempotency key.
    fn reserve(
        &mut self,
        session_id: &str,
        agent_id: &str,
        step: u64,
        output_cap: u64,
        input_estimate: u64,
    ) -> Result<
        dominion_foundation::budget_ledger::HoldId,
        dominion_foundation::budget_ledger::LedgerError,
    > {
        let estimate = output_cap.saturating_add(input_estimate);
        let key = format!("{session_id}:{agent_id}:{step}");
        if let Some((hold, previous)) = self.holds.get(&key) {
            return if *previous == estimate {
                Ok(*hold)
            } else {
                Err(dominion_foundation::budget_ledger::LedgerError::IdempotencyConflict)
            };
        }
        let available = self.ledger.available(self.account)?;
        let amount = estimate.min(available);
        // Expiry only matters to `sweep_expired`, which a turn-local ledger
        // never runs; the deadline just bounds a leaked hold's lifetime if
        // this ever moves to shared ownership.
        let expires_at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis() as u64)
            .unwrap_or(0)
            .saturating_add(60 * 60 * 1_000);
        let hold = self.ledger.hold(self.account, amount, expires_at_ms, &key)?;
        self.holds.insert(key, (hold, estimate));
        Ok(hold)
    }

    /// Record the actual usage delta. An overrun past the whole remaining
    /// budget cannot be represented in the ledger, so it settles at the
    /// budget ceiling: available drops to zero, the next reserve fails, and
    /// the turn ends. The true total stays in session usage, which the
    /// post-hoc safety-net checks read.
    fn settle(
        &mut self,
        hold: dominion_foundation::budget_ledger::HoldId,
        actual: u64,
    ) -> Result<(), dominion_foundation::budget_ledger::LedgerError> {
        use dominion_foundation::budget_ledger::LedgerError;
        match self.ledger.settle(hold, actual) {
            Err(LedgerError::SettleExceedsHold { held, .. }) => {
                let ceiling = held.saturating_add(self.ledger.available(self.account)?);
                self.ledger.settle(hold, ceiling)
            }
            result => result,
        }
    }
}

/// One durable transcript belongs to each room. It is shared by the owner and
/// every participant; changing the selected speaker never changes this binding.
pub fn ensure_room_session(state: &AppState, room_id: &str) -> Result<Value, String> {
    let room = state
        .store
        .get(crate::kinds::room::ROOM, room_id)
        .ok_or("대화방을 찾을 수 없습니다.")?;
    let session_id = room
        .get(crate::fields::identity::SESSION_ID)
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("room:{room_id}"));
    let session = match state.store.get(crate::kinds::session::SESSION, &session_id) {
        Some(mut session) => {
            if session
                .get(crate::fields::identity::ROOM_ID)
                .and_then(Value::as_str)
                .is_some_and(|id| id != room_id)
                || session
                    .get("channelContext")
                    .is_some_and(|value| !value.is_null())
            {
                return Err("다른 대화방 또는 외부 채널의 세션을 연결할 수 없습니다.".into());
            }
            if session.get(crate::fields::identity::ROOM_ID).is_none_or(Value::is_null) {
                // A pre-group implementation could save an untyped session.
                // Do not adopt an ordinary private chat merely because its id
                // was entered into a room record.
                let expected = format!("room:{room_id}");
                if session_id != expected {
                    return Err("대화방 소유권이 없는 기존 세션은 연결할 수 없습니다.".into());
                }
                session[crate::fields::identity::ROOM_ID] = json!(room_id);
                state
                    .store
                    .put(crate::kinds::session::SESSION, &session)
                    .ok_or("대화방 세션을 저장할 수 없습니다.")?
            } else {
                session
            }
        }
        None => {
            let record = json!({"id":session_id,"title":room.get("name").cloned().unwrap_or(json!("대화방")),"roomId":room_id,"kind":"room"});
            match state.store.put_if_absent(crate::kinds::session::SESSION, &record) {
                Some(session) => session,
                None => state
                    .store
                    .get(crate::kinds::session::SESSION, &session_id)
                    .filter(|session| session[crate::fields::identity::ROOM_ID].as_str() == Some(room_id))
                    .ok_or("대화방 세션을 만들 수 없습니다.")?,
            }
        }
    };
    if room[crate::fields::identity::SESSION_ID].as_str() != Some(session_id.as_str()) {
        // Stable GETs must remain read-only: emitting a room record here makes
        // event subscribers refetch /state, which otherwise emits it again.
        // Compare the binding itself so concurrent first reads also avoid a
        // redundant write/event once another reader has established it.
        match state.store.patch_if(crate::kinds::room::ROOM,
            room_id,
            "sessionId",
            room.get(crate::fields::identity::SESSION_ID).unwrap_or(&Value::Null),
            &json!({"sessionId":session_id}),
        ) {
            Some(saved) => state.bus.record(crate::kinds::room::ROOM, &saved),
            None if state
                .store
                .get(crate::kinds::room::ROOM, room_id)
                .is_some_and(|room| room[crate::fields::identity::SESSION_ID].as_str() == Some(session_id.as_str())) => {}
            None => return Err("대화방 세션 연결을 저장할 수 없습니다.".into()),
        }
    }
    Ok(session)
}

/// Choose initial responders. Discussion visits the roster, round robin picks
/// the next member, and mentioned waits for a real @name/@id. Explicit owner
/// selections override the initial routing, without changing room membership.
fn is_deep_request(input: &str) -> bool {
    let lower = input.to_lowercase();
    input.chars().count() > 240
        || [
            "분석", "설계", "구현", "검토", "조사", "테스트", "버그", "최적화", "리팩터",
            "원인", "해결", "비교", "계획", "문서", "아키텍처", "리뷰", "debug", "refactor",
            "design", "analyze", "investigate",
        ]
        .iter()
        .any(|term| lower.contains(term))
}

/// Chooses the smallest useful cohort for a discussion turn. The owner can
/// still force everyone with "다들/모두/전원"; mentions override this entirely.
fn speaker_window(
    state: &AppState,
    room: &Value,
    input: &str,
    roster: &[String],
) -> Vec<String> {
    // Small rooms are cheap enough to keep everyone; trimming them loses more
    // perspective than it saves.
    if roster.len() <= 3 {
        return roster.to_vec();
    }
    // An explicit total cap of at least one turn per participant is the
    // owner's instruction that everyone should speak. Do not silently trim
    // that room down to two casual responders.
    if room["maxTurns"]
        .as_u64()
        .is_some_and(|turns| turns as usize >= roster.len())
    {
        return roster.to_vec();
    }
    let lower = input.to_lowercase();
    if [
        "다들", "다 같이", "다같이", "모두", "모든", "전원", "전부", "각자",
        "나머지", "나머지도", "아홉", "9명", "인사", "everyone", "all agents",
    ]
        .iter()
        .any(|term| lower.contains(term))
    {
        return roster.to_vec();
    }
    let count = if is_deep_request(input) {
        6.min(roster.len())
    } else if input.chars().count() <= 60 {
        2.min(roster.len())
    } else {
        3.min(roster.len())
    };
    if count >= roster.len() {
        return roster.to_vec();
    }
    let mut terms: Vec<String> = input
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| word.chars().count() >= 2)
        .map(|word| word.to_lowercase())
        .collect();
    if let Some(topic) = room["topic"].as_str() {
        terms.extend(
            topic
                .split(|ch: char| !ch.is_alphanumeric())
                .filter(|word| word.chars().count() >= 2)
                .map(|word| word.to_lowercase()),
        );
    }
    terms.sort();
    terms.dedup();
    let mut scored: Vec<(usize, usize, String)> = roster
        .iter()
        .enumerate()
        .map(|(index, id)| {
            let agent = state.store.get(crate::kinds::agent::AGENT, id).unwrap_or(Value::Null);
            let mut text = String::new();
            for key in ["name", "description", "role", "systemPrompt"] {
                if let Some(value) = agent[key].as_str() {
                    text.push_str(value);
                    text.push(' ');
                }
            }
            for alias in agent["aliases"].as_array().into_iter().flatten() {
                if let Some(alias) = alias.as_str() {
                    text.push_str(alias);
                    text.push(' ');
                }
            }
            let text = text.to_lowercase();
            let score = terms
                .iter()
                .filter(|term| text.contains(term.as_str()))
                .count();
            (score + usize::from(index == 0), index, id.clone())
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut selected: Vec<usize> = scored.into_iter().take(count).map(|row| row.1).collect();
    if !selected.contains(&0) {
        if let Some(last) = selected.last_mut() {
            *last = 0;
        }
    }
    selected.sort_unstable();
    selected.into_iter().map(|index| roster[index].clone()).collect()
}

/// Stable model assignment by participant order. Different participants get
/// different pool entries whenever the pool is large enough, and the same
/// participant keeps its entry for every turn of the room.
fn pool_slot(roster: &[String], agent_id: &str, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    roster
        .iter()
        .position(|id| id == agent_id)
        .unwrap_or(0)
        % len
}

fn auto_reasoning_effort(input: &str) -> String {
    if is_deep_request(input) {
        "medium".into()
    } else if input.chars().count() <= 60 {
        "none".into()
    } else {
        "low".into()
    }
}

pub fn plan_speakers(
    state: &AppState,
    room: &Value,
    input: &str,
    explicit: Option<&Value>,
) -> Result<Vec<String>, String> {
    let roster = participants(room)?;
    for id in &roster {
        let agent = state
            .store
            .get(crate::kinds::agent::AGENT, id)
            .ok_or_else(|| format!("참가 에이전트를 찾을 수 없습니다: {id}"))?;
        if agent["enabled"].as_bool() == Some(false) {
            return Err(format!(
                "비활성 에이전트가 참가자로 지정되어 있습니다: {id}"
            ));
        }
    }
    let mode = routing_mode(state, room)?;
    if let Some(value) = explicit {
        let selected = id_list(value)?;
        if selected.iter().any(|id| !roster.contains(id)) {
            return Err("응답자는 대화방 참가자 중에서 선택하세요.".into());
        }
        return Ok(selected);
    }
    let mentioned = mentioned_agents(state, &roster, input)?;
    match mode.as_str() {
        "discussion" => {
            if !mentioned.is_empty() {
                return Ok(mentioned);
            }
            Ok(speaker_window(state, room, input, &roster))
        }
        "round_robin" => {
            if !mentioned.is_empty() {
                return Ok(mentioned);
            }
            let next = room["nextSpeakerIndex"].as_u64().unwrap_or(0) as usize % roster.len();
            Ok(vec![roster[next].clone()])
        }
        "mentioned" => Ok(mentioned),
        _ => unreachable!(),
    }
}

/// Each job responds to one actual owner message in the shared transcript.
/// Model instructions never create extra user messages or turn peer claims
/// into owner facts. Autonomous exchanges end at a finite turn budget.
/// Distinct provider/model pairs from the room's participants. This is
/// generic: any room size reuses the same pool and rotates per turn instead
/// of hardcoding named agents.
fn model_pool(state: &crate::state::AppState, room: &Value) -> Vec<(String, String, Option<String>)> {
    let mut pool = Vec::new();
    let mut seen = std::collections::HashSet::new();
    // An explicit owner selection wins over agent defaults. This is how the
    // owner says "use these Fast FreeLLMAPI models, never anything else".
    for entry in room["models"].as_array().into_iter().flatten() {
        let provider = entry[crate::fields::identity::PROVIDER_ID].as_str().unwrap_or("");
        let model = entry["model"].as_str().unwrap_or("");
        let effort = entry["reasoningEffort"].as_str().filter(|value| !value.is_empty()).map(str::to_string);
        if provider.is_empty() || model.is_empty() {
            continue;
        }
        // A provider disabled or removed after the owner picked it must not
        // keep every turn on a dead route; participants' routes take over.
        if !state
            .store
            .get(crate::kinds::provider::PROVIDER, provider)
            .is_some_and(|record| record["enabled"].as_bool() != Some(false))
        {
            continue;
        }
        let key = format!("{provider}|{model}");
        if seen.insert(key) {
            pool.push((provider.to_string(), model.to_string(), effort));
        }
    }
    if !pool.is_empty() {
        return pool;
    }
    for id in room["agentIds"].as_array().into_iter().flatten() {
        let Some(agent) = id.as_str().and_then(|id| state.store.get(crate::kinds::agent::AGENT, id)) else {
            continue;
        };
        let provider = agent[crate::fields::identity::PROVIDER_ID].as_str().unwrap_or("");
        let model = agent["model"].as_str().unwrap_or("");
        if provider.is_empty() || model.is_empty() {
            continue;
        }
        let key = format!("{provider}|{model}");
        if seen.insert(key) {
            pool.push((provider.to_string(), model.to_string(), None));
        }
    }
    pool
}

pub async fn run(context: &JobContext, job: &Value) -> Result<Value, String> {
    let input = job.get("input").cloned().unwrap_or_else(|| json!({}));
    let room_id = input[crate::fields::identity::ROOM_ID].as_str().ok_or("대화방 ID가 필요합니다.")?;
    let lock_id = format!("room-run:{room_id}");
    if !context.state.begin_session(&lock_id) {
        return Err("deferred: room conversation is already running".into());
    }
    let _guard = context.state.session_guard(&lock_id);
    let result = run_locked(context, job, &input, room_id).await;
    if let Err(error) = &result {
        if !error.starts_with("deferred:") {
            let current = context
                .state
                .store
                .get(crate::kinds::room::ROOM, room_id)
                .unwrap_or(Value::Null);
            if current["lastJobId"].as_str() == Some(context.job_id.as_str()) {
                let cancelled = job_cancelled(context);
                patch_room(
                    &context.state,
                    room_id,
                    json!({"status":if cancelled {"paused"} else {"needs_review"},"activeAgentId":null,"pauseReason":if cancelled {"stopped"} else {"execution_failed"},"lastError":error}),
                );
            }
        }
    }
    result
}

async fn run_locked(
    context: &JobContext,
    job: &Value,
    input: &Value,
    room_id: &str,
) -> Result<Value, String> {
    let state = &context.state;
    let current_room = state
        .store
        .get(crate::kinds::room::ROOM, room_id)
        .ok_or("대화방을 찾을 수 없습니다.")?;
    // Permissions and membership are the owner's configuration when this
    // message was submitted, never a later model-supplied policy.
    let room = input
        .get("roomSnapshot")
        .filter(|value| value.is_object())
        .cloned()
        .unwrap_or_else(|| current_room.clone());
    if room
        .get("id")
        .and_then(Value::as_str)
        .is_some_and(|id| id != room_id)
    {
        return Err("대화방 설정 스냅샷이 다른 방을 가리킵니다.".into());
    }
    let existing = job.get("roomState").cloned().unwrap_or_else(|| json!({}));
    if existing["inFlight"].as_bool() == Some(true) {
        patch_room(
            state,
            room_id,
            json!({"status":"needs_review","activeAgentId":null,"pauseReason":"uncertain_turn"}),
        );
        return Ok(
            json!({"roomId":room_id,"sessionId":existing.get(crate::fields::identity::SESSION_ID),"status":"needs_review","reason":"중단된 발언 또는 도구 작업은 확인 없이 반복하지 않습니다."}),
        );
    }
    let session = ensure_room_session(state, room_id)?;
    let session_id = session["id"].as_str().ok_or("대화방 세션 ID가 없습니다.")?;
    if input
        .get(crate::fields::identity::SESSION_ID)
        .and_then(Value::as_str)
        .is_some_and(|id| id != session_id)
    {
        return Err("작업이 다른 대화방 세션을 가리킵니다.".into());
    }
    let generation = input
        .get("generation")
        .or_else(|| existing.get("generation"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if job_cancelled(context) || !state.resume_session_if_generation(session_id, generation) {
        return Ok(finish(
            context,
            room_id,
            session_id,
            "cancelled",
            &[],
            "stopped",
            None,
        ));
    }

    // Internal automations and compatibility callers receive the same frozen
    // policy as the owner-message API, including on a later safe restart.
    let mut bound_input = input.clone();
    bound_input["roomSnapshot"] = room.clone();
    bound_input[crate::fields::identity::SESSION_ID] = json!(session_id);
    bound_input["generation"] = json!(generation);
    context.checkpoint(json!({"input":bound_input}))?;

    let source = owner_message(context, input, session_id, room_id)?;
    let source_id = source["id"].as_str().ok_or("주인 메시지 ID가 없습니다.")?;
    let owner_text = source["content"].as_str().unwrap_or("");
    // The owner's images belong to every speaker's turn, and the vision gate
    // must see them before a text-only route is chosen.
    let attachment_ids = match input.get("attachmentIds") {
        Some(value) if !value.is_null() => {
            crate::engine::attachments::ids(value).unwrap_or_default()
        }
        _ => Vec::new(),
    };
    // One root task per owner utterance. Every speaker below is an attempt on
    // this root, and peers' replies are observations, not new owner requests.
    let task_id = format!("room-task-{source_id}");
    let root = crate::engine::episode::start_root(
        state,
        crate::engine::episode::RootSpec {
            task_id: &task_id,
            intent: owner_text,
            family: "room",
            source: "owner",
            source_message_id: Some(source_id),
            scope: json!({"partition": "local", "sessionId": session_id, "roomId": room_id}),
            mandatory: source["metadata"]["acceptance"]["checks"]
                .as_array()
                .cloned()
                .unwrap_or_default(),
        },
    );
    let task_revision = root
        .as_ref()
        .and_then(crate::engine::episode::contract_revision)
        .map(str::to_string);
    bound_input["taskId"] = json!(task_id);
    bound_input["taskRevision"] = json!(task_revision);
    context.checkpoint(json!({"input":bound_input}))?;
    let roster = if let Some(value) = existing.get("roster") {
        id_list(value)?
    } else {
        participants(&room)?
    };
    if roster.is_empty() {
        return Err("대화방 참가자가 없습니다.".into());
    }
    let mode = existing["routingMode"]
        .as_str()
        .or_else(|| input["routingMode"].as_str())
        .map(str::to_string)
        .unwrap_or(routing_mode(state, &room)?);
    if !matches!(mode.as_str(), "discussion" | "round_robin" | "mentioned") {
        return Err("지원하지 않는 대화방 응답 방식입니다.".into());
    }
    let initial = if let Some(value) = existing.get("initialSpeakers") {
        id_list(value)?
    } else {
        let explicit = input["explicitAgentIds"]
            .as_bool()
            .unwrap_or(input.get("agentIds").is_some());
        let mut routing = room.clone();
        if mode == "round_robin" {
            routing["nextSpeakerIndex"] = current_room["nextSpeakerIndex"].clone();
        }
        let selection = if mode == "round_robin" && !explicit {
            None
        } else {
            input.get("agentIds")
        };
        plan_speakers(state, &routing, owner_text, selection)?
    };
    if initial.iter().any(|id| !roster.contains(id)) {
        return Err("실행 체크포인트의 응답자가 대화방 참가자가 아닙니다.".into());
    }
    let rounds = room["rounds"].as_i64().unwrap_or(DEFAULT_ROUNDS as i64).clamp(1, max_turns_ceiling() as i64) as usize;
    // rounds is the primary control: one round means every participant
    // speaks once. maxTurns > 0 is an explicit total cap; 0 means automatic.
    let budget = existing["turnBudget"]
        .as_u64()
        .map(|value| value as usize)
        .unwrap_or_else(|| {
            room["maxTurns"]
                .as_i64()
                .filter(|value| *value > 0)
                .map(|value| value as usize)
                .unwrap_or(roster.len() * rounds)
        })
        .clamp(1, max_turns_ceiling());
    // 0/unset used to mean unlimited; a room turn now always has a ceiling
    // so one owner message cannot multiply into an unbounded bill.
    let token_budget = match room["tokenBudget"].as_u64() {
        Some(value) if value > 0 => value,
        _ => DEFAULT_TOKEN_BUDGET,
    };
    // Per-speaker output cap, shared by the request and the budget hold so
    // the reservation matches what the call may actually generate.
    let output_cap = room["maxOutputTokens"]
        .as_u64()
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_MAX_OUTPUT_TOKENS);
    // token_budget is always > 0 above, so the root account always opens.
    let mut room_budget = RoomTurnBudget::open(token_budget)
        .ok_or("대화방 토큰 예산 원장을 열 수 없습니다.")?;
    let mut speaker_attempt = 0u64;
    let usage_baseline = state.store.session_usage(session_id)["totalTokens"]
        .as_u64()
        .unwrap_or(0);
    let conflict_strategy =
        crate::engine::algorithms::variant_for_agent(state, "multiagent.conflict", None);
    let mut conflict_resolution = existing
        .get("conflictResolution")
        .cloned()
        .unwrap_or(Value::Null);
    let mut outputs = existing["outputs"].as_array().cloned().unwrap_or_default();
    if outputs.len() > budget {
        return Err("대화방 발언 체크포인트가 허용 횟수를 초과했습니다.".into());
    }
    let mut round_slots = 0usize;
    let mut cohort: Vec<String> = Vec::new();
    let mut pending: VecDeque<String> = if let Some(value) = existing.get("pendingSpeakers") {
        id_list_with_repeats(value)?.into()
    } else {
        let count = if mode == "discussion" { rounds } else { 1 };
        (0..count)
            .flat_map(|_| initial.iter().cloned())
            .skip(outputs.len())
            .take(budget.saturating_sub(outputs.len()))
            .collect()
    };
    if pending.iter().any(|id| !roster.contains(id)) {
        return Err("대화방 발언 순서에 없는 참가자가 포함되어 있습니다.".into());
    }
    patch_room(
        state,
        room_id,
        json!({"status":"running","activeAgentId":null,"lastJobId":context.job_id,"lastSourceMessageId":source_id,"pauseReason":null,"lastError":null}),
    );
    checkpoint(
        context, session_id, generation, source_id, &mode, &roster, &initial, &pending, &outputs,
        budget, false, None,
    )?;

    while outputs.len() < budget {
        if mode == "discussion" && (cohort.is_empty() || round_slots >= roster.len()) {
            round_slots = 0;
            // Mentions since the owner's message define who may speak this
            // round. Recomputed each round so a member pulled in later joins.
            let mut text = owner_text.to_string();
            for output in &outputs {
                if let Some(content) = output["content"].as_str() {
                    text.push('\n');
                    text.push_str(content);
                }
            }
            let mentioned = mentioned_agents(state, &roster, &text).unwrap_or_default();
            // Explicit owner selection wins over mentions in model replies.
            cohort = selected_discussion_cohort(
                input["explicitAgentIds"].as_bool().unwrap_or(input.get("agentIds").is_some()),
                &initial,
                if mentioned.is_empty() { roster.clone() } else { mentioned },
            );
        }
        if stopped(context, session_id, generation) {
            return Ok(finish(
                context,
                room_id,
                session_id,
                "cancelled",
                &outputs,
                "stopped",
                None,
            ));
        }
        if let Some(newer) = newer_owner_message(state, session_id, source_id) {
            return Ok(finish(
                context,
                room_id,
                session_id,
                "completed",
                &outputs,
                "new_owner_message",
                Some(&newer),
            ));
        }
        let Some(agent_id) = pending.pop_front() else {
            break;
        };
        round_slots += 1;
        if mode == "discussion" && !cohort.contains(&agent_id) {
            context.emit(json!({"type":"silence","roomId":room_id,"agentId":agent_id,"reason":"not_mentioned"}));
            continue;
        }
        let agent = state
            .store
            .get(crate::kinds::agent::AGENT, &agent_id)
            .ok_or_else(|| format!("참가 에이전트가 삭제되었습니다: {agent_id}"))?;
        if agent["enabled"].as_bool() == Some(false) {
            return Err(format!("참가 에이전트가 비활성 상태입니다: {agent_id}"));
        }
        // Per-agent utterance dial: the owner can cap how many times one
        // participant speaks inside a single room turn. Unset/0 stays unlimited
        // so existing rooms keep their behavior. A capped speaker is a silent
        // skip: no model call, no transcript row, the schedule moves on.
        if let Some(cap) = agent["maxUtterances"].as_u64().filter(|value| *value > 0) {
            let spoken = outputs
                .iter()
                .filter(|output| output[crate::fields::identity::AGENT_ID].as_str() == Some(agent_id.as_str()))
                .count() as u64;
            if spoken >= cap {
                context.emit(json!({"type":"silence","roomId":room_id,"agentId":agent_id,"reason":"utterance_cap"}));
                checkpoint(
                    context, session_id, generation, source_id, &mode, &roster, &initial, &pending,
                    &outputs, budget, false, None,
                )?;
                continue;
            }
        }
        // Pre-call budget gate: stop before paying for another speaker,
        // not after the money is already spent. The session-usage check is
        // the safety net; the ledger hold is the admission decision and
        // reserves this speaker's expected upper bound before the call.
        let budget_hold = {
            let used = state.store.session_usage(session_id)["totalTokens"]
                .as_u64().unwrap_or(0).saturating_sub(usage_baseline);
            // Visible input estimate: the owner message plus what earlier
            // speakers already put in front of this one. System/history
            // tokens are not visible here; settle draws any excess from the
            // free balance, so underestimating only weakens the reservation,
            // never the ceiling.
            let input_estimate = crate::engine::chat::estimate_text_tokens(owner_text)
                + outputs
                    .iter()
                    .filter_map(|output| output["content"].as_str())
                    .map(crate::engine::chat::estimate_text_tokens)
                    .sum::<u64>();
            speaker_attempt += 1;
            let hold = if used >= token_budget {
                None
            } else {
                room_budget
                    .reserve(session_id, &agent_id, speaker_attempt, output_cap, input_estimate)
                    .ok()
            };
            match hold {
                Some(hold) => hold,
                None => {
                    checkpoint(context, session_id, generation, source_id, &mode, &roster,
                        &initial, &pending, &outputs, budget, false, None)?;
                    return Ok(finish(context, room_id, session_id, "completed",
                        &outputs, "token_budget", None));
                }
            }
        };
        let name = agent["name"].as_str().unwrap_or(&agent_id);
        context.emit(json!({"type":"speaker","roomId":room_id,"agentId":agent_id,"name":name,"step":outputs.len()+1,"stepTotal":budget}));
        patch_room(
            state,
            room_id,
            json!({"status":"running","activeAgentId":agent_id}),
        );
        // Include the selected speaker in the saved pending queue until the
        // result is durable; any interrupted inFlight turn requires review.
        let mut saved_pending = pending.clone();
        saved_pending.push_front(agent_id.clone());
        checkpoint(
            context,
            session_id,
            generation,
            source_id,
            &mode,
            &roster,
            &initial,
            &saved_pending,
            &outputs,
            budget,
            true,
            Some(&agent_id),
        )?;
        // An explicit owner selection is itself a rotation list. Choosing
        // models in the room UI is the owner saying "use exactly these".
        let explicit_pool = room["models"]
            .as_array()
            .is_some_and(|models| !models.is_empty());
        let pool = if explicit_pool || room["autoModels"].as_bool().unwrap_or(true) {
            model_pool(state, &room)
        } else {
            Vec::new()
        };
        // Keep one model per agent for the whole room. Stable routes preserve
        // the prompt prefix (provider caching) and make costs predictable;
        // rate limits are still spread because different agents hash to
        // different pool entries.
        let rotated = if pool.is_empty() {
            None
        } else {
            Some(pool[pool_slot(&roster, &agent_id, pool.len())].clone())
        };
        let resolved_provider=optional(input,"providerId").or_else(||rotated.as_ref().map(|(provider,_,_)| provider.clone())).or_else(||optional(&agent,"providerId"));
        let resolved_model=optional(input,"model").or_else(||rotated.as_ref().map(|(_,model,_)| model.clone())).or_else(||optional(&agent,"model"));
        let rotated_effort=rotated.as_ref().and_then(|(_,_,effort)| effort.clone());
        // The owner's room model selection is a routing decision, not a hint.
        // Local runtimes are eligible exactly like cloud providers; the gateway
        // still applies local concurrency admission and normal failover.
        let (provider_id, model) = (resolved_provider, resolved_model);
        // Per-model effort wins, then the message, the room and the agent.
        // "none" turns reasoning off; an explicit level turns it on.
        let codex_route = provider_id.as_deref().and_then(|id|state.store.get(crate::kinds::provider::PROVIDER,id))
            .is_some_and(|provider|provider["kind"] == "codex");
        let effort_choice=rotated_effort
            .or_else(||optional(input,"reasoningEffort"))
            .or_else(||optional(&room,"reasoningEffort"))
            .or_else(||optional(&agent,"reasoningEffort"))
            .or_else(||provider_id.as_deref().and_then(|id|state.store.get(crate::kinds::provider::PROVIDER,id)).and_then(|provider|optional(&provider,"reasoningEffort")))
            // Codex's default is model-specific. Do not convert a greeting's
            // heuristic `none` into an unsupported effort on reasoning models.
            .or_else(||(!codex_route).then(||auto_reasoning_effort(owner_text)));
        let reasoning_effort=effort_choice.clone().filter(|effort|codex_route || effort != "none");
        let thinking=input["thinking"].as_bool()
            .or_else(||room["thinking"].as_bool())
            .or_else(||agent["thinking"].as_bool())
            .or_else(||effort_choice.as_deref().map(|effort| effort != "none"))
            .or_else(||(!codex_route).then_some(false));
        let mut request=TurnRequest {
            session_id:Some(session_id.to_string()),client_turn_id:None,input:owner_text.to_string(),agent_id:Some(agent_id.clone()),provider_id,model,attachment_ids: attachment_ids.clone(),tools_enabled:room["toolsEnabled"].as_bool().unwrap_or(false),tools_execution_enabled:true,direct_chat:false, auto_mode: false,thinking,auto_learning:room["autoLearning"].as_bool().unwrap_or(false),reasoning_effort,reasoning_language: (input["reasoningLanguage"].as_str().unwrap_or("ko") == "ko").then(|| "ko".into()),
            task_id:Some(task_id.clone()),parent_task_id:None,task_revision:task_revision.clone(),verification_owner:Some("self".into()),
            // The invariant room identity, participants, topic, and authority
            // are supplied by room_context::core. The current owner message,
            // source ID, and external speaker attribution stay in history.
            system_override:None,
            max_output_tokens:Some(output_cap),
        };
        if let Some(note) = crate::engine::debate::guidance(&conflict_resolution) {
            request.system_override = Some(note.to_string());
        }
        // Durable per-speaker latency allows room stalls to be diagnosed
        // without assuming every speaker has the same generation time.
        let speaker_started=std::time::Instant::now();
        let usage_before_call = state.store.session_usage(session_id)["totalTokens"]
            .as_u64()
            .unwrap_or(0);
        let call_result = run_room_quiet(state, &request, source_id).await;
        // Settle whatever the call actually spent (including empty, silent
        // and failed calls) before any branch can skip past the accounting.
        // A settle error leaves the hold open, which only shrinks the
        // remaining budget: fail-closed, never a second admission.
        let actual = state.store.session_usage(session_id)["totalTokens"]
            .as_u64()
            .unwrap_or(0)
            .saturating_sub(usage_before_call);
        let _ = room_budget.settle(budget_hold, actual);
        let message = match call_result {
            Ok(Some(message)) => message,
            Ok(None) => return Err(format!("{name}의 응답이 비어 있습니다.")),
            Err(_) if stopped(context, session_id, generation) => {
                return Ok(finish(
                    context,
                    room_id,
                    session_id,
                    "cancelled",
                    &outputs,
                    "stopped",
                    None,
                ))
            }
            Err(error) if error.contains("빈 응답") => {
                context.emit(json!({"type":"silence","roomId":room_id,"agentId":agent_id,"reason":"empty"}));
                checkpoint(
                    context, session_id, generation, source_id, &mode, &roster, &initial, &pending,
                    &outputs, budget, false, None,
                )?;
                continue;
            }
            Err(error) => return Err(error),
        };
        let content = message["content"].as_str().unwrap_or("");
        if is_silence(content) {
            context.emit(json!({"type":"silence","roomId":room_id,"agentId":agent_id,"reason":"pass"}));
            checkpoint(
                context, session_id, generation, source_id, &mode, &roster, &initial, &pending,
                &outputs, budget, false, None,
            )?;
            continue;
        }
        // Publish only verified tool receipts after the speaker's completed
        // turn. Board failure must never replay an already executed mutation.
        match crate::addons::room_board::publish(
            state,room_id,session_id,source_id,&message
        ){
            Ok(true)=>context.emit(json!({"type":"room_work_published",
                "roomId":room_id,"agentId":agent_id,"messageId":message["id"]})),
            Ok(false)=>{},
            Err(error)=>state.store.audit("room.board_publish_failed",json!({
                "roomId":room_id,"sessionId":session_id,"sourceMessageId":source_id,
                "messageId":message["id"],"error":error
            })),
        }
        // Commit the participant's read position ONLY after the assistant
        // reply has been durably written. This does not prevent intentional
        // repeated room rounds under the same owner message.
        let reply_id=message["id"].as_str().ok_or("룸 응답 메시지 ID가 없습니다.")?;
        let run_id=message["metadata"][crate::fields::identity::EXECUTION_ID]
            .as_str().ok_or("룸 응답의 실행 ID가 없습니다.")?;
        let committed_run=state.store.get(crate::kinds::execution::EXECUTION,run_id)
            .ok_or("룸 응답의 실행 기록이 없습니다.")?;
        let visible_ids=committed_run["inputContext"]["selectedMessageIds"]
            .as_array().cloned().unwrap_or_default();
        let cursor_advanced=state.store.commit_room_agent_read(
            room_id,session_id,&agent_id,source_id,reply_id,&visible_ids,
        ).map_err(|error|format!(
            "완료된 룸 응답의 읽기 위치를 저장하지 못했습니다. 재실행 전 확인이 필요합니다: {error}"
        ))?;
        // Only an advancing committed cursor publishes delivery. A repeated
        // or delayed speaker must not replay an already visible reply.
        if cursor_advanced {
            let committed=state.store.room_agent_read(
                room_id,session_id,&agent_id
            )?.ok_or("룸 읽기 위치를 다시 찾지 못했습니다.")?;
            state.bus.emit(json!({
                "type":"room_agent_reply",
                "roomId":room_id,"sessionId":session_id,
                "agentId":agent_id,"jobId":context.job_id,
                "executionId":run_id,
                "sourceMessageId":source_id,"replyMessageId":reply_id,
                "readCursor":committed["replyCursor"],
                "selectedMessageIds":committed["selectedMessageIds"]
            }));
        }
        let evidence_count = message_evidence_count(state, &message);
        let elapsed_ms=speaker_started.elapsed().as_millis() as u64;
        let accounting = speaker_model_accounting(state, &message);
        outputs.push(json!({
            "agentId":agent_id,
            "name":name,
            "content":content,
            "messageId":message["id"],
            "evidenceCount":evidence_count,
            "toolCalls":message["tool_calls"].clone(),
            "elapsedMs":elapsed_ms,
            "modelAccounting":accounting,
        }));
        context.emit(json!({"type":"speaker_finished","roomId":room_id,
            "agentId":agent_id,"elapsedMs":elapsed_ms,"step":outputs.len(),
            "stepTotal":budget}));
        let resolution =
            crate::engine::debate::resolve(owner_text, &outputs, &conflict_strategy);
        if resolution["conflict"].as_bool() == Some(true)
            && resolution["revision"].as_str() != conflict_resolution["revision"].as_str()
        {
            if let Some(supported) =
                crate::engine::debate::supported_outcome(&resolution)
            {
                crate::engine::algorithms::record_domain_outcome(
                    state,
                    None,
                    "multiagent.conflict",
                    &conflict_strategy,
                    supported,
                );
            }
            state.store.audit(
                "room.conflict_resolved",
                json!({
                    "roomId": room_id,
                    "turns": outputs.len(),
                    "strategy": resolution["strategy"],
                    "outcome": resolution["outcome"],
                    "winnerAgentId": resolution["winner"][crate::fields::identity::AGENT_ID],
                }),
            );
            conflict_resolution = resolution.clone();
            patch_room(
                state,
                room_id,
                json!({"conflictResolution": conflict_resolution.clone()}),
            );
        }
        if let Some(index) = roster.iter().position(|id| id == &agent_id) {
            patch_room(
                state,
                room_id,
                json!({"nextSpeakerIndex":(index+1)%roster.len()}),
            );
        }
        let mentions = mentioned_agents(state, &roster, content).unwrap_or_default();
        let spoken = outputs
            .iter()
            .filter_map(|output| output[crate::fields::identity::AGENT_ID].as_str())
            .map(str::to_string)
            .collect::<HashSet<_>>();
        route_peers(
            &mut pending,
            &mentions,
            &agent_id,
            outputs.len(),
            budget,
            if mode == "discussion" {
                Some(&spoken)
            } else {
                None
            },
        );
        {
            let used = state.store.session_usage(session_id)["totalTokens"]
                .as_u64()
                .unwrap_or(0)
                .saturating_sub(usage_baseline);
            if used >= token_budget {
                checkpoint(
                    context, session_id, generation, source_id, &mode, &roster, &initial,
                    &pending, &outputs, budget, false, None,
                )?;
                return Ok(finish(
                    context,
                    room_id,
                    session_id,
                    "completed",
                    &outputs,
                    "token_budget",
                    None,
                ));
            }
        }
        checkpoint(
            context, session_id, generation, source_id, &mode, &roster, &initial, &pending,
            &outputs, budget, false, None,
        )?;
    }
    if stopped(context, session_id, generation) {
        return Ok(finish(
            context,
            room_id,
            session_id,
            "cancelled",
            &outputs,
            "stopped",
            None,
        ));
    }
    let reason = if outputs.len() >= budget {
        "turn_limit"
    } else if outputs.is_empty() {
        "waiting_for_mention"
    } else {
        "waiting_for_owner"
    };
    Ok(finish(
        context,
        room_id,
        session_id,
        "completed",
        &outputs,
        reason,
        None,
    ))
}

fn owner_message(
    context: &JobContext,
    input: &Value,
    session_id: &str,
    room_id: &str,
) -> Result<Value, String> {
    let messages = context.state.store.messages(session_id);
    if let Some(id) = input
        .get(crate::fields::identity::MESSAGE_ID)
        .or_else(|| input.get("sourceMessageId"))
        .and_then(Value::as_str)
    {
        return messages
            .into_iter()
            .find(|message| message["id"].as_str() == Some(id) && is_owner(message))
            .ok_or_else(|| "실제 주인 메시지가 대화방 기록에 없습니다.".into());
    }
    // /run compatibility is still one owner utterance, never one per agent.
    let text = input
        .get("goal")
        .or_else(|| input.get("input"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if text.is_empty() {
        return Err("대화 메시지가 비어 있습니다.".into());
    }
    let id = format!("room-owner:{}", context.job_id);
    if let Some(message) = messages
        .into_iter()
        .find(|message| message["id"].as_str() == Some(id.as_str()))
    {
        return Ok(message);
    }
    let saved=context.state.store.write_message(&json!({"id":id,"session_id":session_id,"role":"user","content":text,"agent_id":null,"metadata":{"authorKind":"owner","roomId":room_id}})).ok_or("주인 메시지를 저장할 수 없습니다.")?;
    context.state.bus.message(&saved);
    Ok(saved)
}
fn is_owner(message: &Value) -> bool {
    message["role"] == "user"
        && message["agent_id"].is_null()
        && message
            .pointer("/metadata/authorKind")
            .and_then(Value::as_str)
            == Some("owner")
}
/// Evidence is not only the acceptance-check list. A tool operation that
/// actually completed is evidence too; the previous count ignored it, so a
/// successful tool-using turn could display `evidenceCount: 0`.
/// Every speaker's report uses the exact execution that produced the
/// message, not a room-wide cumulative session counter. Provider receipts
/// and prompt composition estimates are intentionally kept separate.
fn speaker_model_accounting(state: &AppState, message: &Value) -> Value {
    let Some(execution_id)=message.pointer("/metadata/executionId").and_then(Value::as_str)
        else {return json!({"available":false,"reason":"message_missing_execution_id"})};
    let Some(execution)=state.store.get(crate::kinds::execution::EXECUTION,execution_id)
        else {return json!({"available":false,"executionId":execution_id,
            "reason":"execution_record_missing"})};
    let input=&execution["inputContext"];
    let usage=&message["metadata"]["usage"];
    json!({
        "available":true,"executionId":execution_id,
        "status":execution["status"],"taskOutcome":execution["taskOutcome"],
        "contextPolicy":execution["contextPolicy"],
        "modelCalls":execution["modelCalls"],
        "toolCalls":execution["toolCalls"],
        "modelCallUsage":input["modelCallUsage"],
        "provider":{
            "promptTokens":usage["promptTokens"],
            "completionTokens":usage["completionTokens"],
            "totalTokens":usage["totalTokens"],
            "cachedPromptTokens":usage["cachedPromptTokens"],
            "uncachedPromptTokens":usage["uncachedPromptTokens"],
            "estimated":usage["estimated"],
            "providerId":usage[crate::fields::identity::PROVIDER_ID],
            "model":usage["model"]
        },
        "estimatedInputComponents":{
            "persona":input["personaTokens"],
            "system":input["systemTokens"],
            "memory":input["memoryTokens"],
            "ownerState":input["ownerStateTokens"],
            "sharedState":input["sharedStateTokens"],
            "history":input["historyTokens"],
            "toolSchemas":input["toolSchemaTokens"],
            "total":input["totalInputTokens"]
        },
        "projectedPromptTokensEstimate":input["projectedInputTokensEstimate"],
        "providerExact":input["providerUsageExact"],
        "estimatedComponentsNotProviderBill":true
    })
}

fn message_evidence_count(state: &AppState, message: &Value) -> usize {
    let recorded = message["metadata"]["evidence"]
        .as_array()
        .map(|items| items.len())
        .unwrap_or(0);
    let operations = message["metadata"][crate::fields::identity::EXECUTION_ID]
        .as_str()
        .and_then(|run_id| state.store.execution_operations(run_id).ok())
        .map(|items| {
            items
                .iter()
                .filter(|operation| operation["status"].as_str() == Some("completed"))
                .count()
        })
        .unwrap_or(0);
    recorded + operations
}

fn newer_owner_message(state: &AppState, session_id: &str, source_id: &str) -> Option<String> {
    let messages = state.store.messages(session_id);
    let index = messages
        .iter()
        .position(|message| message["id"].as_str() == Some(source_id))?;
    messages[index + 1..]
        .iter()
        .rev()
        .find(|message| is_owner(message))
        .and_then(|message| message["id"].as_str())
        .map(str::to_string)
}
fn job_cancelled(context: &JobContext) -> bool {
    context
        .state
        .store
        .get(crate::kinds::job::JOB, &context.job_id)
        .is_some_and(|job| {
            job["cancelRequested"].as_bool() == Some(true) || job["status"] == "cancelled"
        })
}
fn stopped(context: &JobContext, session_id: &str, generation: u64) -> bool {
    job_cancelled(context)
        || context.state.cancellation_generation(session_id) != generation
        || context.state.is_cancelled(session_id)
}
fn patch_room(state: &AppState, room_id: &str, patch: Value) {
    if let Some(saved) = state
        .store
        .patch_if(crate::kinds::room::ROOM, room_id, "id", &json!(room_id), &patch)
    {
        state.bus.record(crate::kinds::room::ROOM, &saved);
    }
}
#[allow(clippy::too_many_arguments)]
fn checkpoint(
    context: &JobContext,
    session_id: &str,
    generation: u64,
    source_id: &str,
    mode: &str,
    roster: &[String],
    initial: &[String],
    pending: &VecDeque<String>,
    outputs: &[Value],
    budget: usize,
    in_flight: bool,
    active: Option<&str>,
) -> Result<(), String> {
    context.checkpoint(json!({"sessionId":session_id,"stepIndex":outputs.len(),"stepTotal":budget,"roomState":{"sessionId":session_id,"generation":generation,"sourceMessageId":source_id,"routingMode":mode,"roster":roster,"initialSpeakers":initial,"pendingSpeakers":pending,"turnBudget":budget,"outputs":outputs,"inFlight":in_flight,"activeAgentId":active}}))
}
fn finish(
    context: &JobContext,
    room_id: &str,
    session_id: &str,
    status: &str,
    outputs: &[Value],
    reason: &str,
    yielded: Option<&str>,
) -> Value {
    patch_room(
        &context.state,
        room_id,
        json!({"status":if status=="cancelled" {"paused"} else {"idle"},"activeAgentId":null,"pauseReason":reason,"yieldedToMessageId":yielded}),
    );
    context.state.store.audit("room.exchange_finished",json!({"roomId":room_id,"sessionId":session_id,"turns":outputs.len(),"status":status,"reason":reason}));
    context.emit(json!({"type":"room_finished","roomId":room_id,"sessionId":session_id,"status":status,"reason":reason}));
    // One completed exchange is one learning unit. The job is content-
    // addressed by its last message, so retries and duplicate completion do
    // not create duplicate knowledge.
    if status == "completed" && !outputs.is_empty() {
        let learning_enabled = context
            .state
            .store
            .get(crate::kinds::room::ROOM, room_id)
            .is_some_and(|room| room["autoLearning"].as_bool() == Some(true));
        if learning_enabled {
            // Snapshot the exchange this job actually completed. Re-reading the
            // session tail could pick up a newer owner message that arrived
            // while the final turn was finishing.
            if let Some(through) = outputs
                .iter()
                .rev()
                .find_map(|output| output[crate::fields::identity::MESSAGE_ID].as_str())
            {
                crate::engine::room_knowledge::enqueue_automatic(
                    &context.state,
                    room_id,
                    session_id,
                    through,
                );
            }
        }
    }
    json!({"roomId":room_id,"sessionId":session_id,"turns":outputs.len(),"status":status,"outputs":outputs,"pauseReason":reason,"yieldedToMessageId":yielded})
}
fn route_peers(
    pending: &mut VecDeque<String>,
    mentions: &[String],
    speaker: &str,
    used: usize,
    budget: usize,
    discussion_spoken: Option<&HashSet<String>>,
) {
    for id in mentions.iter().rev().filter(|id| id.as_str() != speaker) {
        // Discussion gives the selected cohort a chance to speak before an
        // already-spoken pair can consume all remaining turns mentioning one
        // another. Mentioned/round-robin conversations remain freely directed.
        if discussion_spoken.is_some_and(|spoken| {
            spoken.contains(id) && pending.iter().any(|next| !spoken.contains(next))
        }) {
            continue;
        }
        if let Some(index) = pending.iter().position(|next| next == id) {
            pending.remove(index);
            pending.push_front(id.clone());
        } else if used + pending.len() < budget {
            pending.push_front(id.clone());
        }
    }
}
fn routing_mode(state: &AppState, room: &Value) -> Result<String, String> {
    if let Some(mode) = room["routingMode"].as_str() {
        if matches!(mode, "discussion" | "round_robin" | "mentioned") {
            return Ok(mode.to_string());
        }
        return Err("응답 방식은 discussion, round_robin, mentioned 중 하나여야 합니다.".into());
    }
    let kernel = crate::engine::algorithms::choose_for_agent(
        state, "multiagent.roles", None, None,
    )
    .and_then(|algorithm| algorithm["implementation"].as_str().map(str::to_string))
    .unwrap_or_else(|| "discussion".into());
    Ok(match kernel.as_str() {
        "round-robin" => "round_robin".into(),
        "mentioned" => "mentioned".into(),
        _ => "discussion".into(),
    })
}
fn id_list(value: &Value) -> Result<Vec<String>, String> {
    let mut seen = HashSet::new();
    let ids = id_list_with_repeats(value)?
        .into_iter()
        .filter(|id| seen.insert(id.clone()))
        .collect::<Vec<_>>();
    if ids.len() > MAX_PARTICIPANTS {
        return Err("대화방 참가자는 최대 32명입니다.".into());
    }
    Ok(ids)
}
fn id_list_with_repeats(value: &Value) -> Result<Vec<String>, String> {
    value
        .as_array()
        .ok_or("참가 에이전트 ID 배열이 필요합니다.")?
        .iter()
        .map(|value| {
            value
                .as_str()
                .filter(|id| !id.trim().is_empty())
                .map(str::to_string)
                .ok_or_else(|| "유효하지 않은 에이전트 ID입니다.".into())
        })
        .collect()
}
fn participants(room: &Value) -> Result<Vec<String>, String> {
    let ids = id_list(&room["agentIds"])?;
    if ids.is_empty() {
        return Err("대화방 참가자가 없습니다.".into());
    }
    Ok(ids)
}
fn optional(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Mentions inside examples/code/quoted blocks are data, not routing commands.
fn mention_text(input: &str) -> String {
    let mut fenced = false;
    let mut inline = false;
    let mut out = String::new();
    for line in input.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            out.push('\n');
            continue;
        }
        if fenced || trimmed.starts_with('>') {
            out.push('\n');
            continue;
        }
        let mut quoted:Option<char>=None;
        for ch in line.chars() {
            if ch == '`' && quoted.is_none() {
                inline = !inline;
                out.push(' ');
            } else if inline {
                out.push(' ');
            } else if let Some(close)=quoted {
                if ch==close {quoted=None;}
                out.push(' ');
            } else if let Some(close)=match ch {
                '\''=>Some('\''),'"'=>Some('"'),'‘'=>Some('’'),'“'=>Some('”'),
                '「'=>Some('」'),'『'=>Some('』'),_=>None
            } {
                quoted=Some(close);
                out.push(' ');
            } else {
                out.push(ch);
            }
        }
        inline = false;
        out.push('\n');
    }
    out
}
fn mention_boundary(ch: Option<char>) -> bool {
    ch.is_none_or(|ch| !ch.is_alphanumeric() && !matches!(ch, '_' | '-' | '.'))
}
fn bare_mention_follows(after: &str) -> bool {
    if mention_boundary(after.chars().next()) {
        return true;
    }
    const PARTICLES: &[&str] = &[
        "야", "아", "님", "씨", "에게", "한테", "께", "가", "이", "는", "은", "도", "랑",
        "와", "과", "의",
    ];
    PARTICLES.iter().any(|particle| after.starts_with(particle))
}
/// A bare name in the middle of an example or report is not a routing command.
/// Permit a direct vocative anywhere; ordinary grammatical mentions must
/// begin an addressed clause (including a list led by another participant).
fn bare_name_is_address(before:&str,after:&str,names:&[String])->bool {
    if ["야","아","님","씨","에게","한테","께"].iter().any(|p|after.starts_with(p)){
        return true;
    }
    let lead=before.rsplit('\n').next().unwrap_or("").trim_start();
    if lead.is_empty(){return true;}
    names.iter().any(|name|{
        lead.strip_prefix(name).is_some_and(|rest| {
            let rest=rest.trim_start();
            rest.starts_with("와 ")||rest.starts_with("과 ")||rest.starts_with("랑 ")
                ||rest.starts_with(", ")||rest.starts_with(" 및 ")
        })
    })
}
/// Optional silence: a member may decline its turn instead of speaking.
fn is_silence(content: &str) -> bool {
    let text = content.trim();
    text.is_empty()
        || text.eq_ignore_ascii_case("(pass)")
        || text.eq_ignore_ascii_case("(pass.)")
        || text.eq_ignore_ascii_case("pass")
        || text.eq_ignore_ascii_case("pass.")
}

fn mentioned_agents(
    state: &AppState,
    roster: &[String],
    input: &str,
) -> Result<Vec<String>, String> {
    let text = mention_text(input).to_lowercase();
    let names=roster.iter().filter_map(|id|state.store.get(crate::kinds::agent::AGENT,id)
        .and_then(|agent|agent["name"].as_str().map(str::to_lowercase)))
        .collect::<Vec<_>>();
    let mut matches = Vec::new();
    for (order, id) in roster.iter().enumerate() {
        let agent = state
            .store
            .get(crate::kinds::agent::AGENT, id)
            .ok_or_else(|| format!("참가 에이전트를 찾을 수 없습니다: {id}"))?;
        let mut aliases = vec![id.to_lowercase()];
        if let Some(name) = agent["name"]
            .as_str()
            .filter(|name| !name.trim().is_empty())
        {
            aliases.push(name.to_lowercase());
        }
        aliases.sort();
        aliases.dedup();
        for alias in aliases {
            let marker = format!("@{alias}");
            for (position, _) in text.match_indices(&marker) {
                if mention_boundary(text[..position].chars().next_back())
                    && mention_boundary(text[position + marker.len()..].chars().next())
                {
                    matches.push((position, marker.len(), order, id.clone(), alias.clone()));
                }
            }
            // Owners often address a participant naturally ("샤르티아야",
            // "샤르티아에게") instead of typing an @mention. Treat a bare name
            // followed by a vocative/particle or a boundary as a direct target.
            if alias.chars().count() < 2 {
                continue;
            }
            for (position, _) in text.match_indices(&alias) {
                if text[..position].ends_with('@') {
                    continue;
                }
                if !mention_boundary(text[..position].chars().next_back()) {
                    continue;
                }
                let after = &text[position + alias.len()..];
                if bare_mention_follows(after)
                    && bare_name_is_address(&text[..position],after,&names) {
                    matches.push((position, alias.len(), order, id.clone(), alias.clone()));
                }
            }
        }
    }
    matches.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    for pair in matches.windows(2) {
        if pair[0].0 == pair[1].0 && pair[0].4 == pair[1].4 && pair[0].3 != pair[1].3 {
            return Err("같은 이름의 참가자가 있습니다. @에이전트ID로 지정하세요.".into());
        }
    }
    let mut seen = HashSet::new();
    Ok(matches
        .into_iter()
        .filter_map(|(_, _, _, id, _)| seen.insert(id.clone()).then_some(id))
        .collect())
}

#[cfg(test)]
mod pool_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn participant_model_pool_is_deduplicated_and_generic() {
        let dir = std::env::temp_dir().join(format!("dominion-pool-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let state = crate::state::AppState::new(
            config,
            crate::db::Store::open(&dir.join("db.sqlite")).unwrap(),
            crate::vault::Vault::open(&dir.join("keys.json")),
        );
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"a","providerId":"p1","model":"m1"}));
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"b","providerId":"p1","model":"m1"}));
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"c","providerId":"p2","model":"m2"}));
        let pool = model_pool(&state, &json!({"agentIds":["a","b","c"]}));
        assert_eq!(pool, vec![("p1".into(),"m1".into(),None),("p2".into(),"m2".into(),None)]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn explicit_room_models_override_agent_defaults() {
        let dir = std::env::temp_dir().join(format!("dominion-pool-explicit-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let state = crate::state::AppState::new(
            config,
            crate::db::Store::open(&dir.join("db.sqlite")).unwrap(),
            crate::vault::Vault::open(&dir.join("keys.json")),
        );
        state.store.put(crate::kinds::provider::PROVIDER, &json!({"id":"cloud","kind":"openai","baseUrl":"https://api.example.com/v1"}));
        state.store.put(crate::kinds::provider::PROVIDER, &json!({"id":"local","kind":"ollama","baseUrl":"http://127.0.0.1:11434/v1"}));
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"a","providerId":"cloud","model":"agent-default"}));
        let room = json!({
            "agentIds":["a"],
            "models":[
                {"providerId":"cloud","model":"picked-fast","reasoningEffort":"low"},
                {"providerId":"cloud","model":"picked-fast"},
                {"providerId":"local","model":"picked-local"}
            ]
        });
        let pool = model_pool(&state, &room);
        assert_eq!(
            pool,
            vec![
                ("cloud".into(), "picked-fast".into(), Some("low".into())),
                ("local".into(), "picked-local".into(), None)
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_disabled_room_provider_falls_back_to_participant_models() {
        let dir = std::env::temp_dir().join(format!("dominion-pool-off-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let state = crate::state::AppState::new(
            config,
            crate::db::Store::open(&dir.join("db.sqlite")).unwrap(),
            crate::vault::Vault::open(&dir.join("keys.json")),
        );
        state.store.put(crate::kinds::provider::PROVIDER, &json!({"id":"cloud","kind":"openai","baseUrl":"https://api.example.com/v1"}));
        state.store.put(crate::kinds::provider::PROVIDER, &json!({"id":"off","kind":"openai","baseUrl":"https://off.example.com/v1","enabled":false}));
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"a","providerId":"cloud","model":"agent-model"}));
        let room = json!({
            "agentIds":["a"],
            "models":[
                {"providerId":"off","model":"dead-route"},
                {"providerId":"cloud","model":"picked"}
            ]
        });
        let pool = model_pool(&state, &room);
        assert_eq!(pool, vec![("cloud".into(), "picked".into(), None)]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn participant_model_pool_keeps_local_and_cloud_routes() {
        let dir = std::env::temp_dir().join(format!("dominion-pool-local-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let state = crate::state::AppState::new(
            config,
            crate::db::Store::open(&dir.join("db.sqlite")).unwrap(),
            crate::vault::Vault::open(&dir.join("keys.json")),
        );
        state.store.put(crate::kinds::provider::PROVIDER, &json!({"id":"local","kind":"mlx","local":true,"baseUrl":"http://127.0.0.1:1234/v1"}));
        state.store.put(crate::kinds::provider::PROVIDER, &json!({"id":"cloud","kind":"openai","baseUrl":"https://api.example.com/v1"}));
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"a","providerId":"local","model":"mlx-7b"}));
        state.store.put(crate::kinds::agent::AGENT, &json!({"id":"b","providerId":"cloud","model":"free-model"}));
        let pool = model_pool(&state, &json!({"agentIds":["a","b"]}));
        assert_eq!(
            pool,
            vec![
                ("local".into(), "mlx-7b".into(), None),
                ("cloud".into(), "free-model".into(), None)
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        sync::{Arc, Mutex},
    };

    fn test_state() -> (AppState, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("dominion-shared-room-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let store = crate::db::Store::open(&config.db_path()).unwrap();
        let vault = crate::vault::Vault::open(&config.key_path());
        let state = AppState::new(config, store, vault);
        for (id, name) in [("a", "가람"), ("b", "나루"), ("c", "다온")] {
            state.store.put(crate::kinds::agent::AGENT,
                &json!({"id":id,"name":name,"providerId":"p","model":"test"}),
            );
        }
        state.store.put(crate::kinds::room::ROOM,&json!({"id":"r","name":"우리 대화방","agentIds":["a","b","c"],"routingMode":"discussion","rounds":1,"maxTurns":6,"toolsEnabled":false,"autoLearning":false}));
        (state, dir)
    }
    fn room(state: &AppState) -> Value {
        state.store.get(crate::kinds::room::ROOM, "r").unwrap()
    }

    #[test]
    fn natural_language_vocative_targets_only_the_named_agent() {
        let (state, dir) = test_state();
        for (id, name) in [("s", "샤르티아"), ("a", "아인즈"), ("b", "알베도")] {
            state
                .store
                .put(crate::kinds::agent::AGENT, &json!({"id":id,"name":name}));
        }
        let roster = vec!["s".to_string(), "a".to_string(), "b".to_string()];
        assert_eq!(
            mentioned_agents(&state, &roster, "샤르티아야 니가 결과를 가져와봐라").unwrap(),
            vec!["s".to_string()]
        );
        assert_eq!(
            mentioned_agents(&state, &roster, "샤르티아에게 시켜").unwrap(),
            vec!["s".to_string()]
        );
        assert_eq!(
            mentioned_agents(&state, &roster, "아인즈와 알베도가 확인해").unwrap(),
            vec!["a".to_string(), "b".to_string()]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn quoted_or_explanatory_names_never_route_an_entire_room_to_one_agent(){
        let (state,dir)=test_state();
        for (id,name) in [("s","샤르티아"),("a","아인즈"),("b","알베도")] {
            state.store.put(crate::kinds::agent::AGENT,&json!({"id":id,"name":name})).unwrap();
        }
        let roster=vec!["s".to_string(),"a".to_string(),"b".to_string()];
        for prompt in [
            "예시 문장에 '샤르티아'라고 썼습니다. 모두 자기 숫자를 말하세요.",
            "예시: \"샤르티아\"는 과거에 말한 숫자를 기억합니다.",
            "참고 자료에는 ‘샤르티아’라는 이름이 있습니다.",
            "예시 문장에 샤르티아 이름을 넣었습니다. 모두 답하세요.",
            "앞선 답변에서는 샤르티아가 이미 말했습니다. 다시 전원이 답하세요.",
        ] {
            assert!(mentioned_agents(&state,&roster,prompt).unwrap().is_empty(),
                "quoted/example participant name must not silence others: {prompt}");
        }
        assert_eq!(mentioned_agents(&state,&roster,"샤르티아야 숫자 말해봐").unwrap(),
            vec!["s"]);
        assert_eq!(mentioned_agents(&state,&roster,"아인즈와 알베도가 검토해").unwrap(),
            vec!["a","b"]);
        assert_eq!(mentioned_agents(&state,&roster,"예시 이름은 '@샤르티아'이고 @아인즈 답해").unwrap(),
            vec!["a"]);
        drop(state);let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn room_evidence_count_includes_completed_tool_operations() {
        let (state, dir) = test_state();
        state
            .store
            .put(crate::kinds::execution::EXECUTION, &json!({"id":"run-1","sessionId":"s","agentId":"a"}));
        state.store.put(crate::kinds::execution::EXECUTION_OPERATION,
            &json!({"id":"op-ok","runId":"run-1","tool":"workspace_list","status":"completed"}),
        );
        state.store.put(crate::kinds::execution::EXECUTION_OPERATION,
            &json!({"id":"op-fail","runId":"run-1","tool":"workspace_write","status":"failed"}),
        );
        assert_eq!(
            message_evidence_count(&state, &json!({"metadata":{"executionId":"run-1"}})),
            1
        );
        assert_eq!(
            message_evidence_count(
                &state,
                &json!({"metadata":{"evidence":[{"id":"e1"},{"id":"e2"}]}})
            ),
            2
        );
        assert_eq!(
            message_evidence_count(
                &state,
                &json!({"metadata":{"executionId":"run-1","evidence":[{"id":"e1"}]}})
            ),
            2
        );
        let _ = std::fs::remove_dir_all(dir);
    }
    fn save_owner_job(state: &AppState, id: &str, text: &str) -> Value {
        let session = ensure_room_session(state, "r").unwrap();
        let sid = session["id"].as_str().unwrap();
        let message=state.store.write_message(&json!({"id":format!("{id}:owner"),"session_id":sid,"role":"user","content":text,"metadata":{"authorKind":"owner","roomId":"r"}})).unwrap();
        state.store.put(crate::kinds::job::JOB,&json!({"id":id,"kind":"room","status":"running","input":{"roomId":"r","sessionId":sid,"messageId":message["id"],"sourceMessageId":message["id"],"input":text,"generation":state.cancellation_generation(sid),"roomSnapshot":room(state),"explicitAgentIds":false}})).unwrap()
    }
    type Callback = Arc<dyn Fn(usize, &Value) + Send + Sync>;
    async fn provider(
        state: &AppState,
        deltas: Vec<Value>,
        callback: Option<Callback>,
    ) -> (tokio::task::JoinHandle<()>, Arc<Mutex<Vec<Value>>>) {
        use axum::{extract::State, routing::post, Json, Router};
        #[derive(Clone)]
        struct Mock {
            deltas: Arc<Vec<Value>>,
            bodies: Arc<Mutex<Vec<Value>>>,
            callback: Option<Callback>,
        }
        async fn handle(
            State(mock): State<Mock>,
            Json(body): Json<Value>,
        ) -> ([(&'static str, &'static str); 1], String) {
            let index = {
                let mut bodies = mock.bodies.lock().unwrap();
                let index = bodies.len();
                bodies.push(body.clone());
                index
            };
            if let Some(callback) = &mock.callback {
                callback(index, &body);
            }
            let delta = mock
                .deltas
                .get(index)
                .cloned()
                .unwrap_or(json!({"content":"좋아, 주인 이야기를 기다릴게."}));
            let stream = format!(
                "data: {}\n\ndata: [DONE]\n\n",
                json!({"choices":[{"delta":delta}]})
            );
            ([("content-type", "text/event-stream")], stream)
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        state.store.put(crate::kinds::provider::PROVIDER,&json!({"id":"p","name":"mock","baseUrl":format!("http://127.0.0.1:{port}/v1"),"model":"test","enabled":true,"toolMode":"native"}));
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let router = Router::new()
            .route("/v1/chat/completions", post(handle))
            .with_state(Mock {
                deltas: Arc::new(deltas),
                bodies: bodies.clone(),
                callback,
            });
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        (server, bodies)
    }
    fn text_delta(text: &str) -> Value {
        json!({"content":text})
    }
    fn run_context(state: &AppState, id: &str) -> JobContext {
        JobContext::new(state.clone(), id.to_string())
    }

    #[test]
    fn room_session_is_stable_and_cannot_adopt_private_or_other_room_chat() {
        let (state, dir) = test_state();
        let first = ensure_room_session(&state, "r").unwrap();
        let second = ensure_room_session(&state, "r").unwrap();
        assert_eq!(first["id"], second["id"]);
        assert_eq!(state.store.count(crate::kinds::session::SESSION), 1);
        state
            .store
            .put(crate::kinds::session::SESSION, &json!({"id":"private","title":"private"}));
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"sessionId":"private"}),
        );
        assert!(ensure_room_session(&state, "r").is_err());
        state
            .store
            .put(crate::kinds::session::SESSION, &json!({"id":"other-room","roomId":"other"}));
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"sessionId":"other-room"}),
        );
        assert!(ensure_room_session(&state, "r").is_err());
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn short_casual_requests_use_a_small_speaker_window() {
        let (state, dir) = test_state();
        for (id, name) in [("d", "라온"), ("e", "마루")] {
            state.store.put(crate::kinds::agent::AGENT,
                &json!({"id":id,"name":name,"providerId":"p","model":"test"}),
            );
        }
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"agentIds":["a","b","c","d","e"],"maxTurns":0}),
        );
        let config = room(&state);
        let casual = plan_speakers(&state, &config, "안녕", None).unwrap();
        assert_eq!(casual.len(), 2);
        assert!(casual.contains(&"a".to_string()));
        let everyone = plan_speakers(&state, &config, "다 같이 얘기하자", None).unwrap();
        assert_eq!(everyone, vec!["a", "b", "c", "d", "e"]);
        let mentioned = plan_speakers(&state, &config, "@나루 답해", None).unwrap();
        assert_eq!(mentioned, vec!["b"]);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pool_slots_are_stable_and_distinct_for_participants() {
        let roster = vec!["a".to_string(), "b".to_string()];
        assert_eq!(pool_slot(&roster, "a", 2), 0);
        assert_eq!(pool_slot(&roster, "b", 2), 1);
        assert_eq!(pool_slot(&roster, "a", 2), pool_slot(&roster, "a", 2));
    }

    #[test]
    fn routing_modes_respect_owner_selection_ids_and_real_mentions() {
        let (state, dir) = test_state();
        let mut config = room(&state);
        assert_eq!(
            plan_speakers(&state, &config, "@나루 너부터", None).unwrap(),
            vec!["b"]
        );
        config["routingMode"] = json!("round_robin");
        config["nextSpeakerIndex"] = json!(2);
        assert_eq!(
            plan_speakers(&state, &config, "안녕", None).unwrap(),
            vec!["c"]
        );
        config["routingMode"] = json!("mentioned");
        assert!(plan_speakers(&state, &config, "안녕", None)
            .unwrap()
            .is_empty());
        assert_eq!(
            plan_speakers(&state, &config, "@b 그리고 @가람", None).unwrap(),
            vec!["b", "a"]
        );
        assert_eq!(
            plan_speakers(&state, &config, "안녕", Some(&json!(["c", "c", "a"]))).unwrap(),
            vec!["c", "a"]
        );
        assert!(plan_speakers(&state, &config, "안녕", Some(&json!(["outsider"]))).is_err());
        assert!(plan_speakers(
            &state,
            &config,
            "예시 `@가람`\n> @나루\n```text\n@다온\n```\nmail@b @가람이야",
            None
        )
        .unwrap()
        .is_empty());
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn shared_conversation_stores_owner_once_and_every_agent_sees_previous_peers() {
        let (state, dir) = test_state();
        let (server, bodies) = provider(
            &state,
            vec![
                text_delta("첫 번째 관점"),
                text_delta("첫 번째 의견에 답할게"),
                text_delta("둘의 의견을 보고 내 생각"),
            ],
            None,
        )
        .await;
        let job = save_owner_job(&state, "j", "다 같이 오늘 편하게 얘기하자");
        let context = run_context(&state, "j");
        let result = run(&context, &job).await.unwrap();
        assert_eq!(result["status"], "completed");
        assert_eq!(result["turns"], 3);
        let messages = state.store.messages("room:r");
        assert_eq!(
            messages
                .iter()
                .filter(|message| message["role"] == "user")
                .count(),
            1
        );
        let speakers = messages
            .iter()
            .filter(|message| message["role"] == "assistant")
            .map(|message| message["agent_id"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(speakers, vec!["a", "b", "c"]);
        let requests = bodies.lock().unwrap();
        assert_eq!(requests.len(), 3);
        for body in requests.iter() {
            assert_eq!(
                body["messages"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|message| message["role"] == "user"
                        && message["content"]
                            .as_str()
                            .is_some_and(|content| content.ends_with("오늘 편하게 얘기하자")))
                    .count(),
                1
            );
        }
        assert!(requests[1]["messages"].to_string().contains("첫 번째 관점"));
        assert!(requests[2]["messages"].to_string().contains("첫 번째 관점"));
        assert!(requests[2]["messages"]
            .to_string()
            .contains("첫 번째 의견에 답할게"));
        assert_eq!(
            state.store.get(crate::kinds::job::JOB, "j").unwrap()["roomState"]["inFlight"],
            false
        );
        drop(requests);
        server.abort();
        drop(context);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn mentioned_agents_can_reply_to_each_other_without_fabricated_owner_turns() {
        let (state, dir) = test_state();
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"routingMode":"mentioned","maxTurns":5}),
        );
        let (server, _) = provider(
            &state,
            vec![
                text_delta("@나루 너는 어때?"),
                text_delta("@다온 같이 얘기해보자"),
                text_delta("내 생각은 이래"),
            ],
            None,
        )
        .await;
        let job = save_owner_job(&state, "j", "@가람 오늘 어땠어?");
        let result = run(&run_context(&state, "j"), &job).await.unwrap();
        assert_eq!(result["turns"], 3);
        // Each participant receives an independent durable source cursor.
        for id in ["a","b","c"] {
            let cursor=state.store.room_agent_read("r","room:r",id)
                .unwrap().expect("completed speaker must advance its cursor");
            assert_eq!(cursor["sourceMessageId"],"j:owner");
            let reply=state.store.message(cursor["replyMessageId"].as_str().unwrap())
                .expect("cursor reply must exist in committed transcript");
            assert_eq!(reply["agent_id"],id);
            assert_eq!(reply["metadata"]["replyToMessageId"],"j:owner");
        }
        assert_eq!(
            result["outputs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|output| output[crate::fields::identity::AGENT_ID].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["a", "b", "c"]
        );
        assert_eq!(
            state
                .store
                .messages("room:r")
                .iter()
                .filter(|message| message["role"] == "user")
                .count(),
            1
        );
        server.abort();
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn an_explicit_turn_cap_keeps_all_room_speakers() {
        let (state, dir) = test_state();
        let mut ids = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        for index in 4..=9 {
            let id = format!("a{index}");
            state.store.put(crate::kinds::agent::AGENT,
                &json!({"id":id,"name":format!("참가자{index}"),"providerId":"p","model":"test"}),
            );
            ids.push(id);
        }
        let mut room = json!({
            "id":"r","agentIds":ids,"routingMode":"discussion","rounds":1,"maxTurns":9
        });
        assert_eq!(speaker_window(&state, &room, "다시 인사해봐", &ids).len(), 9);
        assert_eq!(speaker_window(&state, &room, "나머지도 말해라", &ids).len(), 9);
        room["maxTurns"] = json!(0);
        assert_eq!(speaker_window(&state, &room, "짧게 말해", &ids).len(), 2);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn discussion_follows_mentions_and_leaves_others_silent() {
        let (state, dir) = test_state();
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"routingMode":"discussion","rounds":1,"maxTurns":3}),
        );
        let (server, bodies) = provider(&state, vec![text_delta("내 생각은 이래")], None).await;
        let job = save_owner_job(&state, "mention-cohort", "@나루 오늘 어땠어?");
        let result = run(&run_context(&state, "mention-cohort"), &job).await.unwrap();
        assert_eq!(result["turns"], 1);
        assert_eq!(result["outputs"][0][crate::fields::identity::AGENT_ID], "b");
        assert_eq!(bodies.lock().unwrap().len(), 1);
        server.abort();
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn pass_marker_is_silence_and_does_not_store_a_message() {
        let (state, dir) = test_state();
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"routingMode":"discussion","rounds":1,"maxTurns":2}),
        );
        let (server, bodies) = provider(
            &state,
            vec![text_delta("(pass)"), text_delta("나는 말할게")],
            None,
        )
        .await;
        let job = save_owner_job(&state, "pass-silence", "둘이 얘기해봐");
        let result = run(&run_context(&state, "pass-silence"), &job).await.unwrap();
        assert_eq!(result["turns"], 1);
        let speakers = result["outputs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|output| output[crate::fields::identity::AGENT_ID].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(speakers, vec!["b"]);
        assert_eq!(bodies.lock().unwrap().len(), 2);
        server.abort();
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn utterance_cap_silences_the_capped_agent_without_a_model_call() {
        let (state, dir) = test_state();
        state.store
            .put(crate::kinds::agent::AGENT,
                &json!({"id":"a","name":"가람","providerId":"p","model":"test","maxUtterances":1}),
            )
            .unwrap();
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"routingMode":"discussion","rounds":2,"maxTurns":6}),
        );
        let (server, bodies) = provider(
            &state,
            vec![
                text_delta("첫 발언"),
                text_delta("둘째"),
                text_delta("셋째"),
                text_delta("넷째"),
                text_delta("다섯째"),
            ],
            None,
        )
        .await;
        let job = save_owner_job(&state, "utterance-cap", "다들 얘기해봐");
        let result = run(&run_context(&state, "utterance-cap"), &job).await.unwrap();
        // a speaks once (cap), then the second round's a-slot is a silent skip:
        // no model call is spent on a capped speaker.
        let speakers = result["outputs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|output| output[crate::fields::identity::AGENT_ID].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(speakers, vec!["a", "b", "c", "b", "c"]);
        assert_eq!(result["turns"], 5);
        assert_eq!(bodies.lock().unwrap().len(), 5);
        server.abort();
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn peer_loops_are_bounded_and_owner_interjection_yields_at_boundary() {
        let (state, dir) = test_state();
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"routingMode":"mentioned","maxTurns":3}),
        );
        let (server, _) = provider(
            &state,
            vec![
                text_delta("@나루 말해줘"),
                text_delta("@가람 너도"),
                text_delta("@나루 다시"),
            ],
            None,
        )
        .await;
        let job = save_owner_job(&state, "loop", "@가람 얘기해봐");
        let result = run(&run_context(&state, "loop"), &job).await.unwrap();
        assert_eq!(result["turns"], 3);
        assert_eq!(result["pauseReason"], "turn_limit");
        server.abort();
        // The one-shot owner interjection must release its DB clone after
        // firing, even if Axum keeps the HTTP connection task alive.
        let state_clone = Arc::new(Mutex::new(Some(state.clone())));
        let callback: Callback = Arc::new(move |index, _| {
            if index == 0 {
                let state_clone = state_clone.lock().unwrap().take().unwrap();
                state_clone.store.write_message(&json!({"id":"new-owner","session_id":"room:r","role":"user","content":"잠깐, 새 주제로 바꿔","metadata":{"authorKind":"owner","roomId":"r"}}));
            }
        });
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"routingMode":"discussion","maxTurns":6}),
        );
        let (server, _) = provider(&state, vec![text_delta("알겠어")], Some(callback)).await;
        let job = save_owner_job(&state, "interject", "이번 주제에 대해 얘기하자");
        let result = run(&run_context(&state, "interject"), &job).await.unwrap();
        assert_eq!(result["turns"], 1);
        assert_eq!(result["yieldedToMessageId"], "new-owner");
        server.abort();
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn stopped_generation_and_uncertain_turns_never_replay() {
        let (state, dir) = test_state();
        let job = save_owner_job(&state, "j", "얘기하자");
        state.cancel_session("room:r");
        let result = run(&run_context(&state, "j"), &job).await.unwrap();
        assert_eq!(result["status"], "cancelled");
        assert_eq!(state.store.count(crate::kinds::execution::EXECUTION), 0);
        let job=state.store.put(crate::kinds::job::JOB,&json!({"id":"uncertain","status":"running","input":{"roomId":"r"},"roomState":{"sessionId":"room:r","inFlight":true}})).unwrap();
        let result = run(&run_context(&state, "uncertain"), &job).await.unwrap();
        assert_eq!(result["status"], "needs_review");
        assert_eq!(state.store.count(crate::kinds::execution::EXECUTION), 0);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn opted_in_owner_command_executes_real_tools_with_frozen_policy_and_evidence() {
        let (state, dir) = test_state();
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"agentIds":["a"],"maxTurns":1,"toolsEnabled":true,"contextBudgetTokens":1}),
        );
        state
            .store
            .put(crate::kinds::policy::POLICY, &json!({"id":"default","autoApproveAll":true}));
        let tool = json!({"tool_calls":[{"index":0,"id":"write-proof","type":"function","function":{"name":"workspace_write","arguments":json!({"path":"owner-proof.txt","content":"executed by Rust"}).to_string()}}]});
        let (server, bodies) = provider(
            &state,
            vec![tool, text_delta("파일을 실제로 저장했어")],
            None,
        )
        .await;
        let job = save_owner_job(
            &state,
            "tools",
            "내 컴퓨터에 owner-proof.txt 파일을 만들어줘",
        );
        // A queued message keeps the permission snapshot granted by its owner;
        // later UI changes cannot silently widen this particular job's policy.
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"toolsEnabled":false}),
        );
        let result = run(&run_context(&state, "tools"), &job).await.unwrap();
        assert_eq!(result["status"], "completed");
        assert_eq!(
            std::fs::read_to_string(dir.join("owner-proof.txt")).unwrap(),
            "executed by Rust"
        );
        assert!(bodies.lock().unwrap()[0]["tools"]
            .as_array()
            .is_some_and(|tools| !tools.is_empty()));
        let operations = state.store.all(crate::kinds::execution::EXECUTION_OPERATION);
        assert_eq!(state.store.all(crate::kinds::execution::EXECUTION)[0]["contextPolicy"],"native-work-context");
        assert_eq!(operations.len(), 1);
        assert_eq!(operations[0]["status"], "completed");
        assert_eq!(operations[0]["tool"], "workspace_write");
        assert_eq!(operations[0]["arguments"]["path"], "owner-proof.txt");
        assert_eq!(
            state
                .store
                .messages("room:r")
                .iter()
                .filter(|message| message["role"] == "user")
                .count(),
            1
        );
        server.abort();
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn completed_checkpoints_and_compatibility_runs_do_not_repeat_owner_or_speakers() {
        let (state, dir) = test_state();
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"agentIds":["a"],"maxTurns":1}),
        );
        let (server, bodies) = provider(&state, vec![text_delta("안녕")], None).await;
        let job=state.store.put(crate::kinds::job::JOB,&json!({"id":"legacy","status":"running","input":{"roomId":"r","goal":"안녕","generation":0}})).unwrap();
        let context = run_context(&state, "legacy");
        let first = run(&context, &job).await.unwrap();
        assert_eq!(first["turns"], 1);
        let checkpoint = state.store.get(crate::kinds::job::JOB, "legacy").unwrap();
        let second = run(&context, &checkpoint).await.unwrap();
        assert_eq!(second["turns"], 1);
        assert_eq!(bodies.lock().unwrap().len(), 1);
        assert_eq!(
            state
                .store
                .messages("room:r")
                .iter()
                .filter(|message| message["role"] == "user")
                .count(),
            1
        );
        server.abort();
        drop(context);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn nine_participants_share_one_owner_message_and_all_speak() {
        let (state, dir) = test_state();
        let ids = (1..=9)
            .map(|index| format!("agent-{index}"))
            .collect::<Vec<_>>();
        for id in &ids {
            state.store.put(crate::kinds::agent::AGENT,
                &json!({"id":id,"name":id,"providerId":"p","model":"test"}),
            );
        }
        state.store.patch_if(crate::kinds::room::ROOM,
            "r",
            "id",
            &json!("r"),
            &json!({"agentIds":ids,"maxTurns":9}),
        );
        let deltas = (1..=9)
            .map(|index| text_delta(&format!("{index}번 참가자의 의견")))
            .collect();
        let (server, bodies) = provider(&state, deltas, None).await;
        let job = save_owner_job(&state, "nine", "다 같이 편하게 얘기해보자");
        let result = run(&run_context(&state, "nine"), &job).await.unwrap();
        assert_eq!(result["turns"], 9);
        assert!(result["outputs"].as_array().unwrap().iter().all(|output|
            output["elapsedMs"].as_u64().is_some()),
            "each persisted speaker output should contain measured latency");
        let messages = state.store.messages("room:r");
        assert_eq!(
            messages
                .iter()
                .filter(|message| message["role"] == "user")
                .count(),
            1
        );
        assert_eq!(
            messages
                .iter()
                .filter(|message| message["role"] == "assistant")
                .map(|message| message["agent_id"].as_str().unwrap().to_string())
                .collect::<Vec<_>>(),
            ids
        );
        assert_eq!(bodies.lock().unwrap().len(), 9);
        server.abort();
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn nine_participants_three_owner_turns_complete_thirty_messages_with_selective_work_context() {
        let (state, dir) = test_state();
        let ids=(1..=9).map(|index|format!("agent-{index}")).collect::<Vec<_>>();
        for id in &ids {
            state.store.put(crate::kinds::agent::AGENT,&json!({
                "id":id,"name":id,"providerId":"p","model":"test",
            })).unwrap();
        }
        state.store.patch_if(crate::kinds::room::ROOM,"r","id",&json!("r"),&json!({
            "agentIds":ids,"rounds":1,"maxTurns":9,
            "toolsEnabled":true,"autoLearning":false,
            "contextBudgetTokens":1,
        })).unwrap();
        let deltas=(0..27).map(|index|
            text_delta(&format!("SPEAKER_RESPONSE_{index:02}")))
            .collect::<Vec<_>>();
        let (server,bodies)=provider(&state,deltas,None).await;
        for turn in 0..3 {
            let id=format!("three-owner-{turn}");
            let job=save_owner_job(&state,&id,
                &format!("파일 결과에 대해 각자 의견을 말해주세요. 라운드 {turn}"));
            let result=run(&run_context(&state,&id),&job).await.unwrap();
            assert_eq!(result["status"],"completed","round {turn}: {result}");
            assert_eq!(result["turns"],9,"round {turn}: {result}");
            let unique=result["outputs"].as_array().unwrap().iter()
                .filter_map(|item|item[crate::fields::identity::AGENT_ID].as_str())
                .collect::<HashSet<_>>();
            assert_eq!(unique.len(),9,"round {turn}: every agent must speak");
        }
        let transcript=state.store.messages("room:r");
        assert_eq!(transcript.len(),30,"3 owner + 27 distinct agent messages");
        assert_eq!(transcript.iter().filter(|m|m["role"]=="user").count(),3);
        assert_eq!(transcript.iter().filter(|m|m["role"]=="assistant").count(),27);
        assert_eq!(bodies.lock().unwrap().len(),27);
        let all=state.store.all(crate::kinds::execution::EXECUTION);
        assert_eq!(all.len(),27);
        assert!(all.iter().all(|run|
            run["contextPolicy"]=="native-work-context"
            && run["inputContext"]["conversationSelection"]=="room-selective-v1"
            && run["inputContext"]["selectedMessageIds"].is_array()
        ),"work tools must retain selected room history on all 27 executions");
        let bodies=bodies.lock().unwrap();
        let third_round_first=&bodies[18];
        let encoded=third_round_first.to_string();
        assert!(!encoded.contains("SPEAKER_RESPONSE_00"),
            "third owner turn must not resend unrelated first-turn peer replies");
        assert!(encoded.contains("SPEAKER_RESPONSE_09"),
            "last committed peer conversation must remain available to next owner turn");
        drop(bodies);
        server.abort();
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn discussion_mentions_cannot_starve_the_remaining_first_speakers() {
        let mut pending = VecDeque::from(vec!["c".to_string()]);
        let spoken = HashSet::from(["a".to_string(), "b".to_string()]);
        route_peers(&mut pending, &["a".to_string()], "b", 2, 6, Some(&spoken));
        assert_eq!(pending, VecDeque::from(vec!["c".to_string()]));
        route_peers(&mut pending, &["a".to_string()], "b", 2, 6, None);
        assert_eq!(
            pending,
            VecDeque::from(vec!["a".to_string(), "c".to_string()])
        );
    }
    #[test]
    fn stable_room_session_reads_do_not_publish_record_refresh_events() {
        let (state, dir) = test_state();
        let mut events = state.bus.subscribe();
        let first = ensure_room_session(&state, "r").unwrap();
        let initial = events.try_recv().unwrap();
        assert_eq!(initial["type"], "record");
        assert_eq!(initial["kind"], "room");
        let record = room(&state);
        for _ in 0..10 {
            assert_eq!(ensure_room_session(&state, "r").unwrap()["id"], first["id"]);
        }
        assert!(matches!(
            events.try_recv(),
            Err(tokio::sync::broadcast::error::TryRecvError::Empty)
        ));
        assert_eq!(room(&state), record);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn speaker_accounting_joins_only_the_owning_execution_and_marks_estimates() {
        let (state,dir)=test_state();
        state.store.put(crate::kinds::execution::EXECUTION,&json!({
            "id":"speaker-a-run","sessionId":"room:r","agentId":"a",
            "status":"completed","taskOutcome":"answered_unverified",
            "modelCalls":2,"toolCalls":1,
            "inputContext":{"personaTokens":36,"systemTokens":150,
                "sharedStateTokens":120,"memoryTokens":null,
                "historyTokens":250,"toolSchemaTokens":0,
                "totalInputTokens":556,"projectedInputTokensEstimate":540,
                "modelCallUsage":[{"completedCallIndex":1,"promptTokens":400,
                    "cachedPromptTokens":null,"newPromptTokens":null,
                    "usageExact":true},{"completedCallIndex":2,
                    "promptTokens":210,"cachedPromptTokens":80,"newPromptTokens":130,
                    "usageExact":true}],
                "providerUsageExact":true}
        })).unwrap();
        state.store.put(crate::kinds::execution::EXECUTION,&json!({
            "id":"speaker-b-run","sessionId":"room:r","agentId":"b",
            "modelCalls":9,"inputContext":{"totalInputTokens":9000}
        })).unwrap();
        let msg=json!({"id":"response-a","metadata":{
            "executionId":"speaker-a-run","usage":{
                "promptTokens":610,"completionTokens":42,
                "totalTokens":652,"cachedPromptTokens":null,
                "estimated":false,"providerId":"p","model":"m"
            }
        }});
        let accounting=speaker_model_accounting(&state,&msg);
        assert_eq!(accounting[crate::fields::identity::EXECUTION_ID],"speaker-a-run");
        assert_eq!(accounting["modelCalls"],2);
        assert_eq!(accounting["provider"]["promptTokens"],610);
        assert_eq!(accounting["estimatedInputComponents"]["total"],556);
        assert_eq!(accounting["estimatedInputComponents"]["memory"],Value::Null);
        assert_eq!(accounting["provider"]["cachedPromptTokens"],Value::Null);
        assert_eq!(accounting["modelCallUsage"][0]["newPromptTokens"],Value::Null,
            "unknown cache reads must never be converted to zero");
        assert_eq!(accounting["modelCallUsage"][1]["newPromptTokens"],130);
        assert_eq!(accounting["modelCallUsage"].as_array().unwrap().len(),2);
        assert_eq!(accounting["providerExact"],true);
        assert_eq!(speaker_model_accounting(&state,&json!({}))["available"],false);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn default_room_routing_uses_the_multiagent_roles_algorithm() {
        let (state, dir) = test_state();
        crate::engine::algorithms::seed(&state);
        for mut algorithm in state.store.all(crate::kinds::improvement::ALGORITHM) {
            if algorithm["kind"].as_str() != Some("multiagent.roles") {
                continue;
            }
            algorithm["status"] = json!(if algorithm["implementation"].as_str()
                == Some("mentioned") { "active" } else { "disabled" });
            state.store.put(crate::kinds::improvement::ALGORITHM, &algorithm);
        }
        let room = json!({"agentIds":["a","b","c"]});
        assert_eq!(routing_mode(&state, &room).unwrap(), "mentioned");
        let explicit = json!({"agentIds":["a","b","c"],"routingMode":"round_robin"});
        assert_eq!(routing_mode(&state, &explicit).unwrap(), "round_robin");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod explicit_cohort_tests {
    #[test]fn room_defaults_cap_the_speaker_round_multiplier(){
        // 9 speakers, everyone called: old default 9x3=27 model calls per
        // owner message, new default 9x1=9. That is a 67% call reduction
        // before any caching, and the token/output ceilings bound the rest.
        let speakers=9usize;
        let old_calls=speakers*3;
        let new_calls=speakers*(super::DEFAULT_ROUNDS as usize);
        assert_eq!((old_calls,new_calls),(27,9));
        assert_eq!(super::DEFAULT_TOKEN_BUDGET,50_000);
        assert_eq!(super::DEFAULT_MAX_OUTPUT_TOKENS,1_024);
        assert!(super::DEFAULT_MAX_OUTPUT_TOKENS*8<=8_192);
    }
    #[test]fn selected_roster_survives_peer_mentions(){
        let initial=vec!["a".to_string(),"b".to_string()];
        assert_eq!(super::selected_discussion_cohort(true,&initial,vec!["b".into()]),initial);
        assert_eq!(super::selected_discussion_cohort(false,&initial,vec!["b".into()]),vec!["b".to_string()]);
    }
}
fn selected_discussion_cohort(explicit:bool,initial:&[String],inferred:Vec<String>)->Vec<String>{
    if explicit { initial.to_vec() } else { inferred }
}

#[cfg(test)]
mod room_budget_tests {
    use super::RoomTurnBudget;

    fn available(budget: &RoomTurnBudget) -> u64 {
        budget.ledger.available(budget.account).unwrap()
    }
    fn settled(budget: &RoomTurnBudget) -> u64 {
        budget.ledger.settled(budget.account).unwrap()
    }

    #[test]
    fn reserve_caps_at_remaining_and_settle_releases_the_rest() {
        let mut budget = RoomTurnBudget::open(1_000).unwrap();
        // Estimate 1024 + 500 exceeds the whole budget: the hold caps at
        // what remains instead of refusing the only speaker outright.
        let hold = budget.reserve("room:r", "a", 1, 1_024, 500).unwrap();
        assert_eq!(available(&budget), 0);
        budget.settle(hold, 300).unwrap();
        assert_eq!(settled(&budget), 300);
        assert_eq!(available(&budget), 700);
        // Next speaker reserves only its estimate, not the whole remainder.
        let hold = budget.reserve("room:r", "b", 2, 400, 100).unwrap();
        assert_eq!(available(&budget), 200);
        budget.settle(hold, 500).unwrap();
        assert_eq!(available(&budget), 200);
    }

    #[test]
    fn exhausted_budget_refuses_the_next_speaker() {
        let mut budget = RoomTurnBudget::open(100).unwrap();
        let hold = budget.reserve("room:r", "a", 1, 60, 10).unwrap();
        budget.settle(hold, 100).unwrap();
        assert_eq!(available(&budget), 0);
        // This Err is what ends the turn on the token_budget path.
        assert!(budget.reserve("room:r", "b", 2, 60, 10).is_err());
    }

    #[test]
    fn settle_overrun_truncates_at_the_budget_ceiling() {
        let mut budget = RoomTurnBudget::open(100).unwrap();
        let hold = budget.reserve("room:r", "a", 1, 40, 10).unwrap();
        // Actual spend blows past the whole budget: the ledger records the
        // ceiling, nothing remains, and no further speaker is admitted.
        budget.settle(hold, 150).unwrap();
        assert_eq!(settled(&budget), 100);
        assert_eq!(available(&budget), 0);
        assert!(budget.reserve("room:r", "b", 2, 40, 10).is_err());
    }

    #[test]
    fn reserve_retry_with_same_step_is_idempotent() {
        let mut budget = RoomTurnBudget::open(1_000).unwrap();
        let hold = budget.reserve("room:r", "a", 1, 1_024, 0).unwrap();
        let retry = budget.reserve("room:r", "a", 1, 1_024, 0).unwrap();
        assert_eq!(hold, retry);
        assert_eq!(available(&budget), 0); // capped hold, not double-reserved
    }
}
