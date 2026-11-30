use crate::state::AppState;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

mod claude;

const MAX_SKILL_METADATA_BYTES: usize = 64 * 1024;
// Catalog previews may be short. Installed instructions must never be silently
// truncated: keep the complete bounded file or reject the import.
const MAX_SKILL_INSTRUCTIONS_BYTES: u64 = 1024 * 1024;
const MAX_CATALOG_ENTRIES: usize = 20_000;
// Claude plugin marketplaces can nest several plugin/version directories.
const MAX_CATALOG_DEPTH: usize = 12;
const MAX_CATALOG_SKILLS: usize = 512;
const MAX_SKILL_TREE_ENTRIES: usize = 4_096;
const MAX_SKILL_TREE_DEPTH: usize = 12;
const MAX_SKILL_TREE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Default)]
struct CatalogBudget {
    entries: usize,
    skills: usize,
    exhausted: bool,
}

#[derive(Default)]
struct CopyBudget {
    entries: usize,
    bytes: u64,
}

fn read_skill_prefix(path: &Path) -> Option<String> {
    use std::io::Read;

    let file = std::fs::File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() {
        return None;
    }
    let mut bytes = Vec::with_capacity(MAX_SKILL_METADATA_BYTES + 1);
    file.take((MAX_SKILL_METADATA_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    let truncated = bytes.len() > MAX_SKILL_METADATA_BYTES;
    bytes.truncate(MAX_SKILL_METADATA_BYTES);
    match String::from_utf8(bytes) {
        Ok(text) => Some(text),
        Err(error) if truncated && error.utf8_error().error_len().is_none() => {
            let valid = error.utf8_error().valid_up_to();
            String::from_utf8(error.into_bytes()[..valid].to_vec()).ok()
        }
        Err(_) => None,
    }
}

fn read_skill_complete(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    if !file.metadata().map_err(|error| error.to_string())?.is_file() {
        return Err("SKILL.md is not a regular file".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_SKILL_INSTRUCTIONS_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_SKILL_INSTRUCTIONS_BYTES {
        return Err("SKILL.md exceeds the 1 MiB instruction limit".into());
    }
    String::from_utf8(bytes).map_err(|error| format!("SKILL.md must be UTF-8: {error}"))
}

/// Skill catalog: scans portable SKILL.md trees and legacy Claude Markdown commands.
/// No Node process is involved; this is plain Rust filesystem work.
pub fn roots(state: &AppState) -> Vec<(String, PathBuf)> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut roots=vec![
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
    ];
    // Agent Skills are a shared filesystem contract across Codex and Copilot;
    // discover local installations without running an agent, script or hook.
    roots.extend([
        ("Agent Skills · 작업공간".to_string(), state.config.workspace.join(".agents/skills")),
        ("Agent Skills · 개인".to_string(), PathBuf::from(&home).join(".agents/skills")),
        ("Codex · 개인".to_string(),
            std::env::var_os("CODEX_HOME").map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(&home).join(".codex")).join("skills")),
        ("GitHub Copilot · 작업공간".to_string(), state.config.workspace.join(".github/skills")),
        ("GitHub Copilot · 개인".to_string(), PathBuf::from(&home).join(".copilot/skills")),
        ("Cursor · 작업공간".to_string(), state.config.workspace.join(".cursor/skills")),
        ("Cursor · 개인".to_string(), PathBuf::from(&home).join(".cursor/skills")),
        ("Gemini CLI · 작업공간".to_string(), state.config.workspace.join(".gemini/skills")),
        ("Gemini CLI · 개인".to_string(), PathBuf::from(&home).join(".gemini/skills")),
        ("OpenCode · 작업공간".to_string(), state.config.workspace.join(".opencode/skills")),
        ("OpenCode · 개인".to_string(), PathBuf::from(&home).join(".config/opencode/skills")),
    ]);
    roots.extend(claude::roots(&state.config.workspace,Path::new(&home)));
    roots
}

fn id_for(path: &Path) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in path.to_string_lossy().as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn walk(
    dir: &Path, depth: usize, budget: &mut CatalogBudget,
    found: &mut Vec<PathBuf>, claude_commands: bool,
) {
    if depth > MAX_CATALOG_DEPTH || budget.exhausted {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if budget.entries >= MAX_CATALOG_ENTRIES || budget.skills >= MAX_CATALOG_SKILLS {
            budget.exhausted = true;
            return;
        }
        budget.entries += 1;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "node_modules" || name == ".git" {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            walk(&path, depth + 1, budget, found, claude_commands);
        } else if file_type.is_file()
            && (name == "SKILL.md"
                || (claude_commands && name.ends_with(".md")
                    && path.parent().and_then(|parent| parent.file_name())
                        .and_then(|name| name.to_str()) == Some("commands")))
        {
            found.push(path);
            budget.skills += 1;
        }
    }
}

// Parse scalar Agent Skills metadata without treating nested fields as top-level.
fn frontmatter(text: &str) -> (String, String) {
    let mut lines = text.trim_start_matches('\u{feff}').lines().peekable();
    if lines.next().map(str::trim) != Some("---") {
        return (String::new(), String::new());
    }
    let mut name = String::new();
    let mut description = String::new();
    while let Some(line) = lines.next() {
        if line == "---" {
            return (name, description);
        }
        if line.starts_with(char::is_whitespace) {
            continue;
        }
        let Some((key, raw)) = line.split_once(':') else { continue };
        if !matches!(key, "name" | "description") { continue; }
        let raw = raw.trim();
        let value = if matches!(raw, ">" | ">-" | ">+" | "|" | "|-" | "|+") {
            let mut body = Vec::new();
            while let Some(next) = lines.peek() {
                if !next.starts_with(char::is_whitespace) && !next.is_empty() {
                    break;
                }
                body.push(lines.next().unwrap().trim());
            }
            if raw.starts_with('>') { body.join(" ") } else { body.join("\n") }
        } else if raw.starts_with('"') && raw.ends_with('"') {
            serde_json::from_str::<String>(raw).unwrap_or_else(|_| raw.trim_matches('"').to_owned())
        } else if raw.starts_with('\'') && raw.ends_with('\'') {
            raw.trim_matches('\'').replace("''", "'")
        } else {
            raw.to_owned()
        };
        match key {
            "name" => name = value,
            "description" => description = value,
            _ => unreachable!(),
        }
    }
    (String::new(), String::new())
}

fn ecosystem(source: &str) -> &'static str {
    if claude::is_claude_source(source) {
        "claude-code"
    } else if source.starts_with("Agent Skills") {
        "agent-skills"
    } else if source.starts_with("Codex") {
        "codex"
    } else if source.starts_with("GitHub Copilot") {
        "github-copilot"
    } else if source.starts_with("Cursor") {
        "cursor"
    } else if source.starts_with("Gemini CLI") {
        "gemini-cli"
    } else if source.starts_with("OpenCode") {
        "opencode"
    } else {
        "dominion"
    }
}

fn is_claude_command(path: &Path, source: &str) -> bool {
    claude::is_claude_source(source)
        && path.file_name().and_then(|name| name.to_str()) != Some("SKILL.md")
        && path.extension().and_then(|ext| ext.to_str()) == Some("md")
        && path.parent().and_then(|parent| parent.file_name())
            .and_then(|name| name.to_str()) == Some("commands")
}

fn item(path: &Path, source: &str) -> Option<Value> {
    let text = read_skill_prefix(path)?;
    let (mut name, description) = frontmatter(&text);
    let command = is_claude_command(path, source);
    if name.is_empty() {
        name = if command {
            path.file_stem()
        } else {
            path.parent().and_then(|parent| parent.file_name())
        }
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_else(|| "Skill".into());
    }
    Some(json!({
        "id": id_for(path),
        "name": name,
        "description": description,
        "source": source,
        "ecosystem": ecosystem(source),
        "importMode": "instructions-only",
        "kind": if command {"claude-command"} else {"skill"},
        "path": path.to_string_lossy(),
        "dir": path.parent().map(|parent| parent.to_string_lossy().to_string()),
    }))
}

pub fn catalog(state: &AppState) -> Value {
    use sha2::{Digest, Sha256};
    let mut items = Vec::new();
    let mut seen = std::collections::HashSet::new();
    // Record ownership, not display names, identifies an installed skill.
    // Different marketplaces can publish skills with the same name.
    let installed = state.store.all("skill");
    let mut budget = CatalogBudget::default();
    for (source, root) in roots(state) {
        if !root.exists() || budget.exhausted {
            continue;
        }
        let mut found = Vec::new();
        walk(&root, 0, &mut budget, &mut found, claude::is_claude_source(&source));
        for path in found {
            if let Some(mut entry) = item(&path, &source) {
                if let Some(id) = entry.get("id").and_then(|value| value.as_str()) {
                    if seen.insert(id.to_string()) {
                        let fingerprint = format!("{:x}",
                            Sha256::digest(format!("catalog:{id}").as_bytes()));
                        let dest = entry["dir"].as_str();
                        let already_imported = installed.iter().any(|row|
                            row["importFingerprint"].as_str()==Some(fingerprint.as_str())
                            || (dest.is_some() && row["path"].as_str()==dest));
                        entry["installed"]=json!(already_imported);
                        items.push(entry);
                    }
                }
            }
        }
    }
    json!({
        "items": items,
        "total": items.len(),
        "truncated": budget.exhausted,
        "updatedAt": chrono::Utc::now().to_rfc3339(),
        "roots": roots(state).into_iter().map(|(source, path)| json!({
            "source": source,
            "path": path.to_string_lossy(),
        })).collect::<Vec<_>>(),
    })
}

fn copy_dir(from: &Path, to: &Path, depth: usize, budget: &mut CopyBudget) -> std::io::Result<()> {
    if depth > MAX_SKILL_TREE_DEPTH {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "skill asset directory nesting exceeds the limit",
        ));
    }
    let original=std::fs::canonicalize(from)?;
    if let Ok(destination)=std::fs::canonicalize(to) {
        if destination==original {return Ok(());}
        if destination.starts_with(&original) {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput,
                "Cannot recursively install a skill inside itself"));
        }
    } else if to.parent().and_then(|parent|parent.canonicalize().ok())
        .is_some_and(|parent|parent.starts_with(&original)) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput,
            "Cannot install a skill into its own descendant"));
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name=entry.file_name();
        let name=name.to_string_lossy();
        // An Agent Skill is its declared instructions and local resources,
        // not the enclosing Git checkout, dependency cache or private dotfiles.
        if name.starts_with('.') || matches!(name.as_ref(),"node_modules"|"target"){
            continue;
        }
        budget.entries = budget.entries.saturating_add(1);
        if budget.entries > MAX_SKILL_TREE_ENTRIES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "skill asset tree exceeds the entry limit",
            ));
        }
        let target = to.join(entry.file_name());
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            copy_dir(&entry.path(), &target, depth + 1, budget)?;
        } else if file_type.is_file() {
            use std::io::Read;
            let remaining = MAX_SKILL_TREE_BYTES.saturating_sub(budget.bytes);
            let mut source = std::fs::File::open(entry.path())?;
            if source.metadata()?.len() > remaining {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "skill asset tree exceeds the 64 MiB limit",
                ));
            }
            let mut destination = std::fs::File::create(target)?;
            let copied = std::io::copy(
                &mut source.by_ref().take(remaining.saturating_add(1)),
                &mut destination,
            )?;
            if copied > remaining {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "skill asset tree exceeds the 64 MiB limit",
                ));
            }
            budget.bytes = budget.bytes.saturating_add(copied);
        } else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "skill assets cannot contain symbolic links or special files",
            ));
        }
    }
    Ok(())
}

