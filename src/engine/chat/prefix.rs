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

/// Where a prefix stopped matching its predecessor. Providers report how
/// many tokens missed the cache, never why; the first differing byte is
/// the why. `cause` names the segment that changed so a regression points
/// at tools vs system prompt instead of a bare hash flip.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PrefixDiff {
    /// Byte offset of the first difference; `None` when identical.
    pub first_diff_offset: Option<usize>,
    /// Bytes shared with the predecessor — the reusable cache span.
    pub common_prefix_bytes: usize,
    /// "identical" | "appended" | "tools" | "system"
    pub cause: &'static str,
}

impl PrefixDiff {
    /// Share of the current prefix a provider could reuse, 0.0..=1.0.
    pub fn reusable_share(&self, current_len: usize) -> f64 {
        if current_len == 0 {
            return 1.0;
        }
        (self.common_prefix_bytes as f64 / current_len as f64).min(1.0)
    }
}

/// Compare two prefix byte strings. `tools_len` is the byte length of the
/// canonical tool array inside each (the `\0` separator sits right after
/// it), used only to name the changed segment.
pub(crate) fn diff_prefix_bytes(previous: &str, current: &str) -> PrefixDiff {
    let (a, b) = (previous.as_bytes(), current.as_bytes());
    let common = a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count();
    if common == a.len() && common == b.len() {
        return PrefixDiff { first_diff_offset: None, common_prefix_bytes: common, cause: "identical" };
    }
    if common == a.len() {
        // Pure append: everything before still hits.
        return PrefixDiff { first_diff_offset: Some(common), common_prefix_bytes: common, cause: "appended" };
    }
    let separator = a.iter().position(|&byte| byte == 0).unwrap_or(a.len());
    let cause = if common <= separator { "tools" } else { "system" };
    PrefixDiff { first_diff_offset: Some(common), common_prefix_bytes: common, cause }
}

/// Block fingerprints of the prefix for stored accounting: consecutive
/// turns' segment lists locate the first changed block without storing
/// prompt text. 512-byte blocks, 16 hex chars of SHA-256 each.
pub(crate) const PREFIX_SEGMENT_BYTES: usize = 512;

pub(crate) fn prefix_segment_hashes(tools: &[Value], system_prompt: &str) -> Vec<String> {
    segment_hashes(&prefix_bytes(tools, system_prompt))
}

/// Segment fingerprints for an already-assembled prefix byte string
/// (tools/settings first, then instructions), same block scheme.
pub(crate) fn segment_hashes(bytes: &str) -> Vec<String> {
    bytes
        .as_bytes()
        .chunks(PREFIX_SEGMENT_BYTES)
        .map(|chunk| format!("{:x}", Sha256::digest(chunk))[..16].to_string())
        .collect()
}

/// Regression verdict between consecutive turns' stored fingerprints.
/// Cache breaks are silent and billed at full price, so a changed
/// early segment is an alert naming the segment (tools/settings vs
/// system), not just a flipped digest. Pure appends and identical
/// prefixes never alert; a first turn has nothing to regress from.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PrefixRegression {
    pub alert: bool,
    pub cause: &'static str,
    pub first_diff_offset: Option<usize>,
    /// Lower bound on the reusable share: whole matching blocks only.
    pub reusable_share: f64,
}

pub(crate) fn prefix_regression(
    previous: &[String],
    current: &[String],
    previous_len: usize,
    current_len: usize,
    tools_len: usize,
) -> PrefixRegression {
    if previous.is_empty() {
        return PrefixRegression { alert: false, cause: "first", first_diff_offset: None, reusable_share: 0.0 };
    }
    match first_diff_segment_offset(previous, current) {
        None => PrefixRegression {
            alert: false,
            cause: if previous.len() == current.len() { "identical" } else { "appended" },
            first_diff_offset: None,
            reusable_share: 1.0,
        },
        // Appending into the final partial block changes its hash
        // exactly like editing it; hashes alone cannot tell them
        // apart, and the reusable loss is under one block, so a
        // longer current prefix differing only there never alerts.
        Some(offset) if offset > 0 && current_len > previous_len
            && offset + PREFIX_SEGMENT_BYTES >= previous_len => PrefixRegression {
            alert: false, cause: "appended", first_diff_offset: Some(offset),
            reusable_share: if current_len == 0 { 1.0 }
                else { (offset as f64 / current_len as f64).min(1.0) },
        },
        Some(offset) => PrefixRegression {
            alert: true,
            cause: if offset <= tools_len { "tools" } else { "system" },
            first_diff_offset: Some(offset),
            reusable_share: if current_len == 0 {
                1.0
            } else {
                (offset as f64 / current_len as f64).min(1.0)
            },
        },
    }
}

