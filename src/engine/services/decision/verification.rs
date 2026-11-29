//! Shared acceptance checks used by ordinary chat and goal execution.
use crate::state::AppState;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub(crate) fn string(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}
/// Only explicit, bounded and machine-checkable predicates are accepted.
pub fn prepare_acceptance_checks(state:&AppState,input:&str)->Value {
    json!(baseline_checks(state,infer_criteria(input)))
}
pub fn check_acceptance(state:&AppState,input:&str,checks:&Value,evidence:&[Value])->Vec<String>{
    acceptance_gaps(state,input,checks,evidence)
}
pub fn validate_criteria(criteria: &Value) -> Result<(), String> {
    let items = criteria
        .as_array()
        .ok_or("successCriteria는 배열이어야 합니다.")?;
    if items.len() > 20 {
        return Err("검증 조건은 최대 20개입니다.".into());
    }
    for item in items {
        let kind = item
            .get("type")
            .and_then(Value::as_str)
            .ok_or("검증 조건의 type이 필요합니다.")?;
        let required: &[&str] = match kind {
            "file_exists" | "file_absent" | "file_changed" => &["path"],
            "file_contains" => &["path", "contains"],
            "file_equals" => &["path", "content"],
            "tool_succeeded" => &["tool"],
            "command_succeeded" => &["command"],
            _ => return Err(format!("지원하지 않는 검증 조건: {kind}")),
        };
        if let Some(path) = item.get("path").and_then(Value::as_str) {
            let path = Path::new(path);
            if !path.is_absolute()
                && path
                    .components()
                    .any(|part| matches!(part, Component::ParentDir))
            {
                return Err("상대 검증 경로는 워크스페이스 안에 있어야 합니다.".into());
            }
        }
        for key in required {
            let value = item
                .get(*key)
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| format!("{kind} 조건에 {key}가 필요합니다."))?;
            if value.len() > 4096 {
                return Err("검증 조건 값이 너무 깁니다.".into());
            }
        }
    }
    Ok(())
}
pub(crate) fn looks_actionable(goal: &str) -> bool {
    [
        "만들",
        "생성",
        "저장",
        "작성",
        "수정",
        "편집",
        "삭제",
        "제거",
        "실행",
        "설치",
        "복사",
        "이동",
        "다운로드",
        "빌드",
        "커밋",
        "배포",
        "create",
        "write",
        "save",
        "edit",
        "delete",
        "remove",
        "run",
        "install",
        "build",
        "update",
        "deploy",
        "commit",
    ]
    .iter()
    .any(|v| goal.to_lowercase().contains(v))
}
pub(crate) fn infer_criteria(goal: &str) -> Vec<Value> {
    if !looks_actionable(goal) {
        return vec![];
    }
    let lower = goal.to_lowercase();
    let deletion = ["삭제", "제거", "delete", "remove"]
        .iter()
        .any(|v| lower.contains(v));
    let writing = [
        "만들", "생성", "저장", "작성", "수정", "편집", "create", "write", "save", "edit", "update",
    ]
    .iter()
    .any(|v| lower.contains(v));
    if !deletion && !writing {
        return vec![];
    }
    if !deletion {
        if let Some(replacement) = goal.split('`').nth(1)
            .and_then(|path| literal_replacement(goal, path))
        {
            return vec![replacement];
        }
    }
    // "a.txt를 읽고 b.txt에 저장해" must not require the read-only input to
    // change. With both a read and a write verb, only the last path is the
    // likely output; without a read verb every path is still inferred.
    let reading = ["읽", "확인", "조회", "read", "check"]
        .iter()
        .any(|verb| lower.contains(verb));
    let mut paths = Vec::new();
    // Explicit Desktop filenames can contain spaces; never infer the last
    // word as a different file from the user's intended destination.
    if let Some(path)=desktop_filename(goal){
        paths.push(json!({"type":if deletion{"file_absent"}else{"file_changed"},
            "path":path,"inferred":true}));
    }
    if paths.is_empty(){
    for raw in goal.split(|c: char| {
        c.is_whitespace() || matches!(c, '`' | '\'' | '"' | ',' | '(' | ')' | '[' | ']')
    }) {
        // Korean particles can follow a path without a space (a.txt를).
        let token = raw.trim_end_matches(|c: char| matches!(c, '.' | ':' | ';' | '!' | '?'));
        let candidate = token.char_indices().find_map(|(index, ch)| {
            (ch == '.')
                .then(|| {
                    let ext: String = token[index + 1..]
                        .chars()
                        .take_while(|ch| ch.is_ascii_alphanumeric())
                        .collect();
                    (index, ext)
                })
                .filter(|(_, ext)| {
                    [
                        "txt", "md", "rs", "json", "py", "js", "ts", "tsx", "csv", "html", "toml",
                        "yaml", "yml", "sh",
                    ]
                    .contains(&ext.as_str())
                })
        });
        if let Some((index, ext)) = candidate {
            let path = &token[..index + 1 + ext.len()];
            if path.contains("://") || path.starts_with('-') || path.is_empty() {
                continue;
            }
            if !paths
                .iter()
                .any(|v: &Value| v.get("path").and_then(Value::as_str) == Some(path))
            {
                paths.push(json!({"type":if deletion {"file_absent"} else {"file_changed"},"path":path,"inferred":true}));
            }
        }
    }
    }
    if reading && paths.len() > 1 {
        if let Some(output) = paths.pop() {
            paths = vec![output];
        }
    }
    if let [check] = paths.as_mut_slice() {
        let path = check["path"].as_str().unwrap_or_default();
        if !deletion {
            if let Some(content) = literal_creation(goal, path) {
                *check = json!({"type":"file_equals","path":path,"content":content,"inferred":true});
            }
            if check["type"]=="file_changed" && simple_file_creation_goal(goal){
                check["type"]=json!("file_exists");
                check["creationOnly"]=json!(true);
            }
        }
    }
    paths
}

