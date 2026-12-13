//! Durable task memo (`plan.md`) for one delegated subagent.
//!
//! A delegated worker starts with a written brief and keeps it current while
//! the work runs: requirements that arrive after the start are recorded there
//! instead of disappearing into the chat transcript. The file lives in the
//! job's own task folder under the data directory, never in the source
//! worktree, so it cannot leak into a frozen patch or a user's repository.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub(crate) const PLAN_FILE: &str = "plan.md";
const MAX_PLAN_CHARS: usize = 20_000;

/// Team children use ids such as `team:<uuid>:worker:0`, and Windows rejects
/// ':' in a file name. Keep only portable characters and append a short
/// digest of the raw id, so two different jobs never share a folder.
fn folder_name(job_id: &str) -> String {
    let safe = job_id.chars()
        .map(|ch| if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') { ch } else { '-' })
        .collect::<String>();
    let safe = safe.trim_matches(|ch| ch == '-' || ch == '.').chars().take(60).collect::<String>();
    let digest = Sha256::digest(job_id.as_bytes());
    let short = digest.iter().take(4).map(|byte| format!("{byte:02x}")).collect::<String>();
    if safe.is_empty() { format!("job-{short}") } else { format!("{safe}-{short}") }
}

/// The job's task folder: `<data_dir>/delegation-plans/<portable job id>/`.
pub(crate) fn plan_path(data_dir: &Path, job_id: &str) -> PathBuf {
    data_dir.join("delegation-plans").join(folder_name(job_id)).join(PLAN_FILE)
}

fn serialize(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

fn stamp() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Write the initial brief. Requirements the parent already fixed stay
/// verbatim; the sections the worker must refine are left explicit.
pub(crate) fn seed(
    data_dir: &Path,
    job_id: &str,
    prompt: &str,
    profile: &str,
    workspace: Option<&str>,
    parent_session: &str,
) -> Result<Value, String> {
    let path = plan_path(data_dir, job_id);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("위임 작업 폴더를 만들지 못했습니다: {error}"))?;
    }
    let content = format!(
        "# 위임 작업 계획\n\n\
         - 작업 ID: {job_id}\n\
         - 역할: {profile}\n\
         - 작업 폴더: {workspace}\n\
         - 상위 세션: {parent_session}\n\
         - 시작: {started}\n\n\
         ## 요청\n{prompt}\n\n\
         ## 수용 기준\n\
         - 착수 전에 실제 도구로 확인 가능한 기준으로 다듬는다.\n\n\
         ## 단계\n\
         - [ ] 요구사항·제약 확인\n\
         - [ ] 작업 수행\n\
         - [ ] 실제 도구로 검증\n\
         - [ ] 결과 보고\n\n\
         ## 요구사항 변경 기록\n\
         - 작업 중 요구가 바뀌면 무엇이 바뀌었는지 한 줄씩 남긴다.\n",
        workspace = workspace.unwrap_or("공유 작업공간(부모 세션과 동일)"),
        started = stamp(),
    );
    std::fs::write(&path, &content)
        .map_err(|error| format!("위임 작업 계획을 저장하지 못했습니다: {error}"))?;
    Ok(json!({
        "path": serialize(&path),
        "created": true,
        "chars": content.chars().count(),
        "updatedAt": stamp(),
    }))
}

pub(crate) fn read(path: &Path) -> Result<Value, String> {
    let content = std::fs::read_to_string(path)
        .map_err(|error| format!("작업 계획을 읽지 못했습니다: {error}"))?;
    let updated_at = std::fs::metadata(path).ok()
        .and_then(|meta| meta.modified().ok())
        .map(|at| chrono::DateTime::<chrono::Utc>::from(at).to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
    Ok(json!({
        "path": serialize(path),
        "content": content,
        "chars": content.chars().count(),
        "updatedAt": updated_at,
    }))
}

/// Replace the memo with the worker's own wording. A plan that grew past the
/// limit is rejected instead of being silently cut: a truncated plan would
/// drop the very requirements it exists to keep.
pub(crate) fn write(path: &Path, content: &str) -> Result<Value, String> {
    let chars = content.chars().count();
    if content.trim().is_empty() {
        return Err("작업 계획 내용이 비어 있습니다. 요청·수용 기준·단계를 적으십시오.".into());
    }
    if chars > MAX_PLAN_CHARS {
        return Err(format!(
            "작업 계획은 {MAX_PLAN_CHARS}자 이하여야 합니다(현재 {chars}자). 요지를 남기고 줄이십시오."
        ));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("위임 작업 폴더를 만들지 못했습니다: {error}"))?;
    }
    std::fs::write(path, content)
        .map_err(|error| format!("작업 계획을 저장하지 못했습니다: {error}"))?;
    Ok(json!({
        "path": serialize(path),
        "written": true,
        "chars": chars,
        "updatedAt": stamp(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("dominion-plan-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn seeded_plan_keeps_the_brief_and_is_outside_the_worktree() {
        let dir = temp_dir();
        let seeded = seed(&dir, "job-1", "결제 화면의 재시도 로직을 고친다", "implementation",
            Some("/tmp/worktree"), "parent-session").unwrap();
        let path = seeded["path"].as_str().unwrap();
        let path = Path::new(path);
        assert_eq!(path.file_name().and_then(|name| name.to_str()), Some(PLAN_FILE));
        let folder = path.parent().and_then(|dir| dir.file_name()).and_then(|name| name.to_str())
            .unwrap_or_default();
        assert!(folder.starts_with("job-1-"), "{path:?}");
        assert_eq!(seeded["created"], true);
        let body = std::fs::read_to_string(path).unwrap();
        assert!(body.starts_with("# 위임 작업 계획"));
        assert!(body.contains("결제 화면의 재시도 로직을 고친다"));
        assert!(body.contains("## 수용 기준") && body.contains("## 요구사항 변경 기록"));
        let read_back = read(Path::new(path)).unwrap();
        assert_eq!(read_back["content"].as_str().unwrap(), body);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn team_job_ids_become_portable_and_distinct_folder_names() {
        let dir = temp_dir();
        // Team child job ids contain ':' which Windows rejects in a file name.
        let first = plan_path(&dir, "team:abc:worker:0");
        let second = plan_path(&dir, "team:abc:worker:1");
        for path in [&first, &second] {
            // Only the segments this module creates are checked; a Windows
            // path legitimately starts with a drive prefix such as "C:".
            for part in path.components().filter_map(|component| match component {
                std::path::Component::Normal(name) => name.to_str(),
                _ => None,
            }) {
                assert!(!part.contains(':'), "portable segment: {part}");
            }
            assert_eq!(path.file_name().and_then(|name| name.to_str()), Some(PLAN_FILE));
        }
        assert_ne!(first, second, "different jobs never share a task folder");
        let seeded = seed(&dir, "team:abc:worker:0", "보고서를 작성한다", "inspection",
            None, "parent").unwrap();
        assert!(std::fs::read_to_string(seeded["path"].as_str().unwrap()).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn worker_rewrites_own_the_plan_and_empty_or_oversized_plans_are_rejected() {
        let dir = temp_dir();
        let path = plan_path(&dir, "job-2");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "seed").unwrap();
        let updated = write(&path, "# 계획\n- [x] 요구사항 확인\n- [ ] 검증\n").unwrap();
        assert_eq!(updated["written"], true);
        assert!(std::fs::read_to_string(&path).unwrap().contains("[x] 요구사항 확인"));
        assert!(write(&path, "   ").is_err());
        assert!(write(&path, &"x".repeat(MAX_PLAN_CHARS + 1)).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
