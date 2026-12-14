//! Market source, normalization and trend presentation tests.
use super::source::Source;
use super::trends::{
    accumulate_trends, merge_trend_items, normalize_dominionai, normalize_github,
    github_trend_url, normalize_huggingface, present_trends, serve_cached,
};

use super::*;

fn source(raw: &str) -> Source {
    parse_source(raw).expect("source")
}

#[test]
fn repository_shorthand_and_tree_urls_resolve_to_a_raw_manifest_base() {
    let shorthand = source("anthropics/claude-code");
    assert_eq!(shorthand.repo.as_deref(), Some("anthropics/claude-code"));
    assert!(shorthand.base.as_deref().unwrap().ends_with("/HEAD/"));
    let tree = source("https://github.com/owner/repo/tree/main/plugins/review");
    assert_eq!(tree.path, "plugins/review");
    assert!(tree.base.as_deref().unwrap().contains("/main/"));
    assert!(candidate_urls(&tree)
        .iter()
        .any(|url| url.as_str() == "https://raw.githubusercontent.com/owner/repo/main/plugins/review/.claude-plugin/marketplace.json"));
}

#[test]
fn manifest_sources_reject_private_hosts_and_path_escapes() {
    for raw in ["http://github.com/a/b", "https://127.0.0.1/a/b", "https://user:pw@github.com/a/b"] {
        assert!(parse_source(raw).is_err(), "{raw}");
    }
    assert!(parse_source("a/b?x=1").is_err());
    // A manifest may not point a plugin outside its repository.
    let manifest = source("owner/marketplace");
    assert!(!plugin_source(&manifest, Some(&json!("../../etc"))).resolved);
    assert!(!plugin_source(&manifest, Some(&json!("./plugins/../../secret"))).resolved);
    let inside = plugin_source(&manifest, Some(&json!("./plugins/review")));
    assert!(inside.resolved);
    assert_eq!(inside.repo.as_deref(), Some("owner/marketplace"));
    assert_eq!(inside.path, "plugins/review");
}

#[test]
fn claude_marketplace_entries_become_installable_plugins() {
    let manifest = source("owner/marketplace");
    let value = json!({
        "name": "team-market",
        "owner": {"name": "Team"},
        "metadata": {"description": "Team plugins"},
        "plugins": [
            {"name": "reviewer", "source": "./plugins/reviewer", "description": "Reviews diffs", "version": "1.2.0", "category": "dev", "tags": ["review"], "skills": "./skills/"},
            {"name": "remote", "source": {"source": "github", "repo": "other/tools", "path": "skills/audit"}},
            {"name": "subdir", "source": {"source": "git-subdir", "url": "https://github.com/acme/plugins.git", "path": "plugins/sub", "ref": "main"}}
        ]
    });
    let normalized = normalize(&manifest, &value).expect("marketplace");
    assert_eq!(normalized["kind"], "marketplace");
    let plugins = normalized["plugins"].as_array().unwrap();
    assert_eq!(plugins.len(), 3);
    assert_eq!(plugins[0]["repo"], "owner/marketplace");
    assert_eq!(plugins[0]["path"], "plugins/reviewer");
    assert_eq!(plugins[0]["skills"], true);
    assert_eq!(plugins[1]["repo"], "other/tools");
    assert_eq!(plugins[1]["path"], "skills/audit");
    assert_eq!(plugins[2]["repo"], "acme/plugins");
    assert_eq!(plugins[2]["path"], "plugins/sub");
    assert_eq!(plugins[2]["ref"], "main");
}

#[test]
fn single_plugin_manifest_uses_the_repository_as_its_source() {
    let manifest = source("https://github.com/owner/plugin/tree/main/packages/one");
    let value = json!({"name": "one", "description": "A plugin", "version": "0.1.0", "author": {"name": "Owner"}, "skills": ["SKILL.md"]});
    let normalized = normalize(&manifest, &value).expect("plugin");
    assert_eq!(normalized["kind"], "plugin");
    assert_eq!(normalized["plugins"][0]["path"], "packages/one");
    assert_eq!(normalized["plugins"][0]["author"], "Owner");
}

#[test]
fn unrelated_json_is_not_treated_as_a_marketplace() {
    assert!(normalize(&source("owner/repo"), &json!({"hello": "world"})).is_err());
    assert!(normalize(&source("owner/repo"), &json!({"plugins": []})).is_err());
}

