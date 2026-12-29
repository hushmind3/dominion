//! Bounded SSE framing and optional text tool-call protocol for compatible local models.
use serde_json::{json, Value};

pub(super) async fn tool_manual(state: &crate::state::AppState, native: &[Value], query: &str) -> String {
    let mut manual = crate::engine::chat::harness_prompts::effective(state,"compat.tool_header");
    let lower = query.to_lowercase();
    let mut ranked = native.to_vec();
    ranked.sort_by_key(|definition| {
        let name = definition["function"]["name"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let mut score = 10u8;
        if (name.contains("workspace") || name.contains("file"))
            && ["파일", "폴더", "저장", "읽", "작성", "만들", "수정", "삭제"]
                .iter()
                .any(|term| lower.contains(term))
        {
            score += 10;
        }
        if (name.contains("shell") || name.contains("terminal"))
            && ["실행", "명령", "빌드", "테스트", "설치"]
                .iter()
                .any(|term| lower.contains(term))
        {
            score += 12;
        }
        if (name.contains("web") || name.contains("http"))
            && ["검색", "웹", "http", "url", "찾아"]
                .iter()
                .any(|term| lower.contains(term))
        {
            score += 10;
        }
        if (name.contains("memory") || name.contains("skill"))
            && ["기억", "메모리", "스킬", "학습"]
                .iter()
                .any(|term| lower.contains(term))
        {
            score += 10;
        }
        std::cmp::Reverse(score)
    });
    let mut seen = std::collections::HashSet::new();
    for definition in ranked.iter().take(10) {
        let function = &definition["function"];
        let name = function
            .get("name")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        if name.is_empty() || !seen.insert(name.to_string()) {
            continue;
        }
        manual.push_str(&format!(
            "\n- {}: {}\n  arguments: {}",
            name,
            function
                .get("description")
                .and_then(|value| value.as_str())
                .unwrap_or(""),
            function.get("parameters").cloned().unwrap_or(json!({}))
        ));
    }
    manual.push('\n');
    manual.push_str(&crate::engine::chat::harness_prompts::effective(state,"compat.tool_example"));
    manual
}

// Parses text-based tool calls used by small models and `toolMode: compat`.

/// A text-protocol tool request separated from the answer it arrived in.
/// `cleaned` never contains a protocol block, so a request that cannot be
/// executed is never shown to the owner as raw JSON.
#[derive(Debug, Default)]
pub struct TextToolCalls {
    pub cleaned: String,
    /// Calls whose tool was offered for this round and may be executed.
    pub executable: Vec<(String, String)>,
    /// Tools the model asked for but this round did not offer (deduplicated).
    pub unoffered: Vec<String>,
}

/// Splits text-protocol calls into executable and refused requests while
/// removing every protocol block from the visible answer. Native tool modes
/// are covered too: a relayed or smaller model can emit the text form even
/// when native calls are configured, and its JSON must not reach the screen.
/// `explicit_only` keeps an ordinary answer's fenced or bare JSON out of the
/// tool path while still honoring an explicit `<tool_call>`/DSML block.
pub fn split_text_tool_calls(
    content: &str,
    known: &std::collections::HashSet<String>,
    explicit_only: bool,
) -> TextToolCalls {
    if explicit_only && !content.contains("<tool_call>") && !content.contains("invoke name=\"") {
        return TextToolCalls { cleaned: content.trim().to_string(), ..TextToolCalls::default() };
    }
    let (requested, _) = parse_text_tool_calls(content);
    let (executable, cleaned) = parse_text_tool_calls_known(content, known);
    let mut unoffered: Vec<String> = Vec::new();
    for (name, _) in requested {
        if !known.contains(&name) && !unoffered.contains(&name) {
            unoffered.push(name);
        }
    }
    TextToolCalls { cleaned, executable, unoffered }
}

pub fn parse_text_tool_calls(content: &str) -> (Vec<(String, String)>, String) {
    parse_text_tool_calls_known(content, &std::collections::HashSet::new())
}

pub fn parse_text_tool_calls_known(
    content: &str,
    known: &std::collections::HashSet<String>,
) -> (Vec<(String, String)>, String) {
    let mut calls = Vec::new();
    let mut cleaned = content.to_string();

    // Some models emit a DSML-style block instead of native function calls.
    // Parse it when possible, and always remove the block so a failed call is
    // never shown to the owner as a successful answer.
    let (dsml_calls, dsml_cleaned) = parse_dsml_tool_calls(&cleaned, known);
    if !dsml_calls.is_empty() {
        return (dsml_calls, dsml_cleaned);
    }
    if dsml_cleaned != cleaned {
        cleaned = dsml_cleaned;
    }

    // A small model often forgets the closing tag. Parse the remainder too.
    if let Some(start) = cleaned.find("<tool_call>") {
        if !cleaned[start..].contains("</tool_call>") {
            let body = cleaned[start + "<tool_call>".len()..].to_string();
            if let Some(call) = parse_tool_block(&body, known) {
                calls.push(call);
                cleaned.replace_range(start.., "");
            }
        }
    }

    while let Some(start) = cleaned.find("<tool_call>") {
        let Some(end) = cleaned[start..].find("</tool_call>") else {
            break;
        };
        let end = start + end + "</tool_call>".len();
        let block = cleaned[start + "<tool_call>".len()..end - "</tool_call>".len()].to_string();
        if let Some(call) = parse_tool_block(&block, known) {
            calls.push(call);
            cleaned.replace_range(start..end, "");
        } else {
            cleaned.replace_range(start..end, "");
        }
    }

    // ```json {"tool": ...} ``` fences
    if calls.is_empty() {
        let mut rest = String::new();
        let mut cursor = 0;
        while let Some(open) = cleaned[cursor..].find("```") {
            let open = cursor + open;
            let after = open + 3;
            let Some(close) = cleaned[after..].find("```") else {
                break;
            };
            let close = after + close;
            let body = &cleaned[after..close];
            let body = body.trim_start_matches(|ch| {
                ch == 'j' || ch == 's' || ch == 'o' || ch == 'n' || ch == '\n'
            });
            if let Some(call) = parse_tool_json_known(body, known) {
                calls.push(call);
                rest.push_str(&cleaned[cursor..open]);
                cursor = close + 3;
            } else {
                rest.push_str(&cleaned[cursor..close + 3]);
                cursor = close + 3;
            }
        }
        rest.push_str(&cleaned[cursor..]);
        if !calls.is_empty() {
            cleaned = rest;
        }
    }
    // Bare JSON objects are common with 4B models. Scan balanced objects and
    // only accept shapes that look like a known tool call.
    if calls.is_empty() {
        let mut removals = Vec::new();
        for (start, end) in json_objects(&cleaned) {
            let body = &cleaned[start..=end];
            if let Some(call) = parse_tool_json_known(body, known) {
                calls.push(call);
                removals.push((start, end));
            }
        }
        for (start, end) in removals.into_iter().rev() {
            cleaned.replace_range(start..=end, "");
        }
    }

    (calls, cleaned.trim().to_string())
}

fn json_objects(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'{' {
            index += 1;
            continue;
        }
        let start = index;
        let mut depth = 0i32;
        let mut in_string = false;
        let mut escaped = false;
        let mut end = None;
        while index < bytes.len() {
            let ch = bytes[index];
            if in_string {
                if escaped {
                    escaped = false;
                } else if ch == b'\\' {
                    escaped = true;
                } else if ch == b'"' {
                    in_string = false;
                }
            } else if ch == b'"' {
                in_string = true;
            } else if ch == b'{' {
                depth += 1;
            } else if ch == b'}' {
                depth -= 1;
                if depth == 0 {
                    end = Some(index);
                    break;
                }
            }
            index += 1;
        }
        if let Some(end) = end {
            out.push((start, end));
            index = end + 1;
        } else {
            index = start + 1;
        }
    }
    out
}