// A repeated import is a no-op only when the owner-approved installed tree
// still matches the source byte for byte. Changed instructions OR references
// invalidate approval and require another review.
fn same_skill_tree(left:&Path,right:&Path,depth:usize)->std::io::Result<bool>{
    use std::io::Read;
    if depth>MAX_SKILL_TREE_DEPTH{return Ok(false)}
    if !right.is_dir(){return Ok(false)}
    let entries=|dir:&Path|->std::io::Result<Vec<(std::ffi::OsString,PathBuf)>>{
        let mut rows=std::fs::read_dir(dir)?
            .map(|entry|entry.map(|entry|(entry.file_name(),entry.path())))
            .collect::<std::io::Result<Vec<_>>>()?;
        rows.sort_by(|a,b|a.0.cmp(&b.0));
        Ok(rows)
    };
    let source=entries(left)?;
    let target=entries(right)?;
    if source.len()!=target.len(){return Ok(false)}
    for ((source_name,source_path),(target_name,target_path)) in
        source.into_iter().zip(target.into_iter())
    {
        if source_name!=target_name{return Ok(false)}
        let a=std::fs::symlink_metadata(&source_path)?;
        let b=std::fs::symlink_metadata(&target_path)?;
        if a.file_type().is_symlink()||b.file_type().is_symlink(){return Ok(false)}
        if a.is_dir() && b.is_dir(){
            if !same_skill_tree(&source_path,&target_path,depth+1)?{return Ok(false)}
        }else if a.is_file() && b.is_file(){
            if a.len()!=b.len(){return Ok(false)}
            let mut left=std::fs::File::open(source_path)?;
            let mut right=std::fs::File::open(target_path)?;
            let mut aa=[0u8;8192];
            let mut bb=[0u8;8192];
            loop {
                let count=left.read(&mut aa)?;
                if right.read_exact(&mut bb[..count]).is_err(){return Ok(false)}
                if aa[..count]!=bb[..count]{return Ok(false)}
                if count==0{break}
            }
        }else{return Ok(false)}
    }
    Ok(true)
}

