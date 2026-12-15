//! Optional, separately owned native tool connectors. Core admission,
//! approvals and effect receipts are always enforced before invoking this.
use super::*;
use dominion_algorithms::execution_ladder::{
    after_act, classify_credential_entry, classify_takeover, verify_after_act, ActionOutcome,
    AfterAct, Expectation, LadderStep, TakeoverReason, VerifyVerdict,
};

fn takeover_result(
    ctx: &ToolContext<'_>,
    step: LadderStep,
    reason: TakeoverReason,
    started: std::time::Instant,
) -> Value {
    let result = json!({
        "ok": false,
        "takeover": true,
        "executed": false,
        "reason": reason.as_str(),
        "message": reason.label_ko(),
        "ladderStep": step.as_str(),
    });
    crate::addons::ladder::record_outcome(
        ctx.store,
        step,
        ActionOutcome::Takeover,
        started.elapsed().as_millis() as u64,
        &result,
    );
    result
}

/// Ref/label-addressed desktop actions run on OS accessibility first
/// and demote to coordinates only on failure; credential typing is a
/// human takeover point on either path. Outcomes are recorded per
/// step actually run, read back from the result.
async fn execute_computer(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let action = required_arg(args, "action")?;
    let step = crate::addons::ladder::step_for_args("computer", &action, args);
    let started = std::time::Instant::now();
    if action == "type" {
        let text = args["text"].as_str().unwrap_or("");
        let hint = args["label"].as_str().unwrap_or("");
        if let Some(reason) = classify_credential_entry(hint, text) {
            return Ok(takeover_result(ctx, step, reason, started));
        }
    }
    let outcome = crate::addons::desktop::execute(action.as_str(), args).await;
    match outcome {
        Ok(mut result) => {
            // No cheap cross-platform state probe exists for desktop
            // input yet, so the action is recorded as unverified — counted,
            // not hidden (blueprint: 검증 없는 행동은 숫자로 드러난다).
            // Accessibility acts re-resolve the element immediately
            // before acting, but the post-state is still unchecked.
            let mutating = matches!(
                action.as_str(),
                "click" | "double_click" | "type" | "key" | "scroll"
            );
            // The result names the step that actually ran (a demoted
            // accessibility attempt records as coordinates).
            let ran_step = result["ladderStep"]
                .as_str()
                .and_then(LadderStep::parse)
                .unwrap_or(step);
            if mutating {
                result["ladderStep"] = json!(ran_step.as_str());
                result["verification"] = json!({"verified": false, "reason": "데스크톱 조작은 사후 상태 검사가 없어 미검증으로 기록됩니다."});
            }
            crate::addons::ladder::record_outcome(
                ctx.store,
                ran_step,
                if mutating {
                    ActionOutcome::UnverifiedSuccess
                } else {
                    ActionOutcome::VerifiedSuccess
                },
                started.elapsed().as_millis() as u64,
                &result,
            );
            Ok(result)
        }
        Err(error) => {
            crate::addons::ladder::record_outcome(
                ctx.store,
                step,
                ActionOutcome::Error,
                started.elapsed().as_millis() as u64,
                &json!({"error": error}),
            );
            Err(error)
        }
    }
}

