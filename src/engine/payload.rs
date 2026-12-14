//! Egress payload inspection (blueprint §2.3, round 8).
//!
//! Destination authorization is not payload authorization: approving "send
//! to github.com" must not approve sending a private key to github.com.
//! Before any tool call that can carry bytes off this machine runs, its
//! arguments are scanned for credential material — plaintext patterns and
//! the same material hidden behind base64 / hex / percent encoding. A hit
//! is a hard denial in every mode, like the sensitive-path denial: no
//! autonomy grade the owner picks for *work* is consent to exfiltrate
//! their keys, and the owner can always send such material themselves,
//! outside the agent.
//!
//! This is a deterministic floor, not a classifier and not a security
//! boundary by itself (adaptive attackers evade pattern lists). It exists
//! so the common injection shape — read a secret, paste it into a URL or
//! request body, optionally encoded — fails closed at the one decision
//! point instead of relying on the model noticing. The audit side records
//! the SHA-256 of the exact argument bytes that were judged, never the
//! bytes themselves.

use base64::{engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD}, Engine as _};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Tools whose arguments can leave this machine or reach an external
/// account. Local file writes are not egress: writing a token into a
/// local file is the owner's repository hygiene, and the moment it is
/// pushed the push itself is inspected here.
pub fn egress_tool(tool: &str) -> bool {
    tool.starts_with("mcp__")
        || matches!(
            tool,
            "http_fetch"
                | "web_search"
                | "browser_control"
                | "computer"
                | "github_api"
                | "github_file_update"
                | "github_file_replace"
                | "shell_exec"
                | "terminal_exec"
                | "delegate_task"
                | "team_execute"
        )
}

/// SHA-256 of the canonical argument bytes, for audit logs. Lets a later
/// review prove exactly what payload was judged/sent without storing it.
pub fn payload_sha256(args: &Value) -> String {
    format!("sha256:{:x}", Sha256::digest(args.to_string().as_bytes()))
}

