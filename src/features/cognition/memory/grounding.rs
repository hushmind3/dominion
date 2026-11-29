//! grounding — memory boundary with independently replaceable behavior.
use super::*;

pub fn tool_message_succeeded(store: &Store, scope: &MemoryScope, message: &Value) -> bool {
    let Some(call_id) = message["tool_call_id"].as_str() else {
        return false;
    };
    if message["role"] != "tool" {
        return false;
    }
    let payload_ok = serde_json::from_str::<Value>(message["content"].as_str().unwrap_or(""))
        .ok()
        .is_some_and(|value| {
            value.get("error").is_none()
                && value["ok"].as_bool() != Some(false)
                && value["isError"].as_bool() != Some(true)
                && value["code"].as_i64().unwrap_or(0) == 0
                && value
                    .get("exitCode")
                    .is_none_or(|code| code.as_i64() == Some(0))
                && value["status"].as_u64().is_none_or(|status| status < 400)
        });
    payload_ok
        && store.all("execution_operation").iter().any(|operation| {
            operation["callId"].as_str() == Some(call_id)
                && operation["status"] == "completed"
                && operation["runId"]
                    .as_str()
                    .and_then(|id| store.get("execution", id))
                    .is_some_and(|execution| execution["sessionId"] == scope.session_id)
        })
}

