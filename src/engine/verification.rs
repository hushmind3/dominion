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
    // A location followed by an unquoted filename may contain spaces. Capture
    // the complete span before tokenizing; a suffix such as "ㅂㅅ.md" is not
    // an independently authorized second target.
    if let Some(path) = desktop_filename(goal) {
        paths.push(json!({"type":if deletion {"file_absent"} else {"file_changed"},"path":path,"inferred":true}));
    }
    if paths.is_empty() {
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
    // Natural Korean names need not contain a dot: "메모라는 txt파일".
    if paths.is_empty() {
        for separator in ["이라는", "라는", "이란", "란"] {
            let Some((before, after)) = goal.split_once(separator) else { continue; };
            let after = after.trim_start();
            let extension = ["txt", "md", "csv", "json"].into_iter().find(|extension|
                after.strip_prefix(extension).is_some_and(|rest| rest.trim_start().starts_with("파일")));
            let Some(extension) = extension else { continue; };
            let located_name = ["바탕화면에", "바탕 화면에", "데스크톱에", "데스크탑에"]
                .iter().find_map(|marker| before.split_once(marker).map(|(_, name)|name.trim()));
            let name = located_name.unwrap_or_else(||before.trim_end().rsplit(char::is_whitespace).next().unwrap_or(""))
                .trim_matches(|ch| matches!(ch, '`' | '\'' | '"'));
            if name.is_empty() || name.contains('/') || name.contains('\\') || name.chars().any(char::is_control) {
                continue;
            }
            let name = if name.ends_with(&format!(".{extension}")) {name.to_string()}
                else {format!("{name}.{extension}")};
            paths.push(json!({"type":if deletion {"file_absent"} else {"file_changed"},"path":name,"inferred":true}));
            break;
        }
    }
    if lower.contains("바탕화면") || lower.contains("desktop") {
        for check in &mut paths {
            if let Some(path) = check["path"].as_str().filter(|path|
                !path.contains('/') && !path.contains('\\')) {
                check["path"] = json!(format!("~/Desktop/{path}"));
            }
        }
    }
    if let [check] = paths.as_mut_slice() {
        let path = check["path"].as_str().unwrap_or_default();
        if !deletion {
            if let Some(content) = literal_creation(goal, path) {
                *check = json!({"type":"file_equals","path":path,"content":content,"inferred":true});
            }
        }
        if check["type"] == "file_changed" && simple_file_creation_goal(goal) {
            check["type"] = json!("file_exists");
            check["creationOnly"] = json!(true);
        }
    }
    paths
}

pub(crate) fn simple_file_creation_goal(input: &str) -> bool {
    let lower = input.to_lowercase();
    // A creation noun inside a prohibition is not a request to create.
    // Keep the no-model shortcut only for an affirmative creation command;
    // all other natural language goes through the model's ordinary tool loop.
    let command=lower.trim().trim_end_matches(['.','!','?']);
    let affirmative=["만들어줘","만들어 줘","만들어주세요","만들어 주세요","만들어","만들어라","생성해줘","생성해 줘","생성해주세요","생성해 주세요","생성해","생성하라"]
        .iter().any(|suffix|command.ends_with(suffix))
        ||["create ","please create ","can you create ","could you create "]
            .iter().any(|prefix|command.starts_with(prefix));
    input.chars().count() <= 240 && !input.contains('\n') && affirmative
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
        } else if check["type"] == "file_changed" || check["creationOnly"] == true
            || (check["type"] == "file_equals" && check["inferred"] == true)
        {
            check["baseline"] = resolve_path(state, check["path"].as_str().unwrap_or(""))
                .map(|path| fingerprint(&path))
                .unwrap_or(Value::Null);
        }
    }
    json!(checks)
}
/// Nonterminal response states must not be counted as completed tool effects.
/// Keep this separate from definitive failures: a mutation may still settle.
pub(crate) fn result_is_unsettled(value: &Value) -> bool {
    matches!(
        value["status"].as_str(),
        Some("queued" | "pending" | "accepted" | "running" | "working"
            | "input_required" | "interrupted" | "needs_review" | "effect_unknown"
            | "started" | "prepared")
    ) || value["outcomeUnknown"] == true
        || matches!(value["effectState"].as_str(),
            Some("effect_unknown" | "needs_review" | "started" | "prepared"))
}

fn disqualifying_state(value: &Value) -> bool {
    result_is_unsettled(value)
        || matches!(value["status"].as_str(),
            Some("cancelled" | "canceled" | "failed" | "blocked" | "denied" | "inspected"))
        || matches!(value["effectState"].as_str(),
            Some("failed" | "denied" | "inspected" | "cancelled"))
}

