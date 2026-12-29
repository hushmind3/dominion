//! Pickle-compatible mobile surface.
//!
//! The Android client (hushmind3/A-4) speaks a small `/v1` contract:
//! conversations, messages, calls and a handful of profile/feature endpoints.
//! Everything here is a projection of data that already lives in Dominion
//! (rooms, room messages, agents, LiveKit), so this module owns no state.
use crate::api::rooms;
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use rand::RngCore;
use sha2::Sha256;
use std::collections::HashMap;

const DEFAULT_LIVEKIT_PORT: u16 = 7880;

fn env_or(name: &str, fallback: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

fn livekit_key() -> String {
    env_or("DOMINION_LIVEKIT_KEY", "dominion")
}

/// LiveKit signing secret: explicit deployment env override, otherwise a
/// CSPRNG 32-byte secret generated on first use and stored sealed in the vault.
/// Never falls back to a hardcoded development secret.
fn livekit_secret(state: &AppState) -> String {
    if let Ok(value) = std::env::var("DOMINION_LIVEKIT_SECRET") {
        if !value.trim().is_empty() {
            return value;
        }
    }
    if let Some(existing) = state.read_secret("livekit:secret") {
        if existing.len() >= 32 {
            return existing;
        }
    }
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let secret = URL_SAFE_NO_PAD.encode(bytes);
    state.save_secret("livekit:secret", &secret);
    secret
}

fn livekit_url(headers: &HeaderMap) -> String {
    if let Ok(url) = std::env::var("DOMINION_LIVEKIT_URL") {
        if !url.trim().is_empty() {
            return url;
        }
    }
    let host = headers
        .get(axum::http::header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("127.0.0.1:4317");
    let hostname = host.rsplit_once(':').map(|(name, _)| name).unwrap_or(host);
    format!("ws://{hostname}:{DEFAULT_LIVEKIT_PORT}")
}

fn sign_token(key: &str, secret: &str, room: &str, identity: &str, ttl_secs: u64) -> String {
    let now = chrono::Utc::now().timestamp();
    let header = json!({"alg": "HS256", "typ": "JWT"});
    let payload = json!({
        "iss": key,
        "sub": identity,
        "nbf": now,
        "exp": now + ttl_secs as i64,
        "video": {
            "room": room,
            "roomJoin": true,
            "canPublish": true,
            "canSubscribe": true,
            "canPublishData": true,
        }
    });
    let signing_input = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(header.to_string()),
        URL_SAFE_NO_PAD.encode(payload.to_string())
    );
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes())
        .expect("HMAC accepts keys of any length");
    mac.update(signing_input.as_bytes());
    let signature = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
    format!("{signing_input}.{signature}")
}

fn epoch_millis(value: Option<&Value>) -> i64 {
    value
        .and_then(|value| match value {
            Value::Number(number) => number.as_i64().map(|raw| {
                if raw.abs() < 100_000_000_000 {
                    raw.saturating_mul(1000)
                } else {
                    raw
                }
            }),
            Value::String(text) => chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S")
                .ok()
                .map(|stamp| stamp.and_utc().timestamp_millis())
                .or_else(|| {
                    chrono::DateTime::parse_from_rfc3339(text)
                        .ok()
                        .map(|stamp| stamp.timestamp_millis())
                }),
            _ => None,
        })
        .unwrap_or(0)
}

fn now_millis() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

// ---------------------------------------------------------------- accounts

pub async fn me(State(state): State<AppState>) -> Json<Value> {
    // Single-user local deployment: there is no account store, so report a
    // stable owner profile derived from the configured owner profile.
    let owner = state
        .store
        .get(crate::kinds::infrastructure::OWNER_PROFILE, "default")
        .unwrap_or_else(|| json!({}));
    let name = owner
        .get("name")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or("주인");
    Json(json!({"data": {
        "id": "owner",
        "name": name,
        "birthday": "",
        "phone": "",
        "email": "",
        "plan": "free",
        "jelly": 0,
        "energy": 10,
        "energy_max": 10,
        "tickets": 0,
        "credits": 0,
        "invite_code": "",
        "level": 1,
        "xp": 0,
        "xp_goal": 100,
    }}))
}

