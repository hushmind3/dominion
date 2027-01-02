//! Opt-in end-to-end encrypted API-key sync for paired phones.
//!
//! The PC generates a random 256-bit recovery key shown only to the owner in
//! settings. Provider API keys are sealed locally with ChaCha20-Poly1305
//! (AAD binds the item id) before they reach the sync ledger; the ledger and
//! any relay only ever see ciphertext and a keyed fingerprint. The phone
//! decrypts after the owner enters the same recovery key there.

use crate::api::engine_pair::{authorize_engine, error_json, json_response, touch_device};
use crate::state::AppState;
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
    Json,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    ChaCha20Poly1305, Nonce,
};
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const SECRET_NAME: &str = "key_sync:key";
const META_ID: &str = "meta";
const CHECK_LABEL: &[u8] = b"dominion-key-sync-v1";
const RECOVERY_LABEL: &[u8] = b"dominion-recovery-key-v1";
const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn timestamp() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&text[index..index + 2], 16).ok())
        .collect()
}

fn key_bytes(state: &AppState) -> Option<[u8; 32]> {
    let raw = state.read_secret(SECRET_NAME)?;
    let bytes = hex_decode(raw.trim())?;
    bytes.try_into().ok()
}

/// Recovery key display format: 256-bit key + 3-byte truncated SHA-256
/// checksum (35 bytes = 56 Crockford Base32 characters), grouped in fours.
/// The checksum catches typos before any decryption is attempted.
pub(crate) fn format_recovery_key(key: &[u8; 32]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(RECOVERY_LABEL);
    hasher.update(key);
    let digest = hasher.finalize();
    let mut bytes = Vec::with_capacity(35);
    bytes.extend_from_slice(key);
    bytes.extend_from_slice(&digest[..3]);
    let mut code = String::with_capacity(56);
    let mut buffer: u32 = 0;
    let mut bits = 0;
    for byte in &bytes {
        buffer = (buffer << 8) | *byte as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            code.push(CROCKFORD[((buffer >> bits) & 31) as usize] as char);
        }
    }
    code.as_bytes()
        .chunks(4)
        .map(|chunk| std::str::from_utf8(chunk).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("-")
}

fn check_for(key: &[u8; 32]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(CHECK_LABEL);
    hasher.update(key);
    hex_encode(&hasher.finalize())
}

fn aad(id: &str) -> Vec<u8> {
    format!("dominion-key-sync-v1:{id}").into_bytes()
}

fn fingerprint(key: &[u8; 32], plaintext: &[u8]) -> Option<String> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).ok()?;
    mac.update(plaintext);
    Some(hex_encode(&mac.finalize().into_bytes()))
}

fn encrypt(key: &[u8; 32], id: &str, plaintext: &[u8]) -> Option<String> {
    let cipher = ChaCha20Poly1305::new(key.into());
    let mut nonce = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload { msg: plaintext, aad: &aad(id) },
        )
        .ok()?;
    let mut out = nonce.to_vec();
    out.extend_from_slice(&ciphertext);
    Some(STANDARD.encode(out))
}

fn decrypt(key: &[u8; 32], id: &str, encoded: &str) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(encoded).ok()?;
    if bytes.len() < 13 {
        return None;
    }
    let (nonce, ciphertext) = bytes.split_at(12);
    ChaCha20Poly1305::new(key.into())
        .decrypt(Nonce::from_slice(nonce), Payload { msg: ciphertext, aad: &aad(id) })
        .ok()
}

fn meta(state: &AppState) -> Value {
    state
        .store
        .get(crate::kinds::sync::SYNC_KEY_META, META_ID)
        .unwrap_or(Value::Null)
}

fn save_meta(state: &AppState, value: Value) {
    let _ = state.store.put(crate::kinds::sync::SYNC_KEY_META, &value);
}

fn syncable_provider(record: &Value) -> bool {
    let Some(id) = record["id"].as_str().filter(|id| !id.is_empty() && id.len() <= 80) else {
        return false;
    };
    if id.starts_with("codex-oauth") || record["local"].as_bool() == Some(true) {
        return false;
    }
    let base_url = record["baseUrl"].as_str().unwrap_or("");
    if !base_url.starts_with("https://") || base_url.contains("dominion-cloud") {
        return false;
    }
    true
}

