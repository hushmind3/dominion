//! Lazy per-task tool catalog selection, schema limits, and read-only gates.
use super::*;

pub(super) fn parallel_read_admitted(
    call: &ToolCall, _session: &Value, _definitions: &[Value],
    strategies: &[Value], input: &str, completed: &[Value],
) -> bool {
    if !tool_is_read_only(&call.name) {
        return false;
    }
    let Ok(arguments) = serde_json::from_str::<Value>(&call.arguments) else { return false; };
    if !arguments.is_object() { return false; }
    !strategies.iter().any(|strategy| {
        (strategy["enforce"] == true || strategy["verification"]["enforce"] == true)
            && crate::engine::procedure::applies(strategy, input, Some(&call.name), Some(&arguments))
            && crate::engine::procedure::missing_requirement(
                strategy, &call.name, &arguments, completed,
            ).is_some()
    })
}

pub(super) fn tool_is_read_only(name: &str) -> bool {
    matches!(
        name,
        "workspace_list" | "workspace_read" | "workspace_read_range" | "file_list" | "file_read"
            | "web_search" | "http_fetch" | "memory_search"
            | "task_status" | "task_result" | "account_status" | "github_file_read"
            | "github_repositories"
    )
}

pub(super) fn mark_tool_argument_signal(
    state: &AppState, request: &TurnRequest, execution_id: &str, ok: bool,
) {
    let _ = crate::engine::algorithms::choose_for_agent(
        state,
        "tool.arguments",
        request.agent_id.as_deref(),
        Some(execution_id),
    );
    crate::engine::algorithms::mark_signal(state, execution_id, "tool.arguments", ok);
}

pub(super) use dominion_algorithms::tool_selection::{
 normalize_tool_arguments,tool_name,private_tool_request,room_tool_request,
 select_room_tools,select_tool_definitions,trim_tool_definitions,
};

#[cfg(test)]
mod private_tool_request_tests {
    use super::*;
    #[test]
    fn short_room_continuation_keeps_native_gateway_without_casual_schema_bloat() {
        assert!(room_tool_request("그럼 빨리해"));
        assert!(room_tool_request("바로 해"));
        assert!(!room_tool_request("안녕"));
        assert!(!room_tool_request("그거 빨리해?"));
        let definitions=vec![
            json!({"type":"function","function":{"name":"workspace_read",
                "description":"Read a file","parameters":{"type":"object"}}}),
            json!({"type":"function","function":{"name":"workspace_write",
                "description":"Write a file","parameters":{"type":"object"}}}),
        ];
        let selected=select_room_tools(definitions.clone(),"그럼 빨리해",
            &std::collections::HashSet::new(),false);
        assert!(!selected.is_empty());
        assert!(selected.iter().any(|tool|tool_name(tool)=="workspace_read"));
        assert!(select_room_tools(definitions,"안녕",
            &std::collections::HashSet::new(),false).is_empty());
    }
    #[test]
    fn plain_questions_bypass_schemas_but_explicit_actions_retain_tools() {
        for q in ["안녕","안녕하세요 반가워요",
            "러스트의 장점을 한 문장으로 알려줘","이 문장 영어로 번역해줘",
            "Rust 파일 시스템의 장점을 설명해줘"] {
            assert!(!private_tool_request(q),"{q}");
        }
        for q in ["이메일 확인해줘","메일 초안 작성해줘","사이트 로그인 비밀번호 채워줘",
            "내 메일 계정 설정돼 있나?"] {
            assert!(private_tool_request(q),"{q} should expose personal tools");
        }
        for q in ["src/main.rs 파일 읽어줘","웹에서 최신 자료 검색해줘",
            "러스트 테스트 돌려줘","메인","이어서 작업해",
            "깃허브에서 코드 수정해","검색 좀 해줘",
            "코드 리뷰해줘","파일 확인해",
            "workspace_list 도구로 작업 환경을 확인해","계속 확인",
            "그럼 빨리해","바로 해","마저 해","끝까지 해",
            "그거 해","처리해","전수점검해","얼른 해라"] {
            assert!(private_tool_request(q),"{q}");
        }
        for q in ["왜 빨리해?", "그걸 해?", "아까 빠르게 했나요?",
            "잘 부탁해", "Rust 장점을 설명해줘"] {
            assert!(!private_tool_request(q),"{q} should not expose work tools");
        }
    }
}

