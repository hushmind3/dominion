//! Rank only a caller-supplied, already authorized tool catalog.
//! Returning a schema is not authorization to dispatch that tool.
use serde_json::Value;

pub fn normalize_tool_arguments(mut arguments: Value, strategy: &str) -> Value {
    if strategy != "normalize-paths" {
        return arguments;
    }
    let Some(map) = arguments.as_object_mut() else {
        return arguments;
    };
    for key in ["path", "cwd", "file", "filename"] {
        let Some(raw) = map.get(key).and_then(Value::as_str) else {
            continue;
        };
        let mut normalized = raw.trim().to_string();
        // A URI is not a filesystem path: its scheme delimiter and repeated
        // URL path separators must not be rewritten by the path strategy.
        if !normalized.contains("://") {
            normalized = normalized.replace('\\', "/");
            // Windows UNC paths require two leading separators. Collapsing
            // them into one silently redirects tools to a different target.
            let unc = normalized.starts_with("//") && !normalized.starts_with("///");
            while normalized.contains("//") {
                normalized = normalized.replace("//", "/");
            }
            if unc {
                normalized.insert(0, '/');
            }
            while normalized.starts_with("./") {
                normalized = normalized[2..].to_string();
            }
        }
        if !normalized.is_empty() {
            map.insert(key.to_string(), Value::String(normalized));
        }
    }
    arguments
}

pub fn tool_name(definition: &Value) -> &str {
    definition["function"]["name"]
        .as_str()
        .or_else(|| definition["name"].as_str())
        .unwrap_or("")
}

/// Short follow-up imperatives are real work requests even without a resource
/// noun in the last message. The persisted transcript supplies the target;
/// do not strip tools just because the owner said "그럼 빨리해".
/// Question forms remain explanation-only by default.
fn action_followup(input:&str)->bool {
    let trimmed=input.trim();
    if trimmed.ends_with('?') || trimmed.ends_with('？') { return false; }
    let normalized=trimmed.chars().filter(|ch|
        !ch.is_whitespace() && !matches!(ch,'!'|'！'|'.'|'。'|'~'|'～')
    ).flat_map(char::to_lowercase).collect::<String>();
    [
        "빨리해","빨리해라","얼른해","얼른해라","어서해",
        "바로해","지금해","그럼해","그거해","그걸해",
        "이거해","이걸해","마저해","끝까지해","시작해",
        "착수해","처리해","진행시켜","진행해라","바로진행해",
        "전수점검해","다음거해","이어가","이어해","이어서해",
    ].iter().any(|suffix|normalized.ends_with(*suffix))
}

/// A branch name alone is the owner's continuation command, not casual chat.
/// Keep this deliberately exact so ordinary questions about branches do not
/// expose work tools or accidentally turn into execution requests.
fn branch_work_target(input: &str) -> bool {
    let compact = input
        .trim()
        .trim_end_matches(|ch: char| matches!(ch, '!' | '！' | '.' | '。'))
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect::<String>();
    matches!(compact.as_str(),
        "branch1" | "branch2" | "branch3" | "branch4"
        | "브랜치1" | "브랜치2" | "브랜치3" | "브랜치4"
        | "브런치1" | "브런치2" | "브런치3" | "브런치4")
}

