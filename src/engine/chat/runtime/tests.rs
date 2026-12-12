//! Dedicated runtime contract tests; kept outside the production turn driver.
use super::*;

#[cfg(test)]
mod reasoning_controls_tests {
    use super::*;

    #[test]
    fn explicit_thinking_off_never_inherits_agent_or_provider_effort() {
        for kind in ["openai","local","codex"] {
            let (effort, thinking)=resolve_reasoning_effort(
                None,Some(false),Some("high"),Some(false),Some("max"),kind);
            assert_eq!(thinking,Some(false));
            assert_eq!(effort.as_deref(),if kind=="codex"{Some("none")}else{None});
        }
    }

    #[test]
    fn explicit_effort_none_wins_even_against_inherited_thinking() {
        let (effort, thinking)=resolve_reasoning_effort(
            Some("none"),Some(true),Some("high"),Some(false),Some("max"),"deepseek");
        assert_eq!(effort,None);
        assert_eq!(thinking,Some(false));
    }

    #[test]
    fn saved_effort_wins_over_legacy_agent_thinking_false() {
        let (effort, thinking)=resolve_reasoning_effort(
            None,None,Some("ultra"),Some(false),Some("high"),"codex");
        assert_eq!(effort.as_deref(),Some("ultra"));
        assert_eq!(thinking,Some(true));
        let (effort, thinking)=resolve_reasoning_effort(
            None,None,Some(""),Some(false),Some("high"),"codex");
        assert_eq!(effort.as_deref(),Some("high"));
        assert_eq!(thinking,Some(true));
    }

    #[test]
    fn automatic_inheritance_only_when_user_does_not_override() {
        let (effort, thinking)=resolve_reasoning_effort(
            None,None,Some("low"),None,Some("high"),"openai");
        assert_eq!(effort.as_deref(),Some("low"));
        assert_eq!(thinking,Some(true));
        let (effort, thinking)=resolve_reasoning_effort(
            Some("medium"),Some(true),Some("high"),Some(false),Some("max"),"openai");
        assert_eq!(effort.as_deref(),Some("medium"));
        assert_eq!(thinking,Some(true));
        let (effort, thinking)=resolve_reasoning_effort(
            None,None,None,Some(false),None,"deepseek");
        assert_eq!(effort,None);
        assert_eq!(thinking,Some(false));
    }
}

#[cfg(test)]
mod timeout_tests {
    use super::*;

    #[test]
    fn local_room_timeout_leaves_rope_for_cold_gpu_turns() {
        // Cloud failover must fail fast; a local route is the only brain and
        // cold local turns legitimately need minutes.
        assert_eq!(room_timeout_default(true), 600);
        assert_eq!(room_timeout_default(false), 60);
    }
}

#[cfg(test)]
mod outcome_tests;

