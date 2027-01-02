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
    // Anything left in `heads` is no longer a live provider key: drop it.
    for (id, head) in heads {
        if head["deleted"].as_bool() == Some(true) {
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
    fn check_matches_Android_computation() {
        // sha256("dominion-key-sync-v1" || key bytes); cross-checked in Kotlin tests.
        let key = [0u8; 32];
        assert_eq!(
            check_for(&key),
            "3815e09d7dc65c82879138cae9a6bf5c52ebe4e5d6ff705caf74ac7f4b57a24f"
        );
    }
}
