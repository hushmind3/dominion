//! Per-bot growth. The model is chosen by the user and never changed here.
//! What accumulates is the agent's own execution history: success/failure
//! counts, failing tools, recurring failure classes and concrete guidance
//! derived from verified runs. That guidance is injected into the same agent's
//! next turn, so using one bot repeatedly makes that bot better.
use crate::state::AppState;
use serde_json::{json, Value};

fn agent_of(state: &AppState, execution: &Value) -> Option<String> {
    // Explicit null means a direct/default actor. A later selected persona
    // in the same mutable session must never inherit that actor's outcomes.
    if let Some(actor)=execution.get(crate::fields::identity::AGENT_ID){
        return actor.as_str().filter(|value|!value.is_empty()).map(str::to_string);
    }
    execution[crate::fields::identity::SESSION_ID].as_str().and_then(|session_id|{
        state.store.get(crate::kinds::session::SESSION,session_id)
            .and_then(|session|session[crate::fields::identity::AGENT_ID].as_str()
                .filter(|agent|!agent.is_empty()).map(str::to_string))
    })
}

/// Updates the agent's own growth record after an execution. Never writes to
/// another agent's record and never changes the model.
pub fn record(state: &AppState, execution: &Value) -> Option<Value> {
    let agent_id = agent_of(state, execution)?;
    let initial = {
            json!({
                "id": agent_id,
                "agentId": agent_id,
                "runs": 0,
                "succeeded": 0,
                "failed": 0,
                "answeredUnverified": 0,
                "unrated": 0,
                "ratedRuns": 0,
                "toolUses": {},
                "toolFailures": {},
                "failureClasses": {},
                "guidance": [],
                "createdAt": chrono::Utc::now().to_rfc3339(),
            })
        };
    let execution_id=execution["id"].as_str().filter(|id|!id.is_empty())?;
    let operations=state.store.execution_operations(execution_id).ok()?;
    let observed_at=chrono::Utc::now().to_rfc3339();
    let (saved,applied)=match state.store.mutate_agent_growth_once(
        &agent_id,execution_id,initial,|growth|{
            dominion_algorithms::growth::update(
                growth,&agent_id,execution,&operations,&observed_at);
        }){
        Ok(value)=>value,
        Err(error)=>{
            state.store.audit("agent_growth.projection_failed",json!({
                "executionId":execution_id,"agentId":agent_id,"reason":error,
            }));
            return None;
        }
    };
    if applied{state.bus.record(crate::kinds::agent::AGENT_GROWTH,&saved);}
    Some(saved)
}

/// Offline sweep: analyzes terminal executions that were not finalized (for
/// example after a crash) using only stored records. No chat model is called.
pub fn sweep(state: &AppState) -> usize {
    let mut processed = 0;
    for execution in state.store.all(crate::kinds::execution::EXECUTION) {
        if execution["growthFinalized"].as_bool() == Some(true) {
            continue;
        }
        if !matches!(
            execution["status"].as_str(),
            Some("completed" | "failed" | "interrupted" | "cancelled")
        ) {
            continue;
        }
        let Some(id) = execution["id"].as_str() else {
            continue;
        };
        let mut growth_record = execution.clone();
        if let Some(agent_id) = agent_of(state, &growth_record) {
            growth_record[crate::fields::identity::AGENT_ID] = json!(agent_id);
            if record(state,&growth_record).is_none(){continue;}
        }
        crate::engine::algorithms::finalize_execution(state,&growth_record);
        // Never overwrite a concurrent cancellation, later verifier outcome
        // or a new run checkpoint with the stale full execution snapshot.
        if let Some(current)=state.store.get(crate::kinds::execution::EXECUTION,id){
            let expected=current.get("growthFinalized").cloned().unwrap_or(Value::Null);
            let _=state.store.patch_if(crate::kinds::execution::EXECUTION,id,"growthFinalized",&expected,
                &json!({"growthFinalized":true})
            );
        }
        processed += 1;
    }
    processed
}

pub fn growth(state: &AppState, agent_id: &str) -> Value {
    let mut growth = state.store.get(crate::kinds::agent::AGENT_GROWTH, agent_id).unwrap_or_else(|| {
        json!({
            "agentId": agent_id,
            "runs": 0,
            "succeeded": 0,
            "failed": 0,
            "answeredUnverified": 0,
            "unrated": 0,
            "ratedRuns": 0,
            "successRate": 0.0,
            "guidance": [],
        })
    });
    // Older records counted every terminal run as a failure denominator.
    // Recompute from explicit outcomes so unverified chat never reads as 0%.
    let rated_runs = growth["succeeded"].as_u64().unwrap_or(0)
        + growth["failed"].as_u64().unwrap_or(0);
    growth["ratedRuns"] = json!(rated_runs);
    growth["successRate"] = json!(if rated_runs > 0 {
        growth["succeeded"].as_u64().unwrap_or(0) as f64 / rated_runs as f64
    } else {
        0.0
    });
    growth
}