#[cfg(test)]
mod harness_tool_selection_tests {
    use super::*;
    use serde_json::json;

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
        assert!(relevant.iter().any(|tool| tool_name(tool) == "workspace_write"));
        assert!(relevant.iter().any(|tool| tool_name(tool) == "github_api"));
    }

    #[test]
    fn room_tool_selection_is_zero_for_casual_and_exact_for_actions() {
        let definitions = vec![
            json!({"type":"function","function":{"name":"workspace_read","description":"Read a workspace file"}}),
            json!({"type":"function","function":{"name":"workspace_write","description":"Write a workspace file"}}),
            json!({"type":"function","function":{"name":"shell_exec","description":"Run a shell command"}}),
            json!({"type":"function","function":{"name":"web_search","description":"Search the web"}}),
            json!({"type":"function","function":{"name":"memory_store","description":"Store a memory"}}),
            json!({"type":"function","function":{"name":"memory_search","description":"Search memory"}}),
            json!({"type":"function","function":{"name":"mcp_github_search","description":"Search GitHub issues and pull requests"}}),
        ];
        let empty = std::collections::HashSet::new();
        assert!(select_room_tools(definitions.clone(), "안녕", &empty, false).is_empty());
        assert!(select_room_tools(definitions.clone(), "오늘 날씨는 어때 보여?", &empty, false).is_empty());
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
        assert!(memory.iter().any(|tool| tool_name(tool) == "memory_store"), "{memory:?}");
        let files = select_room_tools(definitions.clone(), "파일을 읽고 저장해", &empty, false);
        let file_names = files.iter().map(tool_name).collect::<Vec<_>>();
        assert!(file_names.contains(&"workspace_read"), "{file_names:?}");
        assert!(file_names.contains(&"workspace_write"), "{file_names:?}");
        assert!(!file_names.contains(&"mcp_github_search"), "{file_names:?}");
        let mcp = select_room_tools(definitions.clone(), "github 이슈를 검색해", &empty, false);
        assert!(mcp.iter().any(|tool| tool_name(tool) == "mcp_github_search"));
        let mut recent = std::collections::HashSet::new();
        recent.insert("shell_exec".to_string());
        let continued = select_room_tools(definitions.clone(), "계속", &recent, false);
        assert!(continued.iter().any(|tool| tool_name(tool) == "shell_exec"));
        let accepted = select_room_tools(definitions, "작업", &empty, true);
        assert!(!accepted.is_empty());
    }

    #[test]
    fn room_acceptance_fallback_never_exposes_every_discovered_mcp_schema() {
        let mut definitions = vec![
            json!({"type":"function","function":{"name":"workspace_list"}}),
            json!({"type":"function","function":{"name":"workspace_read"}}),
            json!({"type":"function","function":{"name":"workspace_write"}}),
            json!({"type":"function","function":{"name":"shell_exec"}}),
        ];
        for index in 0..60 {
            definitions.push(json!({
                "type":"function",
                "function":{"name":format!("mcp_misc_{index}"),"description":"opaque adapter"}
            }));
        }
        let selected = select_room_tools(
            definitions,
            "작업",
            &std::collections::HashSet::new(),
            true,
        );
        let names = selected.iter().map(tool_name).collect::<Vec<_>>();
        assert_eq!(selected.len(), 4, "the first step must not load 60 unrelated schemas");
        assert!(names.contains(&"workspace_read"));
        assert!(names.contains(&"workspace_write"));
        assert!(names.contains(&"shell_exec"));
        assert!(!names.iter().any(|name| name.starts_with("mcp_misc_")));
    }

    #[test]
    fn fallback_without_native_tools_is_also_bounded() {
        let definitions = (0..32)
            .map(|index| json!({"type":"function","function":{"name":format!("mcp_extra_{index}")}}))
            .collect::<Vec<_>>();
        let selected = select_room_tools(
            definitions,
            "작업",
            &std::collections::HashSet::new(),
            true,
        );
        assert_eq!(selected.len(), 8);
    }

    #[test]
    fn progressive_disclosure_preserves_search_and_call_but_bounds_large_catalogs() {
        let mut available=crate::engine::tools::definitions();
        for index in 0..90 {
            available.push(json!({"type":"function","function":{
                "name":format!("mcp__catalog__item_{index:03}"),
                "description":"Unrelated third party integration",
                "parameters":{"type":"object","properties":{}}
            }}));
        }
        let shown=tool_catalog::progressive_tools(available.clone(),"read code and inspect files",false);
        let names=shown.iter().map(tool_name).collect::<Vec<_>>();
        assert!(names.contains(&"dominion_tool_search"));
        assert!(names.contains(&"dominion_tool_call"));
        assert!(names.contains(&"workspace_read"));
        assert!(shown.len()<=16,"large catalogs should not flood small models");
        assert!(shown.len()<available.len()/3);
        assert_eq!(names.iter().filter(|name|**name=="dominion_tool_search").count(),1);
    }

    #[test]
    fn casual_private_chat_keeps_native_tools_and_lazy_discovery_for_mcp() {
        let mut all = vec![
            json!({"type":"function","function":{"name":"workspace_read","description":"Read files"}}),
            json!({"type":"function","function":{"name":"workspace_write","description":"Write files"}}),
        ];
        for index in 0..60 {
            all.push(json!({"type":"function","function":{
                "name":format!("mcp__external__tool_{index}"),
                "description":"Long third-party schema ".repeat(60),
                "parameters":{"type":"object","properties":{"large":{"type":"string","description":"x".repeat(300)}}}
            }}));
        }
        let casual = tool_catalog::progressive_tools(all.clone(), "안녕", false);
        let names = casual.iter().map(tool_name).collect::<Vec<_>>();
        assert!(names.contains(&"dominion_tool_search") && names.contains(&"dominion_tool_call"),
            "missing tools remain discoverable without replacing directly useful tools");
        assert!(names.contains(&"workspace_read") && names.contains(&"workspace_write"),
            "native core tools stay directly callable on an ordinary turn: {names:?}");
        assert!(names.iter().all(|name| !name.starts_with("mcp__")),
            "the MCP tail still requires discovery: {names:?}");
        let bytes = |defs: &[Value]| defs.iter().map(|d|d.to_string().len()).sum::<usize>();
        assert!(bytes(&casual) * 10 < bytes(&all),
            "casual conversation should avoid full MCP parameter schemas");

        let action = tool_catalog::progressive_tools(all.clone(), "파일을 읽고 수정해", false);
        assert!(action.iter().any(|d| tool_name(d) == "workspace_read"));
        assert!(action.iter().any(|d| tool_name(d) == "workspace_write"));

        // An explicit acceptance must preserve tool access even for "응".
        let resumed = tool_catalog::progressive_tools(all, "응", true);
        assert!(resumed.iter().any(|d| tool_name(d) == "workspace_read"));
    }

    #[test]
    fn casual_room_predicate_skips_only_non_action_turns() {
        assert!(!tool_catalog::room_tool_request("안녕"));
        assert!(!tool_catalog::room_tool_request("오늘 기분은 어때?"));
        assert!(tool_catalog::room_tool_request("파일 읽어서 수정해"));
        assert!(tool_catalog::room_tool_request("계속"));
    }

    #[test]
    fn small_catalog_retains_native_tool_contracts() {
        let definitions=crate::engine::tools::definitions().into_iter()
            .filter(|definition|matches!(tool_name(definition),
                "workspace_read"|"workspace_write"|"dominion_tool_search"|"dominion_tool_call"))
            .collect::<Vec<_>>();
        let shown=tool_catalog::progressive_tools(definitions,"write file",false);
        assert_eq!(shown.len(),4);
        assert!(shown.iter().any(|definition|tool_name(definition)=="workspace_write"));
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
            ToolCall { id: "1".into(), name: "workspace_write".into(), arguments: "{}".into() },
            ToolCall { id: "2".into(), name: "workspace_read".into(), arguments: "{}".into() },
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
}