fn parse_tool_json_known(
    text: &str,
    known: &std::collections::HashSet<String>,
) -> Option<(String, String)> {
    let value: Value = serde_json::from_str(text.trim()).ok()?;
    parse_tool_value(&value, known)
}

/// Tolerant parser for one `<tool_call>` body: accepts a fenced JSON block,
/// wrapper tokens, or a JSON object surrounded by short prose. Returns None
/// when no real tool-call shape is present so the block is not executed.
fn parse_tool_block(text: &str, known: &std::collections::HashSet<String>) -> Option<(String, String)> {
    let trimmed = text.trim()
        .trim_start_matches("<|tool_call|>").trim_end_matches("<|tool_call|>")
        .trim();
    let trimmed = trimmed.strip_prefix("```json").or_else(|| trimmed.strip_prefix("```")).unwrap_or(trimmed);
    let trimmed = trimmed.strip_suffix("```").unwrap_or(trimmed).trim();
    if let Some(call) = parse_tool_json_known(trimmed, known) {
        return Some(call);
    }
    for (start, end) in json_objects(trimmed) {
        if let Some(call) = parse_tool_json_known(&trimmed[start..=end], known) {
            return Some(call);
        }
    }
    None
}

fn parse_tool_value(
    value: &Value,
    known: &std::collections::HashSet<String>,
) -> Option<(String, String)> {
    let function = value.get("function").unwrap_or(&Value::Null);
    let name = ["name", "tool", "tool_name", "action"]
        .iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .or_else(|| function.get("name").and_then(Value::as_str))?
        .to_string();
    if !known.is_empty() && !known.contains(&name) {
        return None;
    }
    let raw = value
        .get("arguments")
        .or_else(|| value.get("args"))
        .or_else(|| value.get("parameters"))
        .or_else(|| value.get("input"))
        .or_else(|| function.get("arguments"));
    let arguments = match raw {
        Some(Value::Null) => json!({}),
        Some(Value::String(text)) => serde_json::from_str::<Value>(text)
            .ok().filter(Value::is_object)
            .unwrap_or_else(|| json!({ "value": text })),
        Some(value) => value.clone(),
        None => {
            let mut map = serde_json::Map::new();
            for (key, value) in value.as_object()? {
                if !["name", "tool", "tool_name", "action", "function"].contains(&key.as_str()) {
                    map.insert(key.clone(), value.clone());
                }
            }
            Value::Object(map)
        }
    };
    arguments
        .is_object()
        .then(|| (name, arguments.to_string()))
}

