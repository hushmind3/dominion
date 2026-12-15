//! Stream plumbing shared by every provider adapter (Anthropic, Codex HTTP,
//! OpenAI-compatible) and, for delta handling, the Codex WebSocket transport.
//! Adapters keep only their wire parsing; cancellation, SSE framing, HTTP
//! error wording, first-delta timing, size limits and usage recording live
//! here exactly once so a fix cannot land on one provider and miss another.
use super::*;

/// The one cancellation message every transport surfaces. The retry policy
/// matches on provider errors, so this wording must not drift per adapter.
pub(in crate::engine::chat) const CANCELLED_MESSAGE: &str = "실행이 중단되었습니다.";

/// Response content+reasoning (+tool arguments where the adapter counts
/// them) ceiling, checked after every network chunk.
const MAX_RESPONSE_BYTES: usize = 2_000_000;

pub(in crate::engine::chat) fn ensure_not_cancelled(state: &AppState, session_id: &str) -> Result<(), String> {
    if state.is_cancelled(session_id) {
        return Err(CANCELLED_MESSAGE.into());
    }
    Ok(())
}

/// The generic provider HTTP failure wording. Adapters run their own
/// status-specific handling first (auth expiry, rate limits, overload) and
/// fall through to this for everything else. The body is capped by
/// characters, not bytes, so a Korean error page is never split mid-char.
pub(in crate::engine::chat) fn http_call_error(name: &str, status: reqwest::StatusCode, body: &str) -> String {
    format!(
        "{name} 호출 실패 (HTTP {status}): {}",
        body.chars().take(600).collect::<String>()
    )
}

/// Audit record for a context edit prepared before sending. `wire` names the
/// adapter's format; a zero reclaim records nothing.
pub(in crate::engine::chat) fn audit_context_edit(
    state: &AppState,
    session_id: &str,
    provider: &ProviderRef,
    wire: &str,
    reclaimed: usize,
) {
    if reclaimed > 0 {
        state.store.audit("chat.context_edit_prepared", json!({
            "sessionId":session_id,"providerId":provider.id,"model":provider.model,
            "wire":wire,"removedJsonCharsEstimate":reclaimed,
            "billedTokenSavings":Value::Null
        }));
    }
}

/// Serialized tool-schema size used for context fitting on every adapter.
pub(in crate::engine::chat) fn tool_schema_chars(tools: &[Value]) -> usize {
    tools.iter().map(|tool| tool.to_string().chars().count()).sum()
}

pub(in crate::engine::chat) fn mark_first_delta(completion: &mut Completion, started: std::time::Instant) {
    if completion.first_delta_ms.is_none() {
        completion.first_delta_ms = Some(started.elapsed().as_millis() as u64);
    }
}

/// Append a visible text delta and publish it. Returns whether anything was
/// emitted, so transports that must not replay partial output (Codex WS) can
/// latch their output-started flag. Empty deltas emit nothing.
pub(in crate::engine::chat) fn push_text_delta(
    completion: &mut Completion,
    tx: &UnboundedSender<Value>,
    started: std::time::Instant,
    delta: &str,
) -> bool {
    if delta.is_empty() {
        return false;
    }
    mark_first_delta(completion, started);
    completion.content.push_str(delta);
    let _ = tx.send(json!({"type":"text","text":delta}));
    true
}

/// Reasoning counterpart of [`push_text_delta`]; same emission contract.
pub(in crate::engine::chat) fn push_reasoning_delta(
    completion: &mut Completion,
    tx: &UnboundedSender<Value>,
    started: std::time::Instant,
    delta: &str,
) -> bool {
    if delta.is_empty() {
        return false;
    }
    mark_first_delta(completion, started);
    completion.reasoning.push_str(delta);
    let _ = tx.send(json!({"type":"reasoning","text":delta}));
    true
}

/// Flush text held back for a possible split `<tool_call>` tag, unless it is
/// a dangling tag prefix or inside a text tool call.
pub(in crate::engine::chat) fn flush_pending_text(tx: &UnboundedSender<Value>, pending: &str, in_tool: bool) {
    if !in_tool && !pending.is_empty() && !TEXT_TOOL_OPEN.starts_with(pending) {
        let _ = tx.send(json!({"type": "text", "text": pending}));
    }
}

pub(in crate::engine::chat) fn ensure_response_within_limit(
    completion: &Completion,
    tool_argument_bytes: usize,
) -> Result<(), String> {
    if completion.content.len() + completion.reasoning.len() + tool_argument_bytes
        > MAX_RESPONSE_BYTES
    {
        return Err("모델 응답 크기 제한을 초과했습니다.".into());
    }
    Ok(())
}

/// Record one chat call's usage from the settled completion. Cache creation
/// is Anthropic-only telemetry; other adapters pass `None` rather than a
/// fabricated zero.
pub(in crate::engine::chat) fn record_chat_usage(
    state: &AppState,
    provider: &ProviderRef,
    session_id: &str,
    completion: &Completion,
    cache_creation_tokens: Option<u64>,
) {
    record_chat_usage_tokens(
        state,
        provider,
        session_id,
        provider.local,
        completion.prompt_tokens,
        completion.completion_tokens,
        completion.usage,
        completion.cached_prompt_tokens,
        cache_creation_tokens,
        !completion.usage_exact,
    );
}