pub async fn update_me(Json(_body): Json<Value>) -> Json<Value> {
    // Accept and ignore; the local owner profile is edited through Dominion's
    // own settings screen, not the mobile client.
    Json(json!({"data": {
        "id": "owner",
        "name": "주인",
        "plan": "free",
        "energy": 10,
        "energy_max": 10,
        "level": 1,
        "xp": 0,
        "xp_goal": 100,
    }}))
}

// ---------------------------------------------------------------- characters

pub async fn characters(State(state): State<AppState>) -> Json<Value> {
    let agents: Vec<Value> = state
        .store
        .all(crate::kinds::agent::AGENT)
        .iter()
        .map(|agent| {
            json!({
                "id": agent["id"].as_str().unwrap_or_default(),
                "name": agent["name"].as_str().unwrap_or("에이전트"),
                "tagline": agent["description"].as_str().unwrap_or_default(),
                "bio": agent["systemPrompt"].as_str().unwrap_or_default(),
                "color": agent["color"].as_str(),
                "shape": "blob",
                "level": 1,
                "xp": 0,
                "xp_goal": 100,
                "mine": true,
                "online": true,
                "voice": "soft",
                "relation": null,
            })
        })
        .collect();
    Json(json!({"data": agents}))
}

// ---------------------------------------------------------------- conversations

fn conversation_from_room(room: &Value) -> Value {
    let id = room["id"].as_str().unwrap_or_default();
    let agent_id = room["activeAgentId"]
        .as_str()
        .or_else(|| {
            room["agentIds"]
                .as_array()
                .and_then(|ids| ids.first())
                .and_then(Value::as_str)
        })
        .unwrap_or("dominion");
    let title = room["name"]
        .as_str()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or("Dominion");
    json!({
        "id": id,
        "character_id": agent_id,
        "title": title,
        "kind": "direct",
        "pinned": false,
        "muted": false,
        "unread": 0,
        "updated_at": epoch_millis(room.get("lastSubmittedAt").or_else(|| room.get("updatedAt"))),
        "request": false,
        "messages": [],
    })
}

pub async fn conversations(State(state): State<AppState>) -> Json<Value> {
    // Ensure a single-agent mobile assistant room exists so the phone has a
    // usable 1:1 conversation instead of only the 9-agent Nazarick room.
    if state.store.get(crate::kinds::room::ROOM, "assistant").is_none() {
        let body = json!({
            "id": "assistant",
            "name": "도미니언 비서",
            "agentIds": ["dominion-ainz"],
            "routingMode": "discussion",
            "description": "모바일 비서 대화",
            "topic": "",
            "ownerName": "나",
            "rounds": 1,
            "maxTurns": 1000,
            "tokenBudget": 10000000,
            "contextBudgetTokens": 2000,
            "toolsEnabled": false,
            "autoLearning": false,
            "autoModels": true,
            "reasoningEffort": "",
            "models": [{"providerId": "05aa0051-884b-473f-ad90-90fb4dffdb73", "model": "deepseek-v4.1-flash"}],
        });
        let _ = rooms::save(State(state.clone()), Json(body)).await;
    }

    let rooms: Vec<Value> = state
        .store
        .all(crate::kinds::room::ROOM)
        .iter()
        .map(conversation_from_room)
        .collect();
    Json(json!({"data": rooms}))
}

fn message_from_row(row: &Value, conversation_id: &str) -> Value {
    let role = row["role"].as_str().unwrap_or("assistant");
    json!({
        "id": row["id"].as_str().unwrap_or_default(),
        "conversation_id": conversation_id,
        "sender": if role == "user" { "user" } else { "character" },
        "text": row["content"].as_str().unwrap_or_default(),
        "kind": "text",
        "created_at": epoch_millis(row.get("created_at")),
        "card": Value::Null,
        "reply_to": Value::Null,
    })
}

