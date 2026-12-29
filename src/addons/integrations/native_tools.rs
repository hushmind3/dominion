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