/// Token-explicit form for adapters whose recorded totals can differ from
/// the returned completion (compat settles paid usage before rejecting an
/// unterminated stream; the CLI adapter is never a local route).
#[allow(clippy::too_many_arguments)]
pub(in crate::engine::chat) fn record_chat_usage_tokens(
    state: &AppState,
    provider: &ProviderRef,
    session_id: &str,
    local: bool,
    prompt_tokens: u64,
    completion_tokens: u64,
    total_tokens: u64,
    cached_prompt_tokens: Option<u64>,
    cache_creation_tokens: Option<u64>,
    estimated: bool,
) {
    crate::engine::gateway::record_usage_tokens_with_cache(
        state,
        &provider.id,
        &provider.model,
        local,
        "chat",
        Some(session_id),
        prompt_tokens,
        completion_tokens,
        total_tokens,
        cached_prompt_tokens,
        cache_creation_tokens,
        estimated,
    );
}

/// What an adapter's payload handler asks the driver to do next. `Break`
/// stops reading immediately, skipping the chunk-end step for that chunk —
/// the same point where the hand-written loops used `break 'stream`.
pub(in crate::engine::chat) enum SseFlow {
    Continue,
    Break,
}

/// One driver step: a complete SSE `data:` payload, or the end of a network
/// chunk (where adapters enforce the response size limit).
pub(in crate::engine::chat) enum SseStep<'a> {
    Payload(&'a str),
    ChunkEnd,
}

/// Joins the `data:` lines of one SSE block; other fields (`event:`, `id:`)
/// are framing the adapters never read.
fn sse_data_payload(block: &str) -> String {
    block
        .lines()
        .filter(|line| line.starts_with("data:"))
        .map(|line| line[5..].trim_start())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The shared SSE read loop: cancellation is checked before each chunk is
/// touched, chunk/buffer errors keep their wording, and payloads are handed
/// to the adapter in arrival order. Termination meaning (`[DONE]`, terminal
/// event types, malformed JSON) stays with the adapter, because the three
/// wires genuinely disagree on it.
pub(in crate::engine::chat) async fn drive_sse_stream<F>(
    state: &AppState,
    session_id: &str,
    response: reqwest::Response,
    mut on_step: F,
) -> Result<(), String>
where
    F: FnMut(SseStep<'_>) -> Result<SseFlow, String>,
{
    let mut buffer = SseBuffer::default();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        ensure_not_cancelled(state, session_id)?;
        let chunk = chunk.map_err(|error| format!("스트림 오류: {error}"))?;
        buffer.push(&chunk)?;
        while let Some(block) = buffer.pop()? {
            let payload = sse_data_payload(&block);
            if matches!(on_step(SseStep::Payload(&payload))?, SseFlow::Break) {
                return Ok(());
            }
        }
        if matches!(on_step(SseStep::ChunkEnd)?, SseFlow::Break) {
            return Ok(());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_call_error_keeps_wording_and_caps_body_by_characters() {
        let body = "가".repeat(700);
        let error = http_call_error("remote", reqwest::StatusCode::SERVICE_UNAVAILABLE, &body);
        assert_eq!(
            error,
            format!(
                "remote 호출 실패 (HTTP 503 Service Unavailable): {}",
                "가".repeat(600)
            )
        );
        // The retry policy keys off this exact shape.
        assert!(transient_provider_error(&error));
    }

    #[test]
    fn sse_data_payload_joins_only_data_lines() {
        assert_eq!(sse_data_payload("event: x\ndata: {\"a\":1}\n\n"), "{\"a\":1}");
        assert_eq!(sse_data_payload("data: one\ndata:two\nid: 3\n\n"), "one\ntwo");
        assert_eq!(sse_data_payload(": keepalive\n\n"), "");
    }

    #[test]
    fn response_limit_is_exclusive_and_counts_tool_arguments() {
        let mut completion = Completion::default();
        completion.content = "x".repeat(MAX_RESPONSE_BYTES);
        assert!(ensure_response_within_limit(&completion, 0).is_ok());
        assert!(ensure_response_within_limit(&completion, 1).is_err());
        completion.content.push('x');
        assert_eq!(
            ensure_response_within_limit(&completion, 0).unwrap_err(),
            "모델 응답 크기 제한을 초과했습니다."
        );
    }

    #[test]
    fn delta_helpers_skip_empty_and_publish_once() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut completion = Completion::default();
        let started = std::time::Instant::now();
        assert!(!push_text_delta(&mut completion, &tx, started, ""));
        assert!(!push_reasoning_delta(&mut completion, &tx, started, ""));
        assert!(completion.first_delta_ms.is_none());
        assert!(push_reasoning_delta(&mut completion, &tx, started, "생각"));
        assert!(push_text_delta(&mut completion, &tx, started, "답"));
        assert_eq!(completion.reasoning, "생각");
        assert_eq!(completion.content, "답");
        assert!(completion.first_delta_ms.is_some());
        assert_eq!(rx.try_recv().unwrap(), json!({"type":"reasoning","text":"생각"}));
        assert_eq!(rx.try_recv().unwrap(), json!({"type":"text","text":"답"}));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn flush_pending_text_holds_dangling_tag_prefixes() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        flush_pending_text(&tx, "<tool_", false);
        flush_pending_text(&tx, "숨김", true);
        flush_pending_text(&tx, "", false);
        assert!(rx.try_recv().is_err());
        flush_pending_text(&tx, "남은 글", false);
        assert_eq!(rx.try_recv().unwrap(), json!({"type":"text","text":"남은 글"}));
    }
}
