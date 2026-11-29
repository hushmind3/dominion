//! Co-located tests for the decomposed chat execution path.
use super::*;
use serde_json::json;

#[test]
fn main_home_tool_projection_keeps_code_working_without_unrelated_schemas() {
    let catalog = [
        "workspace_read",
        "workspace_read_range",
        "code_search",
        "workspace_apply_patch",
        "workspace_replace_range",
        "shell_exec",
        "file_read",
        "memory_store",
        "memory_search",
        "browser_control",
        "github_api",
        "skill_propose",
        "account_status",
        "mcp__git__search",
    ]
    .iter()
    .map(|name| {
        json!({"type":"function","function":{"name":name,
                "description":"heavy schema","parameters":{"type":"object"}}})
    })
    .collect::<Vec<_>>();
    let projection = select_panel_tool_definitions(
        catalog.clone(),
        "프로젝트 버그를 수정하고 cargo test를 실행해",
    );
    let names = projection.iter().map(tool_name).collect::<Vec<_>>();
    for name in [
        "workspace_read",
        "code_search",
        "workspace_apply_patch",
        "workspace_replace_range",
        "shell_exec",
        "mcp__git__search",
    ] {
        assert!(names.contains(&name), "{name} must remain available");
    }
    for name in [
        "memory_store",
        "browser_control",
        "github_api",
        "file_read",
        "skill_propose",
        "account_status",
    ] {
        assert!(!names.contains(&name), "{name} is unrelated");
    }
    let wanted = select_panel_tool_definitions(
        catalog,
        "깃허브 이슈와 브라우저 스크린샷을 읽고 메모리에 저장해",
    );
    let names = wanted.iter().map(tool_name).collect::<Vec<_>>();
    for name in ["github_api", "browser_control", "memory_store"] {
        assert!(names.contains(&name), "{name} explicitly requested");
    }
    let web = select_panel_tool_definitions(
        vec![
            json!({"function":{"name":"browser_control"}}),
            json!({"function":{"name":"workspace_read"}}),
        ],
        "네이버에서 사이트에 접속해 가격을 확인해",
    );
    assert!(web
        .iter()
        .any(|definition| tool_name(definition) == "browser_control"));
}

#[test]
fn external_harness_is_reachable_only_when_delegation_is_in_core() {
    let defs = vec![
        json!({"type":"function","function":{"name":"workspace_read",
                "description":"read","parameters":{"type":"object"}}}),
        json!({"type":"function","function":{"name":"delegate_task",
                "description":"delegate","parameters":{"type":"object"}}}),
        json!({"type":"function","function":{"name":"external_harness_run",
                "description":"externally delegated coding harness","parameters":{"type":"object"}}}),
    ];
    let normal =
        select_tool_definitions(defs.clone(), "code task", &json!({"implementation":"core"}));
    assert!(normal
        .iter()
        .any(|tool| tool_name(tool) == "external_harness_run"));
    let explicit = select_tool_definitions(
        defs.clone(),
        "code task",
        &json!({"implementation":"core",
                "parameters":{"tools":["workspace_read"]}}),
    );
    assert!(!explicit
        .iter()
        .any(|tool| tool_name(tool) == "external_harness_run"));
    let disabled = defs
        .into_iter()
        .filter(|tool| tool_name(tool) != "external_harness_run")
        .collect::<Vec<_>>();
    let normal = select_tool_definitions(disabled, "delegate", &json!({"implementation":"core"}));
    assert!(!normal
        .iter()
        .any(|tool| tool_name(tool) == "external_harness_run"));
}

#[test]
fn core_coding_tool_selection_advertises_native_multi_file_patch() {
    let definitions = vec![
        json!({"function":{"name":"workspace_read"}}),
        json!({"function":{"name":"workspace_apply_patch"}}),
        json!({"function":{"name":"browser_control"}}),
    ];
    let selected = select_tool_definitions(
        definitions,
        "Fix the repository",
        &json!({"implementation":"core"}),
    );
    assert!(selected
        .iter()
        .any(|tool| tool_name(tool) == "workspace_apply_patch"));
    assert!(!selected
        .iter()
        .any(|tool| tool_name(tool) == "browser_control"));
}

