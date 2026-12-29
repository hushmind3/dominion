//! Provider-facing compaction of older read observations. Only the copy sent
//! to the model is reduced; durable messages and execution receipts stay exact.
use super::*;
use super::context_budget::escaped_content_chars;

/// Context editing for long tool-heavy sessions. Only provider-facing copies
/// are changed: execution_operation and durable chat history remain exact.
/// Inspired by 2026 context-editing practice, but uses no added model call.
///
/// Keep recent observations and all writes/errors intact. Older large reads
/// are reduced only near a declared context limit AND when the reduction is
/// large enough to justify losing a prompt-cache prefix.
/// Which older tool observations may be reduced when a route fills up, and how.
/// Only reads are listed: a write receipt, an approval and an error stay exact.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ReadCompaction {
    /// Free text/log output: keep the head and the tail.
    Plain,
    /// JSON observations (browser snapshots, GitHub payloads): keep every
    /// identifier and shorten long prose instead of cutting the document.
    Structured,
}

fn compactable_read(tool: &str) -> Option<ReadCompaction> {
    match tool {
        "workspace_read" | "workspace_read_range" | "workspace_list" | "file_read"
        | "file_list" | "web_search" | "http_fetch" => Some(ReadCompaction::Plain),
        // A browser snapshot's element indices and a GitHub payload's paths,
        // SHAs and numbers are what a later action needs: they survive.
        "browser_control" | "github_api" | "github_file_read" | "github_repositories" => {
            Some(ReadCompaction::Structured)
        }
        _ => None,
    }
}

/// Per-tool length a single JSON string may keep before it is shortened.
fn structured_string_limit(tool: &str) -> usize {
    match tool {
        "browser_control" => 160,
        _ => 400,
    }
}

fn truncate_chars(text: &str, limit: usize) -> String {
    let total = text.chars().count();
    if total <= limit { return text.to_owned(); }
    let kept: String = text.chars().take(limit).collect();
    format!("{kept}…[{total} chars]")
}

/// Shorten long string values while keeping every key, number, boolean and
/// array element. A string that itself holds JSON (`github_api.body`) becomes
/// that structure, so identifiers in a nested GitHub payload stay readable
/// instead of being escaped behind a blind cut.
fn shrink_json_strings(value: &mut Value, limit: usize, depth: usize) {
    let taken = std::mem::take(value);
    *value = shrink_json_value(taken, limit, depth);
}

fn shrink_json_value(value: Value, limit: usize, depth: usize) -> Value {
    match value {
        Value::String(text) => {
            if text.chars().count() <= limit { return Value::String(text); }
            if depth < 3 {
                if let Ok(nested) = serde_json::from_str::<Value>(&text) {
                    if nested.is_object() || nested.is_array() {
                        return shrink_json_value(nested, limit, depth + 1);
                    }
                }
            }
            Value::String(truncate_chars(&text, limit))
        }
        Value::Array(items) => Value::Array(
            items.into_iter().map(|item| shrink_json_value(item, limit, depth)).collect(),
        ),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, item)| (key, shrink_json_value(item, limit, depth)))
                .collect(),
        ),
        other => other,
    }
}

fn structured_compaction(
    tool: &str, call_id: &str, content: &str,
) -> Option<String> {
    let mut value: Value = serde_json::from_str(content).ok()?;
    shrink_json_strings(&mut value, structured_string_limit(tool), 0);
    Some(format!(
        "[Older {tool} result compacted, call={call_id}, original_chars={}. \
         Element indices, paths, SHAs and other identifiers are preserved; \
         long text values are shortened. The full observation remains in \
         durable execution history.]\n{value}",
        content.chars().count(),
    ))
}

fn plain_compaction(tool: &str, call_id: &str, content: &str) -> String {
    let begin: String = content.chars().take(240).collect();
    let end: String = content.chars().rev().take(120).collect::<Vec<_>>()
        .into_iter().rev().collect();
    format!(
        "[Older {tool} result compacted, call={call_id}, original_chars={}. \
         Original observation remains in durable execution history; \
         re-read if exact bytes are needed.]\n{begin}\n…\n{end}",
        content.chars().count(),
    )
}

/// Tool-result candidates for read compaction, newest first. The most recent
/// three tool results stay verbatim so the current task still has them.
pub(super) fn read_compaction_candidates(messages: &[Value]) -> Vec<(usize, String, usize)> {
    // IDs are only unique within their assistant tool batch. Providers may
    // reuse an ID in a later turn: never reclassify an older WRITE as a READ.
    let mut pending = std::collections::HashMap::<String, String>::new();
    let mut names_by_result = std::collections::HashMap::<usize, String>::new();
    for (index, message) in messages.iter().enumerate() {
        match message["role"].as_str() {
            Some("assistant") => {
                pending.clear();
                for call in message["tool_calls"].as_array().into_iter().flatten() {
                    if let (Some(id), Some(name)) = (call["id"].as_str(),
                        call["function"]["name"].as_str().or_else(|| call["name"].as_str())) {
                        pending.insert(id.to_owned(), name.to_owned());
                    }
                }
            }
            Some("tool") => {
                if let Some(id) = message["tool_call_id"].as_str() {
                    if let Some(name) = pending.remove(id) {
                        names_by_result.insert(index, name);
                    }
                }
            }
            Some("user") => pending.clear(),
            _ => {}
        }
    }
    let mut recent = 0usize;
    let mut candidates = Vec::<(usize, String, usize)>::new();
    for (index, message) in messages.iter().enumerate().rev() {
        if message["role"] != "tool" { continue; }
        recent += 1;
        if recent <= 3 { continue; }
        let Some(id) = message["tool_call_id"].as_str() else { continue; };
        let Some(tool) = names_by_result.get(&index) else { continue; };
        let Some(compaction) = compactable_read(tool) else { continue; };
        let Some(content) = message["content"].as_str() else { continue; };
        let size = escaped_content_chars(content);
        if size < 2400 || content.starts_with("Error:")
            || serde_json::from_str::<Value>(content).ok().is_some_and(|value|
                value.get("error").is_some() || value.get("ok") == Some(&json!(false))) {
            continue;
        }
        let compact = match compaction {
            ReadCompaction::Structured => structured_compaction(tool, id, content)
                .unwrap_or_else(|| plain_compaction(tool, id, content)),
            ReadCompaction::Plain => plain_compaction(tool, id, content),
        };
        let saving = size.saturating_sub(escaped_content_chars(&compact));
        if saving > 1000 { candidates.push((index, compact, saving)); }
    }
    candidates
}

/// Keep a long private conversation's tool output inside a comfortable working
/// set even when the model window is huge. Older read observations are
/// compacted once, oldest first, while the newest three stay verbatim. The
/// compacted text is deterministic, so once a message is compacted it stays
/// that way and the provider prefix up to that message remains reusable.
/// Only the provider-facing copy changes; durable messages stay exact.
pub(crate) fn compact_old_reads_to(messages: &mut [Value], target_chars: usize) -> usize {
    let mut total = messages.iter()
        .filter(|row| row["role"] == "tool")
        .filter_map(|row| row["content"].as_str())
        .map(escaped_content_chars)
        .sum::<usize>();
    if total <= target_chars { return 0; }
    let mut candidates = read_compaction_candidates(messages);
    candidates.reverse();
    let mut cleared = 0usize;
    for (index, compact, saving) in candidates {
        if total <= target_chars { break; }
        messages[index]["content"] = json!(compact);
        total = total.saturating_sub(saving);
        cleared = cleared.saturating_add(saving);
    }
    cleared
}