/// Shared native execution/result predicate. An HTTP error, MCP tool error,
/// or nonterminal result is never a successful operation.
pub(crate) fn successful_tool_result(value: &Value) -> bool {
    !value.is_null()
        && !disqualifying_state(value)
        && value["isError"] != true
        && value["success"] != false
        && value.get("error").is_none_or(Value::is_null)
        && value.get("exitCode").is_none_or(|code| code.as_i64() == Some(0))
        && value["status"].as_u64().is_none_or(|code| code < 400)
}

pub(crate) fn successful_evidence(item: &Value) -> bool {
    !tool_name(item).is_empty()
        && !disqualifying_state(item)
        && !disqualifying_state(&item["toolReceipt"])
        && successful_tool_result(&item["result"])
}
pub(crate) fn tool_name(item: &Value) -> &str {
    item.get("tool")
        .or_else(|| item.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("")
}
pub(crate) fn is_action_evidence(item: &Value) -> bool {
    if !successful_evidence(item) {
        return false;
    }
    match tool_name(item) {
        "workspace_write" | "file_write" => true,
        "skill_manage" => item["result"]["installed"]==true
            || (!item["result"]["id"].is_null() && item["result"]["enabled"].is_boolean()),
        "task_integrate" => item["result"]["changed"] == true,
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
/// A successful observation-only shell receipt cannot prove a newly
/// created or edited file. Composite shell programs remain admissible only
/// when the frozen before/after artifact check independently passes.
fn shell_is_observation_only(item:&Value)->bool{
    if !matches!(tool_name(item),"shell_exec"|"terminal_exec"){return false;}
    let args=item.get("arguments").or_else(||item.get("args")).unwrap_or(&Value::Null);
    let command=args["command"].as_str().unwrap_or("").trim();
    if command.is_empty() || command.chars().any(|ch|
        matches!(ch,';'|'|'|'&'|'>'|'<'|'\n')) {return false;}
    let mut parts=command.split_whitespace();
    let first=parts.next().unwrap_or("");
    let command_name=Path::new(first).file_name().and_then(|name|name.to_str()).unwrap_or("");
    if command_name=="git" {
        return matches!(parts.next().unwrap_or(""),
            "status"|"diff"|"log"|"show"|"branch"|"rev-parse");
    }
    matches!(command_name,"pwd"|"ls"|"cat"|"head"|"tail"|"wc"|"stat"|
        "find"|"grep"|"rg"|"whoami"|"date"|"uname"|"which"|"realpath")
}

pub(crate) fn acceptance_gaps(
    state: &AppState,
    goal: &str,
    checks: &Value,
    evidence: &[Value],
) -> Vec<String> {
    let checks = checks.as_array().cloned().unwrap_or_default();
    let mut gaps = Vec::new();
    let has_explicit_tool = checks.iter().any(|check| {
        matches!(
            check["type"].as_str(),
            Some("tool_succeeded" | "command_succeeded")
        )
    });
    let mut verified_artifact_change = false;
    let mut verified_creation_state = false;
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
            // Creation-only objectives need an observed transition from the
            // frozen baseline. An unchanged old artifact plus a successful
            // unrelated tool (or even a no-op write) is not newly created.
            "file_exists" => resolved.is_file()
                && (check["creationOnly"] != true
                    || check["baseline"].is_null()
                    || fingerprint(&resolved) != check["baseline"]),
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
            "command_succeeded" => evidence
                .iter()
                .any(|item| command_matches(item, check["command"].as_str().unwrap_or(""))),
            _ => false,
        };
        // A frozen before/after artifact check proves a change independently
        // of shell syntax. `cd ... && touch ... && ls ...` must not be treated
        // as a read-only action merely because it contains control operators.
        if passed && (kind == "file_changed" || kind == "file_replace_exact"
            || (kind == "file_equals" && check["inferred"] == true)) {
            verified_artifact_change = true;
        }
        if passed && kind == "file_exists" && check["creationOnly"] == true {
            verified_creation_state = true;
        }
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
    let executed_effect = evidence.iter().any(|item| {
        successful_evidence(item) && !shell_is_observation_only(item)
            && crate::engine::effect::is_effectful(
                tool_name(item),
                item.get("arguments").or_else(||item.get("args")).unwrap_or(&Value::Null),
            )
    });
    if looks_actionable(goal) && !evidence.iter().any(is_action_evidence) && !has_explicit_tool
        && !(verified_artifact_change && executed_effect)
        && !(verified_creation_state && (executed_effect
            || evidence.iter().any(is_action_evidence))) {
        gaps.push("변경 또는 실행을 입증하는 성공한 도구 결과가 없습니다. 조회 결과만으로 행동 목표를 완료할 수 없습니다.".into());
    }
    gaps
}


#[cfg(test)]
mod inference_tests {
    use super::*;

    #[test]
    fn execution_and_acceptance_agree_on_nonterminal_and_error_results() {
        for status in ["queued", "pending", "accepted", "running", "working",
            "input_required", "interrupted", "needs_review", "effect_unknown",
            "started", "prepared", "denied", "blocked", "cancelled", "failed", "inspected"] {
            let result = json!({"status":status,"success":true});
            assert!(!successful_tool_result(&result), "{status}");
            let evidence = json!({"tool":"workspace_write","status":"completed","result":result});
            assert!(!successful_evidence(&evidence), "{status}");
            let nested = json!({"tool":"workspace_write","status":"completed",
                "toolReceipt":{"status":status},"result":{"success":true}});
            assert!(!successful_evidence(&nested), "{status}");
        }
        for result in [Value::Null, json!({"status":503,"success":true}),
            json!({"exitCode":1}), json!({"isError":true}), json!({"outcomeUnknown":true}),
            json!({"effectState":"prepared","success":true})] {
            assert!(!successful_tool_result(&result), "{result}");
        }
        for result in [json!({"status":"completed","success":true}),
            json!({"status":200}), json!({"exitCode":0}), json!({"written":true})] {
            assert!(successful_tool_result(&result), "{result}");
            assert!(successful_evidence(&json!({"tool":"workspace_write","result":result})));
        }
    }

    #[test]
    fn unsettled_receipts_never_prove_action_effects_even_with_success_json(){
        for receipt in [
            json!({"tool":"workspace_write","status":"running",
                "result":{"success":true}}),
            json!({"tool":"workspace_write","status":"pending",
                "result":{"success":true}}),
            json!({"tool":"workspace_write","status":"interrupted",
                "result":{"success":true}}),
            json!({"tool":"workspace_write","status":"cancelled",
                "result":{"success":true}}),
            json!({"tool":"workspace_write","status":"completed",
                "outcomeUnknown":true,"result":{"success":true}}),
            json!({"tool":"workspace_write","status":"completed",
                "result":{"success":true,"outcomeUnknown":true}}),
            json!({"tool":"workspace_write","status":"completed",
                "toolReceipt":{"outcomeUnknown":true},"result":{"success":true}}),
            json!({"tool":"workspace_write","status":"completed",
                "effectState":"effect_unknown","result":{"success":true}}),
            json!({"tool":"workspace_write","status":"completed",
                "toolReceipt":{"status":"effect_unknown"},"result":{"success":true}}),
            json!({"tool":"workspace_write","status":"completed",
                "result":{"status":"pending","success":true}}),
        ]{
            assert!(!successful_evidence(&receipt),"{receipt}");
            assert!(!is_action_evidence(&receipt),"{receipt}");
        }
        assert!(successful_evidence(&json!({"tool":"workspace_write",
            "status":"completed","result":{"success":true}})));
    }

    #[test]
    fn desktop_filename_with_spaces_is_never_replaced_by_its_last_word() {
        for input in [
            "바탕화면에 코덱스 ㅂㅅ.md파일만들어봐라",
            "바탕화면에 `코덱스 ㅂㅅ.md` 파일을 만들어줘",
            "바탕화면에 코덱스 ㅂㅅ라는 md파일 만들어줘",
            "바탕 화면에 \"오늘 할 일.txt\" 파일을 만들어줘",
        ] {
            let checks = infer_criteria(input);
            assert_eq!(checks.len(), 1, "{input}: {checks:?}");
            let expected = if input.contains("오늘") {"~/Desktop/오늘 할 일.txt"} else {"~/Desktop/코덱스 ㅂㅅ.md"};
            assert_eq!(checks[0]["path"], expected, "{input}");
        }
    }

    #[test]
    fn named_korean_desktop_file_has_a_concrete_acceptance_target() {
        for input in ["바탕화면에 메모라는txt파일만들어봐", "바탕화면에 메모라는 txt 파일 만들어줘", "바탕화면에 메모.txt 파일 만들어줘"] {
            let checks = infer_criteria(input);
            assert_eq!(checks.len(), 1, "{input}: {checks:?}");
            assert_eq!(checks[0]["path"], "~/Desktop/메모.txt", "{input}");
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
mod created_artifact_proof_tests {
    use super::*;

    fn fixture()->(AppState,std::path::PathBuf){
        let root=std::env::temp_dir().join(format!(
            "dominion-creation-evidence-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let cfg=crate::config::Config{
            port:0,data_dir:root.clone(),web_dir:root.join("web"),workspace:root.clone()
        };
        let state=AppState::new(cfg.clone(),crate::db::Store::open(&cfg.db_path()).unwrap(),
            crate::vault::Vault::open(&cfg.key_path()));
        (state,root)
    }

    #[test]
    fn previous_unchanged_file_cannot_pass_an_unrelated_successful_tool(){
        let (state,root)=fixture();
        let path=root.join("report.txt");
        std::fs::write(&path,"old").unwrap();
        let instruction="Create report.txt";
        let checks=prepare_acceptance_checks(&state,instruction);
        assert_eq!(checks[0]["type"],"file_exists");
        assert_eq!(checks[0]["creationOnly"],true);
        assert!(!checks[0]["baseline"].is_null());
        let unrelated=vec![json!({
            "tool":"shell_exec","arguments":{"command":"pwd"},"result":{"exitCode":0}
        })];
        assert!(!check_acceptance(&state,instruction,&checks,&unrelated).is_empty());
        let noop=vec![json!({
            "tool":"workspace_write","arguments":{"path":"report.txt","content":"old"},
            "result":{"success":true}
        })];
        assert!(!check_acceptance(&state,instruction,&checks,&noop).is_empty(),
            "a write receipt cannot validate an unchanged artifact");
        std::fs::write(&path,"created in this attempt").unwrap();
        assert!(check_acceptance(&state,instruction,&checks,&noop).is_empty(),
            "a changed artifact plus a successful write is evidence of work");
        drop(state);
        let _=std::fs::remove_dir_all(root);
    }

    #[test]
    fn observational_shell_success_cannot_take_credit_for_an_unrelated_created_file(){
        let (state,root)=fixture();
        let instruction="Create report.txt";
        let checks=prepare_acceptance_checks(&state,instruction);
        std::fs::write(root.join("report.txt"),"someone else created it").unwrap();
        for command in ["pwd","ls","cat README.md","git status","git diff"] {
            let readonly=vec![json!({"tool":"shell_exec",
                "arguments":{"command":command},"result":{"exitCode":0}})];
            assert!(!check_acceptance(&state,instruction,&checks,&readonly).is_empty(),
                "read-only shell '{command}' must not claim file creation");
        }
        let real=vec![json!({"tool":"shell_exec",
            "arguments":{"command":"touch report.txt"},"result":{"exitCode":0}})];
        assert!(check_acceptance(&state,instruction,&checks,&real).is_empty());
        drop(state);
        let _=std::fs::remove_dir_all(root);
    }

    #[test]
    fn composite_mutation_can_satisfy_frozen_file_change_proof(){
        let (state,root)=fixture();
        let path=root.join("report.txt");
        std::fs::write(&path,"before").unwrap();
        let instruction="Modify report.txt";
        let checks=prepare_acceptance_checks(&state,instruction);
        std::fs::write(&path,"after").unwrap();
        let command="cd . && touch report.txt && ls report.txt";
        let evidence=vec![json!({"tool":"shell_exec",
            "arguments":{"command":command},"result":{"exitCode":0}})];
        assert!(check_acceptance(&state,instruction,&checks,&evidence).is_empty(),
            "mutating compound shell + independently changed artifact is sufficient");
        drop(state);
        let _=std::fs::remove_dir_all(root);
    }

    #[test]
    fn an_optimistic_running_write_cannot_claim_an_existing_generated_file(){
        let (state,root)=fixture();
        let instruction="Create report.txt";
        let checks=prepare_acceptance_checks(&state,instruction);
        std::fs::write(root.join("report.txt"),"artifact actually exists").unwrap();
        let pending=vec![json!({"tool":"workspace_write","status":"running",
            "arguments":{"path":"report.txt"},"result":{"success":true}})];
        assert!(!check_acceptance(&state,instruction,&checks,&pending).is_empty(),
            "a file plus an unsettled write is not a verified completed action");
        let settled=vec![json!({"tool":"workspace_write","status":"completed",
            "arguments":{"path":"report.txt"},"result":{"success":true}})];
        assert!(check_acceptance(&state,instruction,&checks,&settled).is_empty());
        let _=std::fs::remove_dir_all(root);
    }

    #[test]
    fn genuinely_new_file_passes_the_original_frozen_creation_predicate(){
        let (state,root)=fixture();
        let instruction="Create newly_created.txt";
        let checks=prepare_acceptance_checks(&state,instruction);
        assert!(checks[0]["baseline"].is_null());
        let evidence=vec![json!({"tool":"workspace_write",
            "arguments":{"path":"newly_created.txt","content":"hello"},
            "result":{"success":true}})];
        assert!(!check_acceptance(&state,instruction,&checks,&evidence).is_empty());
        std::fs::write(root.join("newly_created.txt"),"hello").unwrap();
        assert!(check_acceptance(&state,instruction,&checks,&evidence).is_empty());
        drop(state);
        let _=std::fs::remove_dir_all(root);
    }
}