#[test]
fn tool_discovery_selects_core_or_query_relevant_tools() {
    let definitions = vec![
        json!({"type":"function","function":{"name":"workspace_write","description":"write"}}),
        json!({"type":"function","function":{"name":"web_search","description":"search the web"}}),
        json!({"type":"function","function":{"name":"github_api","description":"github"}}),
    ];
    let core = select_tool_definitions(
        definitions.clone(),
        "검색",
        &json!({"implementation":"core"}),
    );
    assert_eq!(core.len(), 2);
    assert!(core.iter().all(|tool| tool_name(tool) != "github_api"));
    let relevant = select_tool_definitions(
        definitions,
        "github issue",
        &json!({"implementation":"query-relevant","parameters":{"extra":2}}),
    );
    assert!(relevant
        .iter()
        .any(|tool| tool_name(tool) == "workspace_write"));
    assert!(relevant.iter().any(|tool| tool_name(tool) == "github_api"));
}

#[test]
fn room_tool_selection_is_zero_for_casual_and_exact_for_actions() {
    let definitions = vec![
        json!({"type":"function","function":{"name":"workspace_read","description":"Read a workspace file"}}),
        json!({"type":"function","function":{"name":"workspace_write","description":"Write a workspace file"}}),
        json!({"type":"function","function":{"name":"workspace_apply_patch","description":"Apply a multi-file workspace patch"}}),
        json!({"type":"function","function":{"name":"shell_exec","description":"Run a shell command"}}),
        json!({"type":"function","function":{"name":"web_search","description":"Search the web"}}),
        json!({"type":"function","function":{"name":"memory_store","description":"Store a memory"}}),
        json!({"type":"function","function":{"name":"memory_search","description":"Search memory"}}),
        json!({"type":"function","function":{"name":"mcp_github_search","description":"Search GitHub issues and pull requests"}}),
    ];
    let empty = std::collections::HashSet::new();
    assert!(select_room_tools(definitions.clone(), "안녕", &empty, false).is_empty());
    assert!(
        select_room_tools(definitions.clone(), "오늘 날씨는 어때 보여?", &empty, false).is_empty()
    );
    assert!(select_room_tools(definitions.clone(), "책 읽는 건 좋아해?", &empty, false).is_empty());
    assert!(select_room_tools(
        definitions.clone(),
        "내가 첫 턴에 뭐라고 했는지 기억해?",
        &empty,
        false
    )
    .iter()
    .all(|tool| !matches!(tool_name(tool), "memory_store" | "memory_search")));
    let memory = select_room_tools(definitions.clone(), "메모리에 저장해", &empty, false);
    assert!(
        memory.iter().any(|tool| tool_name(tool) == "memory_store"),
        "{memory:?}"
    );
    let files = select_room_tools(definitions.clone(), "파일을 읽고 저장해", &empty, false);
    let file_names = files.iter().map(tool_name).collect::<Vec<_>>();
    assert!(file_names.contains(&"workspace_read"), "{file_names:?}");
    assert!(file_names.contains(&"workspace_write"), "{file_names:?}");
    assert!(
        file_names.contains(&"workspace_apply_patch"),
        "{file_names:?}"
    );
    assert!(!file_names.contains(&"mcp_github_search"), "{file_names:?}");
    let mcp = select_room_tools(definitions.clone(), "github 이슈를 검색해", &empty, false);
    assert!(mcp
        .iter()
        .any(|tool| tool_name(tool) == "mcp_github_search"));
    let mut recent = std::collections::HashSet::new();
    recent.insert("shell_exec".to_string());
    let continued = select_room_tools(definitions.clone(), "계속", &recent, false);
    assert!(continued.iter().any(|tool| tool_name(tool) == "shell_exec"));
    let accepted = select_room_tools(definitions, "작업", &empty, true);
    assert!(!accepted.is_empty());
    assert!(accepted
        .iter()
        .all(|item| tool_name(item) != "mcp_github_search"));
}