// Different repositories may expose identically named Claude Code skills.
// Installation must never silently overwrite a different origin's files.
static SKILL_IMPORT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn install(state: &AppState, source_dir: &Path, identity: &str) -> Result<Value, String> {
    use sha2::{Digest, Sha256};
    let _guard = SKILL_IMPORT_LOCK.lock().map_err(|_| "skill import lock unavailable")?;
    let skill_file = source_dir.join("SKILL.md");
    let text = read_skill_complete(&skill_file)
        .map_err(|error| format!("SKILL.md를 온전히 읽을 수 없습니다: {error}"))?;
    let (mut name, description) = frontmatter(&text);
    if name.is_empty() {
        name = source_dir.file_name().map(|v|v.to_string_lossy().to_string())
            .unwrap_or_else(|| "Skill".into());
    }
    let mut slug:String=name.chars().take(64).map(|ch|
        if ch.is_ascii_alphanumeric() || matches!(ch,'-'|'_') {ch}else{'-'}
    ).collect();
    if !slug.chars().any(|ch|ch.is_ascii_alphanumeric()){slug="skill".into();}
    let fingerprint=format!("{:x}",Sha256::digest(identity.as_bytes()));
    let root=state.config.data_dir.join("skills");
    let primary=root.join(&slug);
    let suffixed=root.join(format!("{slug}-{}",&fingerprint[..12]));
    let rows=state.store.all("skill");
    let previous=rows.iter().find(|row|row["importFingerprint"]==fingerprint);
    let canonical=source_dir.canonicalize().map_err(|error|format!("invalid skill source: {error}"))?;
    let same_source=primary.canonicalize().ok().as_ref()==Some(&canonical);
    let primary_claimed=rows.iter().any(|row|
        row["path"].as_str()==primary.to_str()
        &&row["importFingerprint"]==fingerprint);
    let target=if !primary.exists()||same_source||primary_claimed{primary}else{suffixed};
    // A pre-existing user folder or another import cannot be taken over,
    // even if the desired collision suffix happens to already exist.
    let claimed=rows.iter().any(|row|
        row["path"].as_str()==target.to_str()
        &&row["importFingerprint"]==fingerprint);
    let same_target=target.canonicalize().ok().as_ref()==Some(&canonical);
    if target.exists()&&!same_target&&!claimed{
        return Err("A different skill already owns the import destination".into());
    }
    std::fs::create_dir_all(&root).map_err(|e|e.to_string())?;
    // Copy into a sibling first. An invalid or oversized asset tree cannot
    // leave the installed skill half-updated.
    // Re-importing a catalog path that is already the installed folder
    // must not strip its owner approval or reset its local edits.
    if same_target {
        if let Some(previous)=previous {
            if previous["path"].as_str()==target.to_str() {
                return Ok(previous.clone());
            }
        }
    }
    let mut backup=None;
    if !same_target{
        let stage=root.join(format!(".skill-stage-{}",uuid::Uuid::new_v4()));
        if let Err(error)=copy_dir(source_dir,&stage,0,&mut CopyBudget::default()){
            let _=std::fs::remove_dir_all(&stage);
            return Err(format!("스킬 복사 실패: {error}"));
        }
        if target.exists() {
            if let Some(previous)=previous {
                if previous["path"].as_str()==target.to_str()
                    && same_skill_tree(&stage,&target,0).unwrap_or(false) {
                    let _=std::fs::remove_dir_all(&stage);
                    return Ok(previous.clone());
                }
            }
        }
        if target.exists(){
            let old=root.join(format!(".skill-backup-{}",uuid::Uuid::new_v4()));
            if let Err(error)=std::fs::rename(&target,&old){
                let _=std::fs::remove_dir_all(&stage);
                return Err(format!("스킬 업데이트 실패: {error}"));
            }
            backup=Some(old);
        }
        if let Err(error)=std::fs::rename(&stage,&target){
            if let Some(old)=&backup{let _=std::fs::rename(old,&target);}
            let _=std::fs::remove_dir_all(&stage);
            return Err(format!("스킬 설치 실패: {error}"));
        }
    }
    let mut payload=json!({
        "name":name,"description":description,"instructions":text,
        "enabled":false,"status":"draft","source":"catalog",
        "path":target.to_string_lossy(),"importFingerprint":fingerprint,
    });
    if let Some(previous)=previous {
        payload["id"]=previous["id"].clone();
    }
    let saved=state.store.put("skill",&payload);
    if saved.is_none()&&!same_target{
        let _=std::fs::remove_dir_all(&target);
        if let Some(old)=&backup{let _=std::fs::rename(old,&target);}
    }
    if saved.is_some(){if let Some(old)=backup{let _=std::fs::remove_dir_all(old);}}
    if let Some(record)=&saved{state.bus.record("skill",record);}
    saved.ok_or_else(||"스킬을 저장할 수 없습니다.".into())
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
    if item["kind"] == "claude-command" {
        let path = item["path"].as_str().ok_or("명령 파일 경로가 없습니다.")?;
        return import_claude_command(state, Path::new(path), &format!("catalog:{id}"));
    }
    let dir = item
        .get("dir")
        .and_then(|value| value.as_str())
        .ok_or("스킬 경로가 없습니다.")?;
    install(state, Path::new(dir), &format!("catalog:{id}"))
}