/// Private conversation does not need a schema catalog solely because the
/// user enabled tools. Actual tool actions still use the same native gateway.
pub fn private_tool_request(input:&str)->bool {
    if branch_work_target(input) || action_followup(input) { return true; }
    let q=input.trim().to_lowercase();
    if matches!(q.as_str(),"메인"|"main"|"계속"|"계속해"|"다음 단계"|"다음단계"){
        return true;
    }
    let compact=q.chars().filter(|ch|!ch.is_whitespace()).collect::<String>();
    // Explicit runtime/tool names are actions, even when the sentence has
    // none of the Korean file/edit verbs. Keep compat and failover contracts.
    if ["workspace_","file_list","file_read","file_write","shell_exec",
        "terminal_exec","web_search","http_fetch","mcp__","delegate_task",
        "task_status","task_result","browser_control","memory_search"]
        .iter().any(|name|q.contains(name)){
        return true;
    }
    // A follow-up instruction inherits an action request: a bare "계속 확인"
    // must not lose its live tool catalog after a tool-enabled first turn.
    if compact.starts_with("계속") && (compact.contains("확인")||compact.contains("진행")){
        return true;
    }
    let resource=["파일","폴더","코드","레포","저장소","프로젝트",
        "깃허브","github","브랜치","커밋","로그"]
        .iter().any(|term|q.contains(term));
    let inspection=["읽어","읽고","열어","검토","리뷰","확인","살펴","분석",
        "보여","진단"].iter().any(|term|q.contains(term));
    if resource && inspection{return true;}
    // Personal assistant subjects (mail and saved site logins) are tool-backed
    // even when phrased as a question or a terse follow-up.
    if ["메일","이메일","mail","imap","smtp","초안","사이트 로그인","비밀번호","금고",
        "fill_secret","totp","2단계 인증","인증 코드","일정","캘린더","calendar",
        "리마인더","알림","스케줄","예약 작업","비서","연결된","연결돼","등록돼","등록되",
        "로그인","회원가입","가입","인증","sign in","sign up","signup","login"]
        .iter().any(|term|q.contains(term)){
        return true;
    }
    if ["스킬","플러그인","패키지","skill","plugin"].iter().any(|term|q.contains(term))
        && ["깔","설치","추가","연결","install"].iter().any(|term|q.contains(term)){return true;}
    [
        "검색해","검색해서","검색좀","찾아줘","찾아봐","찾아보고",
        "조사해","조사해서","조회해","웹에서","인터넷에서",
        "깃허브에서","github.com","http://","https://",
        "파일 읽","파일을 읽","파일 보여","파일을 보여","파일 수정","파일을 수정",
        "파일 삭제","파일을 삭제","폴더를","폴더 만들",
        "코드 수정","코드를 수정","코드 고쳐","코드를 고쳐",
        "고쳐줘","수정해","수정하","삭제해","삭제하","만들어","만들어줘",
        "완성해","완성시켜","완성시키","끝내","해결해","처리해",
        "생성해","작성해","추가해","적용해","실행해","실행해줘",
        "테스트해","테스트 돌","빌드해","설치해","배포해",
        "열어줘","열어봐","클릭해","접속해","위임해",
        "작업해","진행해","진행하",
        "다운로드해","저장해","기억해둬","기억해 둬",
        "read file","write file","edit file","run tests","search the web",
        "look up","browse to","open url","deploy","install package"
    ].iter().any(|mark|q.contains(mark)||compact.contains(
        &mark.chars().filter(|ch|!ch.is_whitespace()).collect::<String>()))
}
pub fn room_tool_request(input: &str) -> bool {
    if branch_work_target(input) { return true; }
    // A room owner can continue an ongoing multi-agent task with a terse
    // imperative too. The native room tool routing still enforces authority.
    if action_followup(input) { return true; }
    let lower = input.to_lowercase();
    [
        "파일", "폴더", "읽고", "읽어", "읽어줘", "읽어봐", "읽기",
        "쓰기", "써줘", "써 줘", "저장해", "저장하", "수정해", "수정하",
        "삭제해", "삭제하", "만들어", "만들어줘", "작성해", "작성하",
        "열어줘", "열어봐", "보여줘", "보여 줘", "실행", "명령", "터미널",
        "빌드", "테스트", "설치", "검색", "웹",
        "http", "url", "api", "코드", "버그", "도구", "계속", "이어", "마저",
        "결과", "가져와", "확인해", "진행해", "팀", "병렬", "협업", "team", "parallel",
        "스킬", "메모리", "브라우저", "깃허브", "github", "shell", "file", "read",
        "write", "run", "search", "fetch", "install", "build", "test", "tool",
        "browser", "memory", "delegate", "task",
    ]
    .iter()
    .any(|term| lower.contains(term))
}