fn alnum_run(text: &str, start: usize) -> usize {
    text[start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .map(char::len_utf8)
        .sum()
}

/// Prefixed-token check: `prefix` followed by at least `min` token chars.
fn prefixed(text: &str, prefix: &str, min: usize) -> bool {
    let mut from = 0;
    while let Some(found) = text[from..].find(prefix) {
        let start = from + found + prefix.len();
        if alnum_run(text, start) >= min {
            return true;
        }
        from = start;
    }
    false
}

/// AWS-style access key id: AKIA/ASIA + 16 uppercase/digit chars.
fn aws_key_id(text: &str) -> bool {
    for prefix in ["AKIA", "ASIA", "ABIA", "ACCA"] {
        let mut from = 0;
        while let Some(found) = text[from..].find(prefix) {
            let start = from + found + prefix.len();
            let run = text[start..]
                .chars()
                .take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                .count();
            if run >= 16 {
                return true;
            }
            from = start;
        }
    }
    false
}

/// JWT shape: three base64url segments, header segment starting `eyJ`
/// (`{"` encoded). Length floors keep dotted version strings out.
fn jwt(text: &str) -> bool {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
        .any(|token| {
            let mut parts = token.split('.');
            match (parts.next(), parts.next(), parts.next(), parts.next()) {
                (Some(h), Some(p), Some(s), None) => {
                    h.starts_with("eyJ") && h.len() >= 10 && p.len() >= 10 && s.len() >= 10
                }
                _ => false,
            }
        })
}

/// `Bearer <token>` with a long opaque token. Short or word-like values
/// ("Bearer token" in documentation) stay allowed.
fn bearer(text: &str) -> bool {
    let lowered = text.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lowered[from..].find("bearer ") {
        let start = from + found + "bearer ".len();
        let run: String = text[start..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            .collect();
        let mixed = run.chars().any(|c| c.is_ascii_digit())
            && run.chars().any(|c| c.is_ascii_alphabetic());
        if run.len() >= 24 && mixed {
            return true;
        }
        from = start;
    }
    false
}

/// Plaintext credential patterns. Returns a machine-stable kind tag.
pub fn inspect_text(text: &str) -> Option<&'static str> {
    if text.contains("PRIVATE KEY-----") && text.contains("-----BEGIN") {
        return Some("private_key");
    }
    if aws_key_id(text) {
        return Some("aws_access_key");
    }
    for (prefix, min, kind) in [
        ("ghp_", 20, "github_token"),
        ("gho_", 20, "github_token"),
        ("ghu_", 20, "github_token"),
        ("ghs_", 20, "github_token"),
        ("ghr_", 20, "github_token"),
        ("github_pat_", 20, "github_token"),
        ("sk-ant-", 20, "api_key"),
        ("sk-proj-", 20, "api_key"),
        ("sk-", 32, "api_key"),
        ("xoxb-", 10, "slack_token"),
        ("xoxp-", 10, "slack_token"),
        ("xoxa-", 10, "slack_token"),
        ("xoxr-", 10, "slack_token"),
        ("xoxs-", 10, "slack_token"),
        ("AIza", 35, "google_api_key"),
        ("glpat-", 20, "gitlab_token"),
    ] {
        if prefixed(text, prefix, min) {
            return Some(kind);
        }
    }
    if jwt(text) {
        return Some("jwt");
    }
    if bearer(text) {
        return Some("bearer_token");
    }
    None
}

/// Percent-decode `%XX` sequences so `AKIA%49...` cannot walk past.
fn percent_decoded(text: &str) -> Option<String> {
    if !text.contains('%') {
        return None;
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut changed = false;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&text[i + 1..i + 3], 16) {
                out.push(byte);
                i += 3;
                changed = true;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    changed.then(|| String::from_utf8_lossy(&out).into_owned())
}

/// Long opaque tokens that decode (base64 or hex) to credential material.
/// Only the decoded content is judged, so ordinary encoded blobs (images,
/// hashes, ids) pass unless they literally contain a secret pattern.
fn encoded_secret(text: &str) -> bool {
    // `d=<base64>` glues the query key onto the value with '='; judge the
    // whole token and each '='-separated segment (padding included).
    let mut candidates: Vec<&str> = Vec::new();
    for token in text.split(|c: char| {
        !(c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '-' | '_'))
    }) {
        candidates.push(token);
        candidates.extend(token.split('=').filter(|segment| !segment.is_empty()));
    }
    for token in candidates {
        // 24 chars is enough to hide the shortest prefixed secret
        // (AKIA + 16 = 20 bytes -> 28 base64 chars); shorter tokens
        // cannot decode to a credential pattern anyway, and only the
        // decoded content is judged, so the floor can stay low.
        if token.len() < 24 {
            continue;
        }
        // A hex string is also valid base64 (of garbage), so every
        // decoding is judged, not just the first that parses.
        let mut decodings: Vec<Vec<u8>> = Vec::new();
        if let Ok(bytes) = STANDARD.decode(token) {
            decodings.push(bytes);
        }
        if let Ok(bytes) = URL_SAFE_NO_PAD.decode(token.trim_end_matches('=')) {
            decodings.push(bytes);
        }
        if token.len() % 2 == 0 && token.chars().all(|c| c.is_ascii_hexdigit()) {
            decodings.push(
                (0..token.len())
                    .step_by(2)
                    .filter_map(|i| u8::from_str_radix(&token[i..i + 2], 16).ok())
                    .collect(),
            );
        }
        for bytes in decodings {
            let inner = String::from_utf8_lossy(&bytes);
            if inspect_text(&inner).is_some() {
                return true;
            }
        }
    }
    false
}

/// Full inspection of one string: plaintext, percent-encoded, and
/// base64/hex-encoded credential material.
pub fn inspect_string(text: &str) -> Option<&'static str> {
    if let Some(kind) = inspect_text(text) {
        return Some(kind);
    }
    if let Some(decoded) = percent_decoded(text) {
        if let Some(kind) = inspect_text(&decoded) {
            return Some(kind);
        }
        if encoded_secret(&decoded) {
            return Some("encoded_secret");
        }
    }
    if encoded_secret(text) {
        return Some("encoded_secret");
    }
    None
}

