//! Local site-login vault and one-time-code helpers.
//!
//! Secrets live only as ChaCha20-Poly1305 ciphertext inside the same Vault
//! used for provider credentials (and therefore behind the OS key store).
//! Public views and tool results expose presence flags, never plaintext.
use crate::state::AppState;
use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha1::Sha1;

type HmacSha1 = Hmac<Sha1>;

const MAX_FIELD_CHARS: usize = 512;

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// Accepts a bare host or a full URL and returns the canonical lowercase host.
pub fn normalize_site(input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("사이트 주소나 호스트를 입력하세요.".into());
    }
    if trimmed.chars().count() > 2048 || trimmed.chars().any(char::is_control) {
        return Err("사이트 주소 형식이 올바르지 않습니다.".into());
    }
    let candidate = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let parsed = reqwest::Url::parse(&candidate)
        .map_err(|_| "사이트 주소 형식이 올바르지 않습니다.".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("사이트 주소는 http 또는 https여야 합니다.".into());
    }
    let host = parsed
        .host_str()
        .map(|host| host.trim_end_matches('.').to_ascii_lowercase())
        .filter(|host| !host.is_empty())
        .ok_or("사이트 호스트를 찾을 수 없습니다.")?;
    if host.chars().any(char::is_whitespace) {
        return Err("사이트 호스트 형식이 올바르지 않습니다.".into());
    }
    Ok(host)
}

/// Refuses to use a saved secret on any page whose host differs from the
/// saved site. Runs before decryption so a mismatch never touches the secret.
pub fn ensure_site_match(expected_site: &str, page_url: &str) -> Result<(), String> {
    let expected = normalize_site(expected_site)?;
    let parsed = reqwest::Url::parse(page_url)
        .map_err(|_| "현재 페이지 주소를 확인할 수 없습니다.".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("현재 페이지가 웹페이지가 아니라 비밀 정보를 입력하지 않았습니다.".into());
    }
    let current = parsed
        .host_str()
        .map(|host| host.trim_end_matches('.').to_ascii_lowercase())
        .unwrap_or_default();
    if current.is_empty() || current != expected {
        let shown = if current.is_empty() { "알 수 없음" } else { current.as_str() };
        return Err(format!(
            "현재 페이지 호스트({shown})가 저장된 사이트({expected})와 일치하지 않아 입력하지 않았습니다."
        ));
    }
    Ok(())
}

