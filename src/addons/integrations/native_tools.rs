//! Optional, separately owned native tool connectors. Core admission,
//! approvals and effect receipts are always enforced before invoking this.
use super::*;
pub(super) async fn execute(ctx:&ToolContext<'_>,name:&str,args:&Value)->Result<Value,String>{
    match name {
        "computer" => {
            let action = required_arg(args, "action")?;
            crate::addons::desktop::execute(action.as_str(), args).await
        }
        "browser_control" => {
            let action = required_arg(args, "action")?;
            let owner_id=format!("{}:{}",ctx.agent_id.unwrap_or("user"),ctx.session_id);
            crate::engine::browser::execute_for_owner(
                &action,
                args,
                &ctx.state.config.data_dir,
                ctx.workspace,
                &owner_id,
            )
            .await
        }
        "browser_login" => {
            let url = required_arg(args, "url")?;
            let reason = args["reason"].as_str().unwrap_or("");
            let owner_id = format!("{}:{}", ctx.agent_id.unwrap_or("user"), ctx.session_id);
            let data_dir = ctx.state.config.data_dir.clone();
            let (info, receiver) = crate::engine::browser::start_login_handoff(
                &data_dir, &owner_id, &url, reason,
            ).await?;
            let mut event = info.clone();
            event["type"] = json!("browser_login");
            ctx.state.bus.emit(event);
            let wait = std::env::var("DOMINION_LOGIN_WAIT_SECS").ok()
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(240).clamp(20, 900);
            let id = info["id"].as_str().unwrap_or("").to_string();
            match tokio::time::timeout(std::time::Duration::from_secs(wait), receiver).await {
                Ok(Ok(true)) => Ok(json!({
                    "loginCompleted": true,
                    "url": info["url"],
                    "host": info["host"],
                    "message": "사용자가 로그인·인증을 마쳤습니다. 이 로그인은 원래 요청을 끝내기 위한 중간 단계입니다. 같은 로그인 세션 그대로 원래 사용자 요청의 남은 작업을 즉시 브라우저 도구(observe/click/type)로 계속 수행하고, 완료될 때까지 사용자에게 다음 행동을 되묻지 마십시오. 결제·최종 제출은 별도 승인을 받으십시오."
                })),
                Ok(Ok(false)) => {
                    crate::engine::browser::cancel_login_handoff(&id);
                    Err("사용자가 로그인 창 요청을 취소했습니다.".into())
                }
                Ok(Err(_)) => {
                    crate::engine::browser::cancel_login_handoff(&id);
                    Err("로그인 대기 연결이 끊어졌습니다.".into())
                }
                Err(_) => {
                    crate::engine::browser::cancel_login_handoff(&id);
                    Err("로그인 대기 시간이 초과됐습니다. 다시 요청하면 새 로그인 창을 엽니다.".into())
                }
            }
        }
        "email_connect" => {
            let reason = args["reason"].as_str().unwrap_or("");
            let (info, receiver) = crate::engine::email::start_email_connect_handoff(reason)?;
            let mut event = info.clone();
            event["type"] = json!("email_connect");
            ctx.state.bus.emit(event);
            let wait = std::env::var("DOMINION_CONNECT_WAIT_SECS").ok()
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(240).clamp(20, 900);
            let id = info["id"].as_str().unwrap_or("").to_string();
            match tokio::time::timeout(std::time::Duration::from_secs(wait), receiver).await {
                Ok(Ok(true)) => {
                    let accounts = crate::engine::email::list_accounts(ctx.state);
                    let connected = !accounts.is_empty();
                    let message = if connected {
                        "사용자가 이메일 연결 팝업에서 연동을 마쳤습니다. 연결된 계정은 accounts에 있습니다. 이 연결은 원래 요청을 끝내기 위한 중간 단계입니다. 같은 턴에서 원래 사용자 요청의 남은 작업(메일 검색·읽기·초안 등)을 즉시 계속 수행하고, 완료될 때까지 사용자에게 다음 행동을 되묻지 마십시오. 메일 발송은 별도 승인을 받습니다."
                    } else {
                        "사용자가 완료를 눌렀지만 저장된 이메일 계정이 없습니다. 계정이 연결되지 않았음을 짧게 알리고, 다시 연결하도록 안내하십시오."
                    };
                    Ok(json!({
                        "emailConnectCompleted": true,
                        "connected": connected,
                        "accounts": accounts,
                        "message": message,
                    }))
                }
                Ok(Ok(false)) => {
                    crate::engine::email::cancel_email_connect(&id);
                    Err("사용자가 이메일 연결을 취소했습니다.".into())
                }
                Ok(Err(_)) => {
                    crate::engine::email::cancel_email_connect(&id);
                    Err("이메일 연결 대기 연결이 끊어졌습니다.".into())
                }
                Err(_) => {
                    crate::engine::email::cancel_email_connect(&id);
                    Err("이메일 연결 대기 시간이 초과됐습니다. 다시 요청하면 새 연결 팝업을 엽니다.".into())
                }
            }
        }
        "fill_secret" => {
            let site = crate::engine::site_vault::normalize_site(&required_arg(args, "site")?)?;
            let field = required_arg(args, "field")?;
            let selector = required_arg(args, "selector")?;
            let owner_id = format!("{}:{}", ctx.agent_id.unwrap_or("user"), ctx.session_id);
            let state = ctx.state.clone();
            let resolve_site = site.clone();
            let data_dir = ctx.state.config.data_dir.clone();
            crate::engine::browser::fill_secret_for_owner(
                &site,
                &selector,
                &data_dir,
                &owner_id,
                move |page_url| {
                    crate::engine::site_vault::secret_for_page(
                        &state,
                        &resolve_site,
                        &field,
                        page_url,
                    )
                },
            )
            .await
        }
        "mail_search" => crate::engine::email::tool_mail_search(ctx.state, args).await,
        "mail_read" => crate::engine::email::tool_mail_read(ctx.state, args).await,
        "mail_draft" => crate::engine::email::tool_mail_draft(ctx.state, args),
        "mail_send" => crate::engine::email::tool_mail_send(ctx.state, args).await,
        "assistant_status" => Ok(crate::engine::assistant::tool_assistant_status(ctx.state)),
        "calendar_list" => Ok(crate::engine::assistant::tool_calendar_list(ctx.state, args)),
        "calendar_add" => crate::engine::assistant::tool_calendar_add(ctx.state, args),
        "calendar_remove" => crate::engine::assistant::tool_calendar_remove(ctx.state, args),
        "reminder_create" => crate::engine::assistant::tool_reminder_create(ctx.state, args),
        "reminder_list" => Ok(crate::engine::assistant::tool_reminder_list(ctx.state)),
        "reminder_cancel" => crate::engine::assistant::tool_reminder_cancel(ctx.state, args),
        "web_search" => {
            let query = required_arg(args, "query")?;
            web_search(&query).await
        }
        "http_fetch" => {
            let url = required_arg(args, "url")?;
            // A page slice defaults to 4000 characters: enough for an answer
            // and four times cheaper than the old 8000-character default when
            // several pages accumulate in a research loop.
            http_fetch_range(&url,args["startChar"].as_u64().unwrap_or(0) as usize,args["maxChars"].as_u64().unwrap_or(4000) as usize).await
        }
        "notebook"|"memory_store"|"memory_search"|"skill_view"|"skill_propose"|"skill_manage" =>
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
