use crate::state::AppState;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// The agent reader and background refiners use the same current registry
/// record. A more specific disabled override must not reveal a shared fallback.
pub fn resolve(state:&AppState,scope:&crate::engine::memory::MemoryScope,key:&str)->Result<Value,String>{
    if !crate::engine::extensions::enabled(state,&scope.session_id,scope.agent_id.as_deref(),crate::engine::extensions::Extension::Skills){
        return Err("이 대화의 스킬 기능이 비활성화되어 있습니다.".into());
    }
    let mut candidates=state.store.all(crate::kinds::agent::SKILL).into_iter().filter(|r|{
        if r["id"].as_str()!=Some(key)&&r["name"].as_str()!=Some(key){return false;}
        let mut visible=r.clone();visible["enabled"]=json!(true);visible["status"]=json!("active");
        crate::engine::memory::visible(&visible,scope)
    }).collect::<Vec<_>>();
    let rank=|r:&Value|(
        r["id"].as_str()==Some(key),
        r["scope"]=="session",
        r["scope"]=="agent" && r["agentId"].as_str()==scope.agent_id.as_deref(),
        r["partitionKey"].as_str()==Some(scope.partition_key.as_str()),
    );
    candidates.sort_by(|a,b|rank(b).cmp(&rank(a)).then_with(||a["id"].as_str().cmp(&b["id"].as_str())));
    let record=candidates.into_iter().next().ok_or_else(||format!("활성 스킬을 찾을 수 없거나 접근 범위가 다릅니다: {key}"))?;
    if !crate::engine::memory::visible(&record,scope){return Err(format!("스킬이 비활성화되었거나 만료되었습니다: {key}"));}
    Ok(record)
}

/// A per-invocation snapshot; no cached or compiled fallback instructions.
pub struct RefinementSkill {
    lookup:String,
    pub id:String,
    pub instructions:String,
    pub revision:String,
}
impl RefinementSkill {
    pub fn load(state:&AppState,scope:&crate::engine::memory::MemoryScope,key:&str)->Result<Self,String>{
        let record=resolve(state,scope,key)?;
        let instructions=record["instructions"].as_str().filter(|s|!s.trim().is_empty()).ok_or_else(||format!("스킬 본문이 비어 있습니다: {key}"))?.to_string();
        let id=record["id"].as_str().ok_or("스킬 ID가 없습니다.")?.to_string();
        let revision=crate::engine::memory::stable_id(&[&id,&instructions,record["updatedAt"].as_str().unwrap_or("")]);
        Ok(Self{lookup:key.into(),id,instructions,revision})
    }
    pub fn ensure_current(&self,state:&AppState,scope:&crate::engine::memory::MemoryScope)->Result<(),String>{
        let current=Self::load(state,scope,&self.lookup)?;
        if current.id!=self.id || current.revision!=self.revision {
            return Err("정제 중 스킬이 수정되었습니다. 이전 지침의 결과를 저장하지 않았습니다.".into());
        }
        Ok(())
    }
    pub fn reference(&self)->Value {json!({"id":self.id,"revision":self.revision})}
}

/// Skill catalog: scans SKILL.md trees and installs a copy into the data dir.
/// No Node process is involved; this is plain Rust filesystem work.
pub fn roots(state: &AppState) -> Vec<(String, PathBuf)> {
    let home = crate::platform::process::home_dir().unwrap_or_default();
    vec![
        ("DOMINION".to_string(), state.config.data_dir.join("skills")),
        (
            "워크스페이스".to_string(),
            state.config.workspace.join("skills"),
        ),
        (
            "DOMINION 사용자".to_string(),
            PathBuf::from(&home).join(".dominion/skills"),
        ),
        (
            "플러그인".to_string(),
            state.config.data_dir.join("plugins"),
        ),
    ]
}

fn id_for(path: &Path) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in path.to_string_lossy().as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn walk(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    if depth > 5 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "node_modules" || name == ".git" {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            walk(&path, depth + 1, found);
        } else if name == "SKILL.md" {
            found.push(path);
        }
    }
}