/// Guidance for this agent only. It is injected into the same agent's prompt,
/// never into another bot's.
pub fn context_block(state: &AppState, agent_id: &str) -> Option<(String, Vec<Value>)> {
    let growth = state.store.get(crate::kinds::agent::AGENT_GROWTH, agent_id)?;
    dominion_algorithms::growth::context_block(&growth)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;

    fn state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-growth-{}", uuid::Uuid::new_v4()));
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

    fn failed_execution(id: &str, agent: &str) -> Value {
        json!({
            "id": id,
            "sessionId": "s",
            "agentId": agent,
            "taskOutcome": "failed",
            "failureClass": "tool_failed",
            "recoveryHint": "다른 인자를 사용하세요"
        })
    }

    #[test]
    fn growth_projection_counts_each_execution_once_and_preserves_agent_identity(){
        let (state,dir)=state();
        let execution=failed_execution("one-run","agent-a");
        std::thread::scope(|scope|{
            for _ in 0..16{
                scope.spawn(||{record(&state,&execution).unwrap();});
            }
        });
        let result=growth(&state,"agent-a");
        assert_eq!(result["runs"],1,"same run counted twice: {result}");
        assert_eq!(result["failed"],1);
        let receipt=state.store.get(crate::kinds::agent::AGENT_GROWTH_RECEIPT,"one-run").unwrap();
        assert_eq!(receipt[crate::fields::identity::AGENT_ID],"agent-a");
        assert!(record(&state,&failed_execution("one-run","agent-b")).is_none(),
            "a reused run id cannot transfer its growth to another bot");
        assert_eq!(growth(&state,"agent-b")["runs"],0);
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn direct_actor_null_does_not_inherit_later_session_persona(){
        let (state,dir)=state();
        state.store.put(crate::kinds::session::SESSION,&json!({"id":"s","agentId":"agent-b"})).unwrap();
        let direct=json!({"id":"default-run","sessionId":"s",
            "agentId":null,"taskOutcome":"succeeded"});
        assert!(record(&state,&direct).is_none());
        assert_eq!(growth(&state,"agent-b")["runs"],0);
        let legacy=json!({"id":"legacy-run","sessionId":"s",
            "taskOutcome":"succeeded"});
        record(&state,&legacy).unwrap();
        assert_eq!(growth(&state,"agent-b")["runs"],1);
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn crash_after_growth_receipt_can_resume_without_counting_the_same_run_twice(){
        let (state,dir)=state();
        let execution=json!({"id":"offline-replayed","sessionId":"s",
            "agentId":"agent-a","taskOutcome":"failed",
            "status":"completed","failureClass":"tool_failed"});
        state.store.put(crate::kinds::execution::EXECUTION,&execution).unwrap();
        record(&state,&execution).unwrap();
        assert_eq!(growth(&state,"agent-a")["runs"],1);
        assert_eq!(sweep(&state),1);
        assert_eq!(growth(&state,"agent-a")["runs"],1,
            "sweep must not double-train after an interrupted finalizer");
        assert_eq!(state.store.get(crate::kinds::execution::EXECUTION,"offline-replayed")
            .unwrap()["growthFinalized"],true);
        assert_eq!(sweep(&state),0);
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn repeated_failures_become_guidance_for_that_agent_only() {
        let (state, dir) = state();
        for run in ["r1", "r2"] {
            state.store.put(crate::kinds::execution::EXECUTION_OPERATION,
                &json!({"id":format!("{run}:1"),"runId":run,"tool":"shell_exec","status":"failed"}),
            );
            record(&state, &failed_execution(run, "agent-a")).unwrap();
        }
        let growth = growth(&state, "agent-a");
        assert_eq!(growth["runs"], 2);
        assert_eq!(growth["failed"], 2);
        assert!(!growth["guidance"].as_array().unwrap().is_empty());
        let (block, items) = context_block(&state, "agent-a").unwrap();
        assert!(block.contains("Agent growth"));
        assert!(block.contains("tool_failed"));
        assert!(!items.is_empty());
        // Another bot never inherits agent-a's private growth.
        assert!(context_block(&state, "agent-b").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn offline_sweep_grows_a_bot_without_any_model_call() {
        let (state, dir) = state();
        state.store.put(crate::kinds::execution::EXECUTION,
            &json!({
                "id":"offline-run","sessionId":"s","agentId":"agent-a",
                "status":"completed","taskOutcome":"failed","failureClass":"tool_failed"
            }),
        );
        let processed = sweep(&state);
        assert_eq!(processed, 1);
        let growth = growth(&state, "agent-a");
        assert_eq!(growth["runs"], 1);
        assert_eq!(growth["failed"], 1);
        let execution = state.store.get(crate::kinds::execution::EXECUTION, "offline-run").unwrap();
        assert_eq!(execution["growthFinalized"], true);
        assert_eq!(sweep(&state), 0, "sweep is idempotent");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unverified_chat_is_unrated_and_does_not_report_zero_percent() {
        let (state, dir) = state();
        for index in 0..10 {
            record(
                &state,
                &json!({
                    "id": format!("chat-{index}"),
                    "sessionId": "s",
                    "agentId": "agent-a",
                    "taskOutcome": "answered_unverified"
                }),
            )
            .unwrap();
        }
        let growth = growth(&state, "agent-a");
        assert_eq!(growth["runs"], 10);
        assert_eq!(growth["failed"], 0, "{growth}");
        assert_eq!(growth["unrated"], 10, "{growth}");
        assert_eq!(growth["ratedRuns"], 0, "{growth}");
        assert!(context_block(&state,"agent-a").is_none(),
            "unverified chat counters must not be injected into the next model prompt");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stale_failure_details_on_nonfailed_turns_never_become_guidance() {
        let (state, dir) = state();
        for (index, outcome) in [
            "answered_unverified", "cancelled", "answered_unverified", "cancelled"
        ].into_iter().enumerate() {
            record(&state, &json!({
                "id":format!("legacy-{index}"),"sessionId":"s","agentId":"agent-a",
                "taskOutcome":outcome,"failureClass":"legacy_false_failure",
                "recoveryHint":"do not repeat a normal conversation"
            })).unwrap();
        }
        let result=growth(&state,"agent-a");
        assert_eq!(result["failed"],0);
        assert!(result["failureClasses"].get("legacy_false_failure").is_none(),"{result}");
        assert!(result["guidance"].as_array().unwrap().is_empty(),"{result}");
        assert!(context_block(&state,"agent-a").is_none());
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn preexisting_unproven_failure_guidance_is_quarantined_without_deletion() {
        let (state,dir)=state();
        state.store.put(crate::kinds::agent::AGENT_GROWTH,&json!({
            "id":"agent-a","agentId":"agent-a","runs":9,
            "guidance":[
                {"id":"failure:agent-a:execution_error","revision":"legacy",
                    "text":"STALE_FALSE_ERROR_ADVICE","confidence":0.9,"evidenceCount":9},
                {"id":"tool:agent-a:workspace_read","revision":"legacy-tool",
                    "text":"READ_TOOL_RECEIPT_ADVICE","confidence":0.8,"evidenceCount":3}
            ]
        })).unwrap();
        let (block,_items)=context_block(&state,"agent-a").unwrap();
        assert!(!block.contains("STALE_FALSE_ERROR_ADVICE"),"{block}");
        assert!(block.contains("READ_TOOL_RECEIPT_ADVICE"),"{block}");
        let durable=state.store.get(crate::kinds::agent::AGENT_GROWTH,"agent-a").unwrap();
        assert_eq!(durable["guidance"].as_array().unwrap().len(),2,
            "read-time quarantine must not delete historical records");
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_single_success_still_records_the_bot_run() {
        let (state, dir) = state();
        record(
            &state,
            &json!({"id":"ok","sessionId":"s","agentId":"agent-a","taskOutcome":"succeeded"}),
        )
        .unwrap();
        let growth = growth(&state, "agent-a");
        assert_eq!(growth["succeeded"], 1);
        assert_eq!(growth["successRate"], 1.0);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
#[test]
fn concurrent_growth_updates_preserve_both_runs(){
    let dir=std::env::temp_dir().join(format!("dominion-growth-concurrent-{}",uuid::Uuid::new_v4()));
    let cfg=crate::config::Config{port:0,data_dir:dir.clone(),web_dir:dir.clone(),workspace:dir.clone()};
    let state=AppState::new(cfg.clone(),crate::db::Store::open(&cfg.db_path()).unwrap(),crate::vault::Vault::open(&cfg.key_path()));
    std::thread::scope(|scope|{
        let a=scope.spawn(||record(&state,&json!({"id":"one","agentId":"a","taskOutcome":"succeeded"})).unwrap());
        let b=scope.spawn(||record(&state,&json!({"id":"two","agentId":"a","taskOutcome":"failed"})).unwrap());
        a.join().unwrap();b.join().unwrap();
    });
    let saved=growth(&state,"a");
    assert_eq!(saved["runs"],2);
    assert_eq!(saved["succeeded"],1);
    assert_eq!(saved["failed"],1);
    let _=std::fs::remove_dir_all(dir);
}