pub(crate) fn simple_file_creation_goal(input: &str) -> bool {
    let lower = input.to_lowercase();
    input.chars().count() <= 240 && !input.contains('\n')
        && ["만들", "생성", "create"].iter().any(|word|lower.contains(word))
        && !["그리고", "다음", "한 뒤", "후에", "then", "after", ";", "내용", "적어", "써", "저장", "테스트", "빌드", "다운로드", "복사", "수정", "편집", "write", "with", "containing", "copy", "download"]
            .iter().any(|word|lower.contains(word))
}

fn desktop_filename(goal: &str) -> Option<String> {
    let rest = ["바탕화면에", "바탕 화면에", "데스크톱에", "데스크탑에"]
        .iter().find_map(|marker| goal.split_once(marker).map(|(_, rest)|rest.trim_start()))?;
    for (index, ch) in rest.char_indices() {
        if ch != '.' { continue; }
        let extension = rest[index + 1..].chars().take_while(|ch|ch.is_ascii_alphanumeric()).collect::<String>();
        if !["txt","md","rs","json","py","js","ts","tsx","csv","html","toml","yaml","yml","sh"].contains(&extension.as_str()) {
            continue;
        }
        let end = index + 1 + extension.len();
        let suffix = rest[end..].trim_start_matches(|ch:char|ch.is_whitespace() || matches!(ch,'`'|'\''|'"'));
        if !["파일", "를", "을", "만들", "생성", "삭제", "제거"].iter().any(|word|suffix.starts_with(word)) {
            continue;
        }
        let name = rest[..end].trim().trim_matches(|ch|matches!(ch,'`'|'\''|'"'));
        if name.is_empty() || name.contains('/') || name.contains('\\')
            || name.chars().any(char::is_control)
            || ["그리고", "읽고", "확인하고", ";"].iter().any(|marker|name.contains(marker)) {
            return None;
        }
        return Some(format!("~/Desktop/{name}"));
    }
    None
}

/// Recognize a bounded, unambiguous owner contract. The hash is captured
/// before any tool runs and covers every untouched byte as well as the edit.
fn literal_replacement(goal: &str, path: &str) -> Option<Value> {
    let mut parts = goal.trim().split('`');
    let (before, file, edit, old, middle, new, after) = (
        parts.next()?, parts.next()?, parts.next()?, parts.next()?,
        parts.next()?, parts.next()?, parts.next()?,
    );
    if parts.next().is_some() || file != path || path.trim().is_empty() || path.len() > 4096
        || path.chars().any(char::is_control) || old.is_empty() || old == new
        || old.len() > 4096 || new.len() > 4096
    {
        return None;
    }
    let korean = before.is_empty()
        && matches!(edit.trim(), "파일을 수정해." | "파일을 수정해 주세요.")
        && matches!(middle.trim(), "을" | "를")
        && matches!(after.trim_end_matches('.').trim(),
            "으로 바꾸고 나머지 내용은 그대로 유지해" | "로 바꾸고 나머지 내용은 그대로 유지해");
    let english = before.eq_ignore_ascii_case("edit ")
        && edit.eq_ignore_ascii_case(" and replace ")
        && middle.eq_ignore_ascii_case(" with ")
        && after.trim_end_matches('.').trim().eq_ignore_ascii_case("and preserve everything else");
    (korean || english).then(|| json!({
        "type":"file_replace_exact", "path":path, "old":old, "new":new, "inferred":true,
    }))
}

fn literal_creation<'a>(goal: &'a str, path: &str) -> Option<&'a str> {
    let rest = goal.trim().trim_end_matches('.').strip_prefix(path)?
        .strip_prefix(" 파일을 만들고 내용을 ")?.strip_suffix("로 저장해")?;
    let content = rest.strip_prefix('`').and_then(|value| value.strip_suffix('`'))
        .unwrap_or(rest);
    (!content.is_empty() && content.len() <= 4096
        && content.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')))
        .then_some(content)
}

pub(crate) fn has_result_verifier(checks: &Value) -> bool {
    checks.as_array().is_some_and(|items| {
        !items.is_empty() && items.iter().all(|item| {
            item["inferred"] != true || item["type"] != "file_changed"
        })
    })
}

fn read_bounded_file(path: &Path) -> Option<Vec<u8>> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    let metadata = std::fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > LIMIT {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= LIMIT).then_some(bytes)
}

fn exact_replacement(bytes: Vec<u8>, old: &str, new: &str) -> Option<String> {
    let content = String::from_utf8(bytes).ok()?;
    if old.is_empty() || content.matches(old).count() != 1 {
        return None;
    }
    Some(content.replacen(old, new, 1))
}