fn frontmatter(text: &str) -> (String, String) {
    let mut name = String::new();
    let mut description = String::new();
    let mut lines = text.lines();
    if let Some(first) = lines.next() {
        if first.trim() == "---" {
            for line in lines {
                let line = line.trim();
                if line == "---" {
                    break;
                }
                if let Some(value) = line.strip_prefix("name:") {
                    name = value.trim().trim_matches('"').to_string();
                } else if let Some(value) = line.strip_prefix("description:") {
                    description = value.trim().trim_matches('"').to_string();
                }
            }
        }
    }
    (name, description)
}

fn item(path: &Path, source: &str) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    let (mut name, description) = frontmatter(&text);
    if name.is_empty() {
        name = path
            .parent()
            .and_then(|parent| parent.file_name())
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_else(|| "Skill".into());
    }
    Some(json!({
        "id": id_for(path),
        "name": name,
        "description": description,
        "source": source,
        "path": path.to_string_lossy(),
        "dir": path.parent().map(|parent| parent.to_string_lossy().to_string()),
    }))
}

pub fn catalog(state: &AppState) -> Value {
    let mut items = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (source, root) in roots(state) {
        if !root.exists() {
            continue;
        }
        let mut found = Vec::new();
        walk(&root, 0, &mut found);
        for path in found {
            if let Some(item) = item(&path, &source) {
                if let Some(id) = item.get("id").and_then(|value| value.as_str()) {
                    if seen.insert(id.to_string()) {
                        items.push(item);
                    }
                }
            }
        }
    }
    json!({
        "items": items,
        "total": items.len(),
        "updatedAt": chrono::Utc::now().to_rfc3339(),
        "roots": roots(state).into_iter().map(|(source, path)| json!({
            "source": source,
            "path": path.to_string_lossy(),
        })).collect::<Vec<_>>(),
    })
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name=entry.file_name();
        if [".git","node_modules","__pycache__",".venv"].iter().any(|skip|name==*skip) || entry.file_type()?.is_symlink(){continue;}
        let target=to.join(name);
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn install(state: &AppState, source_dir: &Path) -> Result<Value, String> {
    let skill_file = source_dir.join("SKILL.md");
    let text = std::fs::read_to_string(&skill_file)
        .map_err(|error| format!("SKILL.md 읽기 실패: {error}"))?;
    let (mut name, description) = frontmatter(&text);
    if name.is_empty() {
        name = source_dir
            .file_name()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_else(|| "Skill".into());
    }
    let slug: String = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '-'
            }
        })
        .collect();
    let target = state.config.data_dir.join("skills").join(&slug);
    // On a case-insensitive filesystem, reviewer/ and Reviewer/ refer to the
    // same folder. Importing an existing skill must not copy onto itself.
    let already_at_target = source_dir.canonicalize().ok()
        .zip(target.canonicalize().ok())
        .is_some_and(|(source, destination)| source == destination);
    if !already_at_target {
        copy_dir(source_dir, &target).map_err(|error| format!("스킬 복사 실패: {error}"))?;
    }

    let record = state.store.put(crate::kinds::agent::SKILL,
        &json!({
            "name": name,
            "description": description,
            "instructions": text,
            "enabled": false,
            "status": "draft",
            "source": "catalog",
            "path": target.to_string_lossy(),
        }),
    );
    if let Some(record) = &record {
        state.bus.record(crate::kinds::agent::SKILL, record);
    }
    record.ok_or_else(|| "스킬을 저장할 수 없습니다.".into())
}

pub fn import(state: &AppState, id: &str) -> Result<Value, String> {
    let catalog = catalog(state);
    let item = catalog
        .get("items")
        .and_then(|value| value.as_array())
        .and_then(|items| {
            items
                .iter()
                .find(|item| item.get("id").and_then(|value| value.as_str()) == Some(id))
        })
        .ok_or_else(|| "카탈로그에서 스킬을 찾을 수 없습니다.".to_string())?;
    let dir = item
        .get("dir")
        .and_then(|value| value.as_str())
        .ok_or("스킬 경로가 없습니다.")?;
    install(state, Path::new(dir))
}

#[path = "skill_manage.rs"]
mod management;
pub use management::manage;

pub async fn import_repo(state: &AppState, repo: &str) -> Result<Value,String> {
    management::import_repository(state,repo,None,true).await
}