/// Casual room turns carry zero tool schemas. Action requests select the
/// exact native schemas the harness judges relevant; no model call is used.
pub(super) fn recent_room_tools(state: &AppState, session_id: &str) -> std::collections::HashSet<String> {
    // Session-scoped index lookup: no full-transcript JSON load on every turn.
    state.store.recent_message_tool_names(session_id, 30).unwrap_or_default()
}

/// Preserve a bounded automatic catalog across conversational follow-ups.
/// Re-read current permissions: cache reuse never retains a revoked tool.
pub(super) fn pinned_automatic_tools(state:&AppState,session_id:&str,agent:Option<&str>,selected:Vec<Value>)->Vec<Value>{
    let Some(mut session)=state.store.get(crate::kinds::session::SESSION,session_id) else {return selected};
    if selected.is_empty() || session["delegationWorkspace"].is_object(){return selected;}
    let mut allowed=extensions::tools::native(state,session_id,agent);
    allowed.extend(selected.iter().cloned());
    allowed.retain(|tool|extensions::tool_allowed(state,session_id,agent,tool_name(tool))
        &&tools::profile_tool_visible(&session,tool_name(tool))
        &&(session["readOnly"]!=true||tools::observational(tool_name(tool))));
    let previous=session["automaticToolNames"].as_array().cloned().unwrap_or_default();
    let mut merged=merge_automatic_catalog(&previous,&selected,&allowed);
    let personal_selected=selected.iter().any(|tool|matches!(tool_name(tool),
        "email_connect"|"mail_search"|"mail_read"|"mail_draft"|"mail_send"
        |"browser_login"|"fill_secret"
        |"calendar_list"|"calendar_add"|"calendar_remove"
        |"reminder_create"|"reminder_list"|"reminder_cancel"));
    if personal_selected {
        // A personal task keeps its own small direct catalog; do not carry a
        // stale discovery gateway or unrelated code tools into this execution.
        merged.retain(|tool|selected.iter().any(|item|tool_name(item)==tool_name(tool)));
    }
    let names=json!(merged.iter().map(tool_name).collect::<Vec<_>>());
    if session["automaticToolNames"]!=names {
        session["automaticToolNames"]=names;state.store.put(crate::kinds::session::SESSION,&session);
    }
    merged
}
fn merge_automatic_catalog(previous:&[Value],selected:&[Value],allowed:&[Value])->Vec<Value>{
    let mut seen=std::collections::HashSet::new();
    let requested=previous.iter().filter_map(Value::as_str).chain(selected.iter().map(tool_name))
        .filter(|name|!name.is_empty()&&seen.insert(*name))
        .filter_map(|name|allowed.iter().find(|tool|tool_name(tool)==name)).collect::<Vec<_>>();
    let gateway=|name:&str|matches!(name,crate::engine::capability::SEARCH|crate::engine::capability::CALL);
    let reserved=requested.iter().filter(|tool|gateway(tool_name(tool))).count();
    let mut ordinary=0usize;
    requested.into_iter().filter(|tool|{
        if gateway(tool_name(tool)){true}else{ordinary+=1;ordinary<=12usize.saturating_sub(reserved)}
    }).take(12).cloned().collect()
}
#[cfg(test)]
mod automatic_catalog_tests{
    use super::*;
    #[test]
    fn automatic_catalog_reserves_discovery_and_call_slots_in_large_tasks(){
        let mut definitions=(0..20).map(|i|json!({"function":{"name":format!("fixture_{i}")}})).collect::<Vec<_>>();
        definitions.extend(crate::engine::capability::definitions());
        let selected=merge_automatic_catalog(&[],&definitions,&definitions);
        assert_eq!(selected.len(),12);
        assert!(selected.iter().any(|tool|tool_name(tool)==crate::engine::capability::SEARCH));
        assert!(selected.iter().any(|tool|tool_name(tool)==crate::engine::capability::CALL));
    }
    #[test]
    fn automatic_catalog_keeps_order_but_removes_revoked_tools(){
        let defs=tools::definitions();
        let work=progressive_tools(defs.clone(),"example.py 파일을 고치고 실행해줘",true);
        let previous=work.iter().map(|tool|json!(tool_name(tool))).collect::<Vec<_>>();
        let chat=crate::engine::capability::definitions();
        assert_eq!(merge_automatic_catalog(&previous,&chat,&defs),work);
        let allowed=defs.into_iter().filter(|tool|tool_name(tool)!="workspace_write").collect::<Vec<_>>();
        let revoked=merge_automatic_catalog(&previous,&chat,&allowed);
        assert!(!revoked.iter().any(|tool|tool_name(tool)=="workspace_write"));
        assert!(revoked.len()<=12);
    }
}