pub fn select_room_tools(
    definitions: Vec<Value>,
    query: &str,
    recent: &std::collections::HashSet<String>,
    acceptance: bool,
) -> Vec<Value> {
    if definitions.is_empty() {
        return Vec::new();
    }
    if !acceptance && !room_tool_request(query) {
        return Vec::new();
    }
    if branch_work_target(query) {
        // A one-word branch handoff needs both repository inspection and a
        // path to edit and verify. The catalog is already permission-filtered.
        let priority = [
            "github_repositories", "github_file_read", "github_api",
            "github_file_update", "github_file_replace", "workspace_list",
            "workspace_read", "shell_exec", "workspace_write",
        ];
        let picked = priority.iter().filter_map(|name|
            definitions.iter().find(|item| tool_name(item) == *name)
        ).cloned().take(8).collect::<Vec<_>>();
        return if picked.is_empty() {
            definitions.into_iter().filter(|item| !tool_name(item).is_empty())
                .take(8).collect()
        } else {
            picked
        };
    }
    let lower = query.to_lowercase();
    let groups: &[(&[&str], &[&str])] = &[
        (
            &[
                "파일", "폴더", "읽고", "읽어", "읽어줘", "읽어봐", "읽기",
                "열어줘", "열어봐", "보여줘", "보여 줘", "read", "file",
            ],
            &["workspace_list", "workspace_read", "workspace_read_range", "file_list", "file_read"],
        ),
        (
            &[
                "쓰기", "써줘", "써 줘", "저장해", "저장하", "수정해", "수정하",
                "삭제해", "삭제하", "만들어", "만들어줘", "작성해", "작성하",
                "기록", "남겨", "write", "save", "edit", "delete", "create",
            ],
            &["workspace_read", "workspace_read_range", "workspace_replace_range", "workspace_replace", "workspace_write", "file_write"],
        ),
        (
            &["실행", "명령", "터미널", "빌드", "테스트", "설치", "shell", "run", "build", "test", "install"],
            &["shell_exec", "terminal_exec"],
        ),
        (
            &["검색", "웹", "http", "url", "fetch", "search"],
            &["web_search", "http_fetch"],
        ),
        (
            &["메모리", "memory", "기억해둬", "기억해 둬", "저장해"],
            &["memory_store", "memory_search"],
        ),
        (&["스킬", "skill"], &["skill_manage","skill_view"]),
        (
            &["위임", "delegate", "task", "에이전트"],
            &["delegate_task", "team_execute", "team_integrate",
                "task_integrate", "task_status", "task_result"],
        ),
        (
            &["팀", "협업", "병렬", "team", "parallel", "orchestrat", "multi-agent"],
            &["team_execute", "team_integrate", "task_status", "task_result"],
        ),
        (
            &["브라우저", "browser", "클릭", "click"],
            &["browser_control"],
        ),
        (&["github", "깃허브"], &["github_repositories","github_file_read","github_file_replace","github_file_update","github_api"]),
        (&["계정", "oauth", "account"], &["account_status"]),
    ];
    let mut scored: Vec<(i32, Value)> = definitions
        .iter()
        .filter_map(|definition| {
            let name = tool_name(definition);
            if name.is_empty() { return None; }
            let name_lower = name.to_lowercase();
            let haystack = serde_json::to_string(definition)
                .unwrap_or_default()
                .to_lowercase();
            let mut score = 0i32;
            if lower.contains(&name_lower) {
                score += 30;
            }
            for token in lower
                .split(|ch: char| !ch.is_alphanumeric())
                .filter(|token| token.chars().count() > 1)
            {
                if haystack.contains(token) {
                    score += 2;
                }
            }
            for (terms, tools) in groups {
                if terms.iter().any(|term| lower.contains(term))
                    && tools.contains(&name_lower.as_str())
                {
                    score += 12;
                }
            }
            if recent.contains(&name_lower) {
                score += 8;
            }
            (score > 0).then(|| (score, definition.clone()))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    if scored.is_empty() {
        if acceptance {
            // A requested action with no lexical match still needs a way to
            // inspect and execute. Sending every MCP schema instead can crowd
            // the provider's context before the first useful tool call.
            let fallback = [
                "workspace_list", "workspace_read", "workspace_write",
                "shell_exec", "web_search", "delegate_task",
                "task_status", "task_result",
            ];
            let selected = fallback
                .iter()
                .filter_map(|name| definitions.iter().find(|definition| tool_name(definition) == *name))
                .cloned()
                .collect::<Vec<_>>();
            return if selected.is_empty() {
                definitions.into_iter().take(8).collect()
            } else {
                selected
            };
        }
        return definitions
            .into_iter()
            .filter(|definition| {
                matches!(
                    tool_name(definition),
                    "workspace_list" | "workspace_read" | "workspace_read_range" | "workspace_replace_range" | "workspace_replace" | "workspace_write" | "shell_exec" | "web_search"
                )
            })
            .collect();
    }
    scored.truncate(8);
    scored.into_iter().map(|(_, definition)| definition).collect()
}

pub fn select_tool_definitions(
    definitions: Vec<Value>,
    query: &str,
    algorithm: &Value,
) -> Vec<Value> {
    let strategy = algorithm["implementation"]
        .as_str()
        .or_else(|| algorithm["variant"].as_str())
        .unwrap_or("all");
    if strategy == "all" {
        return definitions;
    }
    let default_core = [
        "workspace_list", "workspace_read", "workspace_read_range", "workspace_replace_range", "workspace_replace", "workspace_write", "shell_exec",
        "web_search", "memory_store", "memory_search", "delegate_task",
        "task_status", "task_result",
    ];
    let core = algorithm["parameters"]["tools"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect::<std::collections::BTreeSet<_>>()
        })
        .unwrap_or_else(|| {
            default_core
                .iter()
                .map(|name| name.to_string())
                .collect::<std::collections::BTreeSet<_>>()
        });
    if branch_work_target(query) {
        // A configured core/query-relevant policy must not accidentally
        // suppress repository tools for a branch-only development command.
        let branch_tools = [
            "github_repositories", "github_file_read", "github_api",
            "github_file_update", "github_file_replace", "workspace_list",
            "workspace_read", "workspace_write", "shell_exec",
        ];
        return definitions.into_iter().filter(|definition|
            core.contains(tool_name(definition))
                || branch_tools.contains(&tool_name(definition))
        ).collect();
    }
    if strategy == "core" {
        return definitions
            .into_iter()
            .filter(|definition| core.contains(tool_name(definition)))
            .collect();
    }
    // query-relevant: always keep the core set, add the best matches.
    let tokens = query
        .to_lowercase()
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|token| token.chars().count() > 1)
        .map(str::to_string)
        .collect::<Vec<_>>();
    let extra = algorithm["parameters"]["extra"].as_u64().unwrap_or(8) as usize;
    let mut matched = definitions
        .iter()
        .filter(|definition| !core.contains(tool_name(definition)))
        .map(|definition| {
            let haystack = serde_json::to_string(definition)
                .unwrap_or_default()
                .to_lowercase();
            let score = tokens
                .iter()
                .filter(|token| haystack.contains(token.as_str()))
                .count();
            (score, definition.clone())
        })
        .filter(|(score, _)| *score > 0)
        .collect::<Vec<_>>();
    matched.sort_by(|a, b| b.0.cmp(&a.0));
    let keep_extra = matched
        .into_iter()
        .take(extra)
        .map(|(_, definition)| definition)
        .collect::<Vec<_>>();
    definitions
        .into_iter()
        .filter(|definition| {
            core.contains(tool_name(definition))
                || keep_extra
                    .iter()
                    .any(|extra| tool_name(extra) == tool_name(definition))
        })
        .collect()
}