pub async fn messages(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    if state.store.get(crate::kinds::room::ROOM, &id).is_none() {
        return (StatusCode::NOT_FOUND, Json(json!({"error": "대화를 찾을 수 없습니다."})))
            .into_response();
    }
    let session = match crate::engine::rooms::ensure_room_session(&state, &id) {
        Ok(session) => session,
        Err(error) => {
            return (StatusCode::BAD_REQUEST, Json(json!({"error": error}))).into_response()
        }
    };
    let session_id = session["id"].as_str().unwrap_or_default();
    let rows: Vec<Value> = state
        .store
        .messages(session_id)
        .iter()
        .map(|row| message_from_row(row, &id))
        .collect();
    Json(json!({"data": rows})).into_response()
}

pub async fn send_message(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let text = body["text"].as_str().unwrap_or_default().trim();
    if text.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "메시지가 비어 있습니다."})))
            .into_response();
    }
    let submitted = json!({"input": text});
    match rooms::submit_internal(&state, &id, &submitted, None, true) {
        Ok(_) => Json(json!({"data": {
            "id": format!("local-{}", uuid::Uuid::new_v4()),
            "conversation_id": id,
            "sender": "user",
            "text": text,
            "kind": "text",
            "created_at": now_millis(),
            "card": Value::Null,
            "reply_to": Value::Null,
        }}))
        .into_response(),
        Err((status, error)) => (status, Json(json!({"error": error}))).into_response(),
    }
}