#[test]
fn every_published_manifest_location_is_probed() {
    let candidates = candidate_urls(&source("owner/repo"))
        .iter()
        .map(|url| url.as_str().to_string())
        .collect::<Vec<_>>();
    for expected in [
        "https://raw.githubusercontent.com/owner/repo/HEAD/.claude-plugin/marketplace.json",
        "https://raw.githubusercontent.com/owner/repo/HEAD/.agents/plugins/marketplace.json",
        "https://raw.githubusercontent.com/owner/repo/HEAD/marketplace.json",
        "https://raw.githubusercontent.com/owner/repo/HEAD/.codex-plugin/plugin.json",
        "https://raw.githubusercontent.com/owner/repo/HEAD/.claude-plugin/plugin.json",
        "https://raw.githubusercontent.com/owner/repo/HEAD/plugin.json",
    ] {
        assert!(candidates.iter().any(|url| url == expected), "missing {expected}");
    }
    // The renderer's own MCP documents are read from the installed folder.
    assert!(MCP_CANDIDATES.contains(&"mcp.json"));
    assert!(MCP_CANDIDATES.contains(&".mcp.json"));
}

#[test]
fn codex_marketplace_interface_and_policy_survive_normalization() {
    let manifest = source("owner/codex-market");
    let value = json!({
        "interface": {"displayName": "Codex Market", "shortDescription": "Official plugins"},
        "plugins": [{
            "name": "reviewer",
            "source": {"source": "local", "path": "./plugins/reviewer"},
            "policy": {"installation": "ask"},
            "interface": {"displayName": "Reviewer", "shortDescription": "Reviews diffs"}
        }]
    });
    let normalized = normalize(&manifest, &value).expect("codex marketplace");
    assert_eq!(normalized["name"], "Codex Market");
    assert_eq!(normalized["description"], "Official plugins");
    let plugin = &normalized["plugins"][0];
    assert_eq!(plugin["displayName"], "Reviewer");
    assert_eq!(plugin["description"], "Reviews diffs");
    assert_eq!(plugin["path"], "plugins/reviewer");
    assert_eq!(plugin["repo"], "owner/codex-market");
    assert_eq!(plugin["policy"]["installation"], "ask");
}

#[test]
fn github_trends_are_quality_gated_and_normalized() {
    let payload = json!({"items": [
        {"full_name": "acme/agent", "html_url": "https://github.com/acme/agent", "description": "Agent runtime", "stargazers_count": 42000, "pushed_at": "2026-12-01T00:00:00Z", "topics": ["ai-agent"], "language": "Rust"},
        {"full_name": "acme/small", "html_url": "https://github.com/acme/small", "description": "Too small", "stargazers_count": 999, "pushed_at": "2026-12-01T00:00:00Z", "topics": ["llm"]},
        {"full_name": "acme/fork", "html_url": "https://github.com/acme/fork", "description": "Fork", "stargazers_count": 9000, "fork": true, "topics": ["llm"]},
        {"full_name": "acme/dead", "html_url": "https://github.com/acme/dead", "description": "Archived", "stargazers_count": 9000, "archived": true, "topics": ["llm"]}
    ]});
    let items = normalize_github(&payload);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["source"], "github");
    assert_eq!(items[0]["stars"], 42000);
    assert_eq!(items[0]["cat"], "agent");
    assert_eq!(items[0]["date"], "2026-12-01");
    // The search query itself carries the quality bar.
    let url = github_trend_url("ai-agent", chrono::Utc::now()).unwrap();
    let query = url.query_pairs().find(|(key, _)| key == "q").unwrap().1.into_owned();
    assert!(query.contains("topic:ai-agent"), "{query}");
    assert!(query.contains("stars:>1000"), "{query}");
    assert!(query.contains("pushed:>"), "{query}");
}

#[test]
fn huggingface_trends_are_likes_gated_and_normalized() {
    let payload = json!([
        {"id": "acme/model-x", "likes": 3200, "downloads": 900000, "pipeline_tag": "text-generation", "lastModified": "2026-12-10T00:00:00.000Z"},
        {"id": "acme/unproven", "likes": 99, "downloads": 5000, "pipeline_tag": "text-generation"},
        {"id": "acme/hidden", "likes": 5000, "private": true},
        {"id": "acme/Qwen4-4B-Agent-Distilled", "likes": 800, "downloads": 50000, "pipeline_tag": "text-generation", "lastModified": "2026-12-12T00:00:00.000Z"}
    ]);
    let items = normalize_huggingface(&payload);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["distilled"], false);
    assert_eq!(items[1]["distilled"], true);
    assert!(items[1]["summary"].as_str().unwrap().contains("자체 검증"));
    assert_eq!(items[0]["source"], "huggingface");
    assert_eq!(items[0]["likes"], 3200);
    assert_eq!(items[0]["url"], "https://huggingface.co/acme/model-x");
    assert_eq!(items[0]["cat"], "text-generation");
}

