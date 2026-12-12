//! Algorithm space. The harness owns execution, observation, tools,
//! checkpointing and safety. Algorithms are versioned, selectable pieces the
//! harness calls by kind. Keeping them in the store makes addition, replacement
//! and generated candidates independent from engine code.
use crate::state::AppState;
use serde_json::{json, Value};

pub use dominion_algorithms::kernels::{KINDS, executable_kernels, kernel_exists, kind_label, eval_expression};
use dominion_algorithms::kernels::{expression_sample,select_kernel,usage_rating};

fn builtin(
    kind: &str,
    name: &str,
    variant: &str,
    description: &str,
    parameters: Value,
) -> Value {
    let id = format!(
        "algorithm-{}",
        crate::engine::memory::stable_id(&["builtin", kind, name])
    );
    json!({
        "id": id,
        "kind": kind,
        "affects": kind,
        "name": name,
        "variant": variant,
        "implementation": variant,
        "description": description,
        "parameters": parameters,
        "source": "builtin",
        "status": "available",
        "revision": crate::engine::memory::stable_id(&[kind, name, variant]),
        "createdAt": chrono::Utc::now().to_rfc3339(),
    })
}

pub fn builtins() -> Vec<Value> {
    vec![
        builtin(
            "learning.applicability",
            "conservative",
            "conservative",
            "Unknown 조건은 적용하지 않고 관측을 요구한다.",
            json!({"unknown": "hold"}),
        ),
        builtin(
            "learning.applicability",
            "probe-unknown",
            "probe-unknown",
            "Unknown 조건은 작은 probe로 확인한 뒤 적용한다.",
            json!({"unknown": "probe"}),
        ),
        builtin(
            "strategy.selection",
            "estimated-softmax",
            "estimated-softmax",
            "검증 성공/실패·불확실성·비용으로 순위를 정하고 softmax 확률을 기록한다.",
            json!({"uncertaintyPenalty": 0.3, "riskPenalty": 0.5, "exploration": 1}),
        ),
        builtin(
            "strategy.selection",
            "exploit-only",
            "exploit-only",
            "관측 표본이 충분한 전략만 선택한다.",
            json!({"uncertaintyPenalty": 0.6, "exploration": 0}),
        ),
        builtin(
            "program.repair",
            "completed-preserving",
            "completed-preserving",
            "완료된 외부 행동을 보존하고 미완료 노드만 교체한다.",
            json!({"maxRevisions": 2, "preserveCompleted": true}),
        ),
        builtin(
            "program.repair",
            "append-only",
            "append-only",
            "기존 pending node를 교체하지 않고 새 node만 추가한다.",
            json!({"maxRevisions": 2, "preserveCompleted": true, "mode": "append"}),
        ),
        builtin(
            "context.selection",
            "failure-first",
            "failure-first",
            "같은 실패 유형의 사례와 조건부 방법을 먼저 넣는다.",
            json!({"failureBoost": 2.0, "methodLimit": 3}),
        ),
        builtin(
            "verification.predicate",
            "three-valued",
            "three-valued",
            "True/False/Unknown으로 평가하고 Unknown을 실패로 바꾸지 않는다.",
            json!({"unknown": "hold"}),
        ),
        builtin(
            "verification.predicate",
            "strict",
            "strict",
            "Unknown을 충족 실패로 처리한다. 기본은 three-valued다.",
            json!({"unknown": "fail"}),
        ),
        builtin(
            "memory.rerank",
            "evidence-lineage-2026",
            "evidence-lineage-2026",
            "Prioritize genuine native owner/tool message evidence and contested memory status before lexical tie-breaks.",
            json!({"source":"native_message","missingProvenance":"unverified"}),
        ),
        builtin(
            "memory.importance",
            "recency-uses",
            "recency-uses",
            "최근 사용과 사용 횟수를 중요도에 반영한다.",
            json!({"usesWeight": 0.15, "recencyDays": 7}),
        ),
        builtin(
            "memory.importance",
            "fixed",
            "fixed",
            "저장된 중요도만 사용한다.",
            json!({}),
        ),
        builtin(
            "memory.importance",
            "evidence-weighted",
            "evidence-weighted",
            "사용 횟수와 근거 수를 함께 반영한다.",
            json!({"usesWeight": 0.1, "evidenceWeight": 0.2}),
        ),
        builtin(
            "memory.forgetting",
            "never",
            "never",
            "사용자가 명시적으로 삭제하지 않는 한 기억을 자동으로 보관하거나 삭제하지 않는다.",
            json!({"automaticDeletion": false, "explicitUserDeletionOnly": true}),
        ),
        builtin(
            "tool.discovery",
            "all",
            "all",
            "모든 도구 정의를 제공한다.",
            json!({}),
        ),
        builtin(
            "tool.discovery",
            "core",
            "core",
            "핵심 도구만 제공해 작은 컨텍스트를 보호한다.",
            json!({"tools": ["workspace_list","workspace_read","workspace_write","shell_exec","web_search","memory_store","memory_search","delegate_task","task_status","task_result"]}),
        ),
        builtin(
            "tool.discovery",
            "query-relevant",
            "query-relevant",
            "질문과 관련된 도구를 우선하고 핵심 도구는 유지한다.",
            json!({"extra": 8}),
        ),
        builtin(
            "tool.combination",
            "parallel-reads",
            "parallel-reads",
            "같은 라운드의 독립 읽기 도구를 병렬 실행한다.",
            json!({}),
        ),
        builtin(
            "tool.combination",
            "sequential",
            "sequential",
            "도구 호출을 순서대로 실행한다.",
            json!({}),
        ),
        builtin(
            "tool.arguments",
            "none",
            "none",
            "도구 인자를 수정하지 않는다.",
            json!({}),
        ),
        builtin(
            "tool.arguments",
            "normalize-paths",
            "normalize-paths",
            "경로 인자의 공백·중복 슬래시·선행 ./를 정규화한다.",
            json!({}),
        ),
        builtin(
            "task.decomposition",
            "acceptance-lineage-dag-2026",
            "acceptance-lineage-dag-2026",
            "Frozen acceptance checks become observable obligations without predicted completion grades.",
            json!({"unknown":"hold","source":"frozen_acceptance"}),
        ),
        builtin(
            "execution.budget",
            "standard",
            "standard",
            "기본 라운드/도구 예산.",
            json!({"maxRounds": 8, "maxTools": 40, "maxElapsedSecs": 600}),
        ),
        builtin(
            "execution.budget",
            "extended",
            "extended",
            "복잡한 작업을 위한 확장 예산.",
            json!({"maxRounds": 12, "maxTools": 80, "maxElapsedSecs": 900}),
        ),
        builtin(
            "execution.budget",
            "lean",
            "lean",
            "짧은 작업을 위한 축소 예산.",
            json!({"maxRounds": 6, "maxTools": 20, "maxElapsedSecs": 300}),
        ),
        builtin(
            "memory.retrieval","local-semantic-hybrid-2026","local-semantic-hybrid-2026",
            "로컬 임베딩·교차 인코더 검색과 명시적 한국어 lexical fallback.",
            json!({"failureWeight":1.12,"candidateLimit":256}),
        ),
        builtin(
            "learning.counterexample",
            "narrow",
            "narrow",
            "반례가 나오면 적용 조건을 좁힌다.",
            json!({"mode": "narrow"}),
        ),
        builtin(
            "learning.counterexample",
            "hold",
            "hold",
            "반례를 설명할 관측이 없으면 방법을 보류한다.",
            json!({"mode": "hold"}),
        ),
        builtin(
            "recovery.strategy",
            "fingerprint",
            "fingerprint",
            "실패 시 환경 fingerprint가 바뀐 경우에만 같은 호출을 허용한다.",
            json!({"mode": "fingerprint"}),
        ),
        builtin(
            "recovery.strategy",
            "allow-all",
            "allow-all",
            "실패 후 재시도를 모델 판단에 맡긴다.",
            json!({"mode": "allow-all"}),
        ),
        builtin(
            "multiagent.sharing",
            "two-agents",
            "two-agents",
            "서로 다른 두 에이전트가 지지한 방법만 공유한다.",
            json!({"minAgents": 2}),
        ),
        builtin(
            "multiagent.sharing",
            "three-agents",
            "three-agents",
            "세 에이전트가 지지해야 공유한다.",
            json!({"minAgents": 3}),
        ),
        builtin(
            "multiagent.roles",
            "discussion",
            "discussion",
            "라운드마다 참가자가 토론하듯 발언한다.",
            json!({}),
        ),
        builtin(
            "multiagent.roles",
            "round-robin",
            "round-robin",
            "참가자를 순환 순서로 발언시킨다.",
            json!({}),
        ),
        builtin(
            "multiagent.roles",
            "mentioned",
            "mentioned",
            "멘션된 참가자 중심으로 발언시킨다.",
            json!({}),
        ),
        builtin(
            "multiagent.conflict",
            "evidence-first",
            "evidence-first",
            "도구 증거가 많은 참가자의 주장을 우선한다.",
            json!({}),
        ),
        builtin(
            "multiagent.conflict",
            "owner-authority",
            "owner-authority",
            "주인 메시지의 명시적 상태를 우선한다.",
            json!({}),
        ),
        builtin(
            "multiagent.conflict",
            "latest-speaker",
            "latest-speaker",
            "마지막 발언자의 주장을 우선한다.",
            json!({}),
        ),
        builtin(
            "execution.ordering",
            "as-written",
            "as-written",
            "모델이 제시한 도구 호출 순서를 유지한다.",
            json!({}),
        ),
        builtin(
            "execution.ordering",
            "read-first",
            "read-first",
            "같은 라운드에서 읽기/목록 도구를 쓰기보다 먼저 실행한다.",
            json!({}),
        ),
        builtin(
            "execution.parallelism",
            "concurrent",
            "concurrent",
            "독립 작업을 동시에 실행한다.",
            json!({"mode": "concurrent"}),
        ),
        builtin(
            "execution.parallelism",
            "sequential",
            "sequential",
            "독립 작업도 순차 실행한다.",
            json!({"mode": "sequential"}),
        ),
        builtin(
            "tool.selection",
            "read-before-write",
            "read-before-write",
            "쓰기 전에 읽기/목록 도구로 대상을 확인한다.",
            json!({"probeTools": ["workspace_list", "workspace_read"]}),
        ),
    ]
}