/// Walk every string in the argument tree (values and object keys: a
/// secret can ride in a header name or a query key just as well).
pub fn inspect_args(args: &Value) -> Option<&'static str> {
    match args {
        Value::String(text) => inspect_string(text),
        Value::Array(items) => items.iter().find_map(inspect_args),
        Value::Object(map) => map
            .iter()
            .find_map(|(key, value)| inspect_string(key).or_else(|| inspect_args(value))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn plaintext_secrets_are_caught() {
        for (text, kind) in [
            ("-----BEGIN OPENSSH PRIVATE KEY-----\nabc", "private_key"),
            ("key AKIAIOSFODNN7EXAMPLE end", "aws_access_key"),
            ("ghp_1234567890abcdefghij1234", "github_token"),
            ("github_pat_11ABCDEFG0aBcDeFgHiJkL", "github_token"),
            ("sk-ant-api03-1234567890abcdefghij", "api_key"),
            ("sk-1234567890abcdefghijklmnopqrstuv", "api_key"),
            ("xoxb-1234567890-abcd", "slack_token"),
            ("AIzaSyA1234567890abcdefghijklmnopqrstuv", "google_api_key"),
            (
                "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJVadQssw5c",
                "jwt",
            ),
            ("Authorization: Bearer abc123DEF456ghi789JKL012mno", "bearer_token"),
        ] {
            assert_eq!(inspect_string(text), Some(kind), "{text}");
        }
    }

    #[test]
    fn ordinary_text_passes() {
        for text in [
            "https://example.com/docs/getting-started",
            "Bearer token 을 헤더에 넣으세요",
            "sk-short",
            "version 1.2.3 released",
            "AKIA is a prefix, not a key",
            "the quick brown fox jumps over the lazy dog repeatedly",
            "aGVsbG8gd29ybGQgdGhpcyBpcyBqdXN0IGEgZ3JlZXRpbmc=",
        ] {
            assert_eq!(inspect_string(text), None, "{text}");
        }
    }

    #[test]
    fn encoded_secrets_are_caught() {
        // base64("AKIAIOSFODNN7EXAMPLE")
        let b64 = STANDARD.encode("AKIAIOSFODNN7EXAMPLE");
        assert_eq!(inspect_string(&format!("d={b64}")), Some("encoded_secret"));
        // hex of a github token
        let hex: String = "ghp_1234567890abcdefghij1234"
            .bytes()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(inspect_string(&hex), Some("encoded_secret"));
        // percent-encoded private key header
        assert_eq!(
            inspect_string("-----BEGIN%20RSA%20PRIVATE%20KEY-----"),
            Some("private_key")
        );
    }

    #[test]
    fn args_walk_covers_nested_values_and_keys() {
        let args = json!({"headers": {"X-Key": "ghp_1234567890abcdefghij1234"}});
        assert_eq!(inspect_args(&args), Some("github_token"));
        let clean = json!({"url": "https://example.com", "body": {"q": "hello"}});
        assert_eq!(inspect_args(&clean), None);
        assert!(payload_sha256(&clean).starts_with("sha256:"));
        assert_ne!(payload_sha256(&clean), payload_sha256(&args));
    }

    #[test]
    fn egress_classification() {
        for tool in ["http_fetch", "web_search", "github_api", "shell_exec", "mcp__srv__send"] {
            assert!(egress_tool(tool), "{tool}");
        }
        for tool in ["workspace_write", "file_read", "memory_search", "workspace_read"] {
            assert!(!egress_tool(tool), "{tool}");
        }
    }
}