fn canonical_dsml_tool(name: &str, known: &std::collections::HashSet<String>) -> Option<String> {
    let lower = name.trim().to_lowercase();
    let canonical = match lower.as_str() {
        "bash" | "shell" | "sh" | "terminal" => "shell_exec",
        "read" | "read_file" | "cat" => "workspace_read",
        "write" | "write_file" => "workspace_write",
        "list" | "ls" | "list_files" => "workspace_list",
        "search" | "grep" => "shell_exec",
        _ => lower.as_str(),
    };
    if known.is_empty() || known.contains(canonical) {
        Some(canonical.to_string())
    } else {
        None
    }
}

fn dsml_block_bounds(content: &str) -> Option<(usize, usize)> {
    let invoke = content.find("invoke name=\"")?;
    let start = content[..invoke].rfind('<').unwrap_or(invoke);
    let end = content
        .rfind("calls>")
        .map(|position| position + "calls>".len())
        .or_else(|| {
            content
                .rfind("invoke>")
                .map(|position| position + "invoke>".len())
        })?;
    (end > start).then_some((start, end))
}

/// Parses the DSML-style call block some models emit instead of a native
/// function call. Unknown tools are stripped but not executed.
fn parse_dsml_tool_calls(
    content: &str,
    known: &std::collections::HashSet<String>,
) -> (Vec<(String, String)>, String) {
    let Some((start, end)) = dsml_block_bounds(content) else {
        return (Vec::new(), content.to_string());
    };
    let block = &content[start..end];
    let mut calls = Vec::new();
    let mut cursor = 0;
    while let Some(relative) = block[cursor..].find("invoke name=\"") {
        let name_start = cursor + relative + "invoke name=\"".len();
        let Some(name_end_relative) = block[name_start..].find('"') else {
            break;
        };
        let name_end = name_start + name_end_relative;
        let name = &block[name_start..name_end];
        let after_name = name_end + 1;
        let invoke_end = block[after_name..]
            .find("invoke>")
            .map(|position| after_name + position + "invoke>".len())
            .unwrap_or(block.len());
        let invoke = &block[after_name..invoke_end];
        let mut arguments = serde_json::Map::new();
        let mut parameter_cursor = 0;
        while let Some(relative) = invoke[parameter_cursor..].find("parameter name=\"") {
            let parameter_start =
                parameter_cursor + relative + "parameter name=\"".len();
            let Some(parameter_end_relative) = invoke[parameter_start..].find('"') else {
                break;
            };
            let parameter_end = parameter_start + parameter_end_relative;
            let key = &invoke[parameter_start..parameter_end];
            let Some(gt_relative) = invoke[parameter_end..].find('>') else {
                break;
            };
            let value_start = parameter_end + gt_relative + 1;
            let value_end = invoke[value_start..]
                .find("parameter>")
                .map(|position| value_start + position)
                .unwrap_or(invoke.len());
            arguments.insert(
                key.to_string(),
                json!(invoke[value_start..value_end].trim()),
            );
            parameter_cursor = (value_end + "parameter>".len()).min(invoke.len());
        }
        if let Some(canonical) = canonical_dsml_tool(name, known) {
            calls.push((canonical, Value::Object(arguments).to_string()));
        }
        cursor = invoke_end;
    }
    let mut cleaned = content.to_string();
    cleaned.replace_range(start..end, "");
    (calls, cleaned.trim().to_string())
}

#[derive(Default)]
pub(super) struct SseBuffer(Vec<u8>);

impl SseBuffer {
    pub(super) fn push(&mut self, bytes: &[u8]) -> Result<(), String> {
        if self.0.len() + bytes.len() > 2_000_000 {
            return Err("SSE 이벤트 크기 제한을 초과했습니다.".into());
        }
        self.0.extend_from_slice(bytes);
        Ok(())
    }

    pub(super) fn pop(&mut self) -> Result<Option<String>, String> {
        let lf = self
            .0
            .windows(2)
            .position(|part| part == b"\n\n")
            .map(|index| (index, 2));
        let crlf = self
            .0
            .windows(4)
            .position(|part| part == b"\r\n\r\n")
            .map(|index| (index, 4));
        let Some((index, size)) = [lf, crlf].into_iter().flatten().min_by_key(|part| part.0) else {
            return Ok(None);
        };
        let bytes: Vec<u8> = self.0.drain(..index + size).collect();
        String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| "모델 스트림에 잘못된 UTF-8이 있습니다.".into())
    }
}
