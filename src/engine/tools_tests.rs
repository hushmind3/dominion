//! Tool dispatch, workspace, shell and catalog contract tests.
use super::shell_mod::{output_payload, run_command, valid_executable};
use super::*;
use crate::{config::Config, db::Store, vault::Vault};

#[tokio::test]
async fn enabled_skill_reads_by_id_without_leaking_disabled_or_draft_skills() {
    let dir=std::env::temp_dir().join(format!("dominion-skill-view-{}",uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let config=Config{port:0,data_dir:dir.clone(),web_dir:dir.join("web"),workspace:dir.clone()};
    let store=Store::open(&config.db_path()).unwrap();
    let vault=Vault::open(&config.key_path());
    let state=crate::state::AppState::new(config,store,vault);
    state.store.put(crate::kinds::agent::SKILL,&json!({"id":"enabled-skill","scope":"global",
        "name":"Current research","description":"Short catalog description",
        "instructions":"Heading\nSECRET-SKILL-INSTRUCTION\nFinish",
        "enabled":true,"status":"active"}));
    state.store.put(crate::kinds::agent::SKILL,&json!({"id":"draft-skill","scope":"global",
        "name":"Draft","instructions":"Do not load","enabled":true,"status":"draft"}));
    let ctx=ToolContext{
        workspace:&dir,store:&state.store,state:&state,
        session_id:"test-session",agent_id:None,
        tools_enabled:true,tools_execution_enabled:true,
    };
    let result=execute(&ctx,"skill_view",&json!({"id":"enabled-skill","startLine":2,"maxLines":1}),"run").await.unwrap();
    assert_eq!(result["content"],"SECRET-SKILL-INSTRUCTION");
    assert_eq!(result["totalLines"],3);
    assert_eq!(result["hasMore"],true);
    assert!(execute(&ctx,"skill_view",&json!({"id":"draft-skill"}),"run").await.is_err());
    assert!(execute(&ctx,"skill_view",&json!({"id":"nonexistent"}),"run").await.is_err());
    let _=std::fs::remove_dir_all(dir);
}

use super::*;

#[test]
fn web_search_parsers_produce_real_source_urls_not_empty_success() {
    // The provider parsers carry their own contract tests next to the
    // implementation; this keeps the tool-level guarantee that an
    // unparsable page is never returned as a successful empty search.
    assert!(native_web::parse_ddg_html("<html>blocked</html>").is_empty());
    assert!(native_web::parse_bing_rss("<rss></rss>").is_empty());
}

#[test]
fn workspace_paths_cannot_escape() {
    let dir = std::env::temp_dir().join(format!("dominion-ws-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    assert!(resolve_workspace(&dir, "sub").is_ok());
    assert!(resolve_workspace(&dir, "../etc/passwd").is_err());
    assert!(resolve_workspace(&dir, "/etc/passwd").is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("/", dir.join("outside")).unwrap();
        assert!(resolve_workspace(&dir, "outside/nonexistent.txt").is_err());
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_frozen_version_write_stops_when_the_file_changed() {
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;
    let dir = std::env::temp_dir().join(format!("dominion-frozen-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = Config {
        port: 0,
        data_dir: dir.clone(),
        web_dir: dir.join("web"),
        workspace: dir.clone(),
    };
    let store = Store::open(&config.db_path()).unwrap();
    let state = crate::state::AppState::new(
        config.clone(),
        store,
        Vault::open(&config.key_path()),
    );
    let path = dir.join("frozen.txt");
    std::fs::write(&path, "one").unwrap();
    let expected = format!("{:x}", Sha256::digest(b"one"));
    let ctx = ToolContext {
        workspace: &dir,
        store: &state.store,
        state: &state,
        session_id: "s",
        agent_id: None,
        tools_enabled: true,
        tools_execution_enabled: true,
    };
    let written = checked_write(&ctx, &path, "two", "run", false, Some(&expected))
        .await
        .unwrap();
    assert_eq!(written["written"], true);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");

    // The same frozen version must not overwrite a later change.
    std::fs::write(&path, "external change").unwrap();
    let stale = checked_write(&ctx, &path, "three", "run", false, Some(&expected))
        .await
        .unwrap();
    assert_eq!(stale["staleVersion"], true, "{stale}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "external change");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn workspace_replace_edits_one_exact_block_without_full_content() {
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;
    let dir = std::env::temp_dir().join(format!("dominion-replace-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = Config {
        port: 0,
        data_dir: dir.clone(),
        web_dir: dir.join("web"),
        workspace: dir.clone(),
    };
    let state = crate::state::AppState::new(
        config.clone(),
        Store::open(&config.db_path()).unwrap(),
        Vault::open(&config.key_path()),
    );
    let path = dir.join("large.rs");
    std::fs::write(&path, "let old_value = 1;\nlet untouched = 2;\n").unwrap();
    let expected = format!("{:x}", Sha256::digest(std::fs::read(&path).unwrap()));
    let ctx = ToolContext {
        workspace: &dir,
        store: &state.store,
        state: &state,
        session_id: "s",
        agent_id: None,
        tools_enabled: true,
        tools_execution_enabled: true,
    };
    let result = replace_text(
        &ctx,
        &path,
        "let old_value = 1;",
        "let new_value = 3;",
        Some(&expected),
        "run",
    )
    .await
    .unwrap();
    assert_eq!(result["replaced"], true, "{result}");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "let new_value = 3;\nlet untouched = 2;\n"
    );
    let ambiguous = replace_text(&ctx, &path, "let", "const", None, "run")
        .await
        .unwrap();
    assert_eq!(ambiguous["occurrences"], 2, "{ambiguous}");
    assert!(result["bytes"].as_u64().unwrap() > 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn range_replacement_edits_one_repeated_line_with_frozen_source_and_rejects_stale_edits() {
    use crate::{config::Config, db::Store, vault::Vault};
    let dir=std::env::temp_dir().join(format!("dominion-range-{}",uuid::Uuid::new_v4()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let config=Config {port:0,data_dir:dir.clone(),web_dir:dir.join("web"),workspace:dir.clone()};
    let state=crate::state::AppState::new(config.clone(),
        Store::open(&config.db_path()).unwrap(),Vault::open(&config.key_path()));
    let source="first();\nlet value = 0;\nlet value = 0;\nlast();\n";
    let path=dir.join("src/example.rs");
    std::fs::write(&path,source).unwrap();
    let digest=format!("{:x}",Sha256::digest(source.as_bytes()));
    let ctx=ToolContext {workspace:&dir,store:&state.store,state:&state,
        session_id:"s",agent_id:None,tools_enabled:true,tools_execution_enabled:true};
    state.store.put(crate::kinds::session::SESSION,&json!({"id":"s"})).unwrap();
    let no_op=execute(&ctx,"workspace_replace_range",
        &json!({"path":"src/example.rs","startLine":3,"endLine":3,
            "newText":"let value = 0;","expectedSha256":digest}),"run").await.unwrap();
    assert_eq!(no_op["unchanged"],true);
    assert_eq!(std::fs::read_to_string(&path).unwrap(),source);
    let args=json!({"path":"src/example.rs","startLine":3,"endLine":3,
        "newText":"let value = 42;","expectedSha256":digest});
    let result=execute(&ctx,"workspace_replace_range",&args,"run").await.unwrap();
    assert_eq!(result["replaced"],true,"{result}");
    assert_eq!(result["replacedLines"],1);
    assert_eq!(std::fs::read_to_string(&path).unwrap(),
        "first();\nlet value = 0;\nlet value = 42;\nlast();\n");
    let stale=execute(&ctx,"workspace_replace_range",&args,"run").await.unwrap();
    assert_eq!(stale["staleVersion"],true,"{stale}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(),
        "first();\nlet value = 0;\nlet value = 42;\nlast();\n");
    let mut bad=args.clone();
    bad["endLine"]=json!(999);
    bad["expectedSha256"]=json!(format!("{:x}",Sha256::digest(std::fs::read(&path).unwrap())));
    assert!(execute(&ctx,"workspace_replace_range",&bad,"run").await.is_err());
    drop(ctx);
    drop(state);
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn code_search_finds_indexed_symbols_and_paths() {
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;
    let dir = std::env::temp_dir().join(format!("dominion-code-search-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("src/engine")).unwrap();
    std::fs::write(dir.join("src/engine/agent_kernel.rs"),"fn run_loop() {}\nfn record_agent_lesson() {}\n").unwrap();
    let config = Config {
        port: 0,
        data_dir: dir.clone(),
        web_dir: dir.join("web"),
        workspace: dir.clone(),
    };
    let state = crate::state::AppState::new(
        config.clone(),
        Store::open(&config.db_path()).unwrap(),
        Vault::open(&config.key_path()),
    );
    state
        .store
        .put(crate::kinds::infrastructure::CODEX_INDEX,
            &json!({"id":crate::engine::code_index::index_id(&dir.canonicalize().unwrap()),"sourceDir":dir.canonicalize().unwrap(),"generatedAt":"2026-11-09T00:00:00Z","files":1}),
        )
        .unwrap();
    state
        .store
        .put(crate::kinds::infrastructure::CODEX_INDEX_FILE,
            &json!({
                "id":"idx-test:src/engine/agent_kernel.rs",
                "indexId":crate::engine::code_index::index_id(&dir.canonicalize().unwrap()),
                "path":"src/engine/agent_kernel.rs",
                "symbols":[
                    {"name":"run_loop","kind":"fn","line":120},
                    {"name":"record_agent_lesson","kind":"fn","line":900}
                ]
            }),
        )
        .unwrap();
    let ctx = ToolContext {
        workspace: &dir,
        store: &state.store,
        state: &state,
        session_id: "s",
        agent_id: None,
        tools_enabled: true,
        tools_execution_enabled: true,
    };
    let result = search_code_index(&ctx, "run_loop", 10).unwrap();
    assert_eq!(result["matchCount"], 1, "{result}");
    assert_eq!(result["matches"][0]["path"], "src/engine/agent_kernel.rs");
    assert_eq!(result["matches"][0]["line"], 120);
    state.store.put(crate::kinds::infrastructure::CODEX_INDEX,&json!({"id":"foreign","sourceDir":"/another/repository","generatedAt":"2099-01-01","files":1}));
    state.store.put(crate::kinds::infrastructure::CODEX_INDEX_FILE,&json!({"id":"foreign-file","indexId":"foreign","path":"private.rs","symbols":[{"name":"run_loop","kind":"fn","line":999}]}));
    let multi=search_code_index(&ctx,"fn run_loop record_agent_lesson",10).unwrap();
    assert_eq!(multi["matchCount"],2,"{multi}");
    assert!(multi["matches"].as_array().unwrap().iter().all(|row|row["path"]!="private.rs"));
    let path_result = search_code_index(&ctx, "agent_kernel.rs", 10).unwrap();
    assert!(path_result["matches"]
        .as_array()
        .unwrap()
        .iter()
        .any(|row| row["kind"] == "file"));
    std::fs::remove_file(dir.join("src/engine/agent_kernel.rs")).unwrap();
    let removed=search_code_index(&ctx,"run_loop",10).unwrap();
    assert_eq!(removed["matchCount"],0,"deleted runtime must not reappear through cached symbols: {removed}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn delegation_depth_is_bounded_and_cycle_safe() {
    use crate::config::Config;
    use crate::db::Store;
    let dir = std::env::temp_dir().join(format!("dominion-depth-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = Config {
        port: 0,
        data_dir: dir.clone(),
        web_dir: dir.join("web"),
        workspace: dir.clone(),
    };
    let store = Store::open(&config.db_path()).unwrap();
    for (id, parent) in [
        ("root", None),
        ("d1", Some("root")),
        ("d2", Some("d1")),
        ("d3", Some("d2")),
    ] {
        store.put(crate::kinds::session::SESSION,
            &json!({"id":id,"parentSessionId":parent,"delegated":parent.is_some()}),
        );
    }
    assert_eq!(delegation_depth(&store, "root"), 0);
    assert_eq!(delegation_depth(&store, "d1"), 1);
    assert_eq!(delegation_depth(&store, "d3"), 3);
    store.put(crate::kinds::session::SESSION,
        &json!({"id":"loop","parentSessionId":"d3","delegated":true}),
    );
    store.put(crate::kinds::session::SESSION,
        &json!({"id":"d3","parentSessionId":"loop","delegated":true}),
    );
    assert!(delegation_depth(&store, "loop") <= 4);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn task_results_are_scoped_to_the_owning_or_parent_session() {
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;
    let dir = std::env::temp_dir().join(format!("dominion-task-acl-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = Config {
        port: 0,
        data_dir: dir.clone(),
        web_dir: dir.join("web"),
        workspace: dir.clone(),
    };
    let store = Store::open(&config.db_path()).unwrap();
    let vault = Vault::open(&config.key_path());
    let state = crate::state::AppState::new(config, store, vault);
    state.store.put(crate::kinds::job::JOB,
        &json!({
            "id":"j1","kind":"prompt","status":"completed",
            "input":{"sessionId":"child","parentSessionId":"parent"},
            "result":{"answer":"ok"}
        }),
    );
    let ctx = ToolContext {
        workspace: &dir,
        store: &state.store,
        state: &state,
        session_id: "parent",
        agent_id: None,
        tools_enabled: true,
        tools_execution_enabled: true,
    };
    assert!(task_payload(&ctx, &json!({"jobId":"j1"}), true).is_ok());
    let child = ToolContext {
        workspace: &dir,
        store: &state.store,
        state: &state,
        session_id: "child",
        agent_id: None,
        tools_enabled: true,
        tools_execution_enabled: true,
    };
    assert!(task_payload(&child, &json!({"jobId":"j1"}), true).is_ok());
    let stranger = ToolContext {
        workspace: &dir,
        store: &state.store,
        state: &state,
        session_id: "stranger",
        agent_id: None,
        tools_enabled: true,
        tools_execution_enabled: true,
    };
    assert!(task_payload(&stranger, &json!({"jobId":"j1"}), true).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn public_http_fetch_blocks_internal_and_redirect_destinations() {
    for url in ["http://127.0.0.1:4317","http://10.1.2.3","http://172.16.1.1",
        "http://192.168.1.1","http://169.254.169.254/latest/meta-data/",
        "http://100.100.100.100","http://[::1]/","http://[::ffff:127.0.0.1]/",
        "http://router.local/","http://metadata.google.internal/",
        "file:///etc/passwd","http://localhost:80/"] {
        assert!(public_http_url(url).is_err(),"private target passed: {url}");
    }
    assert!(public_http_url("https://example.com/").is_ok());
    assert!(public_http_url("https://1.1.1.1/").is_ok());
    assert!(public_http_url("https://[2606:4700:4700::1111]/").is_ok());
    assert!(public_http_url("https://127.0.0.1@public.example/").is_err());
    let origin=public_http_url("https://example.com/").unwrap();
    let redirected=origin.join("http://127.0.0.1:4317/private").unwrap();
    assert!(public_http_url(redirected.as_str()).is_err(),
        "redirect must not bypass local address protection");
}

#[test]
fn http_response_capture_stops_at_byte_limit() {
    let mut bytes=Vec::new();
    assert!(!append_http_chunk(&mut bytes,&vec![b'a';HTTP_FETCH_LIMIT-4]));
    assert!(append_http_chunk(&mut bytes,b"abcdefghij"));
    assert_eq!(bytes.len(),HTTP_FETCH_LIMIT);
    assert_eq!(&bytes[HTTP_FETCH_LIMIT-4..],b"abcd");
}

#[test]
fn github_file_tool_paths_and_approval_are_explicit(){
    let args=json!({"owner":"hushmind3","repo":"dominion",
        "path":"src/engine/tools.rs","branch":"branch1"});
    let url=github_file_url(&args).unwrap();
    assert_eq!(url.as_str(),"https://api.github.com/repos/hushmind3/dominion/contents/src/engine/tools.rs?ref=branch1");
    assert!(github_file_url(&json!({"owner":"a","repo":"b","path":"../secret"})).is_err());
    assert!(github_file_url(&json!({"owner":"a","repo":"b","path":"/etc/passwd"})).is_err());
    assert!(requires_approval("github_file_update"));
    assert!(requires_approval("github_file_replace"));
    assert!(!requires_approval("github_file_read"));
    assert!(!requires_approval("github_repositories"));
    assert!(observational("github_file_read"));
    assert!(observational("github_repositories"));
    assert!(!observational("github_file_replace"));
}

#[cfg(windows)]
#[tokio::test]
async fn windows_shell_keeps_korean_output(){
    let output=shell("echo 한글 실행 확인",&std::env::temp_dir()).await.unwrap();
    assert!(output["stdout"].as_str().unwrap().contains("한글 실행 확인"));
}

#[test]
fn executable_paths_are_validated_per_platform() {
    assert!(!valid_executable(""));
    #[cfg(windows)]
    {
        // A full Windows path must survive so tools can start programs
        // outside the workspace, including folders with spaces.
        assert!(valid_executable(r"C:\Program Files\Git\bin\git.exe"));
        assert!(valid_executable("cmd"));
        assert!(!valid_executable("bad\0name"));
    }
    #[cfg(not(windows))]
    {
        assert!(valid_executable("/usr/bin/env"));
        assert!(valid_executable("git"));
        assert!(!valid_executable("echo hi"));
        assert!(!valid_executable("rm;reboot"));
    }
}

#[test]
fn tool_definitions_cover_the_engine() {
    let names = definitions()
        .into_iter()
        .filter_map(|definition| definition["function"]["name"].as_str().map(str::to_string))
        .collect::<Vec<_>>();
    for expected in [
        "workspace_read",
        "workspace_write",
        "shell_exec",
        "memory_store",
        "memory_search",
    ] {
        assert!(
            names.iter().any(|name| name == expected),
            "{expected} missing"
        );
    }
    assert!(requires_approval("shell_exec"));
    assert!(!requires_approval("workspace_read"));
}

#[test]
fn risk_class_separates_routine_sensitive_and_payment() {
    // Reads and searches never need a confirmation.
    assert_eq!(risk_class("workspace_read", &json!({"path":"a.txt"})), RiskClass::Routine);
    assert_eq!(risk_class("web_search", &json!({"query":"weather"})), RiskClass::Sensitive);
    // Mutations are sensitive: auto-approved only under elevated autonomy.
    assert_eq!(risk_class("shell_exec", &json!({"command":"ls"})), RiskClass::Sensitive);
    // MCP tools are external with unknown effect: never Routine, or the
    // permission gate auto-approves what the MCP layer flagged to ask.
    assert_eq!(
        risk_class("mcp__fake_mcp__search_issues", &json!({"query":"repo:dominion"})),
        RiskClass::Sensitive
    );
    assert_eq!(
        risk_class("mcp__shop__checkout", &json!({"url":"https://shop.example/checkout"})),
        RiskClass::Payment
    );
    assert_eq!(risk_class("file_write", &json!({"path":"a","content":"b"})), RiskClass::Sensitive);
    // A browser visit with no money/identity marker is sensitive, not payment.
    assert_eq!(
        risk_class("browser_control", &json!({"action":"open","url":"https://example.com"})),
        RiskClass::Sensitive
    );
    // The same tool becomes Payment the moment it touches money.
    assert_eq!(
        risk_class("browser_control", &json!({"action":"type","url":"https://shop.example/checkout","text":"4111"})),
        RiskClass::Payment
    );
    // Account login/signin is now sensitive (autonomous account work), not payment.
    assert_eq!(
        risk_class("browser_control", &json!({"action":"open","url":"https://id.example/signin"})),
        RiskClass::Sensitive
    );
    assert_eq!(
        risk_class("http_fetch", &json!({"url":"https://api.example/subscription"})),
        RiskClass::Payment
    );
    // A nested argument (array/object) must still trip the payment scan.
    assert_eq!(
        risk_class("computer", &json!({"actions":[{"type":"type","text":"cvv 123"}]})),
        RiskClass::Payment
    );
    // Clean nested args stay sensitive, never misclassified as payment.
    assert_eq!(
        risk_class("computer", &json!({"actions":[{"type":"click","x":10,"y":20}]})),
        RiskClass::Sensitive
    );
}
#[cfg(unix)]
async fn wait_for_marker(path: &Path) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    while !path.exists() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "test command did not start"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
#[cfg(unix)]
fn delayed_child_command(dir: &Path) -> tokio::process::Command {
    // The parent waits while an ordinary child will mutate the temp
    // workspace later. No daemon, user process or external service is used.
    let mut command = tokio::process::Command::new("/bin/sh");
    command
        .args([
            "-c",
            "(sleep 0.6; printf leaked > escaped.txt) & printf ready > ready.txt; wait",
        ])
        .current_dir(dir);
    command
}
#[cfg(unix)]
#[tokio::test]
async fn cancelled_tool_command_stops_background_descendants() {
    let dir =
        std::env::temp_dir().join(format!("dominion-process-cancel-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let cwd = dir.clone();
    let task = tokio::spawn(async move {
        let mut command = delayed_child_command(&cwd);
        run_command(&mut command, Duration::from_secs(10)).await
    });
    wait_for_marker(&dir.join("ready.txt")).await;
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert!(
        !dir.join("escaped.txt").exists(),
        "child continued changing files after Stop"
    );
    std::fs::remove_dir_all(dir).unwrap();
}
#[cfg(unix)]
#[tokio::test]
async fn timed_out_tool_command_stops_background_descendants() {
    let dir =
        std::env::temp_dir().join(format!("dominion-process-timeout-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut command = delayed_child_command(&dir);
    let result = run_command(&mut command, Duration::from_millis(150)).await;
    assert!(result.unwrap_err().contains("timed out"));
    assert!(dir.join("ready.txt").exists());
    tokio::time::sleep(Duration::from_millis(650)).await;
    assert!(
        !dir.join("escaped.txt").exists(),
        "child continued changing files after timeout"
    );
    std::fs::remove_dir_all(dir).unwrap();
}
#[cfg(unix)]
#[tokio::test]
async fn tool_command_preserves_output_exit_status_and_bounded_capture() {
    let mut command = tokio::process::Command::new("/bin/sh");
    command.args(["-c", "printf normal; printf warning >&2; exit 7"]);
    let output = run_command(&mut command, Duration::from_secs(3))
        .await
        .unwrap();
    let payload = output_payload(&output);
    assert_eq!(payload["exitCode"], 7);
    assert_eq!(payload["stdout"], "normal");
    assert_eq!(payload["stderr"], "warning");
    let mut command = tokio::process::Command::new("/bin/sh");
    command.args(["-c", "head -c 250000 /dev/zero"]);
    let output = run_command(&mut command, Duration::from_secs(3))
        .await
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stdout.len() <= 4 * 20_001);
    assert!(output_payload(&output)["stdout"]
        .as_str()
        .unwrap()
        .contains("truncated"));
}