/// Installs every SKILL.md found under one folder of a repository. A Claude
/// Code / Codex marketplace plugin keeps its skills in nested directories
/// (`skills/<name>/SKILL.md`), so an exact folder match would find none.
pub async fn import_prefix(state: &AppState, repo: &str, prefix: &str) -> Result<Value,String> {
    let prefix = prefix.trim().trim_matches('/');
    let selection = if prefix.is_empty() { None } else { Some(format!("{prefix}/")) };
    management::import_repository(state,repo,selection.as_deref(),true).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;

    #[tokio::test]
    async fn refinement_uses_edited_registry_skill() {
        let state=crate::addons::notebook::tests::fixture();
        crate::addons::skill_authoring::install_builtins(&state).unwrap();
        let scope=crate::engine::memory::MemoryScope::for_session(&state.store,"s",None);
        let before=RefinementSkill::load(&state,&scope,"distill-spec").unwrap();
        let edited="현재 확정 요구와 미정을 분리하고 모든 결정에 사용자의 근거를 남긴다.";
        crate::addons::skill_authoring::author(&state,&scope,&json!({
            "action":"update","id":before.id,"expectedRevision":1,
            "description":"수정된 프로젝트 정제 지침","instructions":edited
        }),false).unwrap();
        let current=RefinementSkill::load(&state,&scope,"distill-spec").unwrap();
        assert_eq!(current.instructions,edited);
        assert_ne!(before.revision,current.revision);
        assert!(before.ensure_current(&state,&scope).is_err());
        current.ensure_current(&state,&scope).unwrap();
        let ctx=crate::engine::tools::ToolContext{state:&state,store:&state.store,workspace:&state.config.workspace,
            session_id:"s",agent_id:None,tools_enabled:true,tools_execution_enabled:true};
        let read=crate::engine::extensions::knowledge_tools::execute(&ctx,"skill_view",&json!({"id":"distill-spec"})).await.unwrap();
        assert_eq!(read["content"],edited);
        assert_eq!(read["revision"],current.revision);
        let foreign=crate::engine::memory::MemoryScope::for_session(&state.store,"s",Some("other"));
        assert!(RefinementSkill::load(&state,&foreign,"distill-spec").is_err());
        assert!(RefinementSkill::load(&state,&scope,"not-installed").is_err());
        manage(&state,&json!({"action":"disable","id":current.id})).await.unwrap();
        assert!(current.ensure_current(&state,&scope).is_err());
        assert!(RefinementSkill::load(&state,&scope,"distill-spec").is_err());
    }

    fn temp_state() -> (AppState, PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-skills-{}", uuid::Uuid::new_v4()));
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
    fn scans_and_imports_a_skill() {
        let (state, dir) = temp_state();
        let skill_dir = dir.join("skills").join("reviewer");
        std::fs::create_dir_all(&skill_dir).unwrap();
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: Reviewer\ndescription: Reviews diffs\n---\nBe strict.\n",
        )
        .unwrap();

        let catalog = catalog(&state);
        let items = catalog["items"].as_array().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["name"], "Reviewer");
        let id = items[0]["id"].as_str().unwrap().to_string();

        let installed = import(&state, &id).expect("import");
        assert_eq!(installed["name"], "Reviewer");
        assert!(dir.join("skills/Reviewer/SKILL.md").exists());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn importing_an_existing_skill_directory_never_overwrites_itself() {
        let (state, dir) = temp_state();
        let source = dir.join("skills/Reviewer");
        std::fs::create_dir_all(&source).unwrap();
        let contents = "---\nname: Reviewer\n---\nRead existing source before editing.\n";
        std::fs::write(source.join("SKILL.md"), contents).unwrap();
        let catalog = catalog(&state);
        let id = catalog["items"][0]["id"].as_str().unwrap();
        let record = import(&state, id).expect("import same directory");
        assert_eq!(record["name"], "Reviewer");
        assert_eq!(std::fs::read_to_string(source.join("SKILL.md")).unwrap(), contents);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn rejects_non_http_repo() {
        let (state, dir) = temp_state();
        assert!(import_repo(&state, "file:///etc/passwd").await.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