pub fn decode_base32(secret: &str) -> Result<Vec<u8>, String> {
    let mut clean = String::new();
    for character in secret.chars() {
        if character.is_ascii_whitespace() || character == '-' || character == '=' {
            continue;
        }
        let upper = character.to_ascii_uppercase();
        if !matches!(upper, 'A'..='Z' | '2'..='7') {
            return Err("TOTP 비밀키는 영문 대문자와 숫자 2~7로 된 Base32 문자열이어야 합니다.".into());
        }
        clean.push(upper);
    }
    if clean.is_empty() {
        return Err("TOTP 비밀키가 비어 있습니다.".into());
    }
    let mut bytes = Vec::with_capacity(clean.len() * 5 / 8);
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    for character in clean.chars() {
        let value = match character {
            'A'..='Z' => character as u32 - 'A' as u32,
            '2'..='7' => character as u32 - '2' as u32 + 26,
            _ => return Err("TOTP 비밀키는 Base32 문자열이어야 합니다.".into()),
        };
        buffer = (buffer << 5) | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    if bytes.is_empty() || bytes.len() > 128 {
        return Err("TOTP 비밀키 길이가 올바르지 않습니다.".into());
    }
    Ok(bytes)
}

/// RFC 6238 TOTP: 30-second step, HMAC-SHA1, 6 digits (standard authenticator).
pub fn totp_code(secret: &str, unix_seconds: u64) -> Result<String, String> {
    let key = decode_base32(secret)?;
    let counter = unix_seconds / 30;
    let mut mac = HmacSha1::new_from_slice(&key)
        .map_err(|_| "TOTP 계산을 시작하지 못했습니다.".to_string())?;
    mac.update(&counter.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let offset = (digest[digest.len() - 1] & 0x0f) as usize;
    let binary = ((digest[offset] as u32 & 0x7f) << 24)
        | ((digest[offset + 1] as u32) << 16)
        | ((digest[offset + 2] as u32) << 8)
        | (digest[offset + 3] as u32);
    Ok(format!("{:06}", binary % 1_000_000))
}

fn public_entry(record: &Value) -> Value {
    json!({
        "id": record["id"],
        "site": record["site"],
        "username": record["username"],
        "hasPassword": record["passwordSealed"].as_str().is_some_and(|value| !value.is_empty()),
        "hasTotp": record["totpSecretSealed"].as_str().is_some_and(|value| !value.is_empty()),
        "createdAt": record["createdAt"],
        "updatedAt": record["updatedAt"],
    })
}

pub fn list(state: &AppState) -> Vec<Value> {
    let mut rows: Vec<Value> = state
        .store
        .all(crate::kinds::personal::SITE_CREDENTIAL)
        .iter()
        .map(public_entry)
        .collect();
    rows.sort_by(|a, b| {
        a["site"].as_str().unwrap_or("").cmp(b["site"].as_str().unwrap_or(""))
    });
    rows
}

fn find_by_site(state: &AppState, site: &str) -> Option<Value> {
    state
        .store
        .all(crate::kinds::personal::SITE_CREDENTIAL)
        .into_iter()
        .find(|record| record["site"].as_str() == Some(site))
}

pub fn save(state: &AppState, body: &Value) -> Result<Value, String> {
    let site = normalize_site(body["site"].as_str().unwrap_or(""))?;
    let username = body["username"].as_str().unwrap_or("").trim().to_string();
    if username.is_empty() || username.chars().count() > 256
        || username.chars().any(char::is_control)
    {
        return Err("아이디는 1~256자이며 줄바꿈을 포함할 수 없습니다.".into());
    }
    let id = body["id"].as_str().filter(|value| !value.is_empty());
    let existing = match id {
        Some(id) => Some(
            state
                .store
                .get(crate::kinds::personal::SITE_CREDENTIAL, id)
                .ok_or("수정할 사이트 로그인을 찾을 수 없습니다.".to_string())?,
        ),
        None => None,
    };
    let id_owned = existing
        .as_ref()
        .and_then(|record| record["id"].as_str().map(str::to_string))
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    if find_by_site(state, &site).is_some_and(|record| record["id"].as_str() != Some(id_owned.as_str())) {
        return Err("이미 저장된 사이트입니다. 기존 항목을 수정하세요.".into());
    }
    let password_sealed = match body["password"].as_str() {
        Some(password) if !password.is_empty() => {
            if password.chars().count() > MAX_FIELD_CHARS {
                return Err("비밀번호가 너무 깁니다.".into());
            }
            let sealed = state.vault.seal(password);
            if sealed.is_empty() {
                return Err("비밀번호를 암호화하지 못했습니다.".into());
            }
            Some(sealed)
        }
        _ => existing
            .as_ref()
            .and_then(|record| record["passwordSealed"].as_str().map(str::to_string)),
    };
    let Some(password_sealed) = password_sealed else {
        return Err("비밀번호를 입력하세요.".into());
    };
    let clear_totp = body["removeTotp"].as_bool() == Some(true);
    let totp_secret = body["totpSecret"].as_str().map(str::trim).unwrap_or("");
    let totp_sealed = if clear_totp {
        None
    } else if !totp_secret.is_empty() {
        decode_base32(totp_secret)?;
        let sealed = state.vault.seal(totp_secret);
        if sealed.is_empty() {
            return Err("TOTP 비밀키를 암호화하지 못했습니다.".into());
        }
        Some(sealed)
    } else {
        existing
            .as_ref()
            .and_then(|record| record["totpSecretSealed"].as_str().map(str::to_string))
    };
    let now = now_rfc3339();
    let mut record = json!({
        "id": id_owned,
        "site": site,
        "username": username,
        "passwordSealed": password_sealed,
        "createdAt": existing.as_ref()
            .and_then(|record| record["createdAt"].as_str().map(str::to_string))
            .unwrap_or_else(|| now.clone()),
        "updatedAt": now,
    });
    if let Some(sealed) = totp_sealed {
        record["totpSecretSealed"] = json!(sealed);
    }
    let saved = state
        .store
        .put(crate::kinds::personal::SITE_CREDENTIAL, &record)
        .ok_or("사이트 로그인을 저장하지 못했습니다.".to_string())?;
    state.store.audit(
        "site_login.saved",
        json!({"id": saved["id"], "site": saved["site"], "hasTotp": saved["totpSecretSealed"].is_string()}),
    );
    Ok(public_entry(&saved))
}

pub fn remove(state: &AppState, id: &str) -> Result<bool, String> {
    if id.trim().is_empty() {
        return Err("삭제할 항목 ID가 필요합니다.".into());
    }
    let removed = state.store.remove(crate::kinds::personal::SITE_CREDENTIAL, id);
    if removed {
        state.store.audit("site_login.removed", json!({"id": id}));
    }
    Ok(removed)
}

/// Verifies the page host *first*, then decrypts the requested field. TOTP is
/// computed as the current 6-digit code; no plaintext leaves this function
/// except to the browser injection call, which never returns it.
pub fn secret_for_page(
    state: &AppState,
    site: &str,
    field: &str,
    page_url: &str,
) -> Result<String, String> {
    let field = field.trim().to_ascii_lowercase();
    if !matches!(field.as_str(), "password" | "totp") {
        return Err("field는 password 또는 totp만 지정할 수 있습니다.".into());
    }
    ensure_site_match(site, page_url)?;
    let normalized = normalize_site(site)?;
    let record = find_by_site(state, &normalized)
        .ok_or_else(|| format!("{}에 저장된 로그인 정보가 없습니다.", normalized))?;
    if field == "password" {
        let sealed = record["passwordSealed"]
            .as_str()
            .ok_or("저장된 비밀번호가 없습니다.")?;
        return state
            .vault
            .open_secret(sealed)
            .ok_or_else(|| "저장된 비밀번호를 복호화하지 못했습니다. 금고 키를 확인하세요.".to_string());
    }
    let sealed = record["totpSecretSealed"]
        .as_str()
        .ok_or("이 사이트에는 TOTP 비밀키가 저장되어 있지 않습니다.")?;
    let secret = state
        .vault
        .open_secret(sealed)
        .ok_or_else(|| "저장된 TOTP 비밀키를 복호화하지 못했습니다. 금고 키를 확인하세요.".to_string())?;
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    totp_code(&secret, unix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;

    fn temp_state(name: &str) -> (AppState, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "dominion-site-vault-{}-{}",
            name,
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let config = Config {
            port: 0,
            data_dir: root.clone(),
            web_dir: root.join("web"),
            workspace: root.clone(),
        };
        let state = AppState::new(
            config.clone(),
            Store::open(&config.db_path()).unwrap(),
            Vault::open(&config.key_path()),
        );
        (state, root)
    }

    #[test]
    fn totp_matches_rfc6238_vector() {
        let secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        assert_eq!(totp_code(secret, 59).unwrap(), "287082");
        assert_eq!(totp_code(secret, 1_111_111_109).unwrap(), "081804");
        assert!(decode_base32("not base32!!").is_err());
    }

    #[test]
    fn fill_secret_host_mismatch_is_blocked_before_decryption() {
        let (state, root) = temp_state("host-match");
        save(
            &state,
            &json!({
                "site": "https://bank.example/login",
                "username": "owner",
                "password": "S3cret-pw!",
                "totpSecret": "JBSWY3DPEHPK3PXP"
            }),
        )
        .unwrap();
        let blocked = secret_for_page(
            &state,
            "bank.example",
            "password",
            "https://evil.example/bank.example/login",
        )
        .unwrap_err();
        assert!(blocked.contains("일치하지 않"), "{blocked}");
        assert!(secret_for_page(
            &state,
            "bank.example",
            "totp",
            "https://evil.example/login"
        )
        .is_err());
        let same = secret_for_page(
            &state,
            "bank.example",
            "password",
            "https://BANK.example:443/account",
        )
        .unwrap();
        assert_eq!(same, "S3cret-pw!");
        let code = secret_for_page(
            &state,
            "bank.example",
            "totp",
            "https://bank.example/login",
        )
        .unwrap();
        assert_eq!(code.len(), 6);
        assert!(code.chars().all(|character| character.is_ascii_digit()));
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn public_views_and_records_never_contain_plaintext_secrets() {
        let (state, root) = temp_state("secrecy");
        let saved = save(
            &state,
            &json!({
                "site": "https://mail.example.com/inbox",
                "username": "owner",
                "password": "PLAINTEXT-PASSWORD-123",
                "totpSecret": "JBSWY3DPEHPK3PXP"
            }),
        )
        .unwrap();
        let listed = json!(list(&state));
        let stored_view = json!(state.store.all(crate::kinds::personal::SITE_CREDENTIAL));
        for visible in [&saved, &listed, &stored_view] {
            let text = visible.to_string();
            assert!(!text.contains("PLAINTEXT-PASSWORD-123"), "{text}");
            assert!(!text.contains("JBSWY3DPEHPK3PXP"), "{text}");
        }
        assert_eq!(saved["hasPassword"], true);
        assert_eq!(saved["hasTotp"], true);
        assert_eq!(saved["site"], "mail.example.com");
        assert!(state.store.get(crate::kinds::personal::SITE_CREDENTIAL, saved["id"].as_str().unwrap()).is_some());
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn vault_reopen_decrypts_saved_login_after_restart() {
        let (state, root) = temp_state("reopen");
        let config = state.config.clone();
        let store_path = config.db_path();
        let key_path = config.key_path();
        let saved = save(
            &state,
            &json!({
                "site": "reopen.example",
                "username": "owner",
                "password": "after-restart-secret"
            }),
        )
        .unwrap();
        drop(state);
        let reopened = AppState::new(
            config,
            Store::open(&store_path).unwrap(),
            Vault::open(&key_path),
        );
        assert_eq!(
            secret_for_page(
                &reopened,
                "reopen.example",
                "password",
                "https://reopen.example/login"
            )
            .unwrap(),
            "after-restart-secret"
        );
        assert_eq!(saved["site"], "reopen.example");
        drop(reopened);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn saving_keeps_blank_password_and_replaces_or_clears_totp() {
        let (state, root) = temp_state("update");
        let created = save(
            &state,
            &json!({
                "site": "update.example",
                "username": "owner",
                "password": "first-password",
                "totpSecret": "JBSWY3DPEHPK3PXP"
            }),
        )
        .unwrap();
        let id = created["id"].as_str().unwrap();
        let updated = save(
            &state,
            &json!({"id": id, "site": "update.example", "username": "owner2", "password": ""}),
        )
        .unwrap();
        assert_eq!(updated["username"], "owner2");
        assert_eq!(updated["hasTotp"], true);
        assert_eq!(
            secret_for_page(&state, "update.example", "password", "https://update.example/").unwrap(),
            "first-password"
        );
        let cleared = save(
            &state,
            &json!({"id": id, "site": "update.example", "username": "owner2", "password": "", "removeTotp": true}),
        )
        .unwrap();
        assert_eq!(cleared["hasTotp"], false);
        let duplicate = save(
            &state,
            &json!({"site": "update.example", "username": "other", "password": "other"}),
        );
        assert!(duplicate.unwrap_err().contains("이미 저장된 사이트"));
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }
}