/// Re-encrypts provider API keys when they changed, removes items whose
/// provider or key disappeared. Returns the number of live encrypted items.
pub(crate) fn reconcile(state: &AppState) -> usize {
    let meta = meta(state);
    if meta["enabled"].as_bool() != Some(true) {
        return 0;
    }
    let Some(key) = key_bytes(state) else { return 0 };
    let now = timestamp();
    let mut lamport = meta["lamport"].as_u64().unwrap_or(0);
    let mut heads: std::collections::HashMap<String, Value> = state
        .store
        .all(crate::kinds::sync::SYNC_KEY)
        .into_iter()
        .filter_map(|head| {
            let id = head["id"].as_str()?.to_string();
            Some((id, head))
        })
        .collect();
    let mut live: std::collections::HashSet<String> = std::collections::HashSet::new();
    for record in state.store.all(crate::kinds::provider::PROVIDER) {
        if !syncable_provider(&record) {
            continue;
        }
        let id = record["id"].as_str().unwrap_or("");
        let Some(api_key) = state.read_secret(&format!("provider:{id}")) else { continue };
        let api_key = api_key.trim();
        if api_key.len() < 8
            || api_key.len() > 512
            || api_key.starts_with('•')
            || api_key.starts_with('{')
            || api_key.starts_with('[')
            || api_key.chars().any(|c| c.is_control() || c.is_whitespace())
        {
            continue;
        }
        let item_id = format!("provider:{id}");
        let name = record["name"].as_str().unwrap_or(id).chars().take(120).collect::<String>();
        let payload = json!({
            "v": 1,
            "providerId": id,
            "name": name,
            "baseUrl": record["baseUrl"].as_str().unwrap_or(""),
            "model": record["model"].as_str().unwrap_or(""),
            "apiKey": api_key,
        })
        .to_string();
        let Some(fp) = fingerprint(&key, payload.as_bytes()) else { continue };
        live.insert(item_id.clone());
        let existing = heads.remove(&item_id);
        let unchanged = existing.as_ref().is_some_and(|head| {
            head["deleted"].as_bool() != Some(true)
                && head["fingerprint"].as_str() == Some(fp.as_str())
        });
        if unchanged {
            continue;
        }
        let Some(ciphertext) = encrypt(&key, &item_id, payload.as_bytes()) else { continue };
        lamport += 1;
        let item = json!({
            "id": item_id,
            "ciphertext": ciphertext,
            "fingerprint": fp,
            "lamport": lamport,
            "opId": uuid::Uuid::new_v4().to_string(),
            "updatedAt": now,
        });
        let _ = state.store.put(crate::kinds::sync::SYNC_KEY, &item);
    }
    // Anything left in `heads` that came from a PC provider is no longer a
    // live provider key: drop it. Phone-uploaded source items (`phone:*`) are
    // kept as-is; they mirror keys that were imported into PC providers.
    for (id, head) in heads {
        if !id.starts_with("provider:") || head["deleted"].as_bool() == Some(true) {
            continue;
        }
        lamport += 1;
        let _ = state.store.put(
            crate::kinds::sync::SYNC_KEY,
            &json!({
                "id": id, "deleted": true, "lamport": lamport,
                "opId": uuid::Uuid::new_v4().to_string(), "updatedAt": now,
            }),
        );
    }
    let mut updated = meta;
    updated["lamport"] = json!(lamport.max(updated["lamport"].as_u64().unwrap_or(0)));
    save_meta(state, updated);
    live.len()
}

fn clear_items(state: &AppState) {
    for item in state.store.all(crate::kinds::sync::SYNC_KEY) {
        if let Some(id) = item["id"].as_str() {
            let _ = state.store.remove(crate::kinds::sync::SYNC_KEY, id);
        }
    }
}

fn valid_push_id(id: &str) -> bool {
    id.starts_with("phone:")
        && id.len() <= 80
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b':' || b == b'.')
}

fn hash_hex(value: &[u8]) -> String {
    hex_encode(&Sha256::digest(value))
}

