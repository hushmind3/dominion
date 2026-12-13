//! One implementation for UI imports and agent-initiated skill installation.
use super::*;
use std::time::Duration;

pub(super) async fn import_repository(
    state: &AppState,
    repo: &str,
    selection: Option<&str>,
    all: bool,
) -> Result<Value, String> {
    let source = if all && repo.starts_with("git@") {
        let (host, path) = repo
            .split_once(':')
            .ok_or("SSH 저장소 주소가 올바르지 않습니다.")?;
        format!("ssh://{host}/{path}")
    } else {
        repo.trim().to_string()
    };
    let mut url = reqwest::Url::parse(&source).map_err(|_| "올바른 저장소 주소가 필요합니다.")?;
    let ssh = all && url.scheme() == "ssh" && url.username() == "git";
    if !ssh && (url.scheme() != "https" || !url.username().is_empty() || url.password().is_some()) {
        return Err("로그인 정보가 포함되지 않은 HTTPS 저장소 주소만 지원합니다.".into());
    }
    let parts = url
        .path_segments()
        .map(|parts| parts.map(str::to_string).collect::<Vec<_>>())
        .unwrap_or_default();
    let mut selected = selection.map(str::to_string);
    let mut branch = None;
    // `/tree/<ref>` alone pins the branch; `/tree/<ref>/<path>` also selects
    // that folder. Marketplace installs pass the ref and a separate prefix.
    if url.host_str() == Some("github.com") && parts.len() >= 4 && parts[2] == "tree" {
        branch = Some(parts[3].clone());
        if selected.is_none() && parts.len() > 4 {
            selected = Some(parts[4..].join("/"));
        }
        url.set_path(&format!("/{}/{}", parts[0], parts[1]));
    }
    url.set_fragment(None);
    url.set_query(None);
    let temp = std::env::temp_dir().join(format!("dominion-skills-{}", uuid::Uuid::new_v4()));
    let mut command = crate::platform::process::command("git");
    command
        .args([
            "-c",
            "core.hooksPath=",
            "clone",
            "--depth",
            "1",
            "--single-branch",
        ])
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never");
    if let Some(branch) = branch {
        command.arg("--branch").arg(branch);
    }
    command.arg("--").arg(url.as_str()).arg(&temp);
    let output = crate::engine::tools::run_command(&mut command, Duration::from_secs(60)).await;
    let result = (|| {
        let output = output?;
        if !output.status.success() {
            return Err(format!(
                "저장소 받기 실패: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        let mut found = Vec::new();
        walk(&temp, 0, &mut found);
        found.sort();
        let choices = found
            .iter()
            .filter_map(|file| file.parent()?.strip_prefix(&temp).ok())
            .map(|path| path.to_string_lossy().replace('\\', "/"))
            .collect::<Vec<_>>();
        if let Some(selection) = selected.as_deref() {
            if selection.starts_with('/')
                || selection.contains('\\')
                || selection.split('/').any(|part| part == "..")
            {
                return Err("스킬 경로는 저장소 안의 상대 경로여야 합니다.".into());
            }
            // A trailing slash selects a folder prefix: marketplace plugins
            // nest their skills under `skills/<name>/SKILL.md`, while an exact
            // selection still matches one folder or one folder name.
            let prefix = selection.strip_suffix('/');
            found.retain(|file| {
                file.parent().is_some_and(|dir| {
                    let relative = dir
                        .strip_prefix(&temp)
                        .ok()
                        .map(|path| path.to_string_lossy().replace('\\', "/"));
                    match (&prefix, relative) {
                        (Some(prefix), Some(relative)) => {
                            relative == *prefix || relative.starts_with(selection)
                        }
                        (None, Some(relative)) => {
                            relative == selection
                                || dir.file_name().is_some_and(|name| name == selection)
                        }
                        (_, None) => false,
                    }
                })
            });
        }
        if !all && selected.is_none() && found.len() > 1 {
            return Ok(
                json!({"installed":false,"selectionRequired":true,"paths":choices.into_iter().take(40).collect::<Vec<_>>(),
                "message":"요청한 스킬 폴더를 선택해 같은 도구의 path로 설치하세요."}),
            );
        }
        if found.is_empty() {
            return Err("요청한 경로에서 SKILL.md를 찾지 못했습니다.".into());
        }
        let mut installed = Vec::new();
        for file in found {
            let mut record = install(state, file.parent().unwrap())?;
            if !all {
                let path = record["path"]
                    .as_str()
                    .ok_or("설치 경로를 확인할 수 없습니다.")?;
                let actual = std::fs::read_to_string(Path::new(path).join("SKILL.md"))
                    .map_err(|e| e.to_string())?;
                if record["instructions"].as_str() != Some(actual.as_str()) {
                    return Err("설치한 스킬 내용 검증에 실패했습니다.".into());
                }
                record["enabled"] = json!(true);
                record["status"] = json!("active");
                record["source"] = json!(url.as_str());
                record = state
                    .store
                    .put(crate::kinds::agent::SKILL, &record)
                    .ok_or("스킬 사용 설정 저장 실패")?;
                state.bus.record(crate::kinds::agent::SKILL, &record);
            }
            installed.push(json!({"id":record["id"],"name":record["name"],"enabled":record["enabled"],"path":record["path"]}));
        }
        Ok(json!({"repo":url.as_str(),"added":installed.len(),"installed":true,"skills":installed}))
    })();
    let _ = std::fs::remove_dir_all(&temp);
    result
}

pub async fn manage(state: &AppState, args: &Value) -> Result<Value, String> {
    let action = args["action"]
        .as_str()
        .ok_or("스킬 작업 종류가 필요합니다.")?;
    if action == "list" {
        let query = args["query"].as_str().unwrap_or("").to_lowercase();
        let items=state.store.all(crate::kinds::agent::SKILL).into_iter()
            .filter(|row|row["name"].as_str().unwrap_or("").to_lowercase().contains(&query)).take(30)
            .map(|row|json!({"id":row["id"],"name":row["name"],"description":row["description"],"enabled":row["enabled"]})).collect::<Vec<_>>();
        return Ok(json!({"items":items}));
    }
    if action == "install" {
        let repo = args["repository"]
            .as_str()
            .ok_or("설치할 저장소 주소가 필요합니다.")?
            .to_string();
        let selection = args["path"].as_str().map(str::to_string);
        return import_repository(state, &repo, selection.as_deref(), false).await;
    }
    if matches!(action, "enable" | "disable") {
        let id = args["id"].as_str().ok_or("변경할 스킬 ID가 필요합니다.")?;
        let mut record = state
            .store
            .get(crate::kinds::agent::SKILL, id)
            .ok_or("스킬을 찾지 못했습니다.")?;
        record["enabled"] = json!(action == "enable");
        record["status"] = json!(if action == "enable" {
            "active"
        } else {
            "disabled"
        });
        let saved = state
            .store
            .put(crate::kinds::agent::SKILL, &record)
            .ok_or("스킬 사용 설정 저장 실패")?;
        state.bus.record(crate::kinds::agent::SKILL, &saved);
        return Ok(json!({"id":saved["id"],"name":saved["name"],"enabled":saved["enabled"]}));
    }
    Err("지원하지 않는 스킬 관리 작업입니다.".into())
}
