//! Local engine identity proof.
//!
//! A process squatting on the well-known local port must not be trusted as
//! the user's engine just because its health response carries the right
//! constant strings. Instead the engine owns a secret token that never
//! travels over HTTP: it is generated on first start, stored in the data
//! directory with owner-only permissions, and verifiers that can read that
//! file ask the engine to prove possession by answering a fresh challenge
//! with an HMAC of the nonce. A squatter cannot forge the proof without
//! the token, and the token itself is never sent, so it cannot be captured
//! and replayed.
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::path::{Path, PathBuf};

/// Environment override for the identity token (tests, managed installs).
pub const TOKEN_ENV: &str = "DOMINION_ENGINE_TOKEN";
/// Environment override pointing at a token file outside the data directory.
pub const TOKEN_FILE_ENV: &str = "DOMINION_IDENTITY_FILE";
/// Header carrying the verifier's fresh nonce to `/api/health`.
pub const CHALLENGE_HEADER: &str = "x-dominion-challenge";

const TOKEN_FILE_NAME: &str = "engine-identity.token";
const MIN_TOKEN_LEN: usize = 32;

pub fn token_path(data_dir: &Path) -> PathBuf {
    data_dir.join(TOKEN_FILE_NAME)
}

fn usable(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (trimmed.len() >= MIN_TOKEN_LEN).then(|| trimmed.to_string())
}

fn env_token() -> Option<String> {
    std::env::var(TOKEN_ENV).ok().and_then(|value| usable(&value))
}

fn read_token_file(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|value| usable(&value))
}

/// Load the token for verification only. Never creates a token: a verifier
/// that minted its own would "prove" nothing about the running engine.
pub fn load_token(data_dir: &Path) -> Option<String> {
    if let Some(token) = env_token() {
        return Some(token);
    }
    if let Some(path) = std::env::var_os(TOKEN_FILE_ENV) {
        if let Some(token) = read_token_file(Path::new(&path)) {
            return Some(token);
        }
    }
    read_token_file(&token_path(data_dir))
}

/// Load the engine's token, generating and persisting one on first start.
/// The file is written only when the data directory already exists, so
/// constructing state in tests or read-only contexts has no side effects
/// beyond the returned in-memory token.
pub fn load_or_create_token(data_dir: &Path) -> String {
    if let Some(token) = load_token(data_dir) {
        return token;
    }
    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    if data_dir.is_dir() {
        let path = token_path(data_dir);
        if write_owner_only(&path, &token).is_ok() {
            // Another engine may have won the race; prefer the stored token
            // so every verifier reading the file agrees with this process.
            if let Some(stored) = read_token_file(&path) {
                return stored;
            }
        }
    }
    token
}

fn write_owner_only(path: &Path, token: &str) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(token.as_bytes())?;
        file.write_all(b"\n")
    }
    #[cfg(not(unix))]
    {
        // Windows inherits the data directory ACL, which is per-user for
        // the installed app. create_new still avoids clobbering a token a
        // concurrently started engine just wrote.
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        file.write_all(token.as_bytes())?;
        file.write_all(b"\n")
    }
}

/// Load or create a named owner-only token file in the data directory.
/// Used for the sensitive-write owner token, separate from the engine
/// identity token so presenting one never compromises the other.
pub fn load_or_create_named_token(data_dir: &Path, file_name: &str) -> String {
    let path = data_dir.join(file_name);
    if let Some(token) = read_token_file(&path) {
        return token;
    }
    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    if data_dir.is_dir() && write_owner_only(&path, &token).is_ok() {
        if let Some(stored) = read_token_file(&path) {
            return stored;
        }
    }
    token
}

/// Constant-time equality for token comparison.
pub fn tokens_equal(expected: &str, presented: &str) -> bool {
    let (expected, presented) = (expected.as_bytes(), presented.as_bytes());
    if expected.len() != presented.len() {
        return false;
    }
    expected.iter().zip(presented).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

/// HMAC-SHA256 proof that the responder holds `token`, bound to `nonce`.
pub fn proof(token: &str, nonce: &str) -> String {
    let mut mac =
        Hmac::<Sha256>::new_from_slice(token.as_bytes()).expect("HMAC accepts any key length");
    mac.update(b"dominion-engine-identity-v1:");
    mac.update(nonce.as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Verify a proof in constant time over the proof bytes.
pub fn verify_proof(token: &str, nonce: &str, candidate: &str) -> bool {
    let expected = proof(token, nonce);
    let (expected, candidate) = (expected.as_bytes(), candidate.as_bytes());
    if expected.len() != candidate.len() {
        return false;
    }
    expected
        .iter()
        .zip(candidate)
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proof_requires_the_token_and_the_fresh_nonce() {
        let token = "a".repeat(64);
        let answer = proof(&token, "nonce-1");
        assert!(verify_proof(&token, "nonce-1", &answer));
        assert!(!verify_proof(&token, "nonce-2", &answer));
        assert!(!verify_proof(&"b".repeat(64), "nonce-1", &answer));
        assert!(!verify_proof(&token, "nonce-1", "00"));
        assert!(!verify_proof(&token, "nonce-1", ""));
    }

    #[test]
    fn token_is_created_once_and_reused() {
        let dir = std::env::temp_dir().join(format!("dominion-identity-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = load_or_create_token(&dir);
        assert!(first.len() >= MIN_TOKEN_LEN);
        assert_eq!(load_token(&dir).as_deref(), Some(first.as_str()));
        assert_eq!(load_or_create_token(&dir), first);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(token_path(&dir))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn verification_load_never_creates_a_token() {
        let dir = std::env::temp_dir().join(format!("dominion-identity-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(load_token(&dir).is_none());
        assert!(!token_path(&dir).exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