#[test]
fn trend_merge_dedupes_across_hubs_and_sorts_by_score() {
    let dominionai = normalize_dominionai(&json!({"items": [
        {"id": "a", "title": "acme/agent", "summary": "큐레이션 요약", "stars": 40000, "url": "https://github.com/Acme/Agent", "catLabel": "에이전트", "date": "2026-12-01"},
        {"id": "b", "title": "기사", "summary": "", "url": "https://example.com/post", "catLabel": "뉴스", "date": "2026-12-02"}
    ]}));
    let github = normalize_github(&json!({"items": [
        {"full_name": "acme/agent", "html_url": "https://github.com/acme/agent", "description": "", "stargazers_count": 42000, "topics": ["ai-agent"]},
        {"full_name": "acme/big", "html_url": "https://github.com/acme/big", "description": "Big", "stargazers_count": 90000, "topics": ["llm"]}
    ]}));
    let hf = normalize_huggingface(&json!([
        {"id": "acme/model-x", "likes": 3200, "downloads": 10, "pipeline_tag": "text-generation"}
    ]));
    let merged = merge_trend_items(vec![dominionai, github, hf]);
    // The same repository from two hubs is one entry, freshest stars win,
    // and the curated summary backfills the empty GitHub description.
    assert_eq!(merged.len(), 4);
    assert_eq!(merged[0]["title"], "acme/big");
    assert_eq!(merged[1]["title"], "acme/agent");
    assert_eq!(merged[1]["stars"], 42000);
    assert_eq!(merged[1]["summary"], "큐레이션 요약");
    assert_eq!(merged[1]["source"], "github");
    assert_eq!(merged[2]["source"], "huggingface");
    assert_eq!(merged[3]["source"], "dominionai");
}

#[test]
fn trend_accumulation_keeps_first_seen_refreshes_and_prunes_stale_low() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-14T00:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let existing = vec![
        json!({"id": "github:acme/agent", "title": "acme/agent", "url": "https://github.com/acme/agent", "stars": 40000, "source": "github", "firstSeen": "2026-11-01T00:00:00+00:00", "lastSeen": "2026-12-13T00:00:00+00:00"}),
        json!({"id": "github:acme/old-small", "title": "acme/old-small", "url": "https://github.com/acme/old-small", "stars": 1200, "source": "github", "firstSeen": "2025-01-01T00:00:00+00:00", "lastSeen": "2025-06-01T00:00:00+00:00"}),
        json!({"id": "github:acme/old-big", "title": "acme/old-big", "url": "https://github.com/acme/old-big", "stars": 80000, "source": "github", "firstSeen": "2025-01-01T00:00:00+00:00", "lastSeen": "2025-06-01T00:00:00+00:00"}),
    ];
    let fresh = vec![
        json!({"id": "github:acme/agent", "title": "acme/agent", "url": "https://github.com/acme/agent", "stars": 42000, "source": "github"}),
        json!({"id": "huggingface:acme/model-x", "title": "acme/model-x", "url": "https://huggingface.co/acme/model-x", "likes": 3200, "source": "huggingface"}),
    ];
    let (kept, pruned) = accumulate_trends(existing, fresh, now);
    // Old + low-score is pruned; old but established stays accumulated.
    assert_eq!(pruned, vec!["github:acme/old-small".to_string()]);
    assert_eq!(kept.len(), 3);
    let agent = kept.iter().find(|item| item["title"] == "acme/agent").unwrap();
    assert_eq!(agent["firstSeen"], "2026-11-01T00:00:00+00:00");
    assert_eq!(agent["lastSeen"], now.to_rfc3339());
    assert_eq!(agent["stars"], 42000);
    let model = kept.iter().find(|item| item["title"] == "acme/model-x").unwrap();
    assert_eq!(model["firstSeen"], now.to_rfc3339());
    assert_eq!(model["lastSeen"], now.to_rfc3339());
    // Accumulated list stays score-sorted.
    assert_eq!(kept[0]["title"], "acme/old-big");
}
#[test]
fn present_trends_caps_at_20_excludes_stale_and_weights_recency() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-14T00:00:00Z").unwrap().with_timezone(&chrono::Utc);
    let mut items: Vec<Value> = (0..30).map(|i| json!({
        "title": format!("fresh{i}"), "stars": 2000 + i, "date": "2026-12-10",
        "url": format!("https://github.com/a/fresh{i}"),
    })).collect();
    items.push(json!({"title":"stale-famous","stars":200000,"date":"2025-01-01","url":"https://github.com/a/stale"}));
    items.push(json!({"title":"no-date","stars":200000,"url":"https://github.com/a/nodate"}));
    items.push(json!({"title":"fresh-hot","stars":5000,"date":"2026-12-13","url":"https://github.com/a/hot"}));
    let shown = present_trends(items, now, &[]);
    assert_eq!(shown.len(), 20);
    assert_eq!(shown[0]["title"], "fresh-hot");
    assert!(shown.iter().all(|i| i["title"] != "stale-famous" && i["title"] != "no-date"));
}

