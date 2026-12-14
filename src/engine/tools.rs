#[path = "../addons/integrations/native_tools.rs"]
mod native_tools;
#[path = "../addons/integrations/native_github.rs"]
mod native_github;
#[path = "../addons/integrations/native_web.rs"]
mod native_web;
use native_github::{github_api,github_file_read,github_file_update};
#[cfg(test)]
use native_github::github_file_url;
use native_web::http_fetch_range;
use native_web::{web_search, SearchKeys};
#[cfg(test)]
use native_web::{public_http_url,append_http_chunk};
#[path = "../addons/integrations/tool_github_repositories.rs"]
mod github_repositories;
#[path = "../addons/integrations/tool_github_replace.rs"]
mod github_replace;
#[path = "../addons/integrations/tool_delegation.rs"]
mod delegation;
use delegation::{delegate, task_payload, task_plan};
#[cfg(test)]
use delegation::delegation_depth;
pub(crate) use delegation::{profile_tool_allowed, profile_tool_visible};
use crate::db::Store;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Everything a tool needs in order to run. Tools are pure Rust: no Node,
/// no sidecar process.
pub struct ToolContext<'a> {
    pub workspace: &'a Path,
    pub store: &'a Store,
    pub state: &'a crate::state::AppState,
    pub session_id: &'a str,
    pub agent_id: Option<&'a str>,
    /// Parent turn's model tool permission. Delegation is attenuated, never
    /// widened.
    pub tools_enabled: bool,
    /// Parent turn's overall execution permission.
    pub tools_execution_enabled: bool,
}

#[path = "tools_definitions.rs"]
mod definitions_mod;
#[path = "tools_fs.rs"]
mod fs;
#[path = "tools_shell.rs"]
mod shell_mod;
#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;

pub use definitions_mod::definitions;
pub(crate) use fs::{mutation_lock, resolve_workspace, WORKSPACE_ESCAPE};
use fs::{
    canonical_target, checked_write, list_dir, observed_read, page_read, replace_range,
    replace_text, required_arg, search_code_index, string_arg,
};
pub(crate) use shell_mod::{run_command, HTTP_FETCH_LIMIT, HTTP_REDIRECT_LIMIT};
use shell_mod::{executable, output_payload, shell};

/// Permission classification and verdicts live in `engine::permission`, the
/// single decision point. These re-exports keep existing call sites stable.
#[allow(unused_imports)]
pub use crate::engine::permission::{
    observational, requires_approval, risk_class, RiskClass,
};

