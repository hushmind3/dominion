//! Prompt-prefix byte discipline (blueprint §2.4, search round 3 §3.2).
//!
//! Provider prefix caches key on exact bytes: one changed byte near the
//! front invalidates everything after it. Tool definitions therefore go
//! out name-sorted with canonical key order, duplicates collapse, and
//! the compiled prefix carries a digest so a cache-breaking change is
//! visible in accounting instead of silently costing tokens. Dynamic
//! values (timestamps, counters, this turn's retrieval) belong after
//! the prefix, never inside it.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

fn tool_name(definition: &Value) -> &str {
    definition
        .pointer("/function/name")
        .and_then(Value::as_str)
        .unwrap_or("")
}

/// Freeze a provider-visible tool catalog: same set in, same bytes out,
/// regardless of the order selection produced or key order inside each
/// schema. Duplicate names keep the canonical-smallest definition so
/// the survivor does not depend on input order either.
pub(crate) fn freeze_tool_definitions(definitions: Vec<Value>) -> Vec<Value> {
    let mut by_name: std::collections::BTreeMap<String, (String, Value)> =
        std::collections::BTreeMap::new();
    for definition in definitions {
        let name = tool_name(&definition).to_string();
        if name.is_empty() {
            continue;
        }
        let canonical = crate::db::canonical_json(&definition);
        match by_name.get(&name) {
            Some((existing, _)) if *existing <= canonical => {}
            _ => {
                by_name.insert(name, (canonical, definition));
            }
        }
    }
    // Rebuild each definition from its canonical bytes so the wire
    // serialization itself is byte-stable, not just the sort order.
    by_name
        .into_values()
        .map(|(canonical, _)| serde_json::from_str(&canonical).unwrap_or(Value::Null))
        .collect()
}

pub(crate) fn tool_names(definitions: &[Value]) -> Vec<String> {
    definitions.iter().map(|d| tool_name(d).to_string()).collect()
}

/// Exact prefix bytes: canonical tool array, then the system prompt.
/// History and dynamic context are deliberately excluded — they append
/// after the prefix and must not change its identity.
pub(crate) fn prefix_bytes(tools: &[Value], system_prompt: &str) -> String {
    format!(
        "{}\u{0}{}",
        crate::db::canonical_json(&json!(tools)),
        system_prompt
    )
}

pub(crate) fn prefix_digest(tools: &[Value], system_prompt: &str) -> String {
    format!("{:x}", Sha256::digest(prefix_bytes(tools, system_prompt).as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str, description: &str) -> Value {
        json!({"type":"function","function":{"name":name,"description":description,
            "parameters":{"type":"object","properties":{"path":{"type":"string"}},
            "required":["path"]}}})
    }

    #[test]
    fn same_tool_set_freezes_to_identical_bytes_regardless_of_order() {
        let forward = freeze_tool_definitions(vec![
            tool("workspace_read", "read"),
            tool("terminal_exec", "run"),
            tool("code_search", "search"),
        ]);
        // Reversed selection order and shuffled JSON keys.
        let shuffled: Vec<Value> = vec![
            serde_json::from_str(
                r#"{"function":{"parameters":{"required":["path"],"properties":{"path":{"type":"string"}},"type":"object"},"description":"search","name":"code_search"},"type":"function"}"#,
            )
            .unwrap(),
            tool("workspace_read", "read"),
            tool("terminal_exec", "run"),
        ];
        let backward = freeze_tool_definitions(shuffled);
        assert_eq!(tool_names(&forward), ["code_search", "terminal_exec", "workspace_read"]);
        assert_eq!(
            prefix_bytes(&forward, "system"),
            prefix_bytes(&backward, "system"),
            "prefix bytes must not depend on selection or key order"
        );
        assert_eq!(
            prefix_digest(&forward, "system"),
            prefix_digest(&backward, "system")
        );
    }

    #[test]
    fn duplicates_collapse_and_dynamic_suffix_never_enters_prefix() {
        let frozen = freeze_tool_definitions(vec![
            tool("workspace_read", "read"),
            tool("workspace_read", "read"),
            tool("workspace_read", "different description"),
        ]);
        assert_eq!(frozen.len(), 1);
        let digest = prefix_digest(&frozen, "stable system");
        // The digest covers tools+system only: a new turn's dynamic
        // content appends after it and cannot change this identity,
        // while any system change must.
        assert_eq!(digest, prefix_digest(&frozen, "stable system"));
        assert_ne!(digest, prefix_digest(&frozen, "stable system 2026-12-14"));
        assert_ne!(
            digest,
            prefix_digest(&freeze_tool_definitions(vec![tool("workspace_write", "read")]),
                "stable system")
        );
    }

    #[test]
    fn lazy_gateway_is_a_fraction_of_the_full_catalog() {
        let full = crate::engine::tools::definitions();
        let gateway = crate::engine::capability::definitions();
        let full_bytes = prefix_bytes(&freeze_tool_definitions(full.clone()), "").len();
        let gateway_bytes = prefix_bytes(&freeze_tool_definitions(gateway), "").len();
        let reduction = 100.0 * (1.0 - gateway_bytes as f64 / full_bytes as f64);
        eprintln!("lazy gateway: {} tools {}B -> 2 tools {}B ({:.1}% reduction)",
            full.len(), full_bytes, gateway_bytes, reduction);
        assert!(
            reduction > 85.0,
            "deferred loading must cut schema bytes by >85%: {full_bytes} -> {gateway_bytes} ({reduction:.1}%)"
        );
        assert!(full.len() >= 30, "native catalog size changed: {}", full.len());
    }
}