/// Imports a phone-uploaded, end-to-end encrypted Direct-AI key. The ciphertext
/// uses the same AAD/id scheme as PC items; the PC validates the payload,
/// updates an existing provider at the same endpoint or creates a new
/// `phone-*` provider, and keeps the sealed source item for the ledger.
fn import_phone_key(state: &AppState, id: &str, ciphertext: &str) -> Result<(), &'static str> {
    if !valid_push_id(id) || ciphertext.len() > 16 * 1024 {
        return Err("invalid_id");
    }
    let key = key_bytes(state).ok_or("no_key")?;
    let plain = decrypt(&key, id, ciphertext).ok_or("decrypt_failed")?;
    let payload: Value = serde_json::from_slice(&plain).map_err(|_| "invalid_payload")?;
    if payload["v"].as_u64() != Some(1) {
        return Err("invalid_payload");
    }
    let provider_id = payload["providerId"].as_str().unwrap_or("").trim();
    if provider_id.is_empty()
        || provider_id.len() > 40
        || !provider_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("invalid_provider");
    }
    let name: String = payload["name"].as_str().unwrap_or("").trim().chars().take(80).collect();
    let base_url = payload["baseUrl"].as_str().unwrap_or("").trim().trim_end_matches('/').to_string();
    if !base_url.starts_with("https://")
        || base_url.len() > 300
        || base_url.contains("..")
        || base_url.contains("dominion-cloud")
        || base_url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("invalid_base_url");
    }
    let model = payload["model"].as_str().unwrap_or("").trim().to_string();
    if model.is_empty()
        || model.len() > 160
        || !model.chars().all(|c| c.is_ascii_alphanumeric() || "@._:/-".contains(c))
    {
        return Err("invalid_model");
    }
    let api_key = payload["apiKey"].as_str().unwrap_or("").trim();
    if api_key.len() < 8
        || api_key.len() > 512
        || api_key.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("invalid_key");
    }
    let now = timestamp();
    // Prefer an enabled provider at the same endpoint over disabled test or
    // leftover records (several providers may share one API base URL).
    let candidates: Vec<Value> = state
        .store
        .all(crate::kinds::provider::PROVIDER)
        .into_iter()
        .filter(|record| {
            record["local"].as_bool() != Some(true)
                && record["baseUrl"]
                    .as_str()
                    .is_some_and(|url| url.trim_end_matches('/').eq_ignore_ascii_case(&base_url))
        })
        .collect();
    let existing = candidates
        .iter()
        .find(|record| record["enabled"].as_bool() == Some(true))
        .cloned()
        .or_else(|| candidates.into_iter().next());
    if let Some(mut record) = existing {
        let pid = record["id"].as_str().ok_or("invalid_provider")?.to_string();
        state.save_secret(&format!("provider:{pid}"), api_key);
        if record["model"].as_str().unwrap_or("").trim().is_empty() {
            record["model"] = json!(model);
            let _ = state.store.put(crate::kinds::provider::PROVIDER, &record);
        }
    } else {
        let slug: String = provider_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
            .collect();
        let pid = format!("phone-{}-{}", slug.trim_matches('-'), &hash_hex(base_url.as_bytes())[..8]);
        let display = if name.is_empty() { format!("폰 동기화 · {provider_id}") } else { name };
        let record = json!({
            "id": pid,
            "name": display,
            "baseUrl": base_url,
            "model": model,
            "kind": "openai",
            "enabled": true,
            "local": false,
            "learning": false,
            "reflection": false,
            "toolMode": "auto",
            "maxTokens": 4096,
            "source": "phone-sync",
            "createdAt": now,
            "updatedAt": now,
        });
        let _ = state.store.put(crate::kinds::provider::PROVIDER, &record);
        state.save_secret(&format!("provider:{pid}"), api_key);
    }
    let current = state.store.get(crate::kinds::sync::SYNC_KEY, id);
    if current.as_ref().and_then(|head| head["ciphertext"].as_str()) == Some(ciphertext) {
        return Ok(());
    }
    let mut meta_value = meta(state);
    let lamport = meta_value["lamport"].as_u64().unwrap_or(0) + 1;
    meta_value["lamport"] = json!(lamport);
    save_meta(state, meta_value);
    let _ = state.store.put(
        crate::kinds::sync::SYNC_KEY,
        &json!({
            "id": id,
            "ciphertext": ciphertext,
            "lamport": lamport,
            "opId": uuid::Uuid::new_v4().to_string(),
            "updatedAt": now,
            "source": "phone",
        }),
    );
    Ok(())
}