pub async fn start_call(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Json<Value> {
    let room = format!(
        "call-{}",
        id.chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
    );
    let identity = format!("owner-{}", uuid::Uuid::new_v4());
    let token = sign_token(&livekit_key(), &livekit_secret(&state), &room, &identity, 3600);
    Json(json!({"data": {
        "room": room,
        "token": token,
        "url": livekit_url(&headers),
        "expires_at": (chrono::Utc::now().timestamp() + 3600) * 1000,
    }}))
}

// ---------------------------------------------------------------- tasks / schedules / memories

pub async fn tasks(State(state): State<AppState>) -> Json<Value> {
    let data: Vec<Value> = state
        .store
        .all(crate::kinds::task::GOAL)
        .iter()
        .map(|goal| {
            let status = goal["status"].as_str().unwrap_or("open");
            json!({
                "id": goal["id"],
                "title": goal["text"].as_str().or_else(|| goal["title"].as_str()).unwrap_or(""),
                "character_id": goal["sessionId"].as_str().unwrap_or(""),
                "steps": [],
                "due": "",
                "done": matches!(status, "done" | "completed" | "finished" | "cancelled"),
                "status": status,
                "created_at": epoch_millis(goal.get("createdAt").or_else(|| goal.get("created_at"))),
                "updated_at": epoch_millis(goal.get("updatedAt").or_else(|| goal.get("updated_at"))),
            })
        })
        .collect();
    Json(json!({"data": data}))
}

pub async fn schedules(State(state): State<AppState>) -> Json<Value> {
    let data: Vec<Value> = state
        .store
        .all(crate::kinds::infrastructure::AUTOMATION)
        .iter()
        .map(|item| {
            json!({
                "id": item["id"],
                "title": item["name"].as_str()
                    .or_else(|| item["title"].as_str())
                    .or_else(|| item["description"].as_str())
                    .unwrap_or("예약 작업"),
                "character_id": item["agentId"].as_str()
                    .or_else(|| item["sessionId"].as_str())
                    .unwrap_or(""),
                "when_text": item["when"].as_str()
                    .or_else(|| item["schedule"].as_str())
                    .or_else(|| item["cron"].as_str())
                    .or_else(|| item["nextAt"].as_str())
                    .unwrap_or(""),
                "repeat": item["repeat"].as_str()
                    .or_else(|| item["recurrence"].as_str())
                    .unwrap_or("none"),
                "enabled": item["enabled"] != false,
                "next_at": item["nextAt"].as_str().unwrap_or(""),
                "created_at": epoch_millis(item.get("createdAt").or_else(|| item.get("created_at"))),
            })
        })
        .collect();
    Json(json!({"data": data}))
}

pub async fn memories(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> Json<Value> {
    let filter = params
        .get("character_id")
        .map(String::as_str)
        .filter(|value| !value.is_empty());
    let data: Vec<Value> = state
        .store
        .all(crate::kinds::memory::MEMORY)
        .iter()
        .filter(|record| crate::engine::memory::retrieval_eligible(record))
        .filter(|record| {
            filter.is_none()
                || record["agentId"].as_str() == filter
                || record["agent_id"].as_str() == filter
                || record["character_id"].as_str() == filter
        })
        .map(|memory| {
            json!({
                "id": memory["id"],
                "character_id": memory["agentId"].as_str()
                    .or_else(|| memory["agent_id"].as_str())
                    .or_else(|| memory["character_id"].as_str())
                    .unwrap_or("shared"),
                "text": memory["text"].as_str()
                    .or_else(|| memory["content"].as_str())
                    .unwrap_or(""),
                "created_at": epoch_millis(memory.get("createdAt").or_else(|| memory.get("created_at"))),
                "source": memory["source"].as_str().unwrap_or("local"),
            })
        })
        .collect();
    Json(json!({"data": data}))
}

// ---------------------------------------------------------------- friends / connections / explore / vault / credits / inbox

pub async fn friends() -> Json<Value> {
    Json(json!({"data": []}))
}

pub async fn friend_requests() -> Json<Value> {
    Json(json!({"data": []}))
}

pub async fn accept_friend(Path(_id): Path<String>) -> Json<Value> {
    Json(json!({"data": null}))
}

fn connection_from_provider(provider: &Value) -> Value {
    json!({
        "id": provider["id"],
        "name": provider["name"].as_str().unwrap_or("AI 제공자"),
        "provider": provider["kind"].as_str().unwrap_or("openai"),
        "category": "ai",
        "connected": provider["enabled"] != false,
        "scopes": [],
        "last_used": Value::Null,
        "built_in": false,
        "color": "#4797EF",
    })
}

fn connection_from_channel(channel: &Value) -> Value {
    json!({
        "id": channel["id"],
        "name": channel["name"].as_str()
            .or_else(|| channel["kind"].as_str())
            .unwrap_or("메신저 연결"),
        "provider": channel["provider"].as_str()
            .or_else(|| channel["kind"].as_str())
            .unwrap_or("channel"),
        "category": "channel",
        "connected": channel["enabled"] != false,
        "scopes": [],
        "last_used": Value::Null,
        "built_in": false,
        "color": "#6B8AFD",
    })
}

fn set_connection_enabled(state: &AppState, id: &str, enabled: bool) -> Option<Value> {
    if let Some(mut provider) = state.store.get(crate::kinds::provider::PROVIDER, id) {
        provider["enabled"] = json!(enabled);
        let saved = state.store.put(crate::kinds::provider::PROVIDER, &provider)?;
        return Some(connection_from_provider(&saved));
    }
    if let Some(mut channel) = state.store.get(crate::kinds::channel::CHANNEL, id) {
        channel["enabled"] = json!(enabled);
        let saved = state.store.put(crate::kinds::channel::CHANNEL, &channel)?;
        return Some(connection_from_channel(&saved));
    }
    None
}

pub async fn connections(State(state): State<AppState>) -> Json<Value> {
    let mut data: Vec<Value> = state
        .store
        .all(crate::kinds::provider::PROVIDER)
        .iter()
        .map(connection_from_provider)
        .collect();
    data.extend(
        state
            .store
            .all(crate::kinds::channel::CHANNEL)
            .iter()
            .map(connection_from_channel),
    );
    Json(json!({"data": data}))
}

pub async fn connect(State(state): State<AppState>, Path(id): Path<String>) -> Json<Value> {
    Json(json!({"data": set_connection_enabled(&state, &id, true)}))
}

pub async fn disconnect(State(state): State<AppState>, Path(id): Path<String>) -> Json<Value> {
    Json(json!({"data": set_connection_enabled(&state, &id, false)}))
}

pub async fn explore(Query(_params): Query<HashMap<String, String>>) -> Json<Value> {
    Json(json!({"data": []}))
}

pub async fn vault(State(state): State<AppState>) -> Json<Value> {
    let data: Vec<Value> = state
        .store
        .all(crate::kinds::personal::VAULT_ITEM)
        .iter()
        .map(|item| {
            json!({
                "id": item["id"],
                "type": item["type"].as_str().unwrap_or("login"),
                "title": item["title"].as_str().unwrap_or(""),
                "username": item["username"].as_str().unwrap_or(""),
                "secret": item["secret"].as_str().unwrap_or(""),
                "note": item["note"].as_str().unwrap_or(""),
                "updated_at": epoch_millis(item.get("updatedAt").or_else(|| item.get("updated_at"))),
            })
        })
        .collect();
    Json(json!({"data": data}))
}

pub async fn transactions(State(state): State<AppState>) -> Json<Value> {
    let mut data: Vec<Value> = state
        .store
        .all(crate::kinds::personal::TRANSACTION)
        .iter()
        .map(|entry| {
            json!({
                "id": entry["id"],
                "title": entry["title"].as_str()
                    .or_else(|| entry["description"].as_str())
                    .unwrap_or(""),
                "amount": entry["amount"].as_i64().unwrap_or(0),
                "created_at": epoch_millis(entry.get("createdAt").or_else(|| entry.get("created_at"))),
                "kind": entry["kind"].as_str().unwrap_or("use"),
            })
        })
        .collect();
    data.sort_by_key(|entry| std::cmp::Reverse(entry["created_at"].as_i64().unwrap_or(0)));
    Json(json!({"data": data}))
}

pub async fn notifications(State(state): State<AppState>) -> Json<Value> {
    let mut data: Vec<Value> = state
        .store
        .all(crate::kinds::personal::NOTIFICATION)
        .iter()
        .map(|item| {
            json!({
                "id": item["id"],
                "title": item["title"].as_str().unwrap_or("알림"),
                "body": item["body"].as_str()
                    .or_else(|| item["text"].as_str())
                    .or_else(|| item["message"].as_str())
                    .unwrap_or(""),
                "kind": item["kind"].as_str().unwrap_or("notice"),
                "read": item["read"].as_bool().unwrap_or(false),
                "created_at": epoch_millis(item.get("createdAt").or_else(|| item.get("created_at"))),
            })
        })
        .collect();
    for approval in state.store.all(crate::kinds::approval::APPROVAL) {
        if approval["status"].as_str() != Some("pending") {
            continue;
        }
        let summary = approval["description"].as_str()
            .or_else(|| approval["title"].as_str())
            .or_else(|| approval["tool"].as_str())
            .or_else(|| approval["kind"].as_str())
            .unwrap_or("승인이 필요한 작업");
        data.push(json!({
            "id": format!("approval:{}", approval["id"].as_str().unwrap_or("")),
            "title": "승인이 필요합니다",
            "body": summary,
            "kind": "approval",
            "read": false,
            "created_at": epoch_millis(approval.get("createdAt").or_else(|| approval.get("created_at"))),
        }));
    }
    data.sort_by_key(|entry| std::cmp::Reverse(entry["created_at"].as_i64().unwrap_or(0)));
    Json(json!({"data": data}))
}

// ---------------------------------------------------------------- auth (single-user local)

pub async fn sign_in(
    Path(_provider): Path<String>,
    Json(_body): Json<Value>,
) -> Json<Value> {
    Json(json!({"token": "dominion-local", "account": {
        "id": "owner",
        "name": "주인",
        "plan": "free",
        "energy": 10,
        "energy_max": 10,
        "level": 1,
        "xp": 0,
        "xp_goal": 100,
    }}))
}

pub async fn start_phone_sign_in(Json(_body): Json<Value>) -> Json<Value> {
    Json(json!({"data": "000000"}))
}

pub async fn verify_phone_sign_in(Json(_body): Json<Value>) -> Json<Value> {
    Json(json!({"token": "dominion-local", "account": {
        "id": "owner",
        "name": "주인",
        "plan": "free",
        "energy": 10,
        "energy_max": 10,
        "level": 1,
        "xp": 0,
        "xp_goal": 100,
    }}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_three_url_safe_segments() {
        let token = sign_token("key", "secret", "room", "user", 60);
        assert_eq!(token.split('.').count(), 3);
        assert!(token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')));
    }

    #[test]
    fn room_timestamp_becomes_epoch_millis() {
        let stamp = json!("1970-01-01 00:00:01");
        assert_eq!(epoch_millis(Some(&stamp)), 1000);
        assert_eq!(epoch_millis(Some(&json!("1970-01-01T00:00:01Z"))), 1000);
        assert_eq!(epoch_millis(Some(&json!(2000))), 2_000_000);
        assert_eq!(epoch_millis(None), 0);
    }

    fn test_state() -> (AppState, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("dominion-mobile-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: root.clone(),
            web_dir: root.join("web"),
            workspace: root.clone(),
        };
        let state = AppState::new(
            config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()),
        );
        (state, root)
    }

    #[tokio::test]
    async fn livekit_secret_is_random_persisted_and_never_the_old_default() {
        let (state, root) = test_state();
        let first = livekit_secret(&state);
        assert_ne!(first, "dominion-local-dev-secret-0123456789");
        assert_eq!(first.len(), 43);
        assert_eq!(livekit_secret(&state), first);
        let sealed = state.store.get_secret("livekit:secret").unwrap();
        assert!(!sealed.contains(&first), "vault must not store the secret in plaintext");
        // Reopening the same database/vault yields the same persisted secret.
        let reopened = AppState::new(
            state.config.clone(),
            crate::db::Store::open(&state.config.db_path()).unwrap(),
            crate::vault::Vault::open(&state.config.key_path()),
        );
        assert_eq!(livekit_secret(&reopened), first);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn start_call_signs_with_the_persisted_random_secret() {
        use base64::Engine as _;
        let (state, root) = test_state();
        let body = start_call(State(state.clone()), Path("room-1".into()), HeaderMap::new()).await.0;
        let token = body["data"]["token"].as_str().unwrap().to_string();
        let secret = state.read_secret("livekit:secret").unwrap();
        assert_ne!(secret, "dominion-local-dev-secret-0123456789");
        let parts: Vec<&str> = token.split('.').collect();
        assert_eq!(parts.len(), 3);
        let payload: Value = serde_json::from_slice(
            &URL_SAFE_NO_PAD.decode(parts[1]).unwrap()
        ).unwrap();
        assert_eq!(payload["video"]["room"], "call-room-1");
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(format!("{}.{}", parts[0], parts[1]).as_bytes());
        assert_eq!(parts[2], URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes()));
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn mobile_feature_endpoints_read_and_write_the_local_store() {
        let (state, root) = test_state();
        state.store.put(crate::kinds::task::GOAL, &json!({
            "id": "goal-1", "text": "보고서 정리", "sessionId": "s1", "status": "open",
            "createdAt": "2026-12-30T01:02:03Z",
        })).unwrap();
        state.store.put(crate::kinds::infrastructure::AUTOMATION, &json!({
            "id": "auto-1", "name": "아침 요약", "schedule": "0 9 * * *", "enabled": true,
            "agentId": "a1", "nextAt": "2026-12-31T09:00:00Z",
        })).unwrap();
        state.store.put(crate::kinds::memory::MEMORY, &json!({
            "id": "mem-1", "text": "사용자는 보고서를 좋아한다", "agentId": "a1",
            "status": "active", "source": "learn", "createdAt": "2026-12-30 01:02:03",
        })).unwrap();
        state.store.put(crate::kinds::memory::MEMORY, &json!({
            "id": "mem-old", "text": "이전 기억", "agentId": "a1", "status": "superseded",
        })).unwrap();
        state.store.put(crate::kinds::memory::MEMORY, &json!({
            "id": "mem-2", "text": "다른 에이전트 기억", "agentId": "a2", "status": "active",
        })).unwrap();
        state.store.put(crate::kinds::personal::VAULT_ITEM, &json!({
            "id": "vault-1", "type": "login", "title": "은행", "username": "me",
            "secret": "hidden", "note": "메모",
        })).unwrap();
        state.store.put(crate::kinds::personal::TRANSACTION, &json!({
            "id": "tx-1", "title": "크레딧 사용", "amount": -10, "kind": "use",
            "createdAt": "2026-12-30T01:00:00Z",
        })).unwrap();
        state.store.put(crate::kinds::personal::NOTIFICATION, &json!({
            "id": "note-1", "title": "환영합니다", "body": "로컬 알림", "read": false,
            "createdAt": "2026-12-30 01:00:00",
        })).unwrap();
        state.store.put(crate::kinds::approval::APPROVAL, &json!({
            "id": "approval-1", "status": "pending", "description": "파일 쓰기 승인",
        })).unwrap();

        let tasks = tasks(State(state.clone())).await.0;
        assert_eq!(tasks["data"][0]["id"], "goal-1");
        assert_eq!(tasks["data"][0]["title"], "보고서 정리");
        assert_eq!(tasks["data"][0]["done"], false);
        assert!(tasks["data"][0]["created_at"].as_i64().unwrap() > 1_700_000_000_000);

        let schedules = schedules(State(state.clone())).await.0;
        assert_eq!(schedules["data"][0]["title"], "아침 요약");
        assert_eq!(schedules["data"][0]["when_text"], "0 9 * * *");
        assert_eq!(schedules["data"][0]["enabled"], true);

        let all_memories = memories(State(state.clone()), Query(HashMap::new())).await.0;
        assert_eq!(all_memories["data"].as_array().unwrap().len(), 2);
        let mut filter = HashMap::new();
        filter.insert("character_id".to_string(), "a1".to_string());
        let filtered = memories(State(state.clone()), Query(filter)).await.0;
        assert_eq!(filtered["data"].as_array().unwrap().len(), 1);
        assert_eq!(filtered["data"][0]["id"], "mem-1");

        state.store.put(crate::kinds::provider::PROVIDER, &json!({
            "id": "provider-1", "name": "Local AI", "kind": "openai", "enabled": true,
        })).unwrap();
        let connections_before = connections(State(state.clone())).await.0;
        assert_eq!(connections_before["data"][0]["id"], "provider-1");
        assert_eq!(connections_before["data"][0]["connected"], true);
        let toggled = disconnect(State(state.clone()), Path("provider-1".into())).await.0;
        assert_eq!(toggled["data"]["connected"], false);
        assert_eq!(state.store.get(crate::kinds::provider::PROVIDER, "provider-1").unwrap()["enabled"], false);
        let reconnected = connect(State(state.clone()), Path("provider-1".into())).await.0;
        assert_eq!(reconnected["data"]["connected"], true);

        let vault_items = vault(State(state.clone())).await.0;
        assert_eq!(vault_items["data"][0]["title"], "은행");
        assert_eq!(vault_items["data"][0]["secret"], "hidden");
        let ledger = transactions(State(state.clone())).await.0;
        assert_eq!(ledger["data"][0]["id"], "tx-1");
        assert_eq!(ledger["data"][0]["amount"], -10);
        let inbox = notifications(State(state.clone())).await.0;
        assert_eq!(inbox["data"].as_array().unwrap().len(), 2);
        assert!(inbox["data"].as_array().unwrap().iter().any(|item| item["kind"] == "approval"));
        let _ = std::fs::remove_dir_all(root);
    }
}