/// Provider-visible progressive disclosure. The native dispatcher retains the
/// full, owner-enabled catalog; the provider sees a bounded shortlist and
/// stable discovery/search tools, never hundreds of MCP parameter schemas.
pub(super) fn progressive_tools(definitions: Vec<Value>, query: &str, _pending_action: bool) -> Vec<Value> {
    if definitions.is_empty(){return definitions;}
    let q=query.to_lowercase();
    let skill=["스킬","skill","플러그인"].iter().any(|term|q.contains(term));
    let web=["검색","조사","찾아","웹","인터넷","search","browse"].iter().any(|term|q.contains(term));
    let code=["코드","파일","폴더","저장소","프로젝트","테스트","빌드","설치","실행","code","file","repo"].iter().any(|term|q.contains(term));
    let named_file=[".rs",".py",".js",".ts",".tsx",".json",".md",".txt",".toml"]
        .iter().any(|ext|q.contains(ext))
        && !["전체","전부","저장소","프로젝트","병렬","팀","위임"]
            .iter().any(|word|q.contains(word));
    let mail=["메일","이메일","mail","imap","smtp","초안"].iter().any(|term|q.contains(term));
    let compact: String = q.chars().filter(|character| !character.is_whitespace()).collect();
    let wants_email_connect=["이메일연결","이메일연동","메일연결","메일연동",
        "emailconnect","connectemail","linkemail"].iter().any(|term|compact.contains(term));
    let other_mail_task=["메일확인","메일검색","메일읽","메일보내","메일초안","메일요약",
        "받은메일","안읽은","메일함","inbox","mailsearch","mailread","mailsend","maildraft"]
        .iter().any(|term|compact.contains(term));
    let connect_only=wants_email_connect&&!other_mail_task;
    let vault=["사이트 로그인","비밀번호","금고","fill_secret","totp","2단계","인증 코드"].iter().any(|term|q.contains(term));
    let login=["로그인","회원가입","가입","인증","sign in","sign up","signup","login"].iter().any(|term|q.contains(term));
    let schedule=["일정","캘린더","calendar","리마인더","알림","스케줄","예약 작업","비서"].iter().any(|term|q.contains(term));
    let personal=mail||vault||login||schedule;
    let names: &[&str]=if connect_only {&["email_connect","assistant_status"]}
        else if mail {&["email_connect","mail_search","mail_read","mail_draft","mail_send","assistant_status"]}
        else if vault {&["browser_control","browser_login","fill_secret","assistant_status"]}
        else if login {&["browser_control","browser_login","fill_secret","assistant_status"]}
        else if schedule {&["assistant_status","calendar_list","calendar_add","calendar_remove","reminder_list","reminder_create","reminder_cancel"]}
        else if skill {&["web_search","http_fetch","skill_manage","skill_view","notebook"]}
        else if ["프로젝트","기억","요구사항","결정","project","remember","requirement","decision"].iter().any(|term|q.contains(term)) {&["notebook","memory_search","skill_view"]}
        else if web&&!code {&["web_search","http_fetch"]}
        else if named_file {&["workspace_read","workspace_replace","workspace_write","terminal_exec"]}
        else {&["workspace_list","workspace_read","code_search","workspace_write","workspace_replace","terminal_exec","delegate_task","team_execute","task_status","assistant_status"]};
    let mut selected=Vec::new();
    let mut seen=std::collections::HashSet::new();
    for name in names {
        if let Some(item)=definitions.iter().find(|item|tool_name(item)==*name){
            if seen.insert(*name){selected.push(item.clone());}
        }
    }
    for name in ["web_search","http_fetch","team_execute"] {
        let needed=if name=="team_execute" {code&&["전체","전부","병렬","팀","동시에"].iter().any(|term|q.contains(term))}
            else {code&&web&&!named_file};
        if needed&&seen.insert(name){
            if let Some(item)=definitions.iter().find(|item|tool_name(item)==name){selected.push(item.clone());}
        }
    }
    for item in &definitions {
        let name=tool_name(item);
        if !name.is_empty()&&q.contains(name)&&seen.insert(name){selected.push(item.clone());}
    }
    if code || (!personal&&!web&&!skill) || q.contains("mcp") || q.contains("깃허브") || q.contains("github") {
        selected.extend(crate::engine::capability::definitions());
    }
    selected
}