pub(crate) fn resolve_path(state: &AppState, path: &str) -> Result<PathBuf, String> {
    if let Some(relative) = path.strip_prefix("~/") {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .ok_or("사용자 홈 경로를 찾을 수 없습니다.")?;
        if Path::new(relative).components().any(|part| matches!(part, Component::ParentDir)) {
            return Err("홈 검증 경로에 상위 경로 이동을 사용할 수 없습니다.".into());
        }
        return Ok(PathBuf::from(home).join(relative));
    }
    let path = Path::new(path);
    if path.is_absolute() {
        return Ok(path.to_path_buf());
    }
    if path
        .components()
        .any(|part| matches!(part, Component::ParentDir))
    {
        return Err("상대 검증 경로는 워크스페이스 밖으로 나갈 수 없습니다.".into());
    }
    let root = state
        .config
        .workspace
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let resolved = root.join(path);
    let mut ancestor = resolved.as_path();
    while !ancestor.exists() {
        ancestor = ancestor
            .parent()
            .ok_or("검증 경로의 상위 폴더를 찾을 수 없습니다.")?;
    }
    if !ancestor
        .canonicalize()
        .map_err(|e| e.to_string())?
        .starts_with(&root)
    {
        return Err("검증 경로가 심볼릭 링크를 통해 워크스페이스 밖으로 나갑니다.".into());
    }
    Ok(resolved)
}
pub(crate) fn fingerprint(path: &Path) -> Value {
    use std::hash::{Hash, Hasher};
    let Ok(meta) = std::fs::metadata(path) else {
        return Value::Null;
    };
    // Checkpoints are compact. This hash detects changes; it is not a security
    // signature and is never used to authorize access.
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    if meta.is_file() && meta.len() <= 8 * 1024 * 1024 {
        if let Ok(bytes) = std::fs::read(path) {
            bytes.hash(&mut hasher);
            return json!({"bytes":meta.len(),"hash":hasher.finish().to_string()});
        }
    }
    json!({"bytes":meta.len(),"modified":meta.modified().ok().and_then(|t|t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d|d.as_nanos().to_string())})
}
pub(crate) fn baseline_checks(state: &AppState, mut checks: Vec<Value>) -> Value {
    for check in &mut checks {
        if check["type"] == "file_replace_exact" {
            let original = resolve_path(state, check["path"].as_str().unwrap_or_default())
                .ok().and_then(|path| read_bounded_file(&path));
            check["sourceBytes"] = json!(original.as_ref().map(Vec::len));
            check["expectedSha256"] = original.and_then(|bytes| exact_replacement(
                bytes, check["old"].as_str()?, check["new"].as_str()?,
            )).map(|expected| format!("{:x}", Sha256::digest(expected.as_bytes())))
                .map(Value::String).unwrap_or(Value::Null);
        } else if check["type"] == "file_changed" || check["creationOnly"]==true
            || (check["type"] == "file_equals" && check["inferred"] == true)
        {
            check["baseline"] = resolve_path(state, check["path"].as_str().unwrap_or(""))
                .map(|path| fingerprint(&path))
                .unwrap_or(Value::Null);
        }
    }
    json!(checks)
}
pub(crate) fn successful_evidence(item: &Value) -> bool {
    let result = &item["result"];
    if result.is_null() || tool_name(item).is_empty() {
        return false;
    }
    // Tool proposals and ambiguous external effects cannot be counted as
    // completed work even if the embedded result claims a successful write.
    if item["dispatched"] == false
        || matches!(item["status"].as_str(),Some(
            "failed"|"cancelled"|"interrupted"|"denied"|"started"|
            "prepared"|"running"|"pending"|"needs_review"|"waiting_approval"))
        || matches!(item["effectState"].as_str(),Some(
            "effect_unknown"|"needs_review"|"started"|"prepared"|"denied"))
        || result["outcomeUnknown"] == true
        || result["effectUnknown"] == true
        || result.get("isError").and_then(Value::as_bool) == Some(true)
        || result.get("success").and_then(Value::as_bool) == Some(false)
        || result.get("error").map(|value|!value.is_null()).unwrap_or(false)
    {
        return false;
    }
    if let Some(code) = result.get("exitCode") {
        return code.as_i64() == Some(0);
    }
    true
}
pub(crate) fn tool_name(item: &Value) -> &str {
    item.get("tool")
        .or_else(|| item.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("")
}
/// An explicitly requested package invocation can be proven by the native
/// process receipt. This is intentionally narrower than proof of a file edit,
/// deployment, message delivery or any other outside-world change.
fn extension_invocation_evidence(goal:&str,item:&Value)->bool{
    let goal_lower=goal.to_lowercase();
    if !["실행","run ","execute ","invoke "].iter().any(|word|goal_lower.contains(word))
        || ["만들","생성","저장","작성","수정","편집","삭제","제거","설치","복사","이동","다운로드","빌드","커밋","배포",
            "create","write","save","edit","delete","remove","install","build","update","deploy","commit","send","publish"]
            .iter().any(|word|goal_lower.contains(word)){
        return false;
    }
    if item["status"]!="completed"||item["dispatched"]==false||!successful_evidence(item)
        || item["result"]["success"]!=true||item["result"]["outcomeUnknown"]==true
        ||item["result"]["effectUnknown"]==true{return false;}
    let receipt=&item["result"]["extensionExecution"];
    let Some(package)=receipt["packageId"].as_str()else{return false;};
    let Some(tool)=receipt["tool"].as_str()else{return false;};
    let Some(revision)=receipt["revision"].as_str()else{return false;};
    let Some(name)=receipt["packageName"].as_str()else{return false;};
    use dominion_agent_sdk::plugin_protocol as protocol;
    if !protocol::segment(package)||!protocol::segment(tool)||revision.len()!=12
        ||!revision.bytes().all(|b|b.is_ascii_hexdigit())
        ||receipt["protocol"]!=protocol::PROTOCOL||receipt["exitCode"]!=0||receipt["responseMatched"]!=true
        ||!receipt["requestId"].as_str().is_some_and(|id|uuid::Uuid::parse_str(id).is_ok()){
        return false;
    }
    let qualified=format!("{}{}__{}__{}",protocol::PREFIX,package,tool,revision);
    qualified==tool_name(item)&&protocol::explicitly_requested(&qualified,&format!("[{name}]"),goal)
}
pub(crate) fn is_action_evidence(item: &Value) -> bool {
    if !successful_evidence(item) {
        return false;
    }
    match tool_name(item) {
        "workspace_write" | "file_write" | "workspace_replace" | "workspace_replace_range" =>
            item["result"]["written"]==true && item["result"]["changed"]!=false,
        "workspace_apply_patch" => item["result"]["status"]=="completed"
            && item["result"]["files"].as_array().is_some_and(|files|
                files.iter().any(|entry|entry["changed"]==true)),
        "shell_exec" | "terminal_exec" => {
            let args = item
                .get("arguments")
                .or_else(|| item.get("args"))
                .unwrap_or(&Value::Null);
            let command = string(args, "command");
            let first = command.split_whitespace().next().unwrap_or("");
            let program = Path::new(first)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            // A small conservative filter, never a shell parser. Complex or
            // unknown commands need a command_succeeded acceptance criterion.
            if tool_name(item) == "shell_exec"
                && command
                    .chars()
                    .any(|c| matches!(c, ';' | '|' | '&' | '>' | '<' | '\n'))
            {
                return false;
            }
            match program {
                "mkdir" | "rmdir" | "cp" | "mv" | "rm" | "touch" | "install" | "tee" | "pytest"
                | "make" => true,
                "cargo" | "npm" | "pnpm" | "yarn" | "git" => {
                    let subcommand = if tool_name(item) == "terminal_exec" {
                        args.pointer("/args/0")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                    } else {
                        command.split_whitespace().nth(1).unwrap_or("")
                    };
                    matches!(
                        subcommand,
                        "test"
                            | "build"
                            | "check"
                            | "clippy"
                            | "run"
                            | "install"
                            | "add"
                            | "commit"
                            | "push"
                            | "apply"
                            | "checkout"
                            | "switch"
                            | "merge"
                            | "rebase"
                    )
                }
                _ => false,
            }
        }
        "github_api" => item
            .pointer("/arguments/method")
            .or_else(|| item.pointer("/args/method"))
            .and_then(Value::as_str)
            .map(|s| !matches!(s, "GET" | "HEAD" | "OPTIONS"))
            .unwrap_or(false),
        // Unknown remote tools need explicit criteria rather than guessing
        // side effects from a name supplied by an external server.
        _ => false,
    }
}
/// A code edit is not proved by the model's response, a tool-call name or a
/// stale write receipt. The actual final bytes must still equal the bytes
/// recorded when the tool completed successfully.
fn file_receipt_matches(state:&AppState,entry:&Value,target:Option<&str>)->bool{
    if entry["written"]!=true || entry["changed"]!=true {return false;}
    let Some(raw)=entry["path"].as_str()else{return false;};
    let Ok(root)=state.config.workspace.canonicalize()else{return false;};
    let requested=Path::new(raw);
    let path=if requested.is_absolute(){requested.to_path_buf()}else{root.join(requested)};
    if entry["action"]=="delete" || entry["action"]=="move-from"{
        // Deletion was recorded as a native committed operation. A correct
        // final state must still have that path absent.
        if let Some(target)=target{
            let Ok(expected)=resolve_path(state,target)else{return false;};
            if expected!=path{return false;}
        }
        return path.starts_with(&root) && !path.exists();
    }
    let Some(digest)=entry["postSha256"].as_str().filter(|v|v.len()==64
        && v.bytes().all(|ch|ch.is_ascii_hexdigit()))else{return false;};
    let Ok(actual)=path.canonicalize()else{return false;};
    if !actual.starts_with(&root){return false;}
    if let Some(target)=target{
        let Ok(expected)=resolve_path(state,target).and_then(|p|
            p.canonicalize().map_err(|error|error.to_string()))else{return false;};
        if actual!=expected{return false;}
    }
    read_bounded_file(&actual).is_some_and(|bytes|
        format!("{:x}",Sha256::digest(&bytes))==digest)
}

pub(crate) fn proven_workspace_edit(state:&AppState,item:&Value)->bool {
    if !successful_evidence(item){return false;}
    if tool_name(item)=="workspace_apply_patch" {
        return item["result"]["status"]=="completed"
            && item["result"]["files"].as_array().is_some_and(|files|
                !files.is_empty()
                    && files.iter().any(|entry|entry["changed"]==true)
                    && files.iter().all(|entry|file_receipt_matches(state,entry,None)));
    }
    if !matches!(tool_name(item),
        "workspace_write"|"file_write"|"workspace_replace"|"workspace_replace_range"){
        return false;
    }
    file_receipt_matches(state,&item["result"],None)
}

/// One valid receipt for *another* file cannot certify the requested target.
/// This keeps a task with multiple output paths from passing because an
/// unrelated file was edited while the target changed externally.
pub(crate) fn proven_edit_for_path(state:&AppState,item:&Value,target:&str)->bool{
    if !proven_workspace_edit(state,item){return false;}
    if tool_name(item)=="workspace_apply_patch"{
        return item["result"]["files"].as_array().is_some_and(|files|
            files.iter().any(|entry|file_receipt_matches(state,entry,Some(target))));
    }
    let Some(raw)=item["result"]["path"].as_str()else{return false;};
    let Ok(expected)=resolve_path(state,target).and_then(|path|
        path.canonicalize().map_err(|error|error.to_string()))else{return false;};
    let Ok(root)=state.config.workspace.canonicalize()else{return false;};
    let candidate=Path::new(raw);
    let actual=if candidate.is_absolute(){candidate.to_path_buf()}else{root.join(candidate)};
    actual.canonicalize().is_ok_and(|path|path==expected)
}

/// Determine whether the owner asked for LOCAL code/artifact modification,
/// excluding read-only inspection, test execution and remote API actions.
pub(crate) fn local_edit_intent(goal:&str)->bool{
    let text=goal.to_lowercase();
    let mutation=["수정","고치","리팩터","리팩토링","구현","추가","작성","생성","편집",
        "fix","refactor","implement","patch","edit","modify","rewrite",
        "write","update","add ","create"];
    let target=["코드","소스","파일","버그","기능","모듈","프로젝트","저장소",
        "code","source","file","bug","module","project","repo","feature","patch","diff",
        "script","app","application",".rs",".ts",".py",".js",".tsx",".md",".json",".toml"];
    let read_only=["read ","inspect ","review ","explain ","test ","check ",
        "분석","확인","검토","설명","테스트"];
    mutation.iter().any(|v|text.contains(v)) &&
        (target.iter().any(|v|text.contains(v))
            || mutation.iter().any(|v|matches!(*v,"refactor"|"implement"|"patch"|"fix"|"리팩토링"|"리팩터")
                && text.contains(v)))
        && !(read_only.iter().any(|v|text.trim_start().starts_with(v))
            && !mutation.iter().any(|v|text.contains(v)))
}

/// Recognized, actually executed commands able to independently check a code
/// change. Every edit after the last pass invalidates that pass.
fn command_invocation(item:&Value)->Option<String>{
    let tool=tool_name(item);
    if !matches!(tool,"shell_exec"|"terminal_exec"){return None;}
    let args=item.get("arguments").or_else(||item.get("args"))
        .unwrap_or(&Value::Null);
    let mut command=args["command"].as_str().unwrap_or("").to_string();
    if tool=="terminal_exec" {
        if let Some(argv)=args["args"].as_array(){
            for arg in argv.iter().filter_map(Value::as_str){
                if !command.is_empty(){command.push(' ');}
                command.push_str(arg);
            }
        }
    }
    (!command.trim().is_empty()).then_some(command)
}
fn independent_test_command(command:&str)->bool{
    if command.chars().any(|c| matches!(c,';'|'&'|'|'|'>'|'<'|'\n'|'\r'|'$') || (c as u32)==96){
        return false;
    }
    let words=command.split_whitespace().collect::<Vec<_>>();
    matches!(words.as_slice(),
        ["cargo","test",..]|["cargo","check",..]|["cargo","clippy",..]|
        ["npm","test",..]|["npm","run","test",..]|["npm","run","typecheck",..]|
        ["pnpm","test",..]|["pytest",..]|["python","-m","pytest",..]|
        ["go","test",..]|["vitest",..]|["tsc","--noEmit",..])
}
/// Host receipts -> model-independent SDK events, in persisted order.
pub(crate) fn verification_events(evidence:&[Value])
    ->Vec<crate::engine::agent_kernel::verification::EvidenceEvent>{
    use crate::engine::agent_kernel::verification::EvidenceEvent;
    evidence.iter().filter_map(|row|{
        if row["dispatched"]==false{return None;}
        if matches!(tool_name(row),
            "workspace_write"|"file_write"|"workspace_replace"|
            "workspace_replace_range"|"workspace_apply_patch"){
            return Some(EvidenceEvent::FileMutation{observed:is_action_evidence(row)});
        }
        let command=command_invocation(row)?;
        let independent_test=independent_test_command(&command);
        let can_mutate=!independent_test &&
            !crate::engine::agent_kernel::read_only_shell_command(&command);
        Some(EvidenceEvent::Command{command,success:successful_evidence(row),
            independent_test,can_mutate})
    }).collect()
}
pub(crate) fn test_after_last_edit(evidence:&[Value])->bool{
    crate::engine::agent_kernel::verification::has_post_edit_test(&verification_events(evidence))
}

pub(crate) fn command_matches(item: &Value, command: &str) -> bool {
    if !matches!(tool_name(item), "shell_exec" | "terminal_exec") || !successful_evidence(item) {
        return false;
    }
    let args = item
        .get("arguments")
        .or_else(|| item.get("args"))
        .unwrap_or(&Value::Null);
    if tool_name(item) == "shell_exec" {
        return args.get("command").and_then(Value::as_str).map(str::trim) == Some(command.trim());
    }
    let mut actual = string(args, "command");
    if let Some(argv) = args.get("args").and_then(Value::as_array) {
        for arg in argv.iter().filter_map(Value::as_str) {
            actual.push(' ');
            actual.push_str(arg);
        }
    }
    actual.trim() == command.trim()
}
pub(crate) fn acceptance_gaps(
    state: &AppState,
    goal: &str,
    checks: &Value,
    evidence: &[Value],
) -> Vec<String> {
    let checks = checks.as_array().cloned().unwrap_or_default();
    let mut gaps = Vec::new();
    // Bare creation requests are desired-state operations: if an existing
    // file already meets that one owner condition, avoid claiming that the
    // current run modified it or requiring a fresh SHA write receipt.
    let creation_exists=checks.len()==1
        && checks[0]["type"]=="file_exists"
        && checks[0]["creationOnly"]==true
        && checks[0]["path"].as_str().is_some_and(|path|
            resolve_path(state,path).is_ok_and(|path|path.is_file()));
    let has_explicit_tool = checks.iter().any(|check| {
        matches!(
            check["type"].as_str(),
            Some("tool_succeeded" | "command_succeeded")
        )
    });
    if looks_actionable(goal) && !evidence.iter().any(is_action_evidence)
        && !evidence.iter().any(|item|extension_invocation_evidence(goal,item))
        && !has_explicit_tool && !creation_exists {
        gaps.push("변경 또는 실행을 입증하는 성공한 도구 결과가 없습니다. 조회 결과만으로 행동 목표를 완료할 수 없습니다.".into());
    }
    if local_edit_intent(goal) && !creation_exists {
        let targets=checks.iter().filter_map(|check|{
            if matches!(check["type"].as_str(),Some(
                "file_exists"|"file_changed"|"file_equals"|"file_contains"|"file_replace_exact"
            )){
                check["path"].as_str().map(str::to_string)
            }else{None}
        }).collect::<Vec<_>>();
        if targets.is_empty(){
            if !evidence.iter().any(|item|proven_workspace_edit(state,item)){
                gaps.push("실제 변경된 워크스페이스 파일의 최신 SHA-256과 일치하는 쓰기 증거가 없습니다.".into());
            }
        }else{
            for path in targets{
                if !evidence.iter().any(|item|proven_edit_for_path(state,item,&path)){
                    gaps.push(format!("요청한 {path} 파일 자체의 수정 SHA-256 증거가 없습니다."));
                }
            }
        }
        // When there is no frozen file/command criterion, a free-form model
        // claim cannot close a code-edit task: require one real post-edit test.
        if checks.is_empty() && !test_after_last_edit(evidence) {
            gaps.push("파일 목표가 명시되지 않은 코드 수정은 마지막 수정 이후 실제 테스트 성공이 필요합니다.".into());
        }
    }
    for check in checks {
        let kind = check["type"].as_str().unwrap_or("");
        let path = check["path"].as_str().unwrap_or("");
        let resolved = if kind.starts_with("file_") {
            match resolve_path(state, path) {
                Ok(path) => path,
                Err(error) => {
                    gaps.push(error);
                    continue;
                }
            }
        } else {
            state.config.workspace.clone()
        };
        let passed = match kind {
            "file_exists" => resolved.is_file(),
            "file_absent" => std::fs::symlink_metadata(&resolved)
                .map(|_| false)
                .unwrap_or_else(|e| e.kind() == std::io::ErrorKind::NotFound),
            "file_changed" => resolved.is_file() && fingerprint(&resolved) != check["baseline"],
            "file_replace_exact" => check["expectedSha256"].as_str().is_some_and(|expected| {
                read_bounded_file(&resolved)
                    .is_some_and(|bytes| format!("{:x}", Sha256::digest(bytes)) == expected)
            }),
            "file_equals" => check["content"].as_str().is_some_and(|expected| {
                (check["inferred"] != true || fingerprint(&resolved) != check["baseline"])
                    && read_bounded_file(&resolved).is_some_and(|bytes| bytes == expected.as_bytes())
            }),
            "file_contains" => {
                std::fs::metadata(&resolved)
                    .map(|meta| meta.is_file() && meta.len() <= 8 * 1024 * 1024)
                    .unwrap_or(false)
                    && std::fs::read_to_string(&resolved)
                        .map(|text| text.contains(check["contains"].as_str().unwrap_or("")))
                        .unwrap_or(false)
            }
            "tool_succeeded" => evidence.iter().any(|item| {
                successful_evidence(item) && tool_name(item) == check["tool"].as_str().unwrap_or("")
            }),
            "command_succeeded" =>
                crate::engine::agent_kernel::verification::command_is_fresh(
                    &verification_events(evidence),
                    check["command"].as_str().unwrap_or("")),
            _ => false,
        };
        if !passed {
            if kind == "file_replace_exact" {
                gaps.push(format!("The exact replacement in {path} has not been verified. Preserve every other byte of the original file."));
                continue;
            }
            gaps.push(format!(
                "검증 조건 미충족: {}",
                serde_json::to_string(&check).unwrap_or_default()
            ));
        }
    }
    gaps
}


#[cfg(test)]
mod inference_tests {
    use super::*;

    #[test]
    fn unsettled_or_unadmitted_tool_receipts_cannot_prove_action_success(){
        let valid=json!({"tool":"workspace_write","status":"completed",
            "result":{"written":true,"changed":true},"effectState":"verified",
            "dispatched":true});
        assert!(successful_evidence(&valid));
        assert!(is_action_evidence(&valid));
        for field in ["status","effectState","result"]{
            let mut case=valid.clone();
            match field{
                "status"=>case["status"]=json!("needs_review"),
                "effectState"=>case["effectState"]=json!("effect_unknown"),
                _=>case["result"]["outcomeUnknown"]=json!(true),
            }
            assert!(!successful_evidence(&case),"{field}: {case}");
            assert!(!is_action_evidence(&case),"{field}: {case}");
        }
        let mut blocked=valid.clone();
        blocked["dispatched"]=json!(false);
        assert!(!successful_evidence(&blocked));
        let mut denied=valid;
        denied["status"]=json!("denied");
        assert!(!successful_evidence(&denied));
    }

    #[test]
    fn simple_create_is_existing_state_not_a_file_change_and_preserves_content(){
        let dir=std::env::temp_dir().join(format!("dominion-main-create-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config=crate::config::Config{port:0,data_dir:dir.join("data"),
            web_dir:dir.join("web"),workspace:dir.clone()};
        let state=AppState::new(config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()));
        let goal="existing.md 파일을 만들어줘";
        let path=dir.join("existing.md");
        std::fs::write(&path,"Do not overwrite this").unwrap();
        let checks=prepare_acceptance_checks(&state,goal);
        assert_eq!(checks[0]["type"],"file_exists");
        assert_eq!(checks[0]["creationOnly"],true);
        assert!(check_acceptance(&state,goal,&checks,&[]).is_empty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(),"Do not overwrite this");
        std::fs::remove_file(path).unwrap();
        assert!(!check_acceptance(&state,goal,&checks,&[]).is_empty());
        let content_goal="existing.md 파일을 만들고 내용을 hello로 저장해";
        assert_ne!(infer_criteria(content_goal)[0]["type"],"file_exists");
        let _=std::fs::remove_dir_all(dir);
    }
    #[test]
    fn spaced_desktop_filename_is_one_target(){
        for prompt in ["바탕화면에 코덱스 ㅂㅅ.md파일만들어봐라",
            "바탕 화면에 \"오늘 할 일.txt\" 파일을 만들어줘"]{
            let inferred=infer_criteria(prompt);
            assert_eq!(inferred.len(),1,"{inferred:?}");
            assert!(inferred[0]["path"].as_str().unwrap().starts_with("~/Desktop/"));
        }
    }

    #[test]
    fn reading_an_input_does_not_require_it_to_change() {
        let checks = infer_criteria("a.txt를 읽고 b.txt에 결과를 저장해");
        assert_eq!(checks.len(), 1, "{checks:?}");
        assert_eq!(checks[0]["path"], "b.txt");
        assert_eq!(checks[0]["type"], "file_changed");
    }

    #[test]
    fn multiple_outputs_are_still_inferred_without_a_read_verb() {
        let checks = infer_criteria("a.txt와 b.txt를 만들어줘");
        assert_eq!(checks.len(), 2, "{checks:?}");
    }
}

#[cfg(test)]
mod verified_patch_tests {
    use super::*;
    fn state()->(AppState,std::path::PathBuf){
        let dir=std::env::temp_dir().join(format!("dominion-proof-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config=crate::config::Config{port:0,data_dir:dir.join("data"),
            web_dir:dir.join("web"),workspace:dir.clone()};
        let state=AppState::new(config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()));
        (state,dir)
    }
    #[test]
    fn extension_process_receipt_proves_only_named_invocation(){
        let (state,dir)=state();
        let mut item=json!({"status":"completed","tool":"ext__fixture__echo__abcdef123456",
            "result":{"success":true,"result":{"text":"ok"},"extensionExecution":{
                "protocol":"dominion.extension.v1","requestId":uuid::Uuid::new_v4().to_string(),
                "packageId":"fixture","packageName":"문서 도우미","revision":"abcdef123456",
                "tool":"echo","exitCode":0,"responseMatched":true}}});
        let goal="문서 도우미로 실행해";
        assert!(check_acceptance(&state,goal,&json!([]),&[item.clone()]).is_empty());
        assert!(!is_action_evidence(&item));
        assert!(!extension_invocation_evidence("다른 확장을 실행해",&item));
        assert!(!extension_invocation_evidence("문서 도우미로 파일을 수정하고 실행해",&item));
        item["result"]["extensionExecution"]["revision"]=json!("000000000000");
        assert!(!extension_invocation_evidence(goal,&item));
        item["result"]["extensionExecution"]["revision"]=json!("abcdef123456");
        item["result"]["outcomeUnknown"]=json!(true);
        assert!(!extension_invocation_evidence(goal,&item));
        let _=std::fs::remove_dir_all(dir);
    }
    #[test]
    fn no_op_or_forged_write_cannot_mark_local_fix_complete(){
        let (state,dir)=state();
        let goal="Fix bug in src/main.rs";
        let text=b"updated source";
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/main.rs"),text).unwrap();
        let hash=format!("{:x}",Sha256::digest(text));
        let valid=json!({"tool":"workspace_replace_range",
            "result":{"path":dir.join("src/main.rs"),"written":true,
                "changed":true,"postSha256":hash}});
        assert!(proven_workspace_edit(&state,&valid));
        let no_write=json!({"tool":"workspace_replace_range",
            "result":{"path":dir.join("src/main.rs"),"success":true}});
        assert!(!is_action_evidence(&no_write));
        assert!(!proven_workspace_edit(&state,&no_write));
        let no_change=json!({"tool":"workspace_write",
            "result":{"path":dir.join("src/main.rs"),"written":true,
                "changed":false,"postSha256":hash}});
        assert!(!is_action_evidence(&no_change));
        assert!(!proven_workspace_edit(&state,&no_change));
        let bad_hash=json!({"tool":"workspace_write",
            "result":{"path":dir.join("src/main.rs"),"written":true,
                "changed":true,"postSha256":"0".repeat(64)}});
        assert!(!proven_workspace_edit(&state,&bad_hash));
        let test=json!({"tool":"shell_exec",
            "arguments":{"command":"cargo test"},"result":{"exitCode":0}});
        assert!(!check_acceptance(&state,goal,&json!([]),&[no_write,test.clone()]).is_empty());
        assert!(check_acceptance(&state,goal,&json!([]),&[valid.clone(),test]).is_empty());
        std::fs::write(dir.join("src/main.rs"),"external modification").unwrap();
        assert!(!proven_workspace_edit(&state,&valid));
        let _=std::fs::remove_dir_all(dir);
    }
    #[tokio::test]
    async fn actual_rust_tool_write_produces_a_verifiable_sha_receipt() {
        use crate::engine::tools::{self,ToolContext};
        let (state,dir)=state();
        // This test checks stale edit receipts, not bare desired-state
        // creation. An explicit update must reject externally changed bytes;
        // "Create" legitimately succeeds once the requested file exists.
        let goal="Update src/fixed.rs file";
        let checks=prepare_acceptance_checks(&state,goal);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        let args=json!({"path":"src/fixed.rs","content":"pub fn fixed()->bool{true}\n"});
        let ctx=ToolContext{workspace:&dir,store:&state.store,state:&state,
            session_id:"fixture",agent_id:None,tools_enabled:true,tools_execution_enabled:true};
        let output=tools::execute(&ctx,"workspace_write",&args,"test-run").await.unwrap();
        assert_eq!(output["written"],true);
        assert_eq!(output["changed"],true);
        assert_eq!(output["postSha256"].as_str().unwrap().len(),64);
        let evidence=json!({"tool":"workspace_write","arguments":args,"result":output});
        assert!(proven_workspace_edit(&state,&evidence));
        assert!(check_acceptance(&state,goal,&checks,&[evidence.clone()]).is_empty());
        let repeated=tools::execute(&ctx,"workspace_write",&args,"test-run").await.unwrap();
        assert_eq!(repeated["written"],true);
        assert_eq!(repeated["changed"],false);
        assert!(!proven_workspace_edit(&state,&json!({"tool":"workspace_write","result":repeated})));
        std::fs::write(dir.join("src/fixed.rs"),"externally modified").unwrap();
        assert!(!proven_workspace_edit(&state,&evidence));
        assert!(!check_acceptance(&state,goal,&checks,&[evidence]).is_empty());
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn multi_file_task_needs_proof_for_each_requested_file_not_a_random_edit(){
        let (state,dir)=state();
        let goal="Create a.rs and b.rs files";
        let checks=prepare_acceptance_checks(&state,goal);
        assert_eq!(checks.as_array().unwrap().len(),2);
        let make=|name:&str,content:&str|{
            let path=dir.join(name);
            std::fs::write(&path,content).unwrap();
            json!({"tool":"workspace_write","result":{"path":path,
                "written":true,"changed":true,
                "postSha256":format!("{:x}",Sha256::digest(content.as_bytes()))}})
        };
        let a=make("a.rs","pub fn a() {}");
        let b=make("b.rs","pub fn b() {}");
        assert!(proven_edit_for_path(&state,&a,"a.rs"));
        assert!(!proven_edit_for_path(&state,&a,"b.rs"));
        let gaps=check_acceptance(&state,goal,&checks,&[a.clone()]);
        assert!(gaps.iter().any(|gap|gap.contains("b.rs")),"{gaps:?}");
        assert!(check_acceptance(&state,goal,&checks,&[a,b]).is_empty());
        let _=std::fs::remove_dir_all(dir);
    }
    #[test]
    fn proof_checks_each_file_in_a_multi_file_patch_receipt(){
        let (state,dir)=state();
        std::fs::write(dir.join("one.rs"),"one new").unwrap();
        std::fs::write(dir.join("two.rs"),"two new").unwrap();
        let value=json!({
            "tool":"workspace_apply_patch","result":{"status":"completed","written":true,
                "files":[
                  {"path":dir.join("one.rs"),"written":true,"changed":true,
                   "action":"update","postSha256":format!("{:x}",Sha256::digest(b"one new"))},
                  {"path":dir.join("two.rs"),"written":true,"changed":true,
                   "action":"update","postSha256":format!("{:x}",Sha256::digest(b"two new"))}
                ]}});
        assert!(proven_workspace_edit(&state,&value));
        assert!(proven_edit_for_path(&state,&value,"one.rs"));
        assert!(proven_edit_for_path(&state,&value,"two.rs"));
        std::fs::write(dir.join("two.rs"),"stale").unwrap();
        assert!(!proven_workspace_edit(&state,&value),
            "A multi-file edit is not fully proven when ANY output becomes stale");
        assert!(!proven_edit_for_path(&state,&value,"two.rs"));
        let partial=json!({"tool":"workspace_apply_patch","result":{
            "status":"partial","error":"failed","files":value["result"]["files"]}});
        assert!(!proven_workspace_edit(&state,&partial));
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rejected_historical_pass_after_failed_patch_or_retest(){
        let dir=std::env::temp_dir().join(format!("sdk-verifier-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config=crate::config::Config{port:0,data_dir:dir.join("data"),
            web_dir:dir.join("web"),workspace:dir.clone()};
        let state=AppState::new(config.clone(),crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()));
        let checks=json!([{"type":"command_succeeded","command":"cargo test"}]);
        let pass=json!({"tool":"shell_exec","arguments":{"command":"cargo test"},
            "result":{"exitCode":0}});
        let fail=json!({"tool":"shell_exec","arguments":{"command":"cargo test"},
            "status":"failed","result":{"exitCode":1}});
        let partial=json!({"tool":"workspace_apply_patch","status":"failed",
            "result":{"error":"partial move","partialApplied":true}});
        assert!(check_acceptance(&state,"test",&checks,&[pass.clone()]).is_empty());
        assert!(!check_acceptance(&state,"test",&checks,&[pass.clone(),fail]).is_empty());
        assert!(!check_acceptance(&state,"test",&checks,&[pass.clone(),partial.clone()]).is_empty());
        assert!(check_acceptance(&state,"test",&checks,&[partial.clone(),pass.clone()]).is_empty());
        assert!(!test_after_last_edit(&[pass.clone(),partial]));
        assert!(test_after_last_edit(&[json!({"tool":"workspace_write",
            "result":{"written":true,"changed":true}}),pass]));
        let _=std::fs::remove_dir_all(dir);
    }
    #[test]
    fn test_must_follow_latest_edit_and_read_only_is_unchanged(){
        let edit=json!({"tool":"workspace_write","result":{"written":true,"changed":true}});
        let test=json!({"tool":"shell_exec","arguments":{"command":"cargo test"},
            "result":{"exitCode":0}});
        assert!(test_after_last_edit(&[edit.clone(),test.clone()]));
        assert!(!test_after_last_edit(&[test.clone(),edit.clone()]));
        assert!(!test_after_last_edit(&[edit.clone(),test.clone(),edit]));
        assert!(local_edit_intent("Refactor project code"));
        assert!(local_edit_intent("버그를 수정해"));
        assert!(local_edit_intent("Write a patch"));
        assert!(!local_edit_intent("Run cargo test"));
        assert!(!local_edit_intent("프로젝트 분석해"));
    }
}