pub async fn execute(
    ctx: &ToolContext<'_>,
    name: &str,
    args: &Value,
    run_id: &str,
) -> Result<Value, String> {
    // Defense in depth at the execution boundary: credential paths are
    // denied even if a caller skipped the permission verdict.
    if matches!(name, "file_read" | "file_list" | "file_write" | "workspace_read"
        | "workspace_read_range" | "workspace_list" | "workspace_write"
        | "workspace_replace" | "workspace_replace_range")
        && args["path"].as_str().is_some_and(crate::engine::permission::sensitive_path_text)
    {
        return Err("자격증명 파일은 에이전트가 읽거나 쓸 수 없습니다.".into());
    }
    let session = ctx.store.get(crate::kinds::session::SESSION,ctx.session_id).unwrap_or(Value::Null);
    if !profile_tool_allowed(&session,name,args) {
        return Err("위임 역할에 허용되지 않는 도구 또는 명령입니다.".into());
    }
    // Tool schemas can be cached across a policy change. Revalidate at the
    // actual execution boundary, not only when the model saw its catalog.
    if !crate::engine::extensions::tool_allowed(
        ctx.state,ctx.session_id,ctx.agent_id,name) {
        return Err("이 세션에서 해당 부가기능이 비활성화되어 있습니다.".into());
    }
    // Read-only workers still maintain their own task memo: it is their
    // harness scratch file, not the inspected workspace.
    if session["readOnly"]==true && !observational(name) && name!="task_plan" {
        return Err("읽기 전용 위임 작업에는 이 도구를 실행할 권한이 없습니다.".into());
    }
    let parent_isolated=ctx.store.get(crate::kinds::session::SESSION,ctx.session_id).is_some_and(|s|s["delegationWorkspace"].is_object());
    if parent_isolated&&(name.starts_with("mcp__")||matches!(name,"browser_control"|"computer"|"github_api"|"github_repositories"|"github_file_read"|"github_file_update"|"github_file_replace")){
        return Err("격리 위임 작업에서는 외부 변경 도구를 실행할 수 없습니다.".into());
    }
    if parent_isolated&&name=="delegate_task"&&args["isolatedWorktree"]!=true{
        return Err("격리 작업의 하위 위임도 isolatedWorktree가 필요합니다.".into());
    }
    if parent_isolated
        && matches!(name,"file_write"|"file_read"|"file_list") {
        let target=canonical_target(Path::new(&required_arg(args,"path")?)).map_err(|e|e.to_string())?;
        if !target.starts_with(ctx.workspace.canonicalize().map_err(|e|e.to_string())?){return Err("격리 위임에서는 외부 파일에 접근할 수 없습니다.".into());}
    }
    match name {
        "team_execute" => {
            let submitted=crate::addons::team_orchestrator::start(ctx,args,run_id).await?;
            if args["wait"]==false{return Ok(delegation::model_job_result(submitted,"submitted"));}
            let job_id=submitted[crate::fields::identity::JOB_ID].as_str().ok_or("팀 작업 식별자가 없습니다.")?;
            let result=delegation::task_status(ctx,&json!({"jobId":job_id,"waitSeconds":60})).await?;
            Ok(delegation::model_job_result(result,"submitted"))
        },
        "team_integrate" => crate::addons::team_orchestrator::integrate(ctx,args).await,
        "workspace_list" => {
            let path = resolve_workspace(ctx.workspace, string_arg(args, "path").unwrap_or("."))?;
            list_dir(&path).await
        }
        "workspace_read" => {
            let path = resolve_workspace(ctx.workspace, &required_arg(args, "path")?)?;
            observed_read(ctx, &path, run_id).await.map(|result| page_read(result,args))
        }
        "workspace_read_range" => {
            let path = resolve_workspace(ctx.workspace, &required_arg(args, "path")?)?;
            let start = args["startLine"].as_u64().unwrap_or(1).max(1);
            let requested_end = args["endLine"].as_u64().unwrap_or(start.saturating_add(199));
            let result = observed_read(ctx, &path, run_id).await?;
            let text = result["content"].as_str().unwrap_or_default();
            let lines = text.lines().collect::<Vec<_>>();
            let begin = (start as usize).min(lines.len());
            // Honor the bounded read-range contract. Silently cutting a requested
            // 400-line read to 120 forces repeated paid prefix replays.
            let line_cap = 399;
            let end = (requested_end as usize).min(lines.len()).max(begin).min(begin.saturating_add(line_cap));
            let mut numbered = String::new();
            for (offset, line) in lines[begin.saturating_sub(1)..end].iter().enumerate() {
                numbered.push_str(&format!("{:>5} {}\n", begin + offset, line));
            }
            let mut output = json!({
                "path": result["path"],
                "startLine": begin.max(1),
                "endLine": end,
                "totalLines": lines.len(),
                "sourceSha256":format!("{:x}",Sha256::digest(text.as_bytes())),
                "content": numbered,
            });
            if let Some(observation) = result.get("fileObservation") {
                output["fileObservation"] = observation.clone();
            }
            Ok(output)
        }
        "code_search" => {
            let query = required_arg(args, "query")?;
            let limit = args["limit"].as_u64().unwrap_or(20).clamp(1, 50) as usize;
            search_code_index(ctx, &query, limit)
        }
        "workspace_replace" => {
            let path = resolve_workspace(ctx.workspace, &required_arg(args, "path")?)?;
            replace_text(
                ctx,
                &path,
                &required_arg(args, "oldText")?,
                &required_arg(args, "newText")?,
                args["expectedSha256"].as_str(),
                run_id,
            )
            .await
        }
        "workspace_replace_range" => {
            let path = resolve_workspace(ctx.workspace, &required_arg(args, "path")?)?;
            replace_range(
                ctx,
                &path,
                args["startLine"].as_u64().ok_or("startLine must be a positive integer")?,
                args["endLine"].as_u64().ok_or("endLine must be a positive integer")?,
                &required_arg(args, "newText")?,
                &required_arg(args, "expectedSha256")?,
                run_id,
            ).await
        }
        "workspace_write" => {
            let path = resolve_workspace(ctx.workspace, &required_arg(args, "path")?)?;
            checked_write(
                ctx,
                &path,
                &required_arg(args, "content")?,
                run_id,
                name == "workspace_write",
                args["expectedSha256"].as_str(),
            )
            .await
        }
        "file_list" => {
            let path = PathBuf::from(required_arg(args, "path")?);
            list_dir(&path).await
        }
        "file_read" => {
            let path = PathBuf::from(required_arg(args, "path")?);
            observed_read(ctx, &path, run_id).await.map(|result| page_read(result,args))
        }
        "file_write" => {
            let path = PathBuf::from(required_arg(args, "path")?);
            checked_write(
                ctx,
                &path,
                &required_arg(args, "content")?,
                run_id,
                name == "workspace_write",
                args["expectedSha256"].as_str(),
            )
            .await
        }
        "shell_exec" => {
            let command = required_arg(args, "command")?;
            let cwd = match string_arg(args, "cwd") {
                Some(dir) => PathBuf::from(dir),
                None => ctx.workspace.to_path_buf(),
            };
            if crate::engine::sandbox::required(ctx.state,ctx.session_id){
                if !cwd.canonicalize().map_err(|e|e.to_string())?.starts_with(ctx.workspace.canonicalize().map_err(|e|e.to_string())?){return Err("격리 셸의 작업 폴더는 위임 작업공간 내부여야 합니다.".into());}
                let mut child=crate::engine::sandbox::script(ctx.workspace,&command)?;
                child.current_dir(&cwd);
                return run_command(&mut child,Duration::from_secs(120)).await.map(|output|output_payload(&output));
            }
            shell(&command, &cwd).await
        }
        "terminal_exec" => {
            let command = required_arg(args, "command")?;
            let argv: Vec<String> = args
                .get("args")
                .and_then(|value| value.as_array())
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            if crate::engine::sandbox::required(ctx.state,ctx.session_id){
                let mut child=crate::engine::sandbox::command(ctx.workspace,&command,&argv)?;
                return run_command(&mut child,Duration::from_secs(120)).await.map(|output|output_payload(&output));
            }
            executable(&command, &argv, ctx.workspace).await
        }
        "dominion_tool_search" => crate::engine::capability::search_for_agent(
            ctx.state,ctx.session_id,ctx.agent_id,args).await,
        "dominion_tool_call" => Err("발견한 도구는 승인·효과 추적 게이트를 통해서만 호출할 수 있습니다.".into()),
        other => native_tools::execute(ctx,other,args).await,
    }
}