#[cfg(test)]
mod bounded_catalog_tests {
    use super::*;
    #[test]
    fn simple_search_has_two_direct_tools_even_with_pending_work_and_many_extensions(){
        let mut definitions=tools::definitions();
        for index in 0..300 {definitions.push(json!({"type":"function","function":{"name":format!("mcp__fixture_{index}"),"parameters":{"type":"object"}}}));}
        let selected=progressive_tools(definitions,"오늘 공개 웹에서 Rust 소식 검색해줘",true);
        assert_eq!(selected.iter().map(tool_name).collect::<Vec<_>>(),["web_search","http_fetch"]);
        assert!(super::super::super::room_context::estimate(&json!(selected).to_string())<800);
    }
    #[test]
    fn named_file_edit_has_a_small_catalog_with_discovery_for_other_work() {
        let selected=progressive_tools(tools::definitions(),"example.py 파일의 이진 검색을 고치고 실행해줘",true);
        let names=selected.iter().map(tool_name).collect::<Vec<_>>();
        assert!(names.contains(&"workspace_read"));
        assert!(names.contains(&"workspace_replace"));
        assert!(names.contains(&"terminal_exec"));
        assert!(names.contains(&crate::engine::capability::SEARCH));
        assert!(!names.contains(&"workspace_list"));
        assert!(names.len()<=6);
    }
    #[test]
    fn colloquial_skill_installation_and_coding_keep_their_real_executors(){
        let q="이 스킬 유명하더라 깔아봐라";
        assert!(private_tool_request(q));
        assert!(progressive_tools(tools::definitions(),q,false).iter().any(|tool|tool_name(tool)=="skill_manage"));
        let code=progressive_tools(tools::definitions(),"API 오류를 고치고 화면과 연결해서 테스트해",true);
        assert!(code.iter().any(|tool|tool_name(tool)=="task_status"));
        assert!(code.iter().any(|tool|tool_name(tool)=="delegate_task"));
        assert!(code.iter().any(|tool|tool_name(tool)=="team_execute"));
        assert!(code.len()<=12);
        assert!(!tools::definitions().iter().any(|tool|matches!(tool_name(tool),"task_result"|"skill_propose")));
    }
    #[test]
    fn email_connect_uses_only_direct_personal_tools_without_extra_discovery() {
        let defs=tools::definitions();
        let connect=progressive_tools(defs.clone(),"이메일 연결해봐",false);
        let names=connect.iter().map(tool_name).collect::<Vec<_>>();
        assert_eq!(names,["email_connect","assistant_status"]);
        let spaced=progressive_tools(defs.clone(),"이메일 연동해줘",true);
        assert_eq!(spaced.iter().map(tool_name).collect::<Vec<_>>(),["email_connect","assistant_status"]);
        let mail=progressive_tools(defs,"이메일 확인해줘",false);
        let mail_names=mail.iter().map(tool_name).collect::<Vec<_>>();
        assert!(mail_names.contains(&"mail_search"));
        assert!(!mail_names.contains(&"dominion_tool_search"));
        assert!(!mail_names.contains(&"dominion_tool_call"));
    }

    #[test]
    fn mail_and_site_vault_queries_advertise_their_personal_tools() {
        let defs=tools::definitions();
        let mail=progressive_tools(defs.clone(),"이메일 내 대신 보낼 수 있게 설정돼 있나?",false);
        let mail_names=mail.iter().map(tool_name).collect::<Vec<_>>();
        for name in ["email_connect","mail_search","mail_read","mail_draft","mail_send"] {
            assert!(mail_names.contains(&name),"missing {name}: {mail_names:?}");
        }
        let vault=progressive_tools(defs.clone(),"사이트 로그인 비밀번호 채워줘",true);
        let vault_names=vault.iter().map(tool_name).collect::<Vec<_>>();
        assert!(vault_names.contains(&"fill_secret"));
        assert!(vault_names.contains(&"browser_control"));
        assert!(vault_names.contains(&"browser_login"));
        let login=progressive_tools(defs,"네이버에 회원가입하고 로그인해줘",true);
        let login_names=login.iter().map(tool_name).collect::<Vec<_>>();
        for name in ["browser_control","browser_login","fill_secret"] {
            assert!(login_names.contains(&name),"missing {name}: {login_names:?}");
        }
    }
}
