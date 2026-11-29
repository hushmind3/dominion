//! scope — memory boundary with independently replaceable behavior.
use super::*;

#[derive(Clone, Debug)]
pub struct MemoryScope {
    pub session_id: String,
    pub agent_id: Option<String>,
    pub partition_key: String,
}

impl MemoryScope {
    pub fn for_session(store: &Store, session_id: &str, agent_id: Option<&str>) -> Self {
        let session = store.get("session", session_id).unwrap_or(Value::Null);
        let context = &session["channelContext"];
        let partition_key = if let Some(transport) = context["transport"].as_str() {
            // Include the connection: two bots can see different private channels
            // even when a transport happens to reuse the same identifiers.
            let guild = context["guildId"].as_str().unwrap_or("");
            json!([
                transport,
                context["connectionId"].as_str().unwrap_or(""),
                guild,
                context["channelId"].as_str().unwrap_or(""),
                if guild.is_empty() {
                    context["userId"].as_str().unwrap_or("")
                } else {
                    ""
                },
            ])
            .to_string()
        } else if let Some(room_id) = session["roomId"].as_str() {
            json!(["room", room_id]).to_string()
        } else {
            "local".into()
        };
        Self {
            session_id: session_id.into(),
            // Caller supplies the effective actor. In particular, None is the
            // default actor in an old immutable snapshot, not the session's
            // potentially newer selected agent.
            agent_id: agent_id.map(str::to_string),
            partition_key,
        }
    }

    pub(crate) fn owner(&self) -> &str {
        self.agent_id.as_deref().unwrap_or("default")
    }
}

/// Checks lifecycle and expiry before matching an execution scope.
pub fn retrieval_eligible(record: &Value) -> bool {
    if matches!(
        record["status"].as_str(),
        Some("superseded" | "deleted" | "draft" | "archived")
    ) || record["enabled"].as_bool() == Some(false)
    {
        return false;
    }
    if let Some(expiry) = record["expiresAt"].as_str() {
        match chrono::DateTime::parse_from_rfc3339(expiry) {
            Ok(at) if at > chrono::Utc::now() => {}
            _ => return false,
        }
    }
    true
}

/// Legacy learned records stay in their original local session. Explicit
/// shared records can also be enabled for rooms or external channels.
pub fn visible(record: &Value, scope: &MemoryScope) -> bool {
    if !retrieval_eligible(record) {
        return false;
    }
    // A global lesson is intentionally shared across chat, rooms and channels.
    if record["scope"].as_str() == Some("global") {
        return true;
    }
    if let Some(partition) = record["partitionKey"].as_str() {
        if partition != scope.partition_key {
            return false;
        }
        let record_scope = record["scope"].as_str().unwrap_or("shared");
        if record_scope == "session" {
            return record["sessionId"].as_str() == Some(scope.session_id.as_str());
        }
        if matches!(record_scope, "shared" | "global") {
            return true;
        }
        return record["agentId"].as_str().unwrap_or("default") == scope.owner();
    }
    let origin = record["source"].as_str().unwrap_or("user");
    if matches!(origin, "learn" | "agent") {
        if record["sessionId"].as_str() != Some(scope.session_id.as_str()) {
            return false;
        }
        // Legacy records cannot establish which room participant or external
        // conversation produced them. They never gain shared-room visibility.
        if scope.partition_key != "local" {
            return false;
        }
        return record["agentId"].as_str() == scope.agent_id.as_deref();
    }
    if scope.partition_key != "local" {
        let is_room = serde_json::from_str::<Value>(&scope.partition_key)
            .ok()
            .is_some_and(|key| key[0] == "room");
        if is_room && record["shareWithRooms"].as_bool() != Some(true)
            || !is_room && record["shareWithChannels"].as_bool() != Some(true)
        {
            return false;
        }
    }
    match record["scope"].as_str().unwrap_or("shared") {
        "shared" | "global" => true,
        "session" => record["sessionId"].as_str() == Some(scope.session_id.as_str()),
        "agent" => {
            record["agentId"].as_str() == scope.agent_id.as_deref() && scope.agent_id.is_some()
        }
        id => scope.agent_id.as_deref() == Some(id),
    }
}