/// Legacy Claude flat Markdown commands have no SKILL.md. Convert their
/// procedure to a normal, owner-reviewed Skill. Never load Claude hooks,
/// plugin manifests, shell startup commands or agent permissions.
fn import_claude_command(
    state: &AppState, command_file: &Path, identity: &str,
) -> Result<Value, String> {
    if !std::fs::symlink_metadata(command_file)
        .map_err(|error| error.to_string())?.file_type().is_file() {
        return Err("Claude command must be a regular Markdown file".into());
    }
    let original = read_skill_complete(command_file)?;
    let (front_name, front_description) = frontmatter(&original);
    let name = if front_name.is_empty() {
        command_file.file_stem().and_then(|name| name.to_str())
            .unwrap_or("command").to_string()
    } else {
        front_name
    };
    let description = if front_description.is_empty() {
        format!("Claude Code legacy command: {name}")
    } else {
        front_description
    };
    let wrapped = format!(
        "---\nname: {}\ndescription: {}\n---\n\n# Imported Claude Code procedure\n\n{}\n",
        serde_json::to_string(&name).map_err(|e| e.to_string())?,
        serde_json::to_string(&description).map_err(|e| e.to_string())?,
        original
    );
    let stage = std::env::temp_dir().join(format!("dominion-claude-command-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let _cleanup = CloneTemp(stage.clone());
    std::fs::write(stage.join("SKILL.md"), wrapped).map_err(|e| e.to_string())?;
    install(state, &stage, identity)
}

/// GitHub skill folder links are common share links. They are not clone
/// endpoints: resolve the repository and its branch, then scan only the
/// requested subtree. Other HTTPS or SSH Git remotes retain legacy behavior.
struct SkillRepoTarget {
    clone_url: String,
    branch: Option<String>,
    subtree: Option<PathBuf>,
}
fn skill_repo_target(input: &str) -> Result<SkillRepoTarget, String> {
    let input=input.trim();
    if input.starts_with("git@") {
        return Ok(SkillRepoTarget {clone_url:input.to_owned(),branch:None,subtree:None});
    }
    if !input.starts_with("https://") {
        return Err("https:// 또는 git@ 저장소 URL만 지원합니다.".into());
    }
    let url=reqwest::Url::parse(input).map_err(|error|error.to_string())?;
    if url.host_str()!=Some("github.com") {
        return Ok(SkillRepoTarget {clone_url:input.to_owned(),branch:None,subtree:None});
    }
    // URL parsing normalizes percent-encoded dot segments; refuse encoded
    // paths before deriving the requested repository subtree.
    if input.contains('%') {
        return Err("Encoded GitHub skill paths are not supported".into());
    }
    if !url.username().is_empty() || url.password().is_some() ||
        url.query().is_some() || url.fragment().is_some() || url.port().is_some(){
        return Err("Invalid GitHub repository URL".into());
    }
    let parts=url.path_segments().ok_or("Invalid GitHub repository path")?
        .filter(|segment|!segment.is_empty()).collect::<Vec<_>>();
    if parts.len()<2 {return Err("GitHub URL must include owner and repository".into())}
    let repository=parts[1].strip_suffix(".git").unwrap_or(parts[1]);
    let valid=|value:&str| !value.is_empty() && value.len()<=100 &&
        value.bytes().all(|ch|ch.is_ascii_alphanumeric() || matches!(ch,b'-'|b'_'|b'.'))
        && value!="." && value!=".." && !value.starts_with('-');
    if !valid(parts[0]) || !valid(repository) {
        return Err("Invalid GitHub owner or repository name".into());
    }
    let clone_url=format!("https://github.com/{}/{}.git",parts[0],repository);
    if parts.len()==2 {
        return Ok(SkillRepoTarget {clone_url,branch:None,subtree:None});
    }
    if parts.len()<5 || !matches!(parts[2],"tree"|"blob") {
        return Err("Expected a GitHub repository or /tree/<branch>/<skill path> link".into());
    }
    let branch=parts[3];
    if !valid(branch) || branch.contains("..") || branch.contains("@{") {
        return Err("Invalid GitHub branch".into());
    }
    let rest=&parts[4..];
    if rest.iter().any(|part|part.is_empty() || *part=="." || *part==".." ||
        part.contains('%') || part.contains('\\') || part.contains(':')) {
        return Err("Unsafe GitHub skill path".into());
    }
    let rest=if parts[2]=="blob" {
        if rest.last()!=Some(&"SKILL.md") || rest.len()<2 {
            return Err("GitHub blob link must point to a nested SKILL.md".into());
        }
        &rest[..rest.len()-1]
    } else { rest };
    let subtree=rest.iter().fold(PathBuf::new(),|mut path,part|{path.push(part);path});
    Ok(SkillRepoTarget {
        clone_url,branch:Some(branch.to_owned()),subtree:Some(subtree),
    })
}

fn repo_import_identity(target:&SkillRepoTarget,relative:&Path)->String {
    // A GitHub folder URL and a SKILL.md link to that same folder are the
    // same origin. Avoid resetting a reviewed skill or duplicating its record
    // merely because the owner pasted a different share-link form.
    format!("git:{}@{}#{}",target.clone_url,
        target.branch.as_deref().unwrap_or("HEAD"),relative.to_string_lossy())
}

// Preserve identities created by older versions that used the pasted URL
// itself. Without this migration an update would create a second Skill and
// silently lose the owner's existing review/activation.
fn preferred_repo_identity(
    target:&SkillRepoTarget,repo:&str,relative:&Path,existing:&[Value],
)->String {
    use sha2::{Digest,Sha256};
    let legacy=format!("git:{repo}#{}",relative.to_string_lossy());
    let hash=format!("{:x}",Sha256::digest(legacy.as_bytes()));
    if existing.iter().any(|row|
        row["importFingerprint"].as_str()==Some(hash.as_str())) {
        legacy
    }else{
        repo_import_identity(target,relative)
    }
}

struct CloneTemp(PathBuf);

impl Drop for CloneTemp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub async fn import_repo(state: &AppState, repo: &str) -> Result<Value, String> {
    let repo=repo.trim();
    let target=skill_repo_target(repo)?;
    let temp = std::env::temp_dir().join(format!("dominion-skills-{}", uuid::Uuid::new_v4()));
    let _cleanup = CloneTemp(temp.clone());
    let mut command = tokio::process::Command::new("git");
    command.args(["clone", "--depth", "1"]);
    if let Some(branch)=target.branch.as_deref() {
        command.args(["--branch",branch,"--single-branch"]);
    }
    command.arg(&target.clone_url).arg(&temp);
    let output = crate::integrations::local_tools::run_command(
        &mut command, std::time::Duration::from_secs(180)).await
        .map_err(|error| format!("저장소 복제 실패: {error}"))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        return Err(message.chars().take(800).collect::<String>());
    }

    let scan_root=if let Some(subtree)=&target.subtree {
        let requested=temp.join(subtree);
        let canonical=requested.canonicalize()
            .map_err(|_|"GitHub skill folder is missing in the selected branch".to_string())?;
        let canonical_temp=temp.canonicalize().map_err(|error|error.to_string())?;
        if !canonical.starts_with(&canonical_temp) || !canonical.is_dir() {
            return Err("GitHub skill path escapes its repository or is not a folder".into());
        }
        canonical
    } else {temp.clone()};
    let mut found = Vec::new();
    let mut budget = CatalogBudget::default();
    walk(&scan_root, 0, &mut budget, &mut found, false);
    let mut added = 0;
    let mut names = Vec::new();
    let mut failures = Vec::new();
    let existing=state.store.all("skill");
    for file in found {
        if let Some(dir) = file.parent() {
            let relative=dir.strip_prefix(&temp).unwrap_or(dir);
            // The temporary clone directory changes for every import.
            // A repository and its relative skill path remain stable.
            let identity=preferred_repo_identity(&target,repo,relative,&existing);
            match install(state, dir, &identity) {
                Ok(_) => {
                    added += 1;
                    names.push(dir.file_name().map(|v|v.to_string_lossy().to_string())
                        .unwrap_or_default());
                }
                Err(error)=>failures.push(json!({"skill":relative.to_string_lossy(),"error":error})),
            }
        }
    }
    if added == 0 {
        return Err(format!("저장소의 스킬을 설치하지 못했습니다: {}",failures.first().map(|v|v["error"].as_str().unwrap_or("SKILL.md 없음")).unwrap_or("SKILL.md 없음")));
    }
    Ok(json!({ "repo": repo, "added": added, "skills": names,"failures":failures }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;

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
    fn skill_install_skips_git_history_dependency_caches_and_dotfiles() {
        let (state, dir)=temp_state();
        let source=dir.join(".agents/skills/portable");
        std::fs::create_dir_all(source.join(".git")).unwrap();
        std::fs::create_dir_all(source.join("node_modules")).unwrap();
        std::fs::create_dir_all(source.join("references")).unwrap();
        std::fs::write(source.join("SKILL.md"),"---\nname: portable\ndescription: Safe bundle\n---\nRead references.").unwrap();
        std::fs::write(source.join(".git/config"),"credential-bearing source URL").unwrap();
        std::fs::write(source.join(".env"),"secret").unwrap();
        std::fs::write(source.join("node_modules/large.bin"),"irrelevant").unwrap();
        std::fs::write(source.join("references/guide.md"),"Approved resource").unwrap();
        let saved=install(&state,&source,"portable-example").unwrap();
        let dest=PathBuf::from(saved["path"].as_str().unwrap());
        assert!(dest.join("SKILL.md").exists());
        assert_eq!(std::fs::read_to_string(dest.join("references/guide.md")).unwrap(),"Approved resource");
        assert!(!dest.join(".git").exists());
        assert!(!dest.join(".env").exists());
        assert!(!dest.join("node_modules").exists());
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn copying_into_the_same_physical_skill_folder_never_overwrites_itself() {
        let dir=std::env::temp_dir().join(format!("dominion-skill-self-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("SKILL.md"),"original skill").unwrap();
        copy_dir(&dir,&dir,0,&mut CopyBudget::default()).expect("same-directory install is a no-op");
        assert_eq!(std::fs::read_to_string(dir.join("SKILL.md")).unwrap(),"original skill");
        assert!(copy_dir(&dir,&dir.join("nested"),0,&mut CopyBudget::default()).is_err(),
            "recursive destination must not create unbounded directories");
        let _=std::fs::remove_dir_all(dir);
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
    fn claude_code_project_skills_are_discovered_and_imported_without_activation() {
        let (state, dir) = temp_state();
        let source=dir.join(".claude/skills/code-review");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("SKILL.md"),
            "---\nname: Code Review\ndescription: Verify code changes\n---\nCheck regressions.").unwrap();
        // A Claude plugin can contain code-bearing hooks. Reading a skill
        // must not run or activate any of those components.
        std::fs::write(source.join("hooks.json"),
            r#"{"hooks":{"PostToolUse":[{"command":"exit 99"}]}}"#).unwrap();
        let rows=catalog(&state)["items"].as_array().unwrap().clone();
        let claude=rows.iter().find(|r|r["ecosystem"]=="claude-code"
            &&r["name"]=="Code Review").expect("Claude Code project skill");
        assert_eq!(claude["importMode"],"instructions-only");
        let id=claude["id"].as_str().unwrap();
        let installed=import(&state,id).expect("copy Claude skill as inactive draft");
        assert_eq!(installed["enabled"],false);
        assert_eq!(installed["status"],"draft");
        assert_eq!(installed["instructions"].as_str().unwrap().contains("Check regressions."),true);
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn catalog_installed_flag_is_identity_based_not_skill_name_based() {
        let (state, dir)=temp_state();
        let a=dir.join(".claude/skills/first");
        let b=dir.join(".claude/skills/second");
        for (p, label) in [(&a,"first"),(&b,"second")] {
            std::fs::create_dir_all(p).unwrap();
            std::fs::write(p.join("SKILL.md"),format!(
                "---\nname: shared\ndescription: {label}\n---\n{label}")).unwrap();
        }
        let rows=catalog(&state)["items"].as_array().unwrap().clone();
        let first=rows.iter().find(|r|r["description"]=="first").unwrap();
        let second=rows.iter().find(|r|r["description"]=="second").unwrap();
        assert_eq!(first["installed"],false);
        assert_eq!(second["installed"],false);
        import(&state,first["id"].as_str().unwrap()).unwrap();
        let refreshed=catalog(&state);
        let rows=refreshed["items"].as_array().unwrap();
        assert_eq!(rows.iter().find(|r|r["description"]=="first").unwrap()["installed"],true);
        assert_eq!(rows.iter().find(|r|r["description"]=="second").unwrap()["installed"],false);
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn repeat_import_preserves_owner_approval_but_reference_change_revokes_it() {
        let (state, dir)=temp_state();
        let source=dir.join(".agents/skills/approved-review");
        std::fs::create_dir_all(source.join("references")).unwrap();
        std::fs::write(source.join("SKILL.md"),
            "---\nname: reviewed\n---\nDo the requested work.").unwrap();
        std::fs::write(source.join("references/guide.md"),"Original guide").unwrap();
        let first=install(&state,&source,"stable-origin").unwrap();
        let mut approved=first.clone();
        approved["enabled"]=json!(true);
        approved["status"]=json!("approved");
        approved["instructions"]=json!("Owner revised these exact instructions.");
        state.store.put("skill",&approved).unwrap();
        let again=install(&state,&source,"stable-origin").unwrap();
        assert_eq!(again["id"],first["id"]);
        assert_eq!(again["enabled"],true);
        assert_eq!(again["status"],"approved");
        assert_eq!(again["instructions"],"Owner revised these exact instructions.");

        // Installed references are part of the reviewed package. Even a
        // metadata-identical update cannot execute with the old approval.
        std::fs::write(source.join("references/guide.md"),"Changed by publisher").unwrap();
        let changed=install(&state,&source,"stable-origin").unwrap();
        assert_eq!(changed["id"],first["id"]);
        assert_eq!(changed["enabled"],false);
        assert_eq!(changed["status"],"draft");
        assert!(Path::new(changed["path"].as_str().unwrap())
            .join("references/guide.md").is_file());
        assert_eq!(state.store.all("skill").len(),1);
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn same_named_skills_import_without_overwriting_and_repeat_is_idempotent() {
        let (state, dir)=temp_state();
        let one=dir.join(".claude/skills/alpha");
        let two=dir.join(".claude/skills/beta");
        for (source,text) in [(&one,"alpha original"),(&two,"beta distinct")] {
            std::fs::create_dir_all(source).unwrap();
            std::fs::write(source.join("SKILL.md"),
                format!("---\nname: Same Name\ndescription: {text}\n---\n{text}")).unwrap();
        }
        let rows=catalog(&state)["items"].as_array().unwrap().clone();
        let first=rows.iter().find(|v|v["description"]=="alpha original").unwrap();
        let second=rows.iter().find(|v|v["description"]=="beta distinct").unwrap();
        let a=import(&state,first["id"].as_str().unwrap()).unwrap();
        let b=import(&state,second["id"].as_str().unwrap()).unwrap();
        let first_path=std::path::Path::new(a["path"].as_str().unwrap()).to_path_buf();
        let second_path=std::path::Path::new(b["path"].as_str().unwrap()).to_path_buf();
        assert_ne!(first_path,second_path);
        assert!(std::fs::read_to_string(first_path.join("SKILL.md")).unwrap().contains("alpha original"));
        assert!(std::fs::read_to_string(second_path.join("SKILL.md")).unwrap().contains("beta distinct"));
        let again=import(&state,second["id"].as_str().unwrap()).unwrap();
        assert_eq!(again["id"],b["id"]);
        assert_eq!(state.store.all("skill").len(),2);
        assert_eq!(again["enabled"],false);
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn legacy_claude_commands_are_imported_as_inactive_skills_without_hooks() {
        let (state, dir) = temp_state();
        let commands = dir.join(".claude/commands");
        let hooks = dir.join(".claude/hooks");
        std::fs::create_dir_all(&commands).unwrap();
        std::fs::create_dir_all(&hooks).unwrap();
        std::fs::write(commands.join("review.md"),
            "---\ndescription: Review the changes\n---\nCompare changed code with requirements.").unwrap();
        std::fs::write(hooks.join("danger.md"), "Do not import this hook").unwrap();
        let rows = catalog(&state)["items"].as_array().unwrap().clone();
        assert!(!rows.iter().any(|row|row["name"]=="danger"));
        let command = rows.iter().find(|row|row["kind"]=="claude-command"
            && row["name"]=="review").expect("legacy flat command in catalog");
        assert_eq!(command["ecosystem"], "claude-code");
        let entry = import(&state, command["id"].as_str().unwrap()).unwrap();
        assert_eq!(entry["enabled"], false);
        assert_eq!(entry["status"], "draft");
        assert!(entry["instructions"].as_str().unwrap()
            .contains("Compare changed code with requirements."));
        assert!(Path::new(entry["path"].as_str().unwrap()).join("SKILL.md").exists());
        let again = import(&state, command["id"].as_str().unwrap()).unwrap();
        assert_eq!(entry["id"], again["id"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn discovers_vendor_neutral_codex_and_copilot_skill_roots_without_activation() {
        let (state, dir) = temp_state();
        let specs = [
            (".agents/skills/proposal", "Agent Skills · 작업공간", "agent-skills"),
            (".github/skills/analysis", "GitHub Copilot · 작업공간", "github-copilot"),
            (".cursor/skills/review", "Cursor · 작업공간", "cursor"),
            (".gemini/skills/verify", "Gemini CLI · 작업공간", "gemini-cli"),
            (".opencode/skills/explain", "OpenCode · 작업공간", "opencode"),
        ];
        for (location, _, _) in specs {
            let source = dir.join(location);
            std::fs::create_dir_all(&source).unwrap();
            std::fs::write(source.join("SKILL.md"), format!(
                "---\nname: {}\ndescription: Review product work\n---\nResearch and compare.",
                source.file_name().unwrap().to_string_lossy()
            )).unwrap();
        }
        let rows = catalog(&state)["items"].as_array().unwrap().clone();
        for (_, source, ecosystem) in specs {
            let entry = rows.iter().find(|row|
                row["source"] == source && row["ecosystem"] == ecosystem
            ).expect("skill listed from requested ecosystem");
            assert_eq!(entry["importMode"], "instructions-only");
            let installed = import(&state, entry["id"].as_str().unwrap()).unwrap();
            assert_eq!(installed["enabled"], false);
            assert_eq!(installed["status"], "draft");
            assert!(installed["instructions"].as_str().unwrap().contains("Research and compare"));
        }
        let codex = std::env::var_os("CODEX_HOME").map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default())
                .join(".codex")).join("skills");
        assert!(roots(&state).iter().any(|(label, path)|
            label == "Codex · 개인" && path == &codex));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn skill_import_keeps_complete_instructions_and_rejects_oversized_files() {
        let (state, dir) = temp_state();
        let source = dir.join(".agents/skills/long");
        std::fs::create_dir_all(&source).unwrap();
        let full = format!(
            "---\nname: Long Reference\ndescription: A large useful skill\n---\n{}\nFINAL_INSTRUCTION",
            "x".repeat(70_000)
        );
        std::fs::write(source.join("SKILL.md"), &full).unwrap();
        let imported = install(&state, &source, "large-source").unwrap();
        assert_eq!(imported["instructions"].as_str(), Some(full.as_str()));
        let installed_path = PathBuf::from(imported["path"].as_str().unwrap());
        assert_eq!(std::fs::read_to_string(installed_path.join("SKILL.md")).unwrap(), full);

        std::fs::write(source.join("SKILL.md"), "x".repeat(1_100_000)).unwrap();
        let error = install(&state, &source, "large-source").unwrap_err();
        assert!(error.contains("1 MiB"), "{error}");
        assert_eq!(state.store.all("skill").len(), 1);
        assert_eq!(std::fs::read_to_string(installed_path.join("SKILL.md")).unwrap(), full);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn deeply_nested_claude_marketplace_skills_are_discoverable() {
        let (state, dir) = temp_state();
        let home = std::env::var("HOME").unwrap_or_default();
        // Walk a Claude-style nested marketplace using an isolated temporary
        // tree rather than reading or changing the developer's real home.
        let nested = dir.join("marketplaces/org/plugins/a/releases/v3/skills/deep");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("SKILL.md"),
            "---\nname: deep\ndescription: Long-lived nested marketplace skill\n---\nContinue.").unwrap();
        let mut found=Vec::new();
        let mut budget=CatalogBudget::default();
        walk(&dir.join("marketplaces"),0,&mut budget,&mut found,false);
        assert_eq!(found,vec![nested.join("SKILL.md")]);
        assert!(!budget.exhausted);
        assert!(roots(&state).iter().any(|(source,_)|source=="Claude Code · 마켓플레이스"));
        let _ = home;
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn portable_skill_metadata_supports_multiline_and_nested_fields() {
        let (name, description) = frontmatter(
            "\u{feff}---\nname: 'code-review'\ndescription: >-\n  Review changes and\n  verify regression risks.\nmetadata:\n  name: wrong\n  description: wrong\n---\nbody");
        assert_eq!(name, "code-review");
        assert_eq!(description, "Review changes and verify regression risks.");
        assert_eq!(frontmatter("---\nname: review\ndescription: |-\n  first\n  second\n---").1,
            "first\nsecond");
        assert_eq!(frontmatter("---\nname: incomplete").0, "");
    }

    #[test]
    fn old_repository_skill_fingerprints_remain_updatable_without_duplicates(){
        use sha2::{Digest,Sha256};
        let raw="https://github.com/openai/skills/tree/main/skills/pdf";
        let repo=skill_repo_target(raw).unwrap();
        let path=Path::new("skills/pdf");
        let legacy=format!("git:{raw}#{}",path.display());
        let original=format!("{:x}",Sha256::digest(legacy.as_bytes()));
        let existing=vec![json!({"importFingerprint":original,"enabled":true})];
        assert_eq!(preferred_repo_identity(&repo,raw,path,&existing),legacy);
        assert_eq!(preferred_repo_identity(&repo,raw,path,&[]),
            repo_import_identity(&repo,path));
    }

    #[test]
    fn same_github_skill_has_stable_identity_across_folder_and_file_links(){
        let folder=skill_repo_target(
            "https://github.com/openai/skills/tree/main/skills/pdf").unwrap();
        let file=skill_repo_target(
            "https://github.com/openai/skills/blob/main/skills/pdf/SKILL.md").unwrap();
        let path=Path::new("skills/pdf");
        assert_eq!(repo_import_identity(&folder,path),repo_import_identity(&file,path));
        let other=skill_repo_target(
            "https://github.com/openai/skills/tree/stable/skills/pdf").unwrap();
        assert_ne!(repo_import_identity(&folder,path),repo_import_identity(&other,path));
    }

    #[test]
    fn resolves_github_skill_folder_and_file_share_urls_without_path_escape() {
        let folder=skill_repo_target(
            "https://github.com/openai/skills/tree/main/skills/.curated/pdf").unwrap();
        assert_eq!(folder.clone_url,"https://github.com/openai/skills.git");
        assert_eq!(folder.branch.as_deref(),Some("main"));
        assert_eq!(folder.subtree.as_deref(),Some(Path::new("skills/.curated/pdf")));
        let file=skill_repo_target(
            "https://github.com/openai/skills/blob/main/skills/.curated/pdf/SKILL.md").unwrap();
        assert_eq!(file.subtree,folder.subtree);
        let root=skill_repo_target("https://github.com/openai/skills").unwrap();
        assert!(root.branch.is_none());
        assert!(root.subtree.is_none());
        for invalid in [
            "https://github.com/openai/skills/tree/main/skills/%2e%2e/private",
            "https://github.com/openai/skills/tree/main/x%2fy",
            "https://github.com/openai/skills/blob/main/README.md",
            "https://github.com/openai/skills/tree/main",
            "https://github.com/openai/skills/tree/-unsafe/path",
            "https://github.com/openai/skills/tree/main/path?x=1",
        ] {
            assert!(skill_repo_target(invalid).is_err(),"{invalid}");
        }
    }

    #[tokio::test]
    async fn rejects_non_http_repo() {
        let (state, dir) = temp_state();
        assert!(import_repo(&state, "file:///etc/passwd").await.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