/// Owner settings view: status plus the recovery key (only while enabled).
pub(crate) fn status_payload(state: &AppState) -> Value {
    let meta = meta(state);
    let enabled = meta["enabled"].as_bool() == Some(true);
    if !enabled {
        return json!({"enabled": false, "itemCount": 0});
    }
    let count = reconcile(state);
    let key_hex = state.read_secret(SECRET_NAME).unwrap_or_default();
    let recovery_key = hex_decode(key_hex.trim())
        .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok())
        .map(|key| format_recovery_key(&key))
        .unwrap_or_default();
    json!({
        "enabled": true,
        "recoveryKey": recovery_key,
        "itemCount": count,
        "updatedAt": meta["updatedAt"].as_str().unwrap_or(""),
    })
}

pub(crate) fn enable(state: &AppState) -> Value {
    clear_items(state);
    let mut key = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut key);
    let key_hex = hex_encode(&key);
    state.save_secret(SECRET_NAME, &key_hex);
    let previous = meta(state);
    let lamport = previous["lamport"].as_u64().unwrap_or(0) + 1;
    save_meta(
        state,
        json!({
            "id": META_ID,
            "enabled": true,
            "check": check_for(&key),
            "lamport": lamport,
            "updatedAt": timestamp(),
        }),
    );
    reconcile(state);
    status_payload(state)
}

pub(crate) fn disable(state: &AppState) -> Value {
    clear_items(state);
    // Drop the vault copy so re-enabling always rotates the recovery key.
    let sealed_empty = state.vault.seal("");
    state.store.set_secret(SECRET_NAME, &sealed_empty);
    let previous = meta(state);
    save_meta(
        state,
        json!({
            "id": META_ID,
            "enabled": false,
            "lamport": previous["lamport"].as_u64().unwrap_or(0) + 1,
            "updatedAt": timestamp(),
        }),
    );
    json!({"enabled": false, "itemCount": 0})
}

/// `GET /api/settings/key-sync` — owner-only local settings.
pub async fn settings_status(State(state): State<AppState>) -> Json<Value> {
    Json(status_payload(&state))
}

/// `POST /api/settings/key-sync` — `{enabled: true}` generates a new recovery
/// key and starts encrypting provider keys; `{enabled: false}` wipes them.
pub async fn settings_set(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    match body["enabled"].as_bool() {
        Some(true) => json_response(StatusCode::OK, enable(&state)),
        Some(false) => json_response(StatusCode::OK, disable(&state)),
        None => error_json(StatusCode::BAD_REQUEST, "invalid_request"),
    }
}