/// Personal recall follows the bot across owner-operated rooms and chats.
/// Partition-local records keep their provenance; they do not become global
/// instructions or another participant's memory. External channels still use
/// the explicit sharing policy rather than silently exporting conversations.
// Cross-room recall used to fetch the same target/source session and evidence
// separately for EVERY candidate memory. Cache the immutable documents for
// this retrieval only; no stale cache survives a turn or a correction.
#[derive(Default)]
pub(crate) struct RecallCache {
    sessions: HashMap<String, Option<Value>>,
    messages: HashMap<String, Option<Value>>,
}

impl RecallCache {
    fn session<'a>(&'a mut self, store: &Store, id: &str) -> Option<&'a Value> {
        self.sessions.entry(id.to_string())
            .or_insert_with(|| store.get("session", id)).as_ref()
    }

    pub(crate) fn message<'a>(&'a mut self, store: &Store, id: &str) -> Option<&'a Value> {
        self.messages.entry(id.to_string())
            .or_insert_with(|| store.message(id).or_else(||store.source_message(id))).as_ref()
    }
}

pub(crate) fn recallable(store: &Store, record: &Value, scope: &MemoryScope) -> bool {
    recallable_cached(store, record, scope, &mut RecallCache::default())
}

pub(crate) fn recallable_cached(
    store: &Store, record: &Value, scope: &MemoryScope, cache: &mut RecallCache,
) -> bool {
    if record["recordKind"] == "memory_document_chunk" {
        let Some(ids)=record["sourceAttachmentIds"].as_array() else{return false};
        return visible(record,scope) && !ids.is_empty() && ids.iter().all(|value| value.as_str().is_some_and(|id|
            store.get("attachment",id).is_some_and(|source| source["sessionId"]==record["sessionId"]
                && source["sha256"]==record["sourceSha256"] && store.attachment_source(id).is_some())));
    }
    if visible(record, scope) { return true; }
    if !retrieval_eligible(record) || record["scope"] != "agent"
        || scope.agent_id.as_deref().filter(|id| !id.is_empty()).is_none()
        || record["agentId"].as_str() != scope.agent_id.as_deref() {
        return false;
    }
    let Some(source_id) = record["sessionId"].as_str() else { return false };
    let (source_identity, source_is_room, source_is_remote) = {
        let Some(source) = cache.session(store, source_id) else { return false };
        (source["id"].as_str().unwrap_or("").to_string(),
         source["roomId"].is_string(),
         source["channelContext"]["transport"].is_string())
    };
    let target_is_remote = cache.session(store, &scope.session_id)
        .is_some_and(|target| target["channelContext"]["transport"].is_string());
    if source_is_remote || target_is_remote { return false; }

    // Only evidence-backed owner/tool memories cross room boundaries. Never
    // turn another bot's statement or an external message into owner evidence.
    let Some(ids) = record["sourceMessageIds"].as_array().filter(|ids| !ids.is_empty()) else {
        return false;
    };
    ids.iter().all(|value| value.as_str()
        .and_then(|id| cache.message(store, id))
        .is_some_and(|message| {
            message["session_id"] == source_identity
                && !message["metadata"]["origin"].is_object()
                && (message["role"] == "tool"
                    || message["role"] == "user"
                        && (!source_is_room || message["metadata"]["authorKind"] == "owner"))
        }))
}

/// Rank only from evidence that is present in Dominion's own message store.
/// A model-supplied source ID or confidence value never raises this tier.
pub(crate) fn native_lineage_tier(store: &Store, cache: &mut RecallCache, record: &Value) -> u8 {
    if record["counterexampleIds"].as_array().is_some_and(|ids| !ids.is_empty())
        || record["verificationStatus"] == "refuted"
    {
        return 0;
    }
    let Some(ids) = record["sourceMessageIds"].as_array()
        .filter(|ids| !ids.is_empty() && ids.len() <= 32) else {
        return if record["source"] == "user" { 1 } else { 0 };
    };
    let mut has_tool_receipt = false;
    for id in ids {
        let Some(message) = id.as_str().and_then(|id| cache.message(store, id)) else {
            return 0;
        };
        if record["sessionId"].as_str().is_some_and(|session|
            message["session_id"].as_str() != Some(session)) {
            return 0;
        }
        let role = message["role"].as_str().unwrap_or("");
        if role == "tool" {
            has_tool_receipt = true;
        } else if role != "user" || message["metadata"]["authorKind"] != "owner"
            || message["metadata"]["origin"].is_object() {
            return 0;
        }
    }
    if has_tool_receipt { 3 } else { 2 }
}