/// Save only grounded records inside a boundary chosen by the engine. A model
/// cannot move its own memories into a shared/global/other-agent namespace.
pub(crate) fn source_time_rfc3339(value: &str) -> Option<String> {
    if let Ok(timestamp) = chrono::DateTime::parse_from_rfc3339(value) {
        return Some(timestamp.to_utc().to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
    }
    chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S")
        .ok()
        .map(|timestamp| timestamp.and_utc().to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

pub fn save_grounded(
    store: &Store,
    scope: &MemoryScope,
    text: &str,
    kind: &str,
    importance: f64,
    key: Option<&str>,
    source: &str,
    source_message_ids: &[String],
    evidence_quote: &str,
) -> Result<Value, String> {
    if store
        .get("session", &scope.session_id)
        .is_some_and(|session| session["channelContext"]["authorIsBot"].as_bool() == Some(true))
    {
        return Err("봇 발언은 사용자 장기기억의 근거로 저장하지 않습니다.".into());
    }
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 1600 {
        return Err("기억은 1~1600자여야 합니다.".into());
    }
    if !matches!(
        kind,
        "fact" | "preference" | "decision" | "procedure" | "lesson"
    ) {
        return Err("지원하지 않는 기억 유형입니다.".into());
    }
    if source_message_ids.is_empty() || evidence_quote.trim().chars().count() < 4 {
        return Err("기억에 원문 근거가 필요합니다.".into());
    }
    if evidence_quote.chars().count() > 1600
        || contains_secret(text)
        || contains_secret(evidence_quote)
    {
        return Err("민감한 값 또는 지나치게 긴 근거는 장기기억에 저장할 수 없습니다.".into());
    }
    // This routine is also called by memory_store, so source verification is
    // enforced here rather than relying solely on the learner's prompt.
    let messages = store.messages(&scope.session_id);
    let is_room = store
        .get("session", &scope.session_id)
        .is_some_and(|session| {
            session["roomId"].is_string() && !session["channelContext"]["transport"].is_string()
        });
    let evidence: Vec<_> = source_message_ids
        .iter()
        .filter_map(|id| {
            messages
                .iter()
                .find(|message| message["id"].as_str() == Some(id))
        })
        .collect();
    if evidence.len() != source_message_ids.len()
        || evidence.iter().any(|message| {
            !matches!(message["role"].as_str(), Some("user" | "tool"))
                || is_room
                    && message["role"] == "user"
                    && message["metadata"]["authorKind"] != "owner"
                || message["agent_id"]
                    .as_str()
                    .is_some_and(|agent| Some(agent) != scope.agent_id.as_deref())
        })
        || !evidence.iter().any(|message| {
            let role = message["role"].as_str().unwrap_or("");
            if role == "user" {
                message["content"]
                    .as_str()
                    .unwrap_or("")
                    .contains(evidence_quote)
            } else if role == "tool" && matches!(kind, "procedure" | "lesson" | "fact") {
                let content = message["content"].as_str().unwrap_or("");
                content.contains(evidence_quote) && tool_message_succeeded(store, scope, message)
            } else {
                false
            }
        })
    {
        return Err("사용자 발언 또는 성공한 도구 결과의 정확한 인용이 필요합니다.".into());
    }
    // A quote establishes its origin, not the truth of a model's paraphrase.
    // Canonical text therefore stays verbatim; the proposed summary is dropped
    // and never injected as established memory evidence.
    let canonical = evidence_quote.trim();
    let source_author_key = evidence
        .iter()
        .find(|message| message["role"] == "user")
        .and_then(|message| {
            let origin = &message["metadata"]["origin"];
            origin["authorId"]
                .as_str()
                .map(|id| format!("{}:{id}", origin["kind"].as_str().unwrap_or("external")))
        })
        .unwrap_or_else(|| "owner".into());
    let normalized = normalize(canonical);
    let normalized_key = key.map(normalize).filter(|key| !key.is_empty());
    let existing = store
        .all("memory")
        .into_iter()
        .filter(|memory| {
            memory["partitionKey"].as_str() == Some(scope.partition_key.as_str())
                && memory["agentId"].as_str().unwrap_or("default") == scope.owner()
                && memory["scope"].as_str() != Some("session")
                && memory["sourceAuthorKey"].as_str().unwrap_or("owner") == source_author_key
                && memory["status"].as_str() != Some("superseded")
        })
        .collect::<Vec<_>>();
    if let Some(memory) = existing
        .iter()
        .find(|memory| normalize(memory["text"].as_str().unwrap_or("")) == normalized)
    {
        return Ok(memory.clone());
    }
    let id = format!(
        "memory-{}",
        stable_id(&[
            &scope.partition_key,
            scope.owner(),
            &source_author_key,
            &normalized
        ])
    );
    let learned_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, true);
    let valid_from = evidence.iter()
        .find(|message| message["content"].as_str().unwrap_or("").contains(evidence_quote))
        .and_then(|message| message["created_at"].as_str())
        .and_then(source_time_rfc3339)
        .unwrap_or_else(|| learned_at.clone())
        .to_string();
    let saved = json!({
                "id": id, "text": canonical, "type": kind, "importance": importance.clamp(0.0,1.0),
                "revision": stable_id(&[&id, &canonical, kind, "agent", "active"]),
                "scope": "agent", "agentId": scope.agent_id, "partitionKey": scope.partition_key,
                "sessionId": scope.session_id, "source": source, "status": "active",
                "key": normalized_key, "sourceMessageIds": source_message_ids,
                "evidenceQuote": evidence_quote, "createdAt": learned_at,
                "learnedAt": learned_at, "validFrom": valid_from,
                "sourceRole": evidence.iter().find(|message| message["content"].as_str().unwrap_or("").contains(evidence_quote))
                    .and_then(|message|message["role"].as_str()),
                "verification": "source_quote","sourceAuthors":evidence.iter().filter_map(|message|message["metadata"].get("origin").filter(|origin|origin.is_object())).collect::<Vec<_>>(),
                "sourceAuthorKey":source_author_key,
            });
    let mut superseded = Vec::new();
    let mut transitions = Vec::new();
    if let Some(key) = normalized_key {
        for mut previous in existing {
            if previous["key"].as_str() == Some(&key) && previous["id"] != saved["id"] {
                let before = previous.clone();
                previous["status"] = json!("superseded");
                previous["supersededBy"] = saved["id"].clone();
                previous["validUntil"] = json!(valid_from);
                previous["supersededAt"] = json!(learned_at);
                previous["changeSourceMessageIds"] = json!(source_message_ids);
                previous["changeEvidenceQuote"] = json!(evidence_quote);
                let revision = content_revision(&previous);
                previous["revision"] = json!(revision);
                transitions.push(json!({"id":format!("memory-transition-{}",stable_id(&[
                    previous["id"].as_str().unwrap_or(""),saved["id"].as_str().unwrap_or(""),&learned_at,"superseded"])),
                    "partitionKey":scope.partition_key,"agentId":scope.owner(),"key":key,
                    "fromMemoryId":before["id"],"toMemoryId":saved["id"],"occurredAt":learned_at,
                    "kind":"superseded","sourceMessageIds":source_message_ids,"evidenceQuote":evidence_quote,
                    "before":before,"after":saved}));
                superseded.push(previous);
            }
        }
    }
    store.transition_memory(&saved,&superseded,&transitions)
        .map_err(|_| "기억과 변경 이력을 함께 저장하지 못했습니다.")?;
    Ok(saved)
}