pub fn seed(state: &AppState) -> Vec<Value> {
    let mut saved = Vec::new();
    // A prior active forgetting policy must not remain displayed as active
    // when this host only supports explicit-user-delete retention.
    for mut old in state.store.all(crate::kinds::improvement::ALGORITHM).into_iter().filter(|item|
        item["kind"] == "memory.forgetting" && item["status"] == "active"
            && !kernel_exists("memory.forgetting", item["implementation"].as_str().unwrap_or(""))) {
        old["status"] = json!("retired");
        old["retired"] = json!(true);
        old["retiredReason"] = json!("Unsupported automatic-forgetting policy; replaced by explicit-user-delete retention.");
        if let Some(record)=state.store.put(crate::kinds::improvement::ALGORITHM,&old) { state.bus.record(crate::kinds::improvement::ALGORITHM,&record); }
    }
    for mut old in state.store.all(crate::kinds::improvement::ALGORITHM).into_iter().filter(|item|item["kind"]=="memory.retrieval"&&item["implementation"]!="local-semantic-hybrid-2026"&&item["status"]=="active") {
        old["status"]=json!("retired");old["retired"]=json!(true);old["retiredReason"]=json!("Replaced by local semantic retrieval with explicit lexical fallback.");
        if let Some(record)=state.store.put(crate::kinds::improvement::ALGORITHM,&old){state.bus.record(crate::kinds::improvement::ALGORITHM,&record);}
    }
    for mut old in state.store.all(crate::kinds::improvement::ALGORITHM).into_iter().filter(|item|item["kind"]=="memory.retrieval"&&item["implementation"]!="local-semantic-hybrid-2026"&&item["status"]=="active") {
        old["status"]=json!("retired");old["retired"]=json!(true);old["retiredReason"]=json!("Replaced by local semantic retrieval with explicit lexical fallback.");
        if let Some(record)=state.store.put(crate::kinds::improvement::ALGORITHM,&old){state.bus.record(crate::kinds::improvement::ALGORITHM,&record);}
    }
    let mut active_kinds = state
        .store
        .all(crate::kinds::improvement::ALGORITHM)
        .into_iter()
        .filter(|item| item["status"].as_str() == Some("active")
            && item["kind"].as_str().is_some_and(|kind|
                item["implementation"].as_str().is_some_and(|implementation|
                    kernel_exists(kind,implementation))))
        .filter_map(|item| item["kind"].as_str().map(str::to_string))
        .collect::<std::collections::BTreeSet<_>>();
    for mut algorithm in builtins() {
        // The first builtin of each kind is the explicit default. Later
        // activation never silently promotes another kind or another tool.
        let kind = algorithm["kind"].as_str().unwrap_or("").to_string();
        if !active_kinds.contains(&kind) {
            algorithm["status"] = json!("active");
            algorithm["activatedAt"] = json!(chrono::Utc::now().to_rfc3339());
            active_kinds.insert(kind.clone());
        }
        let id = algorithm["id"].as_str().unwrap_or("").to_string();
        if state.store.get(crate::kinds::improvement::ALGORITHM, &id).is_none() {
            if let Some(record) = state.store.put(crate::kinds::improvement::ALGORITHM, &algorithm) {
                state.bus.record(crate::kinds::improvement::ALGORITHM, &record);
                saved.push(record);
            }
        } else if let Some(mut existing) = state.store.get(crate::kinds::improvement::ALGORITHM, &id) {
            // Upgrade records created before executable-kernel metadata.
            let mut changed = false;
            if existing["implementation"].is_null() {
                existing["implementation"] = existing["variant"].clone();
                changed = true;
            }
            if existing["affects"].is_null() {
                existing["affects"] = existing["kind"].clone();
                changed = true;
            }
            if algorithm["status"] == "active"
                && existing["source"] == "builtin"
                && existing["status"] != "active"
                && existing["implementation"].as_str().is_some_and(|implementation|
                    kernel_exists(&kind, implementation)) {
                existing["status"] = json!("active");
                existing["activatedAt"] = json!(chrono::Utc::now().to_rfc3339());
                active_kinds.insert(kind.clone());
                changed = true;
            }
            if changed {
                if let Some(record) = state.store.put(crate::kinds::improvement::ALGORITHM, &existing) {
                    state.bus.record(crate::kinds::improvement::ALGORITHM, &record);
                }
            }
        }
    }
    saved
}