/// Browser actions run on the DOM/accessibility step: login/payment/CAPTCHA
/// and credential entry hand over to the human, mutating actions declare an
/// expected state change and are verified against a cheap DOM observation,
/// snapshots are pruned to the token cap, and repeated verified work files
/// a deterministic script candidate.
async fn execute_browser(ctx: &ToolContext<'_>, args: &Value) -> Result<Value, String> {
    let action = required_arg(args, "action")?;
    let step = crate::addons::ladder::step_for("browser_control", &action);
    let started = std::time::Instant::now();
    let owner_id = format!("{}:{}", ctx.agent_id.unwrap_or("user"), ctx.session_id);
    let run = |action: String, args: Value| {
        let owner_id = owner_id.clone();
        async move {
            crate::engine::browser::execute_for_owner(
                &action,
                &args,
                &ctx.state.config.data_dir,
                ctx.workspace,
                &owner_id,
            )
            .await
        }
    };

    let mutating = matches!(action.as_str(), "click" | "type" | "press");
    if mutating {
        let hint = args["label"].as_str().unwrap_or("");
        if action == "type" {
            if let Some(reason) =
                classify_credential_entry(hint, args["text"].as_str().unwrap_or(""))
            {
                return Ok(takeover_result(ctx, step, reason, started));
            }
        }
        let url = args["url"].as_str().unwrap_or("");
        if let Some(reason) = classify_takeover(url, hint) {
            // Opening a login page is fine; acting on one is the human's.
            return Ok(takeover_result(ctx, step, reason, started));
        }
    }

    // Declared expectation: explicit `expect`, else state must change.
    // `expect: {"kind":"none"}` opts out and is recorded as unverified.
    let expectation = if !mutating {
        None
    } else if args["expect"]["kind"].as_str() == Some("none") {
        None
    } else if let Some(kind) = args["expect"]["kind"].as_str() {
        match Expectation::parse(kind, args["expect"]["value"].as_str().unwrap_or("")) {
            Some(expectation) => Some(expectation),
            None => return Err(format!("알 수 없는 기대 상태 종류입니다: {kind}")),
        }
    } else {
        Some(Expectation::StateChanged)
    };

    let before = if expectation.is_some() {
        run("observe".to_string(), json!({})).await.ok()
    } else {
        None
    };

    let outcome = run(action.clone(), args.clone()).await;
    let mut result = match outcome {
        Ok(result) => result,
        Err(error) => {
            crate::addons::ladder::record_outcome(
                ctx.store,
                step,
                ActionOutcome::Error,
                started.elapsed().as_millis() as u64,
                &json!({"error": error}),
            );
            return Err(error);
        }
    };

    if action == "observe" {
        result = crate::addons::ladder::prune_browser_snapshot(result);
    }

    let mut action_outcome = if mutating {
        ActionOutcome::UnverifiedSuccess
    } else {
        ActionOutcome::VerifiedSuccess
    };
    if let (Some(expectation), Some(before)) = (&expectation, &before) {
        if let Ok(after) = run("observe".to_string(), json!({})).await {
            let before_obs = crate::addons::ladder::observation_from_snapshot(before);
            let after_obs = crate::addons::ladder::observation_from_snapshot(&after);
            let verdict = verify_after_act(expectation, &before_obs, &after_obs);
            let (verified, detail) = match &verdict {
                VerifyVerdict::Verified => (true, String::new()),
                VerifyVerdict::Mismatch { detail } => (false, detail.clone()),
            };
            let next = after_act(step, &verdict);
            result["ladderStep"] = json!(step.as_str());
            result["verification"] = json!({
                "verified": verified,
                "detail": detail,
                "doNotRepeatSameAction": !verified,
                "demoteTo": match next {
                    AfterAct::Demote(next_step) => json!(next_step.as_str()),
                    _ => Value::Null,
                },
                "takeover": next == AfterAct::Takeover,
            });
            action_outcome = if verified {
                ActionOutcome::VerifiedSuccess
            } else {
                ActionOutcome::Mismatch
            };
            // Repeated verified work hardens into a script candidate.
            let label = args["label"]
                .as_str()
                .filter(|label| !label.trim().is_empty())
                .map(str::to_string)
                .or_else(|| {
                    after["focused"]["label"]
                        .as_str()
                        .filter(|label| !label.trim().is_empty())
                        .map(str::to_string)
                })
                .unwrap_or_default();
            let url = after_obs.url.clone();
            let cost = (result.to_string().chars().count() / 4) as u64;
            if let Some(candidate_id) = crate::addons::ladder::record_trajectory(
                ctx.store,
                &action,
                &label,
                &url,
                verified,
                cost,
            ) {
                result["scriptCandidateId"] = json!(candidate_id);
                result["scriptCandidateNote"] =
                    json!("반복 성공한 작업이라 결정론 스크립트 후보로 등록했습니다. 승격 검증 전에는 비활성입니다.");
            }
        }
    }

    crate::addons::ladder::record_outcome(
        ctx.store,
        step,
        action_outcome,
        started.elapsed().as_millis() as u64,
        &result,
    );
    Ok(result)
}

pub(super) async fn execute(ctx:&ToolContext<'_>,name:&str,args:&Value)->Result<Value,String>{
    match name {
        "computer" => execute_computer(ctx, args).await,
        "browser_control" => execute_browser(ctx, args).await,
        "web_search" => {
            let query = required_arg(args, "query")?;
            // Connected search keys are unsealed here, at the tool layer,
            // and injected into provider requests only. The model passes
            // just the query and never sees a key value.
            let keys = SearchKeys {
                perplexity: ctx.state.read_secret("search:perplexity"),
                exa: ctx.state.read_secret("search:exa"),
                brave: ctx.state.read_secret("search:brave"),
            };
            web_search(&query, &keys).await
        }
        "http_fetch" => {
            let url = required_arg(args, "url")?;
            http_fetch_range(&url,args["startChar"].as_u64().unwrap_or(0) as usize,args["maxChars"].as_u64().unwrap_or(8000) as usize).await
        }
        "memory_store"|"memory_search"|"skill_view"|"skill_propose"|"skill_manage" =>
            crate::engine::extensions::knowledge_tools::execute(ctx,name,args).await,
        "workspace_git_status"=>crate::engine::delegation_worktree::inspect(ctx.workspace,false).await,
        "workspace_git_diff"=>crate::engine::delegation_worktree::inspect(ctx.workspace,true).await,
        "delegate_task" => delegate(ctx,args).await.map(|result|super::delegation::model_job_result(result,"submitted")),
        "task_integrate" => crate::engine::delegation_worktree::integrate(ctx,args).await,
        "task_status" => super::delegation::task_status(ctx,args).await.map(|result|super::delegation::model_job_result(result,"observed")),
        "task_result" => task_payload(ctx, args, true),
        "task_plan" => task_plan(ctx, args).await,
        "goal_start"|"goal_status"|"goal_finish" =>
            crate::addons::goal_loop::execute_tool(ctx.state,ctx.session_id,name,args),
        "account_status" => Ok(json!({
            "providers": crate::engine::oauth::status(ctx.state),
        })),
        "github_api" => github_api(ctx, args).await,
        "github_repositories" => github_repositories::list(ctx,args).await,
        "github_file_read" => github_file_read(ctx,args).await,
        "github_file_update" => github_file_update(ctx,args).await,
        "github_file_replace" => github_replace::replace(ctx,args).await,
        other=>Err(format!("Unknown tool: {other}")),
    }
}