#[test]
fn path_arguments_are_normalized_only_when_the_kernel_is_active() {
    let raw = json!({"path":"  ./sub//file.txt  ","content":"x"});
    let untouched = normalize_tool_arguments(raw.clone(), "none");
    assert_eq!(untouched["path"], "  ./sub//file.txt  ");
    let normalized = normalize_tool_arguments(raw, "normalize-paths");
    assert_eq!(normalized["path"], "sub/file.txt");
    assert_eq!(normalized["content"], "x");
}

#[test]
fn read_first_ordering_puts_observation_before_mutation() {
    assert!(tool_is_read_only("workspace_read"));
    assert!(tool_is_read_only("web_search"));
    assert!(!tool_is_read_only("workspace_write"));
    assert!(!tool_is_read_only("shell_exec"));
    let mut calls = vec![
        ToolCall {
            id: "1".into(),
            name: "workspace_write".into(),
            arguments: "{}".into(),
        },
        ToolCall {
            id: "2".into(),
            name: "workspace_read".into(),
            arguments: "{}".into(),
        },
    ];
    calls.sort_by_key(|call| !tool_is_read_only(&call.name));
    assert_eq!(calls[0].name, "workspace_read");
    assert_eq!(calls[1].name, "workspace_write");
}

#[test]
fn tool_schemas_fit_the_selected_provider_budget() {
    let tools = (0..30)
            .map(|index| json!({"type":"function","function":{"name":format!("tool{index}"),"description":"x".repeat(100)}}))
            .collect::<Vec<_>>();
    let kept = trim_tool_definitions(tools, 2_000);
    assert!(!kept.is_empty());
    assert!(kept.len() < 30);
    let total = kept
        .iter()
        .map(|tool| serde_json::to_string(tool).unwrap().len())
        .sum::<usize>();
    assert!(total <= 2_000 || kept.len() == 1);
}

#[test]
fn a_long_prompt_gets_a_bounded_unique_contract_intent() {
    let input = "가".repeat(10_000);
    let intent = bounded_contract_intent(&input);
    assert!(intent.chars().count() <= 4096);
    assert!(intent.ends_with(']'));
    assert_ne!(intent, bounded_contract_intent(&format!("{input}x")));
    assert_eq!(bounded_contract_intent("short"), "short");
}

#[test]
fn product_and_standalone_loops_share_core_atomic_batch_admission() {
    use crate::engine::core::driver::Driver;
    let visible = vec![json!({"type":"function","function":{"name":"workspace_read"}})];
    let batch = vec![
        ToolCall {
            id: "read".into(),
            name: "workspace_read".into(),
            arguments: "{}".into(),
        },
        ToolCall {
            id: "hidden".into(),
            name: "mcp__hidden__write".into(),
            arguments: "{}".into(),
        },
    ];
    let mut driver = Driver::new(3, 3);
    let mut ledger = budget::BudgetLedger::new(3, 3, std::time::Duration::from_secs(30));
    assert!(ledger.charge_proposals(batch.len()));
    assert_eq!(
        driver.admit_batch(
            batch.iter().map(|c| (c.id.as_str(), c.name.as_str())),
            &visible,
            true
        ),
        Err("tool was not advertised")
    );
    let retry = [ToolCall {
        id: "read".into(),
        name: "workspace_read".into(),
        arguments: "{}".into(),
    }];
    assert!(ledger.charge_proposals(retry.len()));
    assert!(driver
        .admit_batch(
            retry.iter().map(|c| (c.id.as_str(), c.name.as_str())),
            &visible,
            true
        )
        .is_ok());
    assert_eq!(ledger.snapshot()["proposals"], 3);
    assert_eq!(
        driver.admit_batch(
            retry.iter().map(|c| (c.id.as_str(), c.name.as_str())),
            &visible,
            true
        ),
        Err("duplicate or missing tool call id")
    );
}