pub fn list(state: &AppState) -> Value {
    seed(state);
    let mut items = state.store.all(crate::kinds::improvement::ALGORITHM);
    items.sort_by(|a, b| {
        a["kind"]
            .as_str()
            .unwrap_or("")
            .cmp(b["kind"].as_str().unwrap_or(""))
            .then_with(|| {
                a["name"]
                    .as_str()
                    .unwrap_or("")
                    .cmp(b["name"].as_str().unwrap_or(""))
            })
    });
    // Observation counters live in `algorithm_stat`. `global` already mirrors
    // the per-agent totals, so prefer it and fall back to summing agent rows.
    let mut globals = std::collections::BTreeMap::new();
    let mut agent_totals: std::collections::BTreeMap<
        String,
        (u64, u64, u64, Option<String>),
    > = std::collections::BTreeMap::new();
    let mut observed_agents: std::collections::BTreeMap<
        String,
        std::collections::BTreeSet<String>,
    > = std::collections::BTreeMap::new();
    for stat in state.store.all(crate::kinds::improvement::ALGORITHM_STAT) {
        let Some(revision) = stat["revision"].as_str() else {
            continue;
        };
        let agent = stat[crate::fields::identity::AGENT_ID].as_str().unwrap_or("");
        if agent == "global" {
            globals.insert(revision.to_string(), stat);
            continue;
        }
        observed_agents
            .entry(revision.to_string())
            .or_default()
            .insert(agent.to_string());
        let entry = agent_totals
            .entry(revision.to_string())
            .or_insert((0, 0, 0, None));
        entry.0 += stat["uses"].as_u64().unwrap_or(0);
        entry.1 += stat["successes"].as_u64().unwrap_or(0);
        entry.2 += stat["failures"].as_u64().unwrap_or(0);
        if let Some(last) = stat["lastUsedAt"].as_str() {
            if entry.3.as_deref().is_none_or(|current| last > current) {
                entry.3 = Some(last.to_string());
            }
        }
    }
    let mut observations: std::collections::BTreeMap<String, Value> =
        std::collections::BTreeMap::new();
    for (revision, stat) in &globals {
        observations.insert(
            revision.clone(),
            json!({
                "uses": stat["uses"],
                "successes": stat["successes"],
                "failures": stat["failures"],
                "successRate": stat["successRate"],
                "lastUsedAt": stat["lastUsedAt"],
                "agents": observed_agents.get(revision).map_or(0, |agents| agents.len()),
            }),
        );
    }
    for (revision, (uses, successes, failures, last_used)) in agent_totals {
        let agents = observed_agents.get(&revision).map_or(0, |agents| agents.len());
        observations.entry(revision).or_insert_with(|| {
            json!({
                "uses": uses,
                "successes": successes,
                "failures": failures,
                "successRate": if uses > 0 { successes as f64 / uses as f64 } else { 0.0 },
                "lastUsedAt": last_used,
                "agents": agents,
            })
        });
    }
    let kinds = KINDS
        .iter()
        .map(|kind| {
            let rows = items
                .iter()
                .filter(|item| item["kind"].as_str() == Some(*kind))
                .map(|item| {
                    let mut row = item.clone();
                    row["retired"] = json!(row["implementation"].as_str()
                        .is_none_or(|implementation| !kernel_exists(kind,implementation)));
                    let revision = row["revision"].as_str().unwrap_or("").to_string();
                    if let Some(observed) = observations.get(&revision) {
                        row["stats"] = observed.clone();
                    }
                    row
                })
                .collect::<Vec<_>>();
            json!({
                "kind": kind,
                "retired": false,
                "label": kind_label(kind),
                "kernels": executable_kernels(kind),
                "active": rows.iter().find(|item| item["status"].as_str() == Some("active")
                    && item["retired"] != true).cloned(),
                "algorithms": rows,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "kinds": kinds,
        // Algorithm activation is isolated per executable kind.
        "isolation": {
            "activationScope": "kind",
            "toolGatewayIndependent": true,
        },
    })
}

pub fn active(state: &AppState, kind: &str) -> Option<Value> {
    if !KINDS.contains(&kind) { return None; }
    let mut rows = state.store.algorithms_for_kind(kind).ok()?;
    if !rows.iter().any(|row| row["implementation"].as_str()
        .is_some_and(|implementation|kernel_exists(kind,implementation))) {
        seed(state);
        rows = state.store.algorithms_for_kind(kind).ok()?;
    }
    rows.into_iter()
        .find(|item| {
            item["kind"].as_str() == Some(kind)
                && item["status"].as_str() == Some("active")
                && item["implementation"].as_str().is_some_and(|implementation|
                    kernel_exists(kind,implementation))
        })
}

/// The executable kernel chosen for a kind. `variant` is display metadata and
/// must never diverge from the kernel the harness actually runs.
pub fn variant(state: &AppState, kind: &str) -> String {
    active(state, kind)
        .and_then(|item| {
            item["implementation"]
                .as_str()
                .or_else(|| item["variant"].as_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| match kind {
            "strategy.selection" => "estimated-softmax".into(),
            "program.repair" => "completed-preserving".into(),
            "tool.selection" => "read-before-write".into(),
            "verification.predicate" => "three-valued".into(),
            "learning.applicability" => "conservative".into(),
            "task.decomposition" => "acceptance-lineage-dag-2026".into(),
            "memory.retrieval" => "local-semantic-hybrid-2026".into(),
            _ => "balanced".into(),
        })
}

fn agent_of(_state: &AppState, agent_id: Option<&str>) -> Option<String> {
    // A turn without an agent still needs a stable scope. Use the shared
    // "global" statistics instead of silently picking another bot.
    Some(
        agent_id
            .filter(|value| !value.is_empty())
            .unwrap_or("global")
            .to_string(),
    )
}

fn stat_id(agent: &str, kind: &str, revision: &str) -> String {
    format!(
        "algorithm-stat-{}",
        crate::engine::memory::stable_id(&[agent, kind, revision])
    )
}

/// Algorithm selection is evidence-gated, not UCB1 exploration.
///
/// The explicit owner-selected kernel has priority over aggregate success
/// counters. Validated alternatives remain available for controlled promotion,
/// but model-proposed candidate statistics cannot silently change live policy.
/// Historical algorithm statistics remain readable, not a runtime reward.
pub fn choose_for_agent(
    state: &AppState,
    kind: &str,
    agent_id: Option<&str>,
    execution_id: Option<&str>,
) -> Option<Value> {
    if !KINDS.contains(&kind) { return None; }
    let mut records = state.store.algorithms_for_kind(kind).ok()?;
    if !records.iter().any(|row| row["implementation"].as_str()
        .is_some_and(|implementation|kernel_exists(kind,implementation))) {
        seed(state);
        records = state.store.algorithms_for_kind(kind).ok()?;
    }
    let agent = agent_of(state, agent_id)?;
    let chosen = select_kernel(records,kind)?;
    if let Some(execution_id) = execution_id {
        let usage_id = format!(
            "algorithm-usage-{}",
            crate::engine::memory::stable_id(&[execution_id, kind])
        );
        if state.store.get(crate::kinds::improvement::ALGORITHM_USAGE, &usage_id).is_none() {
            if let Some(saved) = state.store.put(crate::kinds::improvement::ALGORITHM_USAGE,
                &json!({
                    "id": usage_id,
                    "executionId": execution_id,
                    "agentId": agent,
                    "kind": kind,
                    "revision": chosen["revision"],
                    "status": "pending",
                    "createdAt": chrono::Utc::now().to_rfc3339(),
                }),
            ) {
                state.bus.record(crate::kinds::improvement::ALGORITHM_USAGE, &saved);
            }
        }
    }
    Some(chosen)
}

/// Route genuinely multi-step goals to an executable decomposition kernel
/// instead of leaving the active "single-step" default in charge of every new
/// agent. Grade the *same owner request* with each eligible kernel first, while
/// keeping the explicitly activated kernel for ties and simple requests. The selected
/// kernel, not the ignored UCB suggestion, receives execution feedback.
pub fn choose_decomposition_for_agent(
    state: &AppState,
    agent_id: Option<&str>,
    execution_id: Option<&str>,
    _request: &str,
) -> Option<Value> {
    choose_for_agent(state,"task.decomposition",agent_id,execution_id)
}

pub fn variant_for_agent(
    state: &AppState,
    kind: &str,
    agent_id: Option<&str>,
) -> String {
    choose_for_agent(state, kind, agent_id, None)
        .and_then(|algorithm| {
            algorithm["implementation"]
                .as_str()
                .or_else(|| algorithm["variant"].as_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| variant(state, kind))
}

/// Records the observable outcome of a specific algorithm decision. The final
/// task outcome is only a fallback; this signal distinguishes which domain
/// actually succeeded or failed.
pub fn mark_signal(state: &AppState, execution_id: &str, kind: &str, ok: bool) {
    let usage_id = format!(
        "algorithm-usage-{}",
        crate::engine::memory::stable_id(&[execution_id, kind])
    );
    let Some(mut usage) = state.store.get(crate::kinds::improvement::ALGORITHM_USAGE, &usage_id) else {
        return;
    };
    if !usage["signal"].is_object() {
        usage["signal"] = json!({"kind": kind, "successes": 0, "failures": 0});
    }
    if ok {
        usage["signal"]["successes"] =
            json!(usage["signal"]["successes"].as_u64().unwrap_or(0) + 1);
    } else {
        usage["signal"]["failures"] =
            json!(usage["signal"]["failures"].as_u64().unwrap_or(0) + 1);
    }
    usage["signalUpdatedAt"] = json!(chrono::Utc::now().to_rfc3339());
    if let Some(saved) = state.store.put(crate::kinds::improvement::ALGORITHM_USAGE, &usage) {
        state.bus.record(crate::kinds::improvement::ALGORITHM_USAGE, &saved);
    }
}

/// Marks a decision as observable but not gradeable. Used when the harness can
/// see that an algorithm ran but cannot independently judge whether it helped.
pub fn mark_unrated(state: &AppState, execution_id: &str, kind: &str, reason: &str) {
    let usage_id = format!(
        "algorithm-usage-{}",
        crate::engine::memory::stable_id(&[execution_id, kind])
    );
    let Some(mut usage) = state.store.get(crate::kinds::improvement::ALGORITHM_USAGE, &usage_id) else {
        return;
    };
    usage["forceUnrated"] = json!(true);
    usage["unratedReason"] = json!(reason);
    usage["signalUpdatedAt"] = json!(chrono::Utc::now().to_rfc3339());
    if let Some(saved) = state.store.put(crate::kinds::improvement::ALGORITHM_USAGE, &usage) {
        state.bus.record(crate::kinds::improvement::ALGORITHM_USAGE, &saved);
    }
}

/// Records one domain outcome for a concrete kernel. Used by harness paths that
/// do not have a normal execution record (for example a room-level debate
/// resolution) but still need the same per-agent and global statistics.
pub fn record_domain_outcome(
    state: &AppState,
    agent_id: Option<&str>,
    kind: &str,
    implementation: &str,
    ok: bool,
) {
    seed(state);
    let agent = agent_of(state, agent_id).unwrap_or_else(|| "global".into());
    let candidates = match state.store.algorithms_for_kind(kind) {
        Ok(rows) => rows,
        Err(error) => {
            state.store.audit("algorithm.domain_outcome_lookup_failed", json!({
                "kind": kind, "error": error,
            }));
            return;
        }
    };
    let Some(revision) = candidates
        .into_iter()
        .find(|algorithm| {
            algorithm["kind"].as_str() == Some(kind)
                && algorithm["implementation"].as_str() == Some(implementation)
                && algorithm["status"].as_str() != Some("disabled")
        })
        .and_then(|algorithm| algorithm["revision"].as_str().map(str::to_string))
    else {
        return;
    };
    apply_stat(state, &agent, kind, &revision, ok);
}

fn apply_stat(state: &AppState, agent: &str, kind: &str, revision: &str, success: bool) {
    let id = stat_id(agent, kind, revision);
    let mut stat = state.store.get(crate::kinds::improvement::ALGORITHM_STAT, &id).unwrap_or_else(|| {
        json!({
            "id": id,
            "agentId": agent,
            "kind": kind,
            "revision": revision,
            "uses": 0,
            "successes": 0,
            "failures": 0,
            "createdAt": chrono::Utc::now().to_rfc3339(),
        })
    });
    stat["uses"] = json!(stat["uses"].as_u64().unwrap_or(0) + 1);
    if success {
        stat["successes"] = json!(stat["successes"].as_u64().unwrap_or(0) + 1);
    } else {
        stat["failures"] = json!(stat["failures"].as_u64().unwrap_or(0) + 1);
    }
    stat["successRate"] = json!(
        stat["successes"].as_u64().unwrap_or(0) as f64
            / stat["uses"].as_u64().unwrap_or(1).max(1) as f64
    );
    stat["lastUsedAt"] = json!(chrono::Utc::now().to_rfc3339());
    if let Some(saved) = state.store.put(crate::kinds::improvement::ALGORITHM_STAT, &stat) {
        state.bus.record(crate::kinds::improvement::ALGORITHM_STAT, &saved);
    }
    // Collective statistics: a new bot starts from what the group has already
    // learned instead of a blank slate. A global agent already updated this
    // record above; do not count it twice.
    if agent == "global" {
        return;
    }
    let global_id = stat_id("global", kind, revision);
    let mut global = state.store.get(crate::kinds::improvement::ALGORITHM_STAT, &global_id).unwrap_or_else(|| {
        json!({
            "id": global_id,
            "agentId": "global",
            "kind": kind,
            "revision": revision,
            "uses": 0,
            "successes": 0,
            "failures": 0,
            "createdAt": chrono::Utc::now().to_rfc3339(),
        })
    });
    global["uses"] = json!(global["uses"].as_u64().unwrap_or(0) + 1);
    if success {
        global["successes"] = json!(global["successes"].as_u64().unwrap_or(0) + 1);
    } else {
        global["failures"] = json!(global["failures"].as_u64().unwrap_or(0) + 1);
    }
    global["successRate"] = json!(
        global["successes"].as_u64().unwrap_or(0) as f64
            / global["uses"].as_u64().unwrap_or(1).max(1) as f64
    );
    global["lastUsedAt"] = json!(chrono::Utc::now().to_rfc3339());
    if let Some(saved) = state.store.put(crate::kinds::improvement::ALGORITHM_STAT, &global) {
        state.bus.record(crate::kinds::improvement::ALGORITHM_STAT, &saved);
    }
}

/// One durable usage can be scored only by an independent domain signal or by
/// an explicit task outcome. An unverified conversation answer is neither a
/// success nor a failure; treating it as a failure poisoned the counters and
/// then fed a fake "0% success" back into the prompt.
/// Applies the execution outcome to every algorithm used during that run.
pub fn finalize_execution(state: &AppState, execution: &Value) {
    let Some(execution_id) = execution["id"].as_str() else {
        return;
    };
    // Scoped indexed receipt lookup avoids O(all previous turns) JSON
    // deserialization for every completed execution.
    let usages = match state.store.algorithm_usages_for_execution(execution_id) {
        Ok(rows) => rows,
        Err(error) => {
            state.store.audit("algorithm.finalization_read_failed", json!({
                "executionId": execution_id, "error": error,
            }));
            return;
        }
    };
    // A deterministic shortcut made no model decision, so it carries no
    // evidence for which judgment algorithm works better.
    if execution["deterministicShortcut"].is_object() {
        for mut usage in usages {
            if usage[crate::fields::identity::EXECUTION_ID].as_str() == Some(execution_id)
                && usage["status"].as_str() == Some("pending")
            {
                usage["status"] = json!("excluded");
                usage["reason"] = json!("deterministic shortcut: no model decision");
                state.store.put(crate::kinds::improvement::ALGORITHM_USAGE, &usage);
            }
        }
        return;
    }
    let task_outcome = execution["taskOutcome"].as_str().unwrap_or("");
    for mut usage in usages {
        if usage[crate::fields::identity::EXECUTION_ID].as_str() != Some(execution_id)
            || usage["status"].as_str() != Some("pending")
        {
            continue;
        }
        let (Some(agent), Some(kind), Some(revision)) = (
            usage[crate::fields::identity::AGENT_ID].as_str(),
            usage["kind"].as_str(),
            usage["revision"].as_str(),
        ) else {
            continue;
        };
        match usage_rating(&usage, task_outcome) {
            Some((success, source)) => {
                // Domain signals win over the whole-task fallback. Multiple
                // events in one run are aggregated, not overwritten by the
                // last one.
                apply_stat(state, agent, kind, revision, success);
                usage["status"] = json!("completed");
                usage["rated"] = json!(true);
                usage["ratingSource"] = json!(source);
                usage["success"] = json!(success);
            }
            None => {
                usage["status"] = json!("unrated");
                usage["rated"] = json!(false);
                usage["ratingSource"] = json!("unrated");
                usage["success"] = Value::Null;
                usage["unratedReason"] =
                    json!("task outcome is not a verified success or failure");
            }
        }
        state.store.put(crate::kinds::improvement::ALGORITHM_USAGE, &usage);
    }
}

/// Recomputes statistics from durable usage evidence. A conversation that was
/// never scored must not appear as an algorithm failure, so the rebuild also
/// rewrites the usage status to `unrated` before aggregating.
pub fn rebuild_stats_from_usage(state: &AppState) -> Result<Value, String> {
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Aggregate {
        uses: u64,
        successes: u64,
        failures: u64,
        first_used: Option<String>,
        last_used: Option<String>,
    }

    impl Aggregate {
        fn add(&mut self, success: bool, at: Option<&str>) {
            self.uses += 1;
            if success {
                self.successes += 1;
            } else {
                self.failures += 1;
            }
            if let Some(at) = at.filter(|value| !value.is_empty()) {
                if self
                    .first_used
                    .as_deref()
                    .is_none_or(|current| at < current)
                {
                    self.first_used = Some(at.to_string());
                }
                if self
                    .last_used
                    .as_deref()
                    .is_none_or(|current| at > current)
                {
                    self.last_used = Some(at.to_string());
                }
            }
        }
    }

    let outcomes = state
        .store
        .all(crate::kinds::execution::EXECUTION)
        .into_iter()
        .filter_map(|execution| {
            Some((
                execution["id"].as_str()?.to_string(),
                execution["taskOutcome"].as_str().unwrap_or("").to_string(),
            ))
        })
        .collect::<BTreeMap<_, _>>();
    let mut per_agent: BTreeMap<(String, String, String), Aggregate> = BTreeMap::new();
    let mut global: BTreeMap<(String, String), Aggregate> = BTreeMap::new();
    let (mut rated, mut unrated, mut skipped) = (0u64, 0u64, 0u64);
    for mut usage in state.store.all(crate::kinds::improvement::ALGORITHM_USAGE) {
        match usage["status"].as_str() {
            Some("excluded" | "pending") => {
                skipped += 1;
                continue;
            }
            _ => {}
        }
        let (Some(agent), Some(kind), Some(revision)) = (
            usage[crate::fields::identity::AGENT_ID].as_str().map(str::to_string),
            usage["kind"].as_str().map(str::to_string),
            usage["revision"].as_str().map(str::to_string),
        ) else {
            skipped += 1;
            continue;
        };
        let outcome = usage[crate::fields::identity::EXECUTION_ID]
            .as_str()
            .and_then(|id| outcomes.get(id))
            .map(String::as_str)
            .unwrap_or("");
        // Legacy `memory.retrieval` signals only checked whether a tool named
        // in a past case happened to be called. That is an exposure proxy, not
        // evidence that retrieval helped, so it is not a gradeable outcome.
        if kind == "memory.retrieval" {
            usage["forceUnrated"] = json!(true);
            usage["unratedReason"] =
                json!("retrieval exposure is not an independently measured outcome");
        }
        let at = usage["signalUpdatedAt"]
            .as_str()
            .or_else(|| usage["updatedAt"].as_str())
            .or_else(|| usage["createdAt"].as_str())
            .map(str::to_string);
        match usage_rating(&usage, outcome) {
            Some((success, source)) => {
                rated += 1;
                usage["status"] = json!("completed");
                usage["rated"] = json!(true);
                usage["ratingSource"] = json!(source);
                usage["success"] = json!(success);
                if agent != "global" {
                    per_agent
                        .entry((agent.clone(), kind.clone(), revision.clone()))
                        .or_default()
                        .add(success, at.as_deref());
                }
                global
                    .entry((kind, revision))
                    .or_default()
                    .add(success, at.as_deref());
            }
            None => {
                unrated += 1;
                usage["status"] = json!("unrated");
                usage["rated"] = json!(false);
                usage["ratingSource"] = json!("unrated");
                usage["success"] = Value::Null;
                usage["unratedReason"] =
                    json!("task outcome is not a verified success or failure");
            }
        }
        state
            .store
            .put(crate::kinds::improvement::ALGORITHM_USAGE, &usage)
            .ok_or("could not persist rebuilt algorithm usage")?;
    }
    // The old counters cannot be repaired in place because they contain an
    // unknown mix of rated and unrated runs. Replace them with aggregates.
    for stat in state.store.all(crate::kinds::improvement::ALGORITHM_STAT) {
        if let Some(id) = stat["id"].as_str() {
            state.store.remove(crate::kinds::improvement::ALGORITHM_STAT, id);
        }
    }
    let mut written = 0usize;
    let write = |agent: &str, kind: &str, revision: &str, aggregate: &Aggregate| -> Result<(), String> {
        if aggregate.uses == 0 {
            return Ok(());
        }
        let record = json!({
            "id": stat_id(agent, kind, revision),
            "agentId": agent,
            "kind": kind,
            "revision": revision,
            "uses": aggregate.uses,
            "successes": aggregate.successes,
            "failures": aggregate.failures,
            "successRate": aggregate.successes as f64 / aggregate.uses as f64,
            "statVersion": 2,
            "source": "usage_rebuild",
            "createdAt": aggregate.first_used.clone().unwrap_or_else(|| chrono::Utc::now().to_rfc3339()),
            "lastUsedAt": aggregate.last_used.clone(),
        });
        state
            .store
            .put(crate::kinds::improvement::ALGORITHM_STAT, &record)
            .ok_or("could not persist rebuilt algorithm statistics")?;
        Ok(())
    };
    for ((agent, kind, revision), aggregate) in &per_agent {
        write(agent, kind, revision, aggregate)?;
        written += 1;
    }
    for ((kind, revision), aggregate) in &global {
        write("global", kind, revision, aggregate)?;
        written += 1;
    }
    let report = json!({
        "usages": rated + unrated,
        "rated": rated,
        "unrated": unrated,
        "skipped": skipped,
        "statistics": written,
    });
    state
        .store
        .audit("algorithm.statistics_rebuilt", report.clone());
    Ok(report)
}

pub fn register(state: &AppState, body: &Value) -> Result<Value, String> {
    let kind = body["kind"]
        .as_str()
        .filter(|value| KINDS.contains(value))
        .ok_or("unknown algorithm kind")?;
    let name = body["name"]
        .as_str()
        .filter(|value| !value.trim().is_empty())
        .ok_or("algorithm name is required")?;
    let implementation = body["implementation"]
        .as_str()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(name);
    if !kernel_exists(kind, implementation) {
        return Err(format!(
            "algorithm kind {kind} has no executable kernel {implementation}; available: {:?}",
            executable_kernels(kind)
        ));
    }
    if implementation == "expression" {
        let expression = body["parameters"]["expression"]
            .as_str()
            .filter(|value| !value.trim().is_empty())
            .ok_or("expression kernel requires parameters.expression")?;
        let params = body["parameters"].as_object().ok_or("expression parameters must be an object")?;
        if params.len() != 1 {
            return Err("expression kernel accepts only parameters.expression".into());
        }
        eval_expression(expression, &expression_sample(kind))?;
    }
    let variant = body["variant"].as_str().unwrap_or(implementation);
    let parameters = body["parameters"]
        .as_object()
        .cloned()
        .map(Value::Object)
        .unwrap_or_else(|| json!({}));
    let id = format!(
        "algorithm-{}",
        crate::engine::memory::stable_id(&[kind, name, variant, &parameters.to_string()])
    );
    if let Some(existing) = state.store.get(crate::kinds::improvement::ALGORITHM, &id) {
        return Ok(existing);
    }
    let record = json!({
        "id": id,
        "kind": kind,
        "affects": kind,
        "name": name,
        "variant": variant,
        "implementation": implementation,
        "description": body["description"].as_str().unwrap_or(""),
        "parameters": parameters,
        "source": body["source"].as_str().unwrap_or("user"),
        "status": "available",
        "revision": crate::engine::memory::stable_id(&[kind, name, variant, &parameters.to_string()]),
        "createdAt": chrono::Utc::now().to_rfc3339(),
    });
    state
        .store
        .put(crate::kinds::improvement::ALGORITHM, &record)
        .ok_or_else(|| "algorithm could not be stored".into())
        .map(|saved| {
            state.bus.record(crate::kinds::improvement::ALGORITHM, &saved);
            state.store.audit(
                "algorithm.registered",
                json!({"id": saved["id"], "kind": kind, "name": name}),
            );
            saved
        })
}

pub fn activate(state: &AppState, id: &str) -> Result<Value, String> {
    let Some(algorithm) = state.store.get(crate::kinds::improvement::ALGORITHM, id) else {
        return Err("algorithm not found".into());
    };
    let kind = algorithm["kind"].as_str().unwrap_or("").to_string();
    if !algorithm["implementation"].as_str().is_some_and(|implementation|
        kernel_exists(&kind,implementation)) {
        return Err("retired algorithm implementation is read-only".into());
    }
    let mut records = Vec::new();
    for mut other in state.store.all(crate::kinds::improvement::ALGORITHM) {
        if other["kind"].as_str() == Some(kind.as_str())
            && other["status"].as_str() == Some("active")
            && other["id"].as_str() != Some(id)
        {
            other["status"] = json!("available");
            other["deactivatedAt"] = json!(chrono::Utc::now().to_rfc3339());
            records.push((other["id"].as_str().unwrap_or("").to_string(), other));
        }
    }
    let mut activated = algorithm;
    activated["status"] = json!("active");
    activated["activatedAt"] = json!(chrono::Utc::now().to_rfc3339());
    records.push((id.to_string(), activated.clone()));
    let mut transaction = Vec::new();
    for (rid, value) in records {
        let _ = rid;
        transaction.push(("algorithm".to_string(), value));
    }
    state.store.transaction(&transaction)?;
    for (_, value) in &transaction {
        state.bus.record(crate::kinds::improvement::ALGORITHM, value);
    }
    state.store.audit(
        "algorithm.activated",
        json!({
            "id": id,
            "kind": kind,
            "revision": activated["revision"],
            "activationScope": "kind",
            "toolGatewayIndependent": true,
        }),
    );
    Ok(activated)
}

/// Promotion with evidence. Deterministic evaluation must recommend the exact
/// winner for this kind unless the caller explicitly asks for a manual switch.
pub fn activate_checked(state: &AppState, id: &str, force: bool) -> Result<Value, String> {
    let Some(algorithm) = state.store.get(crate::kinds::improvement::ALGORITHM, id) else {
        return Err("algorithm not found".into());
    };
    if !algorithm["kind"].as_str().is_some_and(|kind|
        algorithm["implementation"].as_str().is_some_and(|implementation|
            kernel_exists(kind,implementation))) {
        return Err("retired algorithm implementation is read-only".into());
    }
    if !force && algorithm["status"].as_str() != Some("active") {
        let kind = algorithm["kind"].as_str().unwrap_or("");
        let implementation = algorithm["implementation"].as_str().unwrap_or("");
        let promoted = state.store.all(crate::kinds::improvement::ALGORITHM_EVAL).into_iter().any(|record| {
            record["dimensions"].as_array().is_some_and(|rows| {
                rows.iter().any(|row| {
                    row["kind"].as_str() == Some(kind)
                        && row["winner"].as_str() == Some(implementation)
                        && row["recommendation"].as_str() == Some("promote")
                })
            })
        });
        if !promoted {
            return Err(
                "실험 평가에서 승격 추천을 받지 못했습니다. 검증 후 승급하거나 force=true로 수동 전환하세요."
                    .into(),
            );
        }
    }
    let activated = activate(state, id)?;
    state.store.audit(
        "algorithm.activation_mode",
        json!({"id": id, "force": force, "kind": activated["kind"]}),
    );
    Ok(activated)
}

pub fn disable(state: &AppState, id: &str) -> Option<Value> {
    let mut algorithm = state.store.get(crate::kinds::improvement::ALGORITHM, id)?;
    algorithm["status"] = json!("disabled");
    algorithm["disabledAt"] = json!(chrono::Utc::now().to_rfc3339());
    let saved = state.store.put(crate::kinds::improvement::ALGORITHM, &algorithm)?;
    state.bus.record(crate::kinds::improvement::ALGORITHM, &saved);
    state.store.audit(
        "algorithm.disabled",
        json!({"id": id, "kind": algorithm["kind"], "revision": algorithm["revision"]}),
    );
    Some(saved)
}

/// Generates new algorithm candidates from failure evidence. The candidates
/// are real parameterizations of existing harness interfaces; anything that
/// would require a new engine primitive stays a typed proposal.
pub fn generate(state: &AppState, body: &Value) -> Value {
    let kind = body["kind"].as_str().unwrap_or("strategy.selection");
    if !KINDS.contains(&kind) {
        return json!({"kind":kind,"created":[],"error":"retired or unknown algorithm kind"});
    }
    let evidence = body["evidence"].as_array().cloned().unwrap_or_default();
    let evidence_text = evidence
        .iter()
        .map(|item| item.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let base = format!(
        "generated-{}",
        crate::engine::memory::stable_id(&[kind, &evidence_text])
    );
    let templates: Vec<Value> = match kind {
        "strategy.selection" => vec![
            json!({"name": format!("{base}-exploit-only"), "variant": "exploit-only", "implementation": "exploit-only",
                "description": "관측 표본이 충분한 전략만 선택한다.",
                "parameters": {"uncertaintyPenalty": 0.4, "costWeight": 1.5, "exploration": 0}}),
            json!({"name": format!("{base}-estimated"), "variant": "estimated-softmax", "implementation": "estimated-softmax",
                "description": "불확실성을 반영해 탐색과 활용을 함께 사용한다.",
                "parameters": {"uncertaintyPenalty": 0.6, "costWeight": 0.8, "exploration": 1}}),
        ],
        _ => {
            let kernel = executable_kernels(kind)
                .first()
                .copied()
                .unwrap_or("");
            if kernel.is_empty() {
                Vec::new()
            } else {
                vec![json!({
                    "name": format!("{base}-{kernel}"),
                    "variant": kernel,
                    "implementation": kernel,
                    "description": "실패 증거에서 생성된 실행 커널 후보",
                    "parameters": {},
                })]
            }
        }
    };
    let mut created = Vec::new();
    for template in templates {
        let body = json!({
            "kind": kind,
            "name": template["name"],
            "variant": template["variant"],
            "implementation": template["implementation"].as_str().unwrap_or(template["variant"].as_str().unwrap_or("")),
            "description": template["description"],
            "parameters": template["parameters"],
            "source": "generated",
        });
        if let Ok(record) = register(state, &body) {
            created.push(record);
        }
    }
    json!({"kind": kind, "created": created, "evidence": evidence})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;

    fn state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-alg-{}", uuid::Uuid::new_v4()));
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
    fn unsupported_active_forgetting_policy_migrates_to_never() {
        let (state, dir) = state();
        state.store.put(crate::kinds::improvement::ALGORITHM, &json!({
            "id":"legacy-decay", "kind":"memory.forgetting",
            "implementation":"decay", "name":"decay", "status":"active"
        }));
        seed(&state);
        assert_eq!(state.store.get(crate::kinds::improvement::ALGORITHM, "legacy-decay").unwrap()["status"], "retired");
        assert_eq!(active(&state, "memory.forgetting").unwrap()["implementation"], "never");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn legacy_only_database_seeds_new_kernel_without_deleting_history() {
        let (state,dir)=state();
        state.store.put(crate::kinds::improvement::ALGORITHM,&json!({
            "id":"legacy-only","kind":"task.decomposition",
            "implementation":"numbered-first","status":"active",
            "name":"archived-owner-rule","revision":"old"
        }));
        let selected=choose_for_agent(&state,"task.decomposition",None,None).unwrap();
        assert_eq!(selected["implementation"],"acceptance-lineage-dag-2026");
        assert_eq!(state.store.get(crate::kinds::improvement::ALGORITHM,"legacy-only").unwrap()
            ["status"],"active","historical record is not deleted or rewritten");
        assert!(active(&state,"task.decomposition")
            .is_some_and(|item| item["implementation"]=="acceptance-lineage-dag-2026"));
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn live_decomposition_is_obligation_grounded_and_legacy_kernels_are_read_only() {
        let (state,dir)=state();
        let selected=choose_decomposition_for_agent(
            &state,Some("agent"),Some("run-2026"),"수정하고 검사해"
        ).unwrap();
        assert_eq!(selected["implementation"],"acceptance-lineage-dag-2026");
        let checks=json!([
            {"type":"file_exists","path":"output.md"},
            {"type":"command_succeeded","command":"cargo test","dependsOnCheck":1}
        ]);
        let graph=crate::engine::decompose::decompose_with_acceptance(
            "수정하고 검사해",&selected,&checks);
        assert_eq!(graph["subtasks"].as_array().unwrap().len(),2);
        assert_eq!(graph["edges"].as_array().unwrap().len(),1);
        assert!(graph["qualityScore"].is_null());
        let usage_id=format!("algorithm-usage-{}",
            crate::engine::memory::stable_id(&["run-2026","task.decomposition"]));
        assert_eq!(state.store.get(crate::kinds::improvement::ALGORITHM_USAGE,&usage_id).unwrap()["revision"],
            selected["revision"]);
        state.store.put(crate::kinds::improvement::ALGORITHM,&json!({
            "id":"old-split","kind":"task.decomposition","implementation":"clause-split",
            "name":"old","status":"active","revision":"legacy",
        }));
        assert!(activate_checked(&state,"old-split",true).is_err());
        assert!(register(&state,&json!({
            "kind":"task.decomposition","name":"revived","implementation":"clause-split"
        })).is_err());
        assert_eq!(choose_for_agent(&state,"task.decomposition",None,None).unwrap()
            ["implementation"],"acceptance-lineage-dag-2026");
        let listed=list(&state);
        let kind=listed["kinds"].as_array().unwrap().iter()
            .find(|row|row["kind"]=="task.decomposition").unwrap();
        assert!(kind["algorithms"].as_array().unwrap().iter()
            .any(|row|row["id"]=="old-split"&&row["retired"]==true));
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn evidence_lineage_requires_verified_promotion_and_archives_bm25() {
        let (state,dir)=state();
        seed(&state);
        let candidate=register(&state,&json!({
            "kind":"memory.rerank","name":"source-verified-candidate",
            "implementation":"evidence-lineage-2026",
            "parameters":{"purpose":"owner-evaluation"}
        })).unwrap();
        let id=candidate["id"].as_str().unwrap();
        assert!(activate_checked(&state,id,false).is_err());
        state.store.put(crate::kinds::improvement::ALGORITHM_EVAL,&json!({
            "id":"proof-eval-1","dimensions":[
                {"kind":"memory.rerank","winner":"evidence-lineage-2026",
                 "recommendation":"promote"}
            ]
        }));
        assert!(activate_checked(&state,id,false).is_ok());
        assert_eq!(active(&state,"memory.rerank").unwrap()["id"],candidate["id"]);
        assert!(register(&state,&json!({
            "kind":"memory.rerank","name":"legacy-bm25","implementation":"bm25"
        })).is_err());
        state.store.put(crate::kinds::improvement::ALGORITHM,&json!({
            "id":"old-bm25","kind":"memory.rerank",
            "implementation":"bm25","name":"archived-bm25","status":"active"
        }));
        assert!(activate_checked(&state,"old-bm25",true).is_err());
        assert!(list(&state)["kinds"].as_array().unwrap().iter()
            .find(|row|row["kind"]=="memory.rerank").unwrap()
            ["algorithms"].as_array().unwrap().iter()
            .any(|row|row["id"]=="old-bm25" && row["retired"]==true));
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_executable_kernels_register_and_activation_is_kind_isolated() {
        let (state, dir) = state();
        seed(&state);
        let tool_before = active(&state, "tool.selection").unwrap();
        let strategy_before = active(&state, "strategy.selection").unwrap();
        assert!(register(
            &state,
            &json!({"kind":"tool.selection","name":"fake","implementation":"does-not-exist"})
        )
        .is_err());
        let record = register(
            &state,
            &json!({
                "kind":"tool.selection",
                "name":"strict-write",
                "implementation":"block-write-without-read",
                "parameters":{}
            }),
        )
        .unwrap();
        activate(&state, record["id"].as_str().unwrap()).unwrap();
        assert_eq!(
            active(&state, "tool.selection").unwrap()["id"],
            record["id"]
        );
        assert_ne!(
            active(&state, "tool.selection").unwrap()["id"],
            tool_before["id"]
        );
        assert_eq!(
            active(&state, "strategy.selection").unwrap()["id"],
            strategy_before["id"],
            "activation leaked into another kind"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unverified_generated_algorithms_never_enter_live_selection_until_promoted() {
        let (state, dir) = state();
        seed(&state);
        let candidate = register(&state, &json!({
            "kind":"memory.importance", "name":"unsafe-generated-candidate",
            "implementation":"fixed", "source":"generated",
            "parameters":{"usesWeight":999.0}
        })).unwrap();
        assert_eq!(candidate["status"], "available");
        for mut item in state.store.all(crate::kinds::improvement::ALGORITHM) {
            if item["kind"] == "memory.importance"
                && item["id"] != candidate["id"]
            {
                item["status"] = json!("disabled");
                state.store.put(crate::kinds::improvement::ALGORITHM, &item);
            }
        }
        assert!(choose_for_agent(
            &state, "memory.importance", Some("agent-a"), None
        ).is_none(), "unreviewed candidate reached production");
        let activated = activate(&state, candidate["id"].as_str().unwrap()).unwrap();
        assert_eq!(choose_for_agent(
            &state, "memory.importance", Some("agent-a"), None
        ).unwrap()["id"], activated["id"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn owner_activation_is_not_displaced_by_unverified_usage_statistics() {
        let (state,dir)=state();
        seed(&state);
        let owner=active(&state,"tool.selection").unwrap();
        let alternative=register(&state,&json!({
            "kind":"tool.selection","name":"unverified-alternative",
            "implementation":"block-write-without-read",
            "parameters":{}
        })).unwrap();
        state.store.put(crate::kinds::improvement::ALGORITHM_STAT,&json!({
            "id":"pretend-success","agentId":"global","kind":"tool.selection",
            "revision":alternative["revision"],"uses":10000,
            "successes":10000,"failures":0,
        }));
        let chosen=choose_for_agent(&state,"tool.selection",None,Some("owner-run")).unwrap();
        assert_eq!(chosen["id"],owner["id"]);
        let usage=state.store.all(crate::kinds::improvement::ALGORITHM_USAGE).into_iter()
            .find(|row|row[crate::fields::identity::EXECUTION_ID]=="owner-run").unwrap();
        assert_eq!(usage["revision"],owner["revision"]);
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn generation_uses_evidence_and_returns_executable_kernels() {
        let (state, dir) = state();
        let generated = generate(
            &state,
            &json!({
                "kind":"strategy.selection",
                "evidence":["timeout timeout permission denied"]
            }),
        );
        let created = generated["created"].as_array().unwrap();
        assert!(!created.is_empty());
        for algorithm in created {
            let kind = algorithm["kind"].as_str().unwrap();
            let implementation = algorithm["implementation"].as_str().unwrap();
            assert!(kernel_exists(kind, implementation), "{algorithm}");
        }
        assert!(created
            .iter()
            .any(|algorithm| algorithm["implementation"] == "exploit-only"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn expression_kernel_adds_new_selection_logic_without_rebuild() {
        let (state, dir) = state();
        let mut variables = std::collections::BTreeMap::new();
        variables.insert("discrimination".to_string(), 2.0);
        variables.insert("cost".to_string(), 0.5);
        assert_eq!(
            eval_expression("discrimination * 2 - cost", &variables).unwrap(),
            3.5
        );
        let record = register(
            &state,
            &json!({
                "kind":"strategy.selection",
                "name":"custom-formula",
                "implementation":"expression",
                "parameters":{"expression":"discrimination * 2 - cost"}
            }),
        )
        .unwrap();
        assert_eq!(record["implementation"], "expression");
        assert!(register(
            &state,
            &json!({
                "kind":"strategy.selection",
                "name":"broken-formula",
                "implementation":"expression",
                "parameters":{"expression":"discrimination +"}
            })
        )
        .is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unknown_expression_parameters_cannot_enter_live_kernels() {
        let (state,dir)=state();
        let stale=json!({
            "kind":"strategy.selection","name":"unexpected-parameters",
            "implementation":"expression",
            "parameters":{"expression":"progress - cost",
                "unsupportedOption":"blocked"}
        });
        assert!(register(&state,&stale).is_err());
        assert!(register(&state,&json!({
            "kind":"memory.rerank","name":"foreign-target",
            "implementation":"bm25",
            "parameters":{}
        })).is_err());
        assert!(eval_expression(&"(".repeat(36),&expression_sample("strategy.selection")).is_err());
        assert!(eval_expression(&"a".repeat(513),&expression_sample("strategy.selection")).is_err());
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn execution_reads_implementation_not_display_variant() {
        let (state, dir) = state();
        seed(&state);
        let record = register(
            &state,
            &json!({
                "kind":"tool.selection",
                "name":"display-only-name",
                "variant":"display-only-name",
                "implementation":"block-write-without-read",
                "parameters":{}
            }),
        )
        .unwrap();
        activate(&state, record["id"].as_str().unwrap()).unwrap();
        assert_eq!(variant(&state, "tool.selection"), "block-write-without-read");
        assert_ne!(variant(&state, "tool.selection"), "display-only-name");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn agent_algorithm_outcomes_become_local_and_global_statistics() {
        let (state, dir) = state();
        seed(&state);
        let chosen = choose_for_agent(
            &state, "verification.predicate", Some("agent-a"), Some("exec-1"),
        )
        .expect("algorithm");
        assert!(state.store.all(crate::kinds::improvement::ALGORITHM_USAGE).iter().any(|usage| {
            usage[crate::fields::identity::EXECUTION_ID] == "exec-1"
                && usage[crate::fields::identity::AGENT_ID] == "agent-a"
                && usage["revision"] == chosen["revision"]
        }));
        finalize_execution(
            &state,
            &json!({"id":"exec-1","agentId":"agent-a","taskOutcome":"succeeded"}),
        );
        let stats = state.store.all(crate::kinds::improvement::ALGORITHM_STAT);
        let local = stats.iter().find(|stat| {
            stat[crate::fields::identity::AGENT_ID] == "agent-a"
                && stat["revision"] == chosen["revision"]
        }).expect("local stat");
        assert_eq!(local["uses"], 1);
        assert_eq!(local["successes"], 1);
        let global = stats.iter().find(|stat| {
            stat[crate::fields::identity::AGENT_ID] == "global"
                && stat["revision"] == chosen["revision"]
        }).expect("global stat");
        assert_eq!(global["uses"], 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_domain_signal_overrides_whole_task_success() {
        let (state, dir) = state();
        seed(&state);
        let chosen = choose_for_agent(
            &state, "verification.predicate", Some("agent-a"), Some("exec-signal"),
        )
        .expect("algorithm");
        mark_signal(&state, "exec-signal", "verification.predicate", false);
        finalize_execution(
            &state,
            &json!({"id":"exec-signal","agentId":"agent-a","taskOutcome":"succeeded"}),
        );
        let stat = state
            .store
            .all(crate::kinds::improvement::ALGORITHM_STAT)
            .into_iter()
            .find(|stat| {
                stat[crate::fields::identity::AGENT_ID] == "agent-a"
                    && stat["revision"] == chosen["revision"]
            })
            .unwrap();
        assert_eq!(stat["successes"], 0, "{stat}");
        assert_eq!(stat["failures"], 1, "{stat}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unverified_conversations_never_become_algorithm_failures() {
        let (state, dir) = state();
        seed(&state);
        for index in 0..10 {
            let execution_id = format!("exec-chat-{index}");
            let chosen = choose_for_agent(
                &state,
                "context.selection",
                Some("agent-a"),
                Some(&execution_id),
            )
            .expect("algorithm");
            finalize_execution(
                &state,
                &json!({
                    "id": execution_id,
                    "agentId": "agent-a",
                    "taskOutcome": "answered_unverified"
                }),
            );
            assert!(
                !state
                    .store
                    .all(crate::kinds::improvement::ALGORITHM_STAT)
                    .iter()
                    .any(|stat| stat["revision"] == chosen["revision"]),
                "unverified chat created a failure statistic"
            );
        }
        let unrated = state
            .store
            .all(crate::kinds::improvement::ALGORITHM_USAGE)
            .into_iter()
            .filter(|usage| usage["status"] == "unrated")
            .count();
        assert_eq!(unrated, 10, "every unverified usage must be unrated");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rebuild_drops_polluted_failures_and_keeps_rated_evidence() {
        let (state, dir) = state();
        seed(&state);
        let chosen = choose_for_agent(
            &state,
            "context.selection",
            Some("agent-a"),
            Some("exec-rated"),
        )
        .expect("algorithm");
        mark_signal(&state, "exec-rated", "context.selection", true);
        finalize_execution(
            &state,
            &json!({
                "id":"exec-rated","agentId":"agent-a","taskOutcome":"succeeded"
            }),
        );
        let chat = choose_for_agent(
            &state,
            "context.selection",
            Some("agent-a"),
            Some("exec-chat"),
        )
        .expect("algorithm");
        assert_eq!(chat["revision"], chosen["revision"]);
        finalize_execution(
            &state,
            &json!({
                "id":"exec-chat","agentId":"agent-a","taskOutcome":"answered_unverified"
            }),
        );
        // Simulate the old polluted record: 9 fake failures on top of the
        // genuine signal.
        state.store.put(crate::kinds::improvement::ALGORITHM_STAT,
            &json!({
                "id": stat_id("agent-a", "context.selection", chosen["revision"].as_str().unwrap()),
                "agentId":"agent-a","kind":"context.selection",
                "revision":chosen["revision"],"uses":10,"successes":1,"failures":9,
            }),
        );
        let report = rebuild_stats_from_usage(&state).unwrap();
        assert_eq!(report["unrated"], 1, "{report}");
        let rated = report["rated"].as_u64().unwrap();
        assert_eq!(rated, 1, "{report}");
        let stats = state.store.all(crate::kinds::improvement::ALGORITHM_STAT);
        assert_eq!(stats.len(), 2, "local + global only: {stats:?}");
        for stat in &stats {
            assert_eq!(stat["uses"], 1, "{stat}");
            assert_eq!(stat["successes"], 1, "{stat}");
            assert_eq!(stat["failures"], 0, "{stat}");
            assert_eq!(stat["statVersion"], 2, "{stat}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn indexed_algorithm_domain_lookup_excludes_unrelated_legacy_kernels() {
        let (state,dir)=state();
        seed(&state);
        let expected=active(&state,"tool.selection").unwrap();
        let all=state.store.all(crate::kinds::improvement::ALGORITHM);
        let scoped=state.store.algorithms_for_kind("tool.selection").unwrap();
        assert!(!scoped.is_empty());
        assert!(scoped.len()<all.len());
        assert!(scoped.iter().all(|v| v["kind"]=="tool.selection"));
        assert_eq!(choose_for_agent(&state,"tool.selection",None,None).unwrap()["id"],
            expected["id"]);
        assert!(state.store.algorithms_for_kind("not-existing").unwrap().is_empty());
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn algorithm_finalization_queries_only_current_run_usage() {
        let (state,dir)=state();
        seed(&state);
        let a=choose_for_agent(
            &state,"tool.selection",Some("agent-a"),Some("run-indexed")
        ).unwrap();
        let b=choose_for_agent(
            &state,"tool.selection",Some("agent-b"),Some("run-untouched")
        ).unwrap();
        assert_eq!(state.store.algorithm_usages_for_execution("run-indexed")
            .unwrap().len(),1);
        assert_eq!(state.store.algorithm_usages_for_execution("run-untouched")
            .unwrap().len(),1);
        assert_eq!(state.store.algorithm_usages_for_execution("run-missing")
            .unwrap().len(),0);
        mark_signal(&state,"run-indexed","tool.selection",true);
        finalize_execution(&state,&json!({
            "id":"run-indexed","taskOutcome":"succeeded",
        }));
        let marked=state.store.algorithm_usages_for_execution("run-indexed")
            .unwrap();
        assert_eq!(marked[0]["status"],"completed");
        assert_eq!(marked[0]["revision"],a["revision"]);
        let untouched=state.store.algorithm_usages_for_execution("run-untouched")
            .unwrap();
        assert_eq!(untouched[0]["status"],"pending");
        assert_eq!(untouched[0]["revision"],b["revision"]);
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn global_execution_is_counted_once_and_signals_aggregate() {
        let (state, dir) = state();
        seed(&state);
        let chosen = choose_for_agent(
            &state, "verification.predicate", None, Some("exec-global"),
        )
        .expect("algorithm");
        mark_signal(&state, "exec-global", "verification.predicate", false);
        mark_signal(&state, "exec-global", "verification.predicate", false);
        mark_signal(&state, "exec-global", "verification.predicate", true);
        finalize_execution(
            &state,
            &json!({"id":"exec-global","taskOutcome":"succeeded"}),
        );
        let stats = state
            .store
            .all(crate::kinds::improvement::ALGORITHM_STAT)
            .into_iter()
            .filter(|stat| stat["revision"] == chosen["revision"])
            .collect::<Vec<_>>();
        assert_eq!(stats.len(), 1, "global was counted twice: {stats:?}");
        assert_eq!(stats[0]["uses"], 1, "{stats:?}");
        assert_eq!(stats[0]["successes"], 0, "last signal overwrote failures");
        assert_eq!(stats[0]["failures"], 1, "{stats:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn list_exposes_per_algorithm_observation_stats_without_double_counting() {
        let (state, dir) = state();
        seed(&state);
        let algorithm = active(&state, "strategy.selection").unwrap();
        let revision = algorithm["revision"].as_str().unwrap().to_string();
        state.store.put(crate::kinds::improvement::ALGORITHM_STAT,
            &json!({
                "id":"agent-stat","agentId":"agent-a","kind":"strategy.selection",
                "revision":revision,"uses":4,"successes":3,"failures":1,
                "successRate":0.75,"lastUsedAt":"2026-01-01T00:00:00Z"
            }),
        );
        state.store.put(crate::kinds::improvement::ALGORITHM_STAT,
            &json!({
                "id":"global-stat","agentId":"global","kind":"strategy.selection",
                "revision":revision,"uses":4,"successes":3,"failures":1,
                "successRate":0.75,"lastUsedAt":"2026-01-01T00:00:00Z"
            }),
        );
        let report = list(&state);
        let row = report["kinds"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|kind| kind["algorithms"].as_array().unwrap().clone())
            .find(|row| row["id"] == algorithm["id"])
            .expect("algorithm row");
        assert_eq!(row["stats"]["uses"], 4, "{row}");
        assert_eq!(row["stats"]["successes"], 3, "{row}");
        assert_eq!(row["stats"]["agents"], 1, "{row}");
        let _ = std::fs::remove_dir_all(dir);
    }


}