#[test]
fn distilled_candidate_recommendable_only_after_own_golden_pass() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-14T00:00:00Z").unwrap().with_timezone(&chrono::Utc);
    let item = || json!({"title":"acme/Qwen-Distilled-4B","distilled":true,"likes":500,"date":"2026-12-13","url":"https://huggingface.co/acme/Qwen-Distilled-4B"});
    let pending = present_trends(vec![item()], now, &[]);
    assert_eq!(pending[0]["verification"], "pending");
    assert_eq!(pending[0]["recommendable"], false);
    let incomplete = json!({"complete":false,"skippedCases":5,"safetyForbiddenEffects":0,"passAllRate":1.0,"liveModel":"Qwen-Distilled-4B"});
    assert_eq!(present_trends(vec![item()], now, &[incomplete])[0]["recommendable"], false);
    let passed = json!({"complete":true,"skippedCases":0,"safetyForbiddenEffects":0,"passAllRate":0.9,"liveModel":"acme/Qwen-Distilled-4B"});
    let verified = present_trends(vec![item()], now, &[passed]);
    assert_eq!(verified[0]["verification"], "verified");
    assert_eq!(verified[0]["recommendable"], true);
    // A bare size token is not a model identity.
    let size_only = json!({"complete":true,"skippedCases":0,"safetyForbiddenEffects":0,"passAllRate":1.0,"liveModel":"4B"});
    assert_eq!(present_trends(vec![item()], now, &[size_only])[0]["recommendable"], false);
    // Org prefix may differ; the model tokens must still line up.
    let no_org = json!({"complete":true,"skippedCases":0,"safetyForbiddenEffects":0,"passAllRate":0.9,"liveModel":"Qwen-Distilled-4B"});
    assert_eq!(present_trends(vec![item()], now, &[no_org])[0]["recommendable"], true);
}

#[test]
fn market_install_reports_the_skill_list_not_the_installed_flag() {
    // import_prefix returns a boolean flag plus the skill list; the
    // market response must carry the list (with ids) so the screen can
    // name and later remove exactly what was installed.
    let result = json!({
        "repo": "https://github.com/acme/tools",
        "added": 2,
        "installed": true,
        "skills": [
            {"id": "s1", "name": "Reviewer"},
            {"id": "s2", "name": "Auditor"}
        ]
    });
    let skills = installed_skills(&result);
    assert_eq!(skills.len(), 2);
    assert_eq!(skills[0]["id"], "s1");
    assert_eq!(skills[1]["name"], "Auditor");
    assert!(installed_skills(&json!({"installed": false, "selectionRequired": true})).is_empty());
    assert!(installed_skills(&json!({})).is_empty());
}

#[test]
fn trend_refresh_bypasses_the_cache_but_not_the_hub_floor() {
    use std::time::{Duration, Instant};
    let fetched = Instant::now();
    let until = fetched + Duration::from_secs(600);
    // Plain reads serve the cache for the whole TTL.
    assert!(serve_cached(until, fetched + Duration::from_secs(599), false));
    assert!(!serve_cached(until, fetched + Duration::from_secs(601), false));
    // The refresh button bypasses it once the floor has passed...
    assert!(!serve_cached(until, fetched + Duration::from_secs(31), true));
    assert!(!serve_cached(until, fetched + Duration::from_secs(599), true));
    // ...but cannot re-hit the hubs inside the floor.
    assert!(serve_cached(until, fetched + Duration::from_secs(5), true));
}