/// `POST /v1/pc/keys/sync` — paired phone pulls the encrypted key items.
pub async fn sync(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let mut device = match authorize_engine(&state, &headers) {
        Ok(device) => device,
        Err(response) => return response,
    };
    let meta = meta(&state);
    if meta["enabled"].as_bool() != Some(true) {
        touch_device(&state, &mut device);
        return json_response(StatusCode::OK, json!({"enabled": false, "items": []}));
    }
    if let Some(push) = body["push"].as_array() {
        if push.len() > 5 {
            return error_json(StatusCode::PAYLOAD_TOO_LARGE, "too_many_ops");
        }
        for item in push {
            let (Some(id), Some(ciphertext)) = (item["id"].as_str(), item["ciphertext"].as_str()) else {
                continue;
            };
            let _ = import_phone_key(&state, id, ciphertext);
        }
    }
    reconcile(&state);
    let mut items: Vec<Value> = state
        .store
        .all(crate::kinds::sync::SYNC_KEY)
        .into_iter()
        .filter(|item| item["deleted"].as_bool() != Some(true))
        .filter_map(|item| {
            Some(json!({
                "id": item["id"].as_str()?,
                "ciphertext": item["ciphertext"].as_str()?,
                "lamport": item["lamport"].as_u64().unwrap_or(0),
                "updatedAt": item["updatedAt"].as_str().unwrap_or(""),
            }))
        })
        .collect();
    items.sort_by_key(|item| item["lamport"].as_u64().unwrap_or(0));
    touch_device(&state, &mut device);
    json_response(
        StatusCode::OK,
        json!({
            "enabled": true,
            "check": meta["check"].as_str().unwrap_or(""),
            "items": items,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn test_state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-key-sync-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let config = Config { port, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone() };
        let state = AppState::new(
            config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()),
        );
        (state, dir)
    }

    fn add_provider(state: &AppState, id: &str, name: &str, base_url: &str, key: &str) {
        state.store.put(crate::kinds::provider::PROVIDER, &json!({
            "id": id, "name": name, "baseUrl": base_url, "model": "model-a", "enabled": true
        })).unwrap();
        state.save_secret(&format!("provider:{id}"), key);
    }

    fn decrypt_item(key_hex: &str, item_id: &str, ciphertext: &str) -> Option<Value> {
        let key: [u8; 32] = hex_decode(key_hex)?.try_into().ok()?;
        let plain = decrypt(&key, item_id, ciphertext)?;
        serde_json::from_slice(&plain).ok()
    }

    #[test]
    fn enable_seals_provider_keys_and_decrypts_with_recovery_key() {
        let (state, dir) = test_state();
        add_provider(&state, "p1", "OpenRouter", "https://openrouter.ai/api/v1", "sk-or-secret-123456");
        let status = enable(&state);
        assert_eq!(status["enabled"], true);
        assert_eq!(status["itemCount"], 1);
        let key_hex = state.read_secret(SECRET_NAME).unwrap();
        assert_eq!(key_hex.len(), 64);
        let raw: [u8; 32] = hex_decode(&key_hex).unwrap().try_into().unwrap();
        assert_eq!(status["recoveryKey"], format_recovery_key(&raw));
        assert_eq!(status["recoveryKey"].as_str().unwrap().len(), 69);
        let item = state.store.get(crate::kinds::sync::SYNC_KEY, "provider:p1").unwrap();
        let ciphertext = item["ciphertext"].as_str().unwrap();
        assert!(!ciphertext.contains("sk-or-secret"));
        assert!(!item.to_string().contains("sk-or-secret"));
        let plain = decrypt_item(&key_hex, "provider:p1", ciphertext).unwrap();
        assert_eq!(plain["apiKey"], "sk-or-secret-123456");
        assert_eq!(plain["baseUrl"], "https://openrouter.ai/api/v1");
        assert_eq!(plain["name"], "OpenRouter");
        // Wrong recovery key cannot decrypt.
        assert!(decrypt_item(&"00".repeat(32), "provider:p1", ciphertext).is_none());
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reconcile_reencrypts_on_key_change_only_and_drops_removed_providers() {
        let (state, dir) = test_state();
        add_provider(&state, "p1", "Groq", "https://api.groq.com/openai/v1", "gsk-first-12345678");
        add_provider(&state, "p2", "Local", "http://127.0.0.1:8080/v1", "local-not-synced");
        state.store.put(crate::kinds::provider::PROVIDER, &json!({
            "id": "p3", "name": "LocalFlag", "baseUrl": "https://example.com/v1", "local": true
        })).unwrap();
        state.save_secret("provider:p3", "local-flag-secret");
        let status = enable(&state);
        // Only the https non-local provider is exported (p2 is http).
        assert_eq!(status["itemCount"], 1);
        let key_hex = state.read_secret(SECRET_NAME).unwrap();
        let first = state.store.get(crate::kinds::sync::SYNC_KEY, "provider:p1").unwrap();
        let lamport = first["lamport"].as_u64().unwrap();
        // Unchanged secret: reconcile is idempotent.
        assert_eq!(reconcile(&state), 1);
        let again = state.store.get(crate::kinds::sync::SYNC_KEY, "provider:p1").unwrap();
        assert_eq!(again["lamport"].as_u64().unwrap(), lamport);
        assert_eq!(again["ciphertext"], first["ciphertext"]);
        // Rotated secret: new ciphertext and lamport.
        state.save_secret("provider:p1", "gsk-rotated-87654321");
        assert_eq!(reconcile(&state), 1);
        let rotated = state.store.get(crate::kinds::sync::SYNC_KEY, "provider:p1").unwrap();
        assert!(rotated["lamport"].as_u64().unwrap() > lamport);
        let plain = decrypt_item(&key_hex, "provider:p1", rotated["ciphertext"].as_str().unwrap()).unwrap();
        assert_eq!(plain["apiKey"], "gsk-rotated-87654321");
        // Removing the provider tombstones the ledger item.
        state.store.remove(crate::kinds::provider::PROVIDER, "p1");
        assert_eq!(reconcile(&state), 0);
        let removed = state.store.get(crate::kinds::sync::SYNC_KEY, "provider:p1").unwrap();
        assert_eq!(removed["deleted"], true);
        // Re-enabling rotates the key and clears old items.
        let fresh = enable(&state);
        assert_ne!(fresh["recoveryKey"].as_str().unwrap(), key_hex);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn disable_wipes_items_and_rotates_key_on_reenable() {
        let (state, dir) = test_state();
        add_provider(&state, "p1", "OpenRouter", "https://openrouter.ai/api/v1", "sk-or-secret-123456");
        let first = enable(&state);
        assert_eq!(first["itemCount"], 1);
        let off = disable(&state);
        assert_eq!(off["enabled"], false);
        assert!(state.store.all(crate::kinds::sync::SYNC_KEY).is_empty());
        assert_eq!(status_payload(&state)["itemCount"], 0);
        let second = enable(&state);
        assert_ne!(second["recoveryKey"], first["recoveryKey"]);
        assert_eq!(second["itemCount"], 1);
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn recovery_key_format_matches_crockford_checksum_vector() {
        let mut key = [0u8; 32];
        for (index, byte) in key.iter_mut().enumerate() {
            *byte = index as u8;
        }
        assert_eq!(
            format_recovery_key(&key),
            "000G-40R4-0M30-E209-185G-R38E-1W81-24GK-2GAH-C5RR-34D1-P70X-3RFR-52TJ"
        );
        let mut other = key;
        other[0] = 1;
        assert_ne!(format_recovery_key(&other), format_recovery_key(&key));
    }

    #[test]
    fn phone_pushed_key_imports_creates_or_updates_pc_provider() {
        let (state, dir) = test_state();
        let status = enable(&state);
        let key_hex = state.read_secret(SECRET_NAME).unwrap();
        let key: [u8; 32] = hex_decode(&key_hex).unwrap().try_into().unwrap();
        let _ = status;
        let push_id = "phone:abcdef123456";
        let seal = |id: &str, payload: &Value| encrypt(&key, id, payload.to_string().as_bytes()).unwrap();
        // New endpoint -> a phone-* provider is created with the decrypted key.
        let first = json!({
            "v": 1, "providerId": "custom", "name": "내 사내 LLM",
            "baseUrl": "https://llm.example.com/v1/", "model": "model-x",
            "apiKey": "phone-secret-12345678"
        });
        import_phone_key(&state, push_id, &seal(push_id, &first)).unwrap();
        let providers = state.store.all(crate::kinds::provider::PROVIDER);
        assert_eq!(providers.len(), 1);
        let pid = providers[0]["id"].as_str().unwrap().to_string();
        assert!(pid.starts_with("phone-custom-"), "{pid}");
        assert_eq!(providers[0]["name"], "내 사내 LLM");
        assert_eq!(providers[0]["baseUrl"], "https://llm.example.com/v1");
        assert_eq!(state.read_secret(&format!("provider:{pid}")).unwrap(), "phone-secret-12345678");
        // The source ciphertext is kept and reconcile exports the new provider too.
        let source = state.store.get(crate::kinds::sync::SYNC_KEY, push_id).unwrap();
        assert_eq!(source["source"], "phone");
        assert_eq!(reconcile(&state), 1);
        assert!(state.store.get(crate::kinds::sync::SYNC_KEY, &format!("provider:{pid}")).is_some());
        // A second push for the same endpoint updates the secret (and rotates the export).
        let lamport_before = state.store.get(crate::kinds::sync::SYNC_KEY, &format!("provider:{pid}")).unwrap()["lamport"].as_u64().unwrap();
        let second = json!({
            "v": 1, "providerId": "custom", "name": "내 사내 LLM",
            "baseUrl": "https://llm.example.com/v1", "model": "model-x",
            "apiKey": "phone-secret-rotated-999"
        });
        import_phone_key(&state, push_id, &seal(push_id, &second)).unwrap();
        assert_eq!(state.store.all(crate::kinds::provider::PROVIDER).len(), 1);
        assert_eq!(state.read_secret(&format!("provider:{pid}")).unwrap(), "phone-secret-rotated-999");
        reconcile(&state);
        let rotated = state.store.get(crate::kinds::sync::SYNC_KEY, &format!("provider:{pid}")).unwrap();
        assert!(rotated["lamport"].as_u64().unwrap() > lamport_before);
        // Existing PC provider at the same baseUrl is updated in place instead of duplicated.
        add_provider(&state, "pc-groq", "Groq", "https://api.groq.com/openai/v1", "gsk-old-pc-key-1234");
        let groq = json!({
            "v": 1, "providerId": "groq", "name": "Groq (phone)",
            "baseUrl": "https://api.groq.com/openai/v1", "model": "openai/gpt-oss-120b",
            "apiKey": "gsk-phone-new-key-5678"
        });
        import_phone_key(&state, "phone:groqsource1", &seal("phone:groqsource1", &groq)).unwrap();
        assert_eq!(state.store.all(crate::kinds::provider::PROVIDER).len(), 2);
        assert_eq!(state.read_secret("provider:pc-groq").unwrap(), "gsk-phone-new-key-5678");
        // With duplicate endpoints, an enabled provider wins over a disabled one.
        state.store.put(crate::kinds::provider::PROVIDER, &json!({
            "id": "aa-disabled-copy", "name": "Old copy", "baseUrl": "https://api.groq.com/openai/v1",
            "enabled": false, "local": false, "model": "old"
        })).unwrap();
        state.save_secret("provider:aa-disabled-copy", "gsk-disabled-copy-1234");
        let groq2 = json!({
            "v": 1, "providerId": "groq", "name": "Groq (phone)",
            "baseUrl": "https://api.groq.com/openai/v1", "model": "openai/gpt-oss-120b",
            "apiKey": "gsk-enabled-wins-9999"
        });
        import_phone_key(&state, "phone:groqsource2", &seal("phone:groqsource2", &groq2)).unwrap();
        assert_eq!(state.read_secret("provider:pc-groq").unwrap(), "gsk-enabled-wins-9999");
        assert_eq!(state.read_secret("provider:aa-disabled-copy").unwrap(), "gsk-disabled-copy-1234");
        state.store.remove(crate::kinds::provider::PROVIDER, "aa-disabled-copy");
        state.store.remove_secret("provider:aa-disabled-copy");
        // Invalid payloads (non-https, short key, wrong id prefix) are rejected.
        let bad_url = json!({"v":1,"providerId":"custom","name":"x","baseUrl":"http://insecure.example/v1","model":"m","apiKey":"long-enough-key-123"});
        assert!(import_phone_key(&state, "phone:bad1", &seal("phone:bad1", &bad_url)).is_err());
        let bad_key = json!({"v":1,"providerId":"custom","name":"x","baseUrl":"https://ok.example/v1","model":"m","apiKey":"short"});
        assert!(import_phone_key(&state, "phone:bad2", &seal("phone:bad2", &bad_key)).is_err());
        assert!(import_phone_key(&state, "provider:pc-groq", &seal("provider:pc-groq", &groq)).is_err());
        assert_eq!(state.store.all(crate::kinds::provider::PROVIDER).len(), 2);
        // Tampered ciphertext fails authentication and changes nothing.
        let tampered = seal("phone:groqsource2", &groq).chars().rev().collect::<String>();
        assert!(import_phone_key(&state, "phone:groqsource2", &tampered).is_err());
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn check_matches_Android_computation() {
        // sha256("dominion-key-sync-v1" || key bytes); cross-checked in Kotlin tests.
        let key = [0u8; 32];
        assert_eq!(
            check_for(&key),
            "3815e09d7dc65c82879138cae9a6bf5c52ebe4e5d6ff705caf74ac7f4b57a24f"
        );
    }
}