/// First differing segment between two stored fingerprint lists, as a
/// byte offset (block start). `None` when one is a prefix of the other
/// and lengths match, or when the shorter is fully shared (append).
pub(crate) fn first_diff_segment_offset(previous: &[String], current: &[String]) -> Option<usize> {
    previous
        .iter()
        .zip(current.iter())
        .position(|(a, b)| a != b)
        .map(|index| index * PREFIX_SEGMENT_BYTES)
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
    fn first_diff_names_the_segment_that_broke_the_cache() {
        let tools = freeze_tool_definitions(vec![tool("workspace_read", "read")]);
        let base = prefix_bytes(&tools, "stable system prompt");
        // Identical and pure-append keep the whole span reusable.
        let same = diff_prefix_bytes(&base, &base);
        assert_eq!(same.cause, "identical");
        assert_eq!(same.first_diff_offset, None);
        assert_eq!(same.reusable_share(base.len()), 1.0);
        let appended = diff_prefix_bytes(&base, &format!("{base} more"));
        assert_eq!(appended.cause, "appended");
        assert_eq!(appended.common_prefix_bytes, base.len());
        // A volatile value inside the system prompt (timestamp) breaks
        // reuse from that byte on and is named "system".
        let stamped = prefix_bytes(&tools, "2026-12-14 stable system prompt");
        let diff = diff_prefix_bytes(&base, &stamped);
        assert_eq!(diff.cause, "system");
        assert!(diff.first_diff_offset.unwrap() < base.len());
        // A reworded tool description breaks reuse inside the tool array.
        let reworded = prefix_bytes(
            &freeze_tool_definitions(vec![tool("workspace_read", "read a file")]),
            "stable system prompt",
        );
        let diff = diff_prefix_bytes(&base, &reworded);
        assert_eq!(diff.cause, "tools");
        assert!(diff.reusable_share(reworded.len()) < 1.0);
        // Stored segment fingerprints locate the changed block without
        // keeping prompt text; identical prefixes share every segment.
        let segments = prefix_segment_hashes(&tools, "stable system prompt");
        assert_eq!(segments, prefix_segment_hashes(&tools, "stable system prompt"));
        assert_eq!(first_diff_segment_offset(&segments, &segments), None);
        let long_system = "x".repeat(PREFIX_SEGMENT_BYTES * 3);
        let before = prefix_segment_hashes(&tools, &long_system);
        let after = prefix_segment_hashes(&tools, &format!("{long_system}y"));
        // Appending past the end changes only the final partial block.
        let offset = first_diff_segment_offset(&before, &after).unwrap();
        assert!(offset >= PREFIX_SEGMENT_BYTES * 2, "offset {offset}");
    }

    #[test]
    fn regression_alert_names_tools_vs_system_and_spares_appends() {
        let tools = "t".repeat(PREFIX_SEGMENT_BYTES * 2);
        let system = "s".repeat(PREFIX_SEGMENT_BYTES * 2);
        let base = format!("{tools}\u{0}{system}");
        let before = segment_hashes(&base);
        // First turn and identical/appended prefixes never alert.
        assert!(!prefix_regression(&[], &before, 0, base.len(), tools.len()).alert);
        assert_eq!(prefix_regression(&before, &before, base.len(), base.len(), tools.len()).cause, "identical");
        let appended = segment_hashes(&format!("{base}{}", "x".repeat(PREFIX_SEGMENT_BYTES)));
        assert!(!prefix_regression(&before, &appended, base.len(), base.len() + PREFIX_SEGMENT_BYTES, tools.len()).alert);
        // A tool-list change breaks reuse from the first block: alert, tools.
        let tool_change = segment_hashes(&format!("u{}\u{0}{system}", &tools[1..]));
        let verdict = prefix_regression(&before, &tool_change, base.len(), base.len(), tools.len());
        assert!(verdict.alert && verdict.cause == "tools" && verdict.reusable_share < 0.1);
        // A late system edit alerts as system with most of the span reusable.
        let system_change = segment_hashes(&format!("{tools}\u{0}{}z", &system[..system.len() - 1]));
        let verdict = prefix_regression(&before, &system_change, base.len(), base.len(), tools.len());
        assert!(verdict.alert && verdict.cause == "system" && verdict.reusable_share > 0.5);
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