pub fn trim_tool_definitions(definitions: Vec<Value>, budget: usize) -> Vec<Value> {
    let mut kept = Vec::new();
    let mut used = 0usize;
    for definition in definitions {
        let size = serde_json::to_string(&definition)
            .map(|text| text.len())
            .unwrap_or(0);
        if used + size > budget && !kept.is_empty() {
            continue;
        }
        used += size;
        kept.push(definition);
    }
    kept
}


#[cfg(test)]
mod tests{
 use super::*;
 use serde_json::json;
 #[test]
 fn selection_cannot_invent_tools_and_casual_room_has_no_schemas(){
  let supplied=vec![json!({"function":{"name":"workspace_read","description":"Read file"}})];
  assert!(select_room_tools(supplied.clone(),"안녕",&Default::default(),false).is_empty());
  assert!(select_room_tools(supplied,"파일 만들어줘",&Default::default(),true).iter().all(|v|tool_name(v)=="workspace_read"));
 }
 
 #[test]
 fn branch_only_handoff_preserves_native_work_and_github_tools() {
  for target in ["branch1", "BRANCH2", "브랜치3", "브런치4", "브랜치 1!"] {
   assert!(private_tool_request(target), "{target}");
   assert!(room_tool_request(target), "{target}");
  }
  assert!(!private_tool_request("브랜치1?"));
  assert!(!room_tool_request("브랜치1?"));
  let supplied=vec![
   json!({"function":{"name":"workspace_read"}}),
   json!({"function":{"name":"github_file_read"}}),
   json!({"function":{"name":"github_file_update"}}),
   json!({"function":{"name":"github_api"}}),
  ];
  let room=select_room_tools(supplied.clone(),"브랜치1",
   &Default::default(),false);
  assert!(room.iter().any(|item|tool_name(item)=="github_file_read"));
  assert!(room.iter().any(|item|tool_name(item)=="github_file_update"));
  let core=select_tool_definitions(supplied,"branch1",
   &json!({"implementation":"core","parameters":{"tools":["workspace_read"]}}));
  assert!(core.iter().any(|item|tool_name(item)=="github_file_update"));
  assert!(core.iter().any(|item|tool_name(item)=="workspace_read"));
 }
 #[test]
 fn nameless_tool_schemas_are_not_treated_as_exact_name_matches() {
  let supplied=vec![
   json!({"description":"anonymous tool"}),
   json!({"function":{"name":"workspace_read","description":"Read a file"}}),
  ];
  let selected=select_room_tools(supplied,"읽어", &Default::default(),false);
  assert!(selected.iter().all(|item|!tool_name(item).is_empty()));
 }

 #[test]
 fn path_normalization_preserves_unc_shares_and_uri_delimiters() {
  let raw=json!({
   "path":r"\\server\share\folder\file.txt",
   "cwd":r"C:\Users\me\project",
   "file":"https://example.com/a//b",
   "filename":"././reports//final.txt"
  });
  let normalized=normalize_tool_arguments(raw.clone(),"normalize-paths");
  assert_eq!(normalized["path"],"//server/share/folder/file.txt");
  assert_eq!(normalized["cwd"],"C:/Users/me/project");
  assert_eq!(normalized["file"],"https://example.com/a//b");
  assert_eq!(normalized["filename"],"reports/final.txt");
  assert_eq!(normalize_tool_arguments(raw.clone(),"all"),raw);
 }
}
