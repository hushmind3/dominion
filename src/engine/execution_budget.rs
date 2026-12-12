//! SQLite host adapter for sub4-style hierarchical budgets. Model transports
//! share this admission; no parallel agent runner or alternate store exists.
use crate::state::AppState;
use dominion_core::delegation::{Tree, Unit};
use serde_json::{json, Value};

fn binding(state: &AppState, session: &str) -> Option<Value> {
    state
        .store
        .get(crate::kinds::budget::BUDGET_BINDING, session)
        .filter(|b| b["status"] == "active")
}
fn mutate<F>(state: &AppState, id: &str, f: F) -> Result<Value, String>
where
    F: FnOnce(&mut Tree, &mut Value) -> Result<Vec<(String, Value)>, String>,
{
    state
        .store
        .mutate_record("budget_tree", id, json!({"id":id}), |record| {
            let mut tree: Tree = serde_json::from_value(record["tree"].clone())
                .map_err(|e| format!("예산 기록 손상: {e}"))?;
            let extra = f(&mut tree, record)?;
            record["tree"] = serde_json::to_value(tree).map_err(|e| e.to_string())?;
            Ok(extra)
        })
}
fn requested(state: &AppState, session: &Value) -> Result<(u64, Unit, bool), String> {
    let owner = session["budgetOwnerId"].as_str();
    let prior = if let Some(owner) = owner {
        state
            .store
            .all(crate::kinds::budget::BUDGET_TREE)
            .into_iter()
            .filter(|row| row["ownerId"] == owner)
            .filter_map(|row| {
                let tree: Tree = serde_json::from_value(row["tree"].clone()).ok()?;
                let root = tree.account(row["id"].as_str()?).ok()?;
                Some(root.limit.saturating_sub(root.remaining()))
            })
            .fold(0u64, u64::saturating_add)
    } else {
        0
    };
    if let Some(usd) = session["budgetUsd"].as_f64() {
        if !usd.is_finite() || usd <= 0.0 || usd > 10000.0 {
            return Err("금액 예산은 0 초과 10000 USD 이하여야 합니다.".into());
        }
        return Ok((
            ((usd * 1_000_000.0).floor() as u64).saturating_sub(prior),
            Unit::UsdMicros,
            true,
        ));
    }
    let explicit = session["tokenBudget"].as_u64();
    Ok((
        explicit
            .unwrap_or(crate::engine::chat::MAX_TOKENS)
            .saturating_sub(if explicit.is_some() { prior } else { 0 }),
        Unit::Tokens,
        explicit.is_some(),
    ))
}
pub struct Execution {
    state: AppState,
    session: String,
    execution: String,
}
impl Execution {
    pub fn finish(&self) {
        let Some(b) =
            binding(&self.state, &self.session).filter(|b| b[crate::fields::identity::EXECUTION_ID] == self.execution)
        else {
            return;
        };
        let record = self
            .state
            .store
            .get(crate::kinds::execution::EXECUTION, &self.execution)
            .unwrap_or(Value::Null);
        let uncertain = record["kernelState"]["modelInFlight"] == true
            || !record["kernelState"]["native"]["in_flight"].is_null()
            || record["kernelState"]["native"]["read_batch_in_flight"]
                .as_array()
                .is_some_and(|calls| !calls.is_empty())
            // On DB error retain the reservation; releasing an uncertain
            // external effect without evidence would permit duplicate billing.
            || self.state.store.has_unknown_execution_effect(&self.execution)
                .unwrap_or(true);
        let result = mutate(
            &self.state,
            b["treeId"].as_str().unwrap_or(""),
            |tree, _| {
                let account = b["accountId"]
                    .as_str()
                    .ok_or("예산 계정 식별자가 없습니다.")?;
                tree.close(account, uncertain)?;
                let mut saved = b.clone();
                saved["status"] = json!(if tree.account(account)?.closed {
                    "closed"
                } else {
                    "waiting"
                });
                Ok(vec![("budget_binding".into(), saved)])
            },
        );
        if let Err(error) = result {
            self.state.store.audit(
                "budget.close_failed",
                json!({"executionId":self.execution,"error":error}),
            );
        }
    }
}
impl Drop for Execution {
    fn drop(&mut self) {
        self.finish();
    }
}
/// A room's token budget must also bound its native Team tree. Without this
/// merge `requested()` falls back to the global 64k default, which split across
/// N workers rejects even small research tasks before a model call. An
/// explicit session budget always wins over the room value.
pub fn with_room_token_budget(session: &Value, room: &Value) -> Value {
    let mut merged = session.clone();
    if merged["tokenBudget"].is_null() {
        if let Some(budget) = room["tokenBudget"].as_u64().filter(|v| *v > 0) {
            merged["tokenBudget"] = json!(budget);
        }
    }
    merged
}
pub fn begin(state: &AppState, session: &Value, execution: &str) -> Result<Execution, String> {
    let id = session["id"].as_str().ok_or("세션 식별자가 없습니다.")?;
    if session["delegated"] == true
        && state
            .store
            .get(crate::kinds::budget::BUDGET_BINDING, id)
            .is_some_and(|b| b["status"] == "closed")
    {
        return Err("종료된 자식 작업은 부모 예산을 새로 예약한 작업으로 시작하세요.".into());
    }
    let old = state.store.get(crate::kinds::budget::BUDGET_BINDING, id).filter(|b| {
        session["delegated"] == true
            && matches!(
                b["status"].as_str(),
                Some("reserved" | "active" | "waiting")
            )
    });
    if let Some(mut b) = old {
        let tree_id = b["treeId"]
            .as_str()
            .ok_or("부모 예산 식별자가 없습니다.")?
            .to_string();
        b[crate::fields::identity::EXECUTION_ID] = json!(execution);
        b["status"] = json!("active");
        mutate(state, &tree_id, |tree, _| {
            let a = tree.account(
                b["accountId"]
                    .as_str()
                    .ok_or("자식 예산 식별자가 없습니다.")?,
            )?;
            if a.closed || a.blocked || !a.calls.is_empty() {
                return Err("재개 전 자식 작업 비용과 불명확한 결과를 확인하세요.".into());
            }
            Ok(vec![("budget_binding".into(), b)])
        })?;
    } else {
        let (limit, unit, limited) = requested(state, session)?;
        let tree = Tree::new(execution, limit, unit);
        state.store.transaction(&[
            ("budget_tree".into(),json!({"id":execution,"tree":tree,"limited":limited,"ownerId":session["budgetOwnerId"]})),
            ("budget_binding".into(),json!({"id":id,"treeId":execution,"accountId":execution,"executionId":execution,"status":"active"}))
        ])?;
    }
    if let Some(mut record) = state.store.get(crate::kinds::execution::EXECUTION, execution) {
        record["budgetBinding"] = state.store.get(crate::kinds::budget::BUDGET_BINDING, id).unwrap_or(Value::Null);
        state
            .store
            .put(crate::kinds::execution::EXECUTION, &record)
            .ok_or("실행 예산 연결을 저장할 수 없습니다.")?;
    }
    Ok(Execution {
        state: state.clone(),
        session: id.into(),
        execution: execution.into(),
    })
}
/// Release a stopped tool hold only after durable operator observation. Paid
/// model reservations remain held until their own billing receipt is reconciled.
pub fn refresh_after_observation(state: &AppState, execution_id: &str) -> Result<(), String> {
    let run = state
        .store
        .get(crate::kinds::execution::EXECUTION, execution_id)
        .ok_or("실행 기록이 없습니다.")?;
    let session = run[crate::fields::identity::SESSION_ID].as_str().ok_or("세션이 없습니다.")?;
    if state.active.lock().unwrap().contains(session) {
        return Err("실행 중인 예산은 복구할 수 없습니다.".into());
    }
    let Some(mut binding) = state
        .store
        .get(crate::kinds::budget::BUDGET_BINDING, session)
        .filter(|b| b[crate::fields::identity::EXECUTION_ID] == execution_id)
    else {
        return Ok(());
    };
    let unknown = run["kernelState"]["modelInFlight"] == true
        || !run["kernelState"]["native"]["in_flight"].is_null()
        || run["kernelState"]["native"]["read_batch_in_flight"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
        || state.store.has_unknown_execution_effect(execution_id)
            .map_err(|error|format!("미확정 실행 효과 조회 실패: {error}"))?;
    let tree_id = binding["treeId"]
        .as_str()
        .ok_or("예산 트리가 없습니다.")?
        .to_owned();
    let account = binding["accountId"]
        .as_str()
        .ok_or("예산 계정이 없습니다.")?
        .to_owned();
    mutate(state, &tree_id, |tree, _| {
        let blocked = unknown || !tree.account(&account)?.calls.is_empty();
        tree.accounts
            .get_mut(&account)
            .ok_or("예산 계정이 없습니다.")?
            .blocked = blocked;
        tree.close(&account, blocked)?;
        binding["status"] = json!(if tree.account(&account)?.closed {
            "closed"
        } else {
            "waiting"
        });
        Ok(vec![("budget_binding".into(), binding)])
    })?;
    Ok(())
}
/// Reserve before making the new job visible. Creation and the parent's
/// allowance move together; a rejected sibling cannot leave an orphan worker.
pub fn enqueue_child(
    state: &AppState,
    parent_session: &str,
    mut session: Value,
    mut job: Value,
    amount: Option<u64>,
) -> Result<Value, String> {
    let b = binding(state, parent_session).ok_or("부모 실행 예산이 없습니다.")?;
    let tree_id = b["treeId"].as_str().ok_or("부모 예산 식별자가 없습니다.")?;
    let child = session["id"]
        .as_str()
        .ok_or("자식 세션 식별자가 없습니다.")?
        .to_owned();
    let parent = b["accountId"]
        .as_str()
        .ok_or("부모 계정 식별자가 없습니다.")?;
    mutate(state, tree_id, |tree, _| {
        let available = tree.account(parent)?.remaining();
        let allowance = amount.unwrap_or_else(|| {
            (available / 2).min(if tree.unit == Unit::Tokens {
                50_000
            } else {
                available
            })
        });
        tree.reserve_child(parent, &child, allowance)?;
        let inherited = json!({"id":child,"treeId":tree_id,"accountId":child,"parentAccountId":parent,"status":"reserved"});
        session["delegationBudget"] =
            json!({"treeId":tree_id,"accountId":child,"unit":tree.unit,"limit":allowance});
        job["input"]["delegationBudget"] = session["delegationBudget"].clone();
        Ok(vec![
            ("session".into(), session),
            ("job".into(), job.clone()),
            ("budget_binding".into(), inherited),
        ])
    })?;
    state.bus.record(crate::kinds::job::JOB, &job);
    Ok(job)
}
/// Atomically publish a Lead team and every reserved worker. An invalid
/// child, exhausted budget or duplicate account leaves NO partially queued
/// tasks behind. All child sessions use the existing native budget tree.
pub fn enqueue_team(
    state: &AppState,
    parent_session: &str,
    team: Value,
    children: Vec<(Value, Value)>,
    per_worker: Option<u64>,
) -> Result<(), String> {
    if children.is_empty() || children.len() > 8 {
        return Err("팀 Worker는 1~8개여야 합니다.".into());
    }
    let binding = binding(state, parent_session).ok_or("팀을 생성할 부모 실행 예산이 없습니다.")?;
    let tree_id = binding["treeId"].as_str().ok_or("팀 예산 트리가 없습니다.")?.to_string();
    let parent = binding["accountId"].as_str().ok_or("부모 예산 계정이 없습니다.")?.to_string();
    if team["kind"] != "team" || team["input"][crate::fields::identity::SESSION_ID] != parent_session {
        return Err("팀 작업은 실제 부모 실행 세션에만 속할 수 있습니다.".into());
    }
    let child_ids = children.iter().map(|(session, job)| {
        let id = session["id"].as_str().ok_or("하위 세션 ID가 없습니다.")?;
        if job["kind"] != "prompt" || job["input"][crate::fields::identity::SESSION_ID] != id
            || job["input"]["parentSessionId"] != parent_session
            || job["input"]["teamJobId"] != team["id"] {
            return Err("팀 Worker의 세션, 소유권 또는 작업 종류가 잘못되었습니다.".into());
        }
        Ok(id.to_string())
    }).collect::<Result<Vec<_>, String>>()?;
    if child_ids.iter().collect::<std::collections::HashSet<_>>().len() != child_ids.len() {
        return Err("팀 Worker 세션 ID가 중복되었습니다.".into());
    }
    mutate(state, &tree_id, |tree, _| {
        let free = tree.account(&parent)?.remaining();
        let allowance = per_worker.unwrap_or_else(|| {
            free.saturating_mul(90) / 100 / children.len() as u64
        });
        if allowance == 0 || allowance > free / children.len() as u64 {
            return Err("팀 Worker 전체 예산이 부모 잔액보다 큽니다.".into());
        }
        let mut records = vec![("job".to_string(), team.clone())];
        for (mut session, mut job) in children {
            let id = session["id"].as_str().ok_or("하위 세션 ID가 없습니다.")?.to_string();
            tree.reserve_child(&parent, &id, allowance)?;
            session["delegationBudget"] = json!({
                "treeId":tree_id,"accountId":id,"unit":tree.unit,"limit":allowance
            });
            job["input"]["delegationBudget"] = session["delegationBudget"].clone();
            let inherited = json!({"id":id,"treeId":tree_id,"accountId":id,
                "parentAccountId":parent,"status":"reserved"});
            records.push(("session".into(), session));
            records.push(("job".into(), job));
            records.push(("budget_binding".into(), inherited));
        }
        Ok(records)
    })?;
    if let Some(id) = team["id"].as_str() {
        if let Some(saved) = state.store.get(crate::kinds::job::JOB, id) {
            state.bus.record(crate::kinds::job::JOB, &saved);
        }
    }
    for id in child_ids {
        if let Some(session) = state.store.get(crate::kinds::session::SESSION, &id) {
            let job_id = session["teamChildJobId"].as_str().unwrap_or("");
            if let Some(job) = state.store.get(crate::kinds::job::JOB, job_id) {
                state.bus.record(crate::kinds::job::JOB, &job);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod team_admission_tests {
    use super::*;
    use crate::{config::Config, db::Store, vault::Vault};
    fn fixture() -> AppState {
        let root = std::env::temp_dir().join(format!("dominion-budget-team-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config=Config{port:0,data_dir:root.clone(),
            web_dir:root.join("web"),workspace:root};
        let state=AppState::new(config.clone(),Store::open(&config.db_path()).unwrap(),
            Vault::open(&config.key_path()));
        state.store.put(crate::kinds::budget::BUDGET_TREE,&json!({"id":"tree","ownerId":"owner",
            "tree":Tree::new("root",100,Unit::Tokens)})).unwrap();
        state.store.put(crate::kinds::budget::BUDGET_BINDING,&json!({"id":"parent","treeId":"tree",
            "accountId":"root","status":"active"})).unwrap();
        state
    }
    fn workers() -> Vec<(Value,Value)> {
        (0..2).map(|i| {
            let session=format!("s{i}");
            (json!({"id":session,"teamChildJobId":format!("w{i}")}),
             json!({"id":format!("w{i}"),"kind":"prompt",
                "input":{"sessionId":session,"parentSessionId":"parent","teamJobId":"team"}}))
        }).collect()
    }
    #[test]
    fn team_budget_reservation_is_atomic_across_all_children() {
        let state=fixture();
        let team=json!({"id":"team","kind":"team","input":{"sessionId":"parent"}});
        assert!(enqueue_team(&state,"parent",team.clone(),workers(),Some(60)).is_err());
        assert!(state.store.get(crate::kinds::job::JOB,"team").is_none());
        assert!(state.store.get(crate::kinds::session::SESSION,"s0").is_none());
        assert!(state.store.get(crate::kinds::budget::BUDGET_BINDING,"s0").is_none());
        assert!(enqueue_team(&state,"parent",team,workers(),Some(25)).is_ok());
        assert_eq!(state.store.get(crate::kinds::job::JOB,"team").unwrap()["kind"],"team");
        assert_eq!(state.store.get(crate::kinds::budget::BUDGET_BINDING,"s1").unwrap()["status"],"reserved");
        assert_eq!(state.store.get(crate::kinds::budget::BUDGET_TREE,"tree").unwrap()["tree"]["accounts"]["root"]["children"]["s0"],25);
    }
}

#[derive(Clone, Copy)]
struct Rates {
    input: f64,
    output: f64,
    cache_read: Option<f64>,
    cache_write: Option<f64>,
}
impl Rates {
    #[cfg(test)]
    fn amount(self, input: u64, output: u64) -> u64 {
        self.observed(input,0,0,output)
    }
    /// Conservative admission: a cache write may be more expensive than
    /// an ordinary input. Never reserve less than the highest configured
    /// possible input rate before provider usage is known.
    fn reserve(self, input:u64, output:u64)->u64 {
        let input_rate=self.input.max(self.cache_write.unwrap_or(self.input))
            .max(self.cache_read.unwrap_or(self.input));
        ((input as f64*input_rate+output as f64*self.output).ceil())
            .min(u64::MAX as f64) as u64
    }
    fn observed(self, input:u64, cached:u64,created:u64,output:u64)->u64 {
        let cached=cached.min(input);
        let created=created.min(input-cached);
        let fresh=input-cached-created;
        ((fresh as f64*self.input
            + cached as f64*self.cache_read.unwrap_or(self.input)
            + created as f64*self.cache_write.unwrap_or(self.input)
            + output as f64*self.output).ceil()).min(u64::MAX as f64) as u64
    }
}
fn rates(state: &AppState, provider: &str, model: &str, local: bool) -> Result<Rates, String> {
    let p = state.store.get(crate::kinds::provider::PROVIDER, provider).unwrap_or(Value::Null);
    let price = p["modelPricing"].get(model).unwrap_or(&p["pricing"]);
    let optional_rate=|name:&str|->Result<Option<f64>,String>{
        match price.get(name) {
            None|Some(Value::Null)=>Ok(None),
            Some(value)=>match value.as_f64() {
                Some(rate) if rate.is_finite()&&rate>=0.0&&rate<=10000.0=>Ok(Some(rate)),
                _=>Err(format!("제공자 pricing.{name} 값이 올바르지 않습니다.")),
            }
        }
    };
    let cache_read=optional_rate("cacheReadUsdPerMillion")?;
    let cache_write=optional_rate("cacheCreationUsdPerMillion")?;
    match (price["inputUsdPerMillion"].as_f64(),price["outputUsdPerMillion"].as_f64()){
        (Some(input),Some(output)) if input.is_finite()&&output.is_finite()&&input>=0.0&&output>=0.0&&input<=10000.0&&output<=10000.0=>
            Ok(Rates{input,output,cache_read,cache_write}),
        (None,None) if local||p["free"]==true=>
            Ok(Rates{input:0.0,output:0.0,cache_read:None,cache_write:None}),
        _=>Err("금액 예산을 사용하려면 제공자 pricing.inputUsdPerMillion/outputUsdPerMillion을 설정하세요.".into())
    }
}
pub struct Call {
    state: AppState,
    session: String,
    tree: String,
    account: String,
    id: String,
    before: Value,
    rates: Option<Rates>,
    maximum: u64,
    finished: bool,
}
impl Call {
    /// Settles observed per-session usage from the authoritative provider
    /// audit, including planner/reviewer/CLI calls. No provider prices invented.
    pub fn completed_without_usage(mut self) -> Result<(), String> {
        mutate(&self.state, &self.tree, |tree, _| {
            tree.settle_call(&self.account, &self.id, self.maximum)?;
            Ok(vec![])
        })?;
        self.state.store.audit("budget.model_charge_estimated",json!({"treeId":self.tree,"accountId":self.account,
            "callId":self.id,"amount":self.maximum,"reason":"completed response without usable provider usage"}));
        self.finished = true;
        Ok(())
    }
    pub fn finish(mut self, success: bool, error: Option<&str>) -> Result<(), String> {
        let after = self.state.store.session_usage(&self.session);
        let input = after["promptTokens"]
            .as_u64()
            .unwrap_or(0)
            .saturating_sub(self.before["promptTokens"].as_u64().unwrap_or(0));
        let output = after["completionTokens"]
            .as_u64()
            .unwrap_or(0)
            .saturating_sub(self.before["completionTokens"].as_u64().unwrap_or(0));
        let total = after["totalTokens"]
            .as_u64()
            .unwrap_or(0)
            .saturating_sub(self.before["totalTokens"].as_u64().unwrap_or(0));
        if success
            && after["calls"].as_u64().unwrap_or(0) == self.before["calls"].as_u64().unwrap_or(0)
        {
            return self.completed_without_usage();
        }
        let no_generation = error.is_some_and(|e| {
            e.contains("[model_not_started]")
                || e.contains("HTTP 4")
                || e.contains("HTTP 5")
                || e.contains("Connection refused")
                || e.contains("tcp connect error")
        });
        if total == 0 && !success && !no_generation {
            return Ok(());
        }
        let cached=after["reportedCachedPromptTokens"].as_u64().unwrap_or(0)
            .saturating_sub(self.before["reportedCachedPromptTokens"].as_u64().unwrap_or(0));
        let created=after["reportedCacheCreationTokens"].as_u64().unwrap_or(0)
            .saturating_sub(self.before["reportedCacheCreationTokens"].as_u64().unwrap_or(0));
        let observed = self.rates.map(|r| r.observed(input,cached,created,output)).unwrap_or(total);
        mutate(&self.state, &self.tree, |tree, _| {
            tree.settle_call(&self.account, &self.id, observed)?;
            Ok(vec![])
        })?;
        self.finished = true;
        Ok(())
    }
}
impl Drop for Call {
    fn drop(&mut self) {
        if !self.finished {
            self.state.store.audit(
                "budget.model_outcome_unknown",
                json!({"treeId":self.tree,"accountId":self.account,"callId":self.id}),
            );
        }
    }
}
pub fn prepare_call(
    state: &AppState,
    session: &str,
    provider: &str,
    model: &str,
    local: bool,
    input: u64,
    max_output: u64,
) -> Result<(Option<Call>, u64), String> {
    let Some(b) = binding(state, session) else {
        return Ok((None, max_output));
    };
    let tree_id = b["treeId"]
        .as_str()
        .ok_or("예산 식별자가 없습니다.")?
        .to_owned();
    let account = b["accountId"]
        .as_str()
        .ok_or("예산 계정이 없습니다.")?
        .to_owned();
    let call_id = uuid::Uuid::new_v4().to_string();
    let snapshot = state
        .store
        .get(crate::kinds::budget::BUDGET_TREE, &tree_id)
        .ok_or("실행 예산 기록이 없습니다.")?;
    let unit: Unit =
        serde_json::from_value(snapshot["tree"]["unit"].clone()).map_err(|e| e.to_string())?;
    let rate = if unit == Unit::UsdMicros {
        Some(rates(state, provider, model, local)?)
    } else {
        None
    };
    let mut output = max_output.max(1);
    mutate(state, &tree_id, |tree, record| {
        let a = tree.account(&account)?;
        let limited = record["limited"] == true || a.parent.is_some() || !a.children.is_empty();
        let reserve = if limited {
            let available = a.remaining();
            if let Some(r) = rate {
                let input_cost = r.reserve(input, 0);
                if input_cost > available {
                    return Err("금액 예산이 부족해 모델 호출 전에 중단했습니다.".into());
                }
                if r.output > 0.0 {
                    output =
                        output.min(((available - input_cost) as f64 / r.output).floor() as u64);
                }
                if output == 0 {
                    return Err("남은 금액 예산으로 출력을 생성할 수 없습니다.".into());
                }
                r.reserve(input, output)
            } else {
                if input >= available {
                    return Err("토큰 예산이 부족해 모델 호출 전에 중단했습니다.".into());
                }
                output = output.min(available - input);
                input.saturating_add(output)
            }
        } else {
            0
        };
        tree.reserve_call(&account, &call_id, reserve)?;
        Ok(vec![])
    })?;
    let maximum = rate
        .map(|r| r.reserve(input, output))
        .unwrap_or(input.saturating_add(output));
    Ok((
        Some(Call {
            state: state.clone(),
            session: session.into(),
            tree: tree_id,
            account,
            id: call_id,
            before: state.store.session_usage(session),
            rates: rate,
            maximum,
            finished: false,
        }),
        output,
    ))
}
pub fn finish_call(call: Option<Call>, success: bool, error: Option<&str>) -> Result<(), String> {
    if let Some(call) = call {
        call.finish(success, error)?;
    }
    Ok(())
}
pub fn close_unstarted_child(state: &AppState, session: &str) {
    let Some(b) = state
        .store
        .get(crate::kinds::budget::BUDGET_BINDING, session)
        .filter(|b| b["status"] == "reserved")
    else {
        return;
    };
    let _ = mutate(state, b["treeId"].as_str().unwrap_or(""), |tree, _| {
        tree.close(b["accountId"].as_str().unwrap_or(""), false)?;
        let mut saved = b.clone();
        saved["status"] = json!("closed");
        Ok(vec![("budget_binding".into(), saved)])
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_input_pricing_is_exact_only_when_configured_and_reservation_is_conservative() {
        let rates=Rates{input:5.0,output:15.0,
            cache_read:Some(0.5),cache_write:Some(6.25)};
        assert_eq!(rates.amount(1_000_000,100_000),6_500_000);
        assert_eq!(rates.observed(1_000_000,600_000,100_000,100_000),3_925_000);
        assert_eq!(rates.reserve(1_000_000,100_000),7_750_000);
        let unspecified=Rates{input:5.0,output:15.0,
            cache_read:None,cache_write:None};
        assert_eq!(unspecified.observed(1_000_000,600_000,100_000,100_000),6_500_000,
            "missing rate information must not fabricate a discounted bill");
    }

    use crate::{config::Config, db::Store, vault::Vault};
    fn state() -> AppState {
        let root =
            std::env::temp_dir().join(format!("dominion-tree-budget-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config = Config {
            port: 0,
            data_dir: root.join("data"),
            web_dir: root.join("web"),
            workspace: root,
        };
        std::fs::create_dir_all(&config.data_dir).unwrap();
        let store = Store::open(&config.db_path()).unwrap();
        let vault = Vault::open(&config.key_path());
        AppState::new(config, store, vault)
    }
    fn session(state: &AppState, id: &str, tokens: u64) -> Value {
        let s = json!({"id":id,"tokenBudget":tokens});
        state.store.put(crate::kinds::session::SESSION, &s).unwrap();
        s
    }
    fn child(id: &str) -> (Value, Value) {
        (
            json!({"id":id,"delegated":true,"parentSessionId":"parent"}),
            json!({"id":format!("job-{id}"),"status":"queued","kind":"prompt","input":{"sessionId":id,"parentSessionId":"parent"}}),
        )
    }
    #[test]
    fn sqlite_reserves_one_winner_without_orphan_jobs() {
        let state = state();
        let s = session(&state, "parent", 100);
        let execution = begin(&state, &s, "parent-run").unwrap();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let handles = (0..2)
            .map(|i| {
                let state = state.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    let (s, j) = child(&format!("c{i}"));
                    barrier.wait();
                    enqueue_child(&state, "parent", s, j, Some(60))
                })
            })
            .collect::<Vec<_>>();
        assert_eq!(
            handles
                .into_iter()
                .map(|h| h.join().unwrap())
                .filter(Result::is_ok)
                .count(),
            1
        );
        assert_eq!(state.store.all(crate::kinds::job::JOB).len(), 1);
        assert_eq!(state.store.all(crate::kinds::session::SESSION).len(), 2);
        drop(execution);
    }
    #[test]
    fn settled_children_cannot_refund_observed_usage_twice() {
        let state = state();
        let s = session(&state, "parent", 100);
        let parent = begin(&state, &s, "parent-run").unwrap();
        let (s, j) = child("c");
        enqueue_child(&state, "parent", s.clone(), j, Some(60)).unwrap();
        let worker = begin(&state, &s, "child-run").unwrap();
        let (call, output) = prepare_call(&state, "c", "p", "m", true, 10, 90).unwrap();
        assert_eq!(output, 50);
        state.store.audit(
            "model.usage",
            json!({"sessionId":"c","promptTokens":10,"completionTokens":5,"totalTokens":15}),
        );
        finish_call(call, true, None).unwrap();
        worker.finish();
        worker.finish();
        let t = state.store.get(crate::kinds::budget::BUDGET_TREE, "parent-run").unwrap();
        assert_eq!(t["tree"]["accounts"]["parent-run"]["spent"], 15);
        drop(worker);
        drop(parent);
    }
    #[test]
    fn provider_uses_configured_prices_and_reserves_before_the_call() {
        let state = state();
        let s = json!({"id":"parent","budgetUsd":0.001});
        state.store.put(crate::kinds::session::SESSION, &s);
        state.store.put(crate::kinds::provider::PROVIDER,
            &json!({"id":"p","pricing":{"inputUsdPerMillion":2.0,"outputUsdPerMillion":4.0}}),
        );
        let execution = begin(&state, &s, "budget-case").unwrap();
        let (call, output) = prepare_call(&state, "parent", "p", "m", false, 100, 1000).unwrap();
        assert_eq!(output, 200);
        assert!(prepare_call(&state, "parent", "p", "m", false, 1, 1).is_err());
        state.store.audit("model.usage",json!({"sessionId":"parent","promptTokens":100,"completionTokens":50,"totalTokens":150}));
        finish_call(call, true, None).unwrap();
        assert_eq!(
            state.store.get(crate::kinds::budget::BUDGET_TREE, "budget-case").unwrap()["tree"]["accounts"]["budget-case"]["spent"],
            400
        );
        drop(execution);
    }
    #[test]
    fn unknown_call_remains_reserved_after_a_dropped_future() {
        let state = state();
        let s = session(&state, "parent", 100);
        let execution = begin(&state, &s, "run").unwrap();
        let (call, _) = prepare_call(&state, "parent", "p", "m", true, 10, 50).unwrap();
        drop(call);
        assert!(prepare_call(&state, "parent", "p", "m", true, 1, 1).is_err());
        execution.finish();
        let record = state.store.get(crate::kinds::budget::BUDGET_TREE, "run").unwrap();
        let tree: Tree = serde_json::from_value(record["tree"].clone()).unwrap();
        assert_eq!(tree.account("run").unwrap().remaining(), 40);
        assert!(!tree.account("run").unwrap().closed);
        drop(execution);
    }
    #[test]
    fn owner_observation_resolves_only_a_stopped_exact_paid_call_once() {
        let state = state();
        let s = session(&state, "parent", 100);
        let execution = begin(&state, &s, "run").unwrap();
        let (call, _) = prepare_call(&state, "parent", "p", "m", true, 10, 50).unwrap();
        drop(call);
        let binding = state.store.get(crate::kinds::budget::BUDGET_BINDING, "parent").unwrap();
        state.store.put(crate::kinds::execution::EXECUTION,
            &json!({"id":"run","sessionId":"parent","status":"interrupted","budgetBinding":binding,
            "kernelState":{"modelInFlight":true}}),
        );
        execution.finish();
        let tree = state.store.get(crate::kinds::budget::BUDGET_TREE, "run").unwrap();
        let id = tree["tree"]["accounts"]["run"]["calls"]
            .as_object()
            .unwrap()
            .keys()
            .next()
            .unwrap()
            .clone();
        let record = state.store.get(crate::kinds::execution::EXECUTION, "run").unwrap();
        let fixed = reconcile(
            &state,
            &record,
            &id,
            20,
            "provider receipt shows the request ended at 20 tokens",
        )
        .unwrap();
        assert_eq!(fixed["tree"]["accounts"]["run"]["spent"], 20);
        assert_eq!(fixed["tree"]["accounts"]["run"]["closed"], true);
        assert!(reconcile(&state, &record, &id, 0, "cannot refund twice").is_err());
        drop(execution);
    }
    #[test]
    fn observed_tool_releases_hold_but_unknown_model_cost_does_not() {
        let state = state();
        let s = session(&state, "parent", 100);
        let execution = begin(&state, &s, "run").unwrap();
        state.store.put(crate::kinds::execution::EXECUTION, &json!({"id":"run","sessionId":"parent","kernelState":{"native":{"in_flight":{"id":"tool"}}}}));
        execution.finish();
        assert_eq!(
            state.store.get(crate::kinds::budget::BUDGET_BINDING, "parent").unwrap()["status"],
            "waiting"
        );
        state.store.put(crate::kinds::execution::EXECUTION,
            &json!({"id":"run","sessionId":"parent","kernelState":{"native":{}}}),
        );
        refresh_after_observation(&state, "run").unwrap();
        refresh_after_observation(&state, "run").unwrap();
        assert_eq!(
            state.store.get(crate::kinds::budget::BUDGET_BINDING, "parent").unwrap()["status"],
            "closed"
        );
        let s = session(&state, "other", 100);
        let execution = begin(&state, &s, "paid").unwrap();
        let (call, _) = prepare_call(&state, "other", "p", "m", true, 10, 50).unwrap();
        drop(call);
        state.store.put(crate::kinds::execution::EXECUTION,
            &json!({"id":"paid","sessionId":"other","kernelState":{"modelInFlight":true}}),
        );
        execution.finish();
        refresh_after_observation(&state, "paid").unwrap();
        let row = state.store.get(crate::kinds::budget::BUDGET_TREE, "paid").unwrap();
        assert_eq!(row["tree"]["accounts"]["paid"]["closed"], false);
        assert_eq!(row["tree"]["accounts"]["paid"]["blocked"], true);
    }
    #[test]
    fn cancellation_cascades_and_refunds_only_unstarted_children() {
        let state = state();
        let s = session(&state, "parent", 100);
        let parent = begin(&state, &s, "root").unwrap();
        let (s, j) = child("c");
        enqueue_child(&state, "parent", s, j, Some(60)).unwrap();
        state.cancel_session("parent");
        assert!(state.is_cancelled("c"));
        assert_eq!(
            state.store.get(crate::kinds::budget::BUDGET_BINDING, "c").unwrap()["status"],
            "closed"
        );
        let tree: Tree =
            serde_json::from_value(state.store.get(crate::kinds::budget::BUDGET_TREE, "root").unwrap()["tree"].clone())
                .unwrap();
        assert_eq!(tree.account("root").unwrap().remaining(), 100);
        drop(parent);
    }
    #[test]
    fn room_token_budget_bounds_the_team_tree() {
        let room = json!({"id":"r","tokenBudget":2_000_000});
        let bare = json!({"id":"room:r"});
        let merged = with_room_token_budget(&bare, &room);
        assert_eq!(merged["tokenBudget"], 2_000_000);
        // An explicit session budget always wins over the room value.
        let explicit = json!({"id":"room:r","tokenBudget":500_000});
        assert_eq!(with_room_token_budget(&explicit, &room)["tokenBudget"], 500_000);
        // A room without a budget leaves the session untouched.
        assert!(with_room_token_budget(&bare, &json!({"id":"r"}))["tokenBudget"].is_null());
        // End to end: the merged session produces a tree capped at the room budget.
        let state = state();
        let s = json!({"id":"room:r","tokenBudget":2_000_000});
        state.store.put(crate::kinds::session::SESSION, &s);
        let execution = begin(&state, &s, "team-launch").unwrap();
        let tree: Tree = serde_json::from_value(
            state.store.get(crate::kinds::budget::BUDGET_TREE, "team-launch").unwrap()["tree"].clone(),
        )
        .unwrap();
        assert_eq!(tree.account("team-launch").unwrap().limit, 2_000_000);
        drop(execution);
    }
}

/// Explicit owner observation for a stopped paid call. This is budget evidence,
/// not a fabricated provider bill or permission to replay a tool effect.
pub fn reconcile(
    state: &AppState,
    execution: &Value,
    call_id: &str,
    charged: u64,
    details: &str,
) -> Result<Value, String> {
    if execution["status"] == "running"
        || execution[crate::fields::identity::SESSION_ID]
            .as_str()
            .is_some_and(|id| state.active.lock().unwrap().contains(id))
    {
        return Err("실행 중인 모델 비용은 수동 정산할 수 없습니다.".into());
    }
    if details.trim().is_empty() || details.len() > 4000 || charged > 1_000_000_000_000 {
        return Err("관측한 비용과 1~4000자의 근거를 입력하세요.".into());
    }
    let tree_id = execution["budgetBinding"]["treeId"]
        .as_str()
        .ok_or("실행 예산이 없습니다.")?;
    let account = execution["budgetBinding"]["accountId"]
        .as_str()
        .ok_or("예산 계정이 없습니다.")?;
    let other_unknown = !execution["kernelState"]["native"]["in_flight"].is_null()
        || execution["kernelState"]["native"]["read_batch_in_flight"]
            .as_array()
            .is_some_and(|items| !items.is_empty())
        || state.store.has_unknown_execution_effect(
            execution["id"].as_str().ok_or("실행 식별자가 없습니다.")?
        ).map_err(|error|format!("미확정 실행 효과 조회 실패: {error}"))?;
    let saved = mutate(state, tree_id, |tree, _| {
        if !tree.account(account)?.calls.contains_key(call_id) {
            return Err("이 실행에서 불명확한 호출을 찾을 수 없습니다.".into());
        }
        tree.settle_call(account, call_id, charged)?;
        tree.accounts.get_mut(account).unwrap().blocked = other_unknown;
        tree.close(account, other_unknown)?;
        let mut record = execution.clone();
        if record["kernelState"].is_object() {
            record["kernelState"]["modelInFlight"] = json!(false);
        }
        record["budgetReconciliation"] = json!({"callId":call_id,"charged":charged,"unit":tree.unit,"details":details,"at":chrono::Utc::now().to_rfc3339()});
        Ok(vec![("execution".into(), record)])
    })?;
    state.store.audit(
        "budget.owner_reconciled",
        json!({"executionId":execution["id"],"callId":call_id,"charged":charged,"details":details}),
    );
    Ok(saved)
}
