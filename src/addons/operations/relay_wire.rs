//! Outbound relay wire protocol (blueprint §2.10 / §8 limit 2).
//!
//! The relay is a blind mailbox: the desktop and the phone both connect
//! *outbound* to it, the gateway itself never binds a public address, and
//! the relay only ever stores ciphertext envelopes. This file is
//! deliberately self-contained (no `crate::` dependencies) so the same code
//! builds into the desktop binary and into the standalone
//! `dominion-relay` server binary.
//!
//! Pairing: the desktop shows a QR payload carrying the relay URL, its
//! X25519 public key and a single-use 256-bit pairing token. The phone
//! claims the pairing at the relay with that token; the relay binds the
//! two mailboxes once and then forgets the token (only its hash is kept,
//! and only until claim/expiry).
//!
//! End-to-end encryption: every message uses a fresh ephemeral X25519 key
//! combined with the static-static shared secret, run through HKDF-SHA256
//! salted with the pairing-token hash, then ChaCha20-Poly1305 with the
//! envelope header as AAD. Consequences:
//! - door check rejects plaintext-named fields only; it cannot prove a
//!   ciphertext field is really ciphertext.
//! - KNOWN GAP: claiming presents the pairing token itself, so a malicious
//!   relay could register its own phone key. Phone->desktop stays safe;
//!   desktop->phone does not until claim uses a hash-proof presentation.
//! - Replay is NOT stopped here: relay UNIQUE + ack deletion + inbox dedupe.
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    ChaCha20Poly1305, Nonce,
};
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path as FsPath;
use std::sync::{Arc, Mutex};
pub const PAIRING_TTL_SECONDS: i64 = 600;
pub const ENVELOPE_TTL_SECONDS: i64 = 7 * 24 * 3600;
pub const MAX_ENVELOPE_BYTES: usize = 64 * 1024;
pub const MAX_MAILBOX_ENVELOPES: usize = 1_000;
pub const QR_PREFIX: &str = "dominion-pair:v1:";


// ---------------------------------------------------------------------------
// X25519 (RFC 7748). Implemented here because the build environment
// cannot fetch new crates; verified against the RFC test vectors below.
// Radix-2^51 field arithmetic mod 2^255-19, Montgomery ladder with
// constant-time conditional swaps. Swap this for an audited crate
// (x25519-dalek) when the dependency can be fetched; the API mirrors it.
// ---------------------------------------------------------------------------

const MASK51: u64 = (1u64 << 51) - 1;
#[derive(Clone, Copy)]
struct Fe([u64; 5]);
impl Fe {
    fn zero() -> Self { Fe([0; 5]) }
    fn one() -> Self { Fe([1, 0, 0, 0, 0]) }

    fn carry(mut self) -> Self {
        for _ in 0..2 {
            let mut c = self.0[0] >> 51;
            self.0[1] += c;
            self.0[0] &= MASK51;
            c = self.0[1] >> 51;
            self.0[2] += c;
            self.0[1] &= MASK51;
            c = self.0[2] >> 51;
            self.0[3] += c;
            self.0[2] &= MASK51;
            c = self.0[3] >> 51;
            self.0[4] += c;
            self.0[3] &= MASK51;
            c = self.0[4] >> 51;
            self.0[0] += c * 19;
            self.0[4] &= MASK51;
        }
        self
    }

    fn add(self, other: Fe) -> Fe {
        Fe([
            self.0[0] + other.0[0],
            self.0[1] + other.0[1],
            self.0[2] + other.0[2],
            self.0[3] + other.0[3],
            self.0[4] + other.0[4],
        ])
        .carry()
    }

    fn sub(self, other: Fe) -> Fe {
        // self + 2p - other, limbs stay non-negative.
        const TWO_P: [u64; 5] = [
            (1u64 << 52) - 38,
            (1u64 << 52) - 2,
            (1u64 << 52) - 2,
            (1u64 << 52) - 2,
            (1u64 << 52) - 2,
        ];
        Fe([
            self.0[0] + TWO_P[0] - other.0[0],
            self.0[1] + TWO_P[1] - other.0[1],
            self.0[2] + TWO_P[2] - other.0[2],
            self.0[3] + TWO_P[3] - other.0[3],
            self.0[4] + TWO_P[4] - other.0[4],
        ])
        .carry()
    }

    fn mul(self, other: Fe) -> Fe {
        let (h, g) = (self.0, other.0);
        let s = [
            h[0] as u128 * g[0] as u128
                + 19 * (h[1] as u128 * g[4] as u128 + h[2] as u128 * g[3] as u128
                    + h[3] as u128 * g[2] as u128 + h[4] as u128 * g[1] as u128),
            h[0] as u128 * g[1] as u128 + h[1] as u128 * g[0] as u128
                + 19 * (h[2] as u128 * g[4] as u128 + h[3] as u128 * g[3] as u128
                    + h[4] as u128 * g[2] as u128),
            h[0] as u128 * g[2] as u128 + h[1] as u128 * g[1] as u128
                + h[2] as u128 * g[0] as u128
                + 19 * (h[3] as u128 * g[4] as u128 + h[4] as u128 * g[3] as u128),
            h[0] as u128 * g[3] as u128 + h[1] as u128 * g[2] as u128
                + h[2] as u128 * g[1] as u128 + h[3] as u128 * g[0] as u128
                + 19 * (h[4] as u128 * g[4] as u128),
            h[0] as u128 * g[4] as u128 + h[1] as u128 * g[3] as u128
                + h[2] as u128 * g[2] as u128 + h[3] as u128 * g[1] as u128
                + h[4] as u128 * g[0] as u128,
        ];
        let mut out = [0u64; 5];
        let mut carry = 0u128;
        for i in 0..5 {
            let total = s[i] + carry;
            out[i] = (total as u64) & MASK51;
            carry = total >> 51;
        }
        out[0] += (carry as u64) * 19;
        Fe(out).carry()
    }

    fn sqr(self) -> Fe { self.mul(self) }

    fn mul_small(self, n: u64) -> Fe {
        let mut out = [0u64; 5];
        let mut carry = 0u128;
        for i in 0..5 {
            let total = self.0[i] as u128 * n as u128 + carry;
            out[i] = (total as u64) & MASK51;
            carry = total >> 51;
        }
        out[0] += (carry as u64) * 19;
        Fe(out).carry()
    }

    fn inv(self) -> Fe {
        // Fermat: self^(p-2), p-2 = 2^255 - 21.
        let mut result = Fe::one();
        for t in (0..=254i32).rev() {
            result = result.sqr();
            let bit = if t >= 5 { 1 } else { (0xEBu32 >> t) & 1 };
            // p-2 bits: low byte 0xEB, bits 8..=254 all one except bit 255.
            let bit = if t >= 8 { 1 } else { bit };
            if bit == 1 {
                result = result.mul(self);
            }
        }
        result
    }

    fn cswap(&mut self, other: &mut Fe, swap: u64) {
        let mask = 0u64.wrapping_sub(swap & 1);
        for i in 0..5 {
            let t = mask & (self.0[i] ^ other.0[i]);
            self.0[i] ^= t;
            other.0[i] ^= t;
        }
    }

    fn from_bytes(bytes: &[u8; 32]) -> Fe {
        let load = |offset: usize| -> u64 {
            let mut buf = [0u8; 8];
            let take = (32 - offset).min(8);
            buf[..take].copy_from_slice(&bytes[offset..offset + take]);
            u64::from_le_bytes(buf)
        };
        Fe([
            load(0) & MASK51,
            (load(6) >> 3) & MASK51,
            (load(12) >> 6) & MASK51,
            (load(19) >> 1) & MASK51,
            (load(24) >> 12) & MASK51,
        ])
    }

    fn to_bytes(self) -> [u8; 32] {
        // Fully reduce: value + 19 >= 2^255 iff value >= p.
        let h = self.carry().carry();
        let mut plus = h.0;
        plus[0] += 19;
        // Carry without the mod-p fold to detect overflow past 2^255.
        for i in 0..4 {
            let c = plus[i] >> 51;
            plus[i + 1] += c;
            plus[i] &= MASK51;
        }
        let limbs = if plus[4] >> 51 != 0 {
            plus[4] &= MASK51;
            plus
        } else {
            h.0
        };
        let mut out = [0u8; 32];
        let mut acc: u128 = 0;
        let mut acc_bits = 0u32;
        let mut pos = 0usize;
        for limb in limbs {
            acc |= (limb as u128) << acc_bits;
            acc_bits += 51;
            while acc_bits >= 8 {
                out[pos] = acc as u8;
                acc >>= 8;
                acc_bits -= 8;
                pos += 1;
            }
        }
        out[pos] = acc as u8;
        out[31] &= 0x7f;
        out
    }
}

fn x25519(scalar: &[u8; 32], u_bytes: &[u8; 32]) -> [u8; 32] {
    let mut k = *scalar;
    k[0] &= 248;
    k[31] &= 127;
    k[31] |= 64;
    let mut u = *u_bytes;
    u[31] &= 127;
    let x1 = Fe::from_bytes(&u);
    let (mut x2, mut z2, mut x3, mut z3) = (Fe::one(), Fe::zero(), x1, Fe::one());
    let mut swap = 0u64;
    for t in (0..=254i32).rev() {
        let bit = ((k[(t / 8) as usize] >> (t % 8)) & 1) as u64;
        swap ^= bit;
        x2.cswap(&mut x3, swap);
        z2.cswap(&mut z3, swap);
        swap = bit;
        let a = x2.add(z2);
        let aa = a.sqr();
        let b = x2.sub(z2);
        let bb = b.sqr();
        let e = aa.sub(bb);
        let c = x3.add(z3);
        let d = x3.sub(z3);
        let da = d.mul(a);
        let cb = c.mul(b);
        x3 = da.add(cb).sqr();
        z3 = x1.mul(da.sub(cb).sqr());
        x2 = aa.mul(bb);
        z2 = e.mul(aa.add(e.mul_small(121665)));
    }
    x2.cswap(&mut x3, swap);
    z2.cswap(&mut z3, swap);
    x2.mul(z2.inv()).to_bytes()
}

#[derive(Clone)]
struct StaticSecret([u8; 32]);
impl StaticSecret {
    fn random() -> Self {
        StaticSecret(random_bytes::<32>())
    }
    fn to_bytes(&self) -> [u8; 32] {
        self.0
    }
    fn diffie_hellman(&self, peer: &PublicKey) -> SharedSecret {
        SharedSecret(x25519(&self.0, &peer.0))
    }
}

impl From<[u8; 32]> for StaticSecret {
    fn from(bytes: [u8; 32]) -> Self {
        StaticSecret(bytes)
    }
}

#[derive(Clone, Copy)]
struct PublicKey([u8; 32]);
impl PublicKey {
    fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl From<&StaticSecret> for PublicKey {
    fn from(secret: &StaticSecret) -> Self {
        let mut base = [0u8; 32];
        base[0] = 9;
        PublicKey(x25519(&secret.0, &base))
    }
}

impl From<[u8; 32]> for PublicKey {
    fn from(bytes: [u8; 32]) -> Self {
        PublicKey(bytes)
    }
}

struct SharedSecret([u8; 32]);
impl SharedSecret {
    fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

#[cfg(test)]
mod x25519_tests {
    use super::{validate_relay_url, x25519};
    #[test]
    fn relay_url_loopback_must_be_exact_host() {
        for ok in ["https://relay.example.com", "http://127.0.0.1:4319", "http://localhost:4319"] {
            assert!(validate_relay_url(ok).is_ok(), "{ok}"); }
        for bad in ["http://localhost.evil.com", "http://127.0.0.1.evil.com", "http://evil.com"] {
            assert!(validate_relay_url(bad).is_err(), "{bad}"); } }

    fn hex32(text: &str) -> [u8; 32] {
        let mut out = [0u8; 32];
        for i in 0..32 {
            out[i] = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).unwrap();
        }
        out
    }

    #[test]
    fn rfc7748_test_vectors() {
        // RFC 7748 §5.2 vector 1.
        let out = x25519(
            &hex32("a546e36bf0527c9d3b16154b82465edd62144c0ac1fc5a18506a2244ba449ac4"),
            &hex32("e6db6867583030db3594c1a424b15f7c726624ec26b3353b10a903a6d0ab1c4c"),
        );
        assert_eq!(
            out,
            hex32("c3da55379de9c6908e94ea4df28d084f32eccf03491c71f754b4075577a28552")
        );
        // RFC 7748 §6.1: Alice's public key from her private key.
        let mut base = [0u8; 32];
        base[0] = 9;
        let alice_pub = x25519(
            &hex32("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a"),
            &base,
        );
        assert_eq!(
            alice_pub,
            hex32("8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a")
        );
    }
}

fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes
}

fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn unb64(text: &str) -> Result<Vec<u8>, String> {
    URL_SAFE_NO_PAD
        .decode(text)
        .map_err(|_| "base64 형식이 아닙니다.".to_string())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Constant-time equality for token hashes.
fn ct_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

// ---------------------------------------------------------------------------
// Device identity + pairing payload (the QR content)
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct DeviceIdentity {
    pub device_id: String,
    secret: StaticSecret,
}

impl DeviceIdentity {
    pub fn generate(device_id: impl Into<String>) -> Self {
        Self {
            device_id: device_id.into(),
            secret: StaticSecret::random(),
        }
    }

    /// Restore from the 32-byte secret the desktop keeps sealed in its
    /// vault. The secret itself never leaves the device.
    pub fn from_secret_bytes(device_id: impl Into<String>, bytes: [u8; 32]) -> Self {
        Self {
            device_id: device_id.into(),
            secret: StaticSecret::from(bytes),
        }
    }

    pub fn secret_bytes(&self) -> [u8; 32] {
        self.secret.to_bytes()
    }

    pub fn public_key_b64(&self) -> String {
        b64(PublicKey::from(&self.secret).as_bytes())
    }
}

/// What the QR code carries. The token is the pairing secret: whoever
/// scans the code proves physical proximity to the desktop screen.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PairingOffer {
    pub relay_url: String,
    pub desktop_id: String,
    pub desktop_public_key: String,
    pub pairing_id: String,
    pub pairing_token: String,
    pub expires_at: i64,
}

impl PairingOffer {
    pub fn to_qr_payload(&self) -> String {
        format!(
            "{QR_PREFIX}{}",
            b64(serde_json::to_string(self).unwrap_or_default().as_bytes())
        )
    }

    pub fn from_qr_payload(payload: &str) -> Result<Self, String> {
        let encoded = payload
            .trim()
            .strip_prefix(QR_PREFIX)
            .ok_or("DOMINION 페어링 QR이 아닙니다.")?;
        let bytes = unb64(encoded)?;
        let offer: PairingOffer =
            serde_json::from_slice(&bytes).map_err(|_| "페어링 QR 내용이 깨졌습니다.".to_string())?;
        if offer.expires_at < now_seconds() {
            return Err("페어링 QR이 만료됐습니다. 컴퓨터에서 새 QR을 띄우십시오.".into());
        }
        validate_relay_url(&offer.relay_url)?;
        Ok(offer)
    }
}

/// Relay URLs must be HTTPS, except loopback HTTP for local testing.
/// A plaintext relay hop would expose metadata and pairing claims.
pub fn validate_relay_url(url: &str) -> Result<(), String> {
    let url = url.trim().trim_end_matches('/');
    if url.starts_with("https://") && url.len() > "https://".len() {
        return Ok(());
    }
    if let Some(rest) = url.strip_prefix("http://") { // exact host, no prefix tricks
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        let host = host.rsplit('@').next().unwrap_or(host).split(':').next().unwrap_or(host);
        if matches!(host, "127.0.0.1" | "localhost" | "[::1]") { return Ok(()); }
    }
    Err("중계 주소는 HTTPS여야 합니다(로컬 테스트만 127.0.0.1 HTTP 허용). 평문 중계는 거부합니다.".into())
}

// ---------------------------------------------------------------------------
// Sealed envelope
// ---------------------------------------------------------------------------

/// The only thing the relay stores. Header fields are routing metadata;
/// everything meaningful is inside `ciphertext`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Envelope {
    pub id: String,
    pub pairing_id: String,
    pub from_device: String,
    pub to_device: String,
    pub ephemeral_public_key: String,
    pub nonce: String,
    pub ciphertext: String,
    pub created_at: i64,
    pub expires_at: i64,
    /// Relay-assigned mailbox sequence; 0 until stored.
    #[serde(default)]
    pub seq: u64,
}

impl Envelope {
    fn aad(&self) -> Vec<u8> {
        format!(
            "dominion-relay-v1|{}|{}|{}|{}|{}|{}",
            self.pairing_id, self.from_device, self.to_device, self.id, self.created_at,
            self.expires_at
        )
        .into_bytes()
    }

    /// Refuse anything that looks like plaintext. The relay calls this on
    /// every submission; a client bug that tries to send a readable body
    /// fails loudly instead of leaking to the relay.
    pub fn validate_ciphertext_only(raw: &Value) -> Result<(), String> {
        for forbidden in ["plaintext", "body", "content", "text", "message", "payload"] {
            if raw.get(forbidden).is_some() {
                return Err(format!(
                    "평문 필드({forbidden})가 있는 봉투는 중계가 거부합니다. 종단 암호화된 봉투만 받습니다."
                ));
            }
        }
        Ok(())
    }
}

/// Plaintext shape inside the seal. `id` + `expires_at` give replay and
/// staleness protection on the receiving side.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RelayMessage {
    pub id: String,
    /// "instruction" (phone -> desktop) or "report" (desktop -> phone).
    pub kind: String,
    pub grade: String,
    pub risky: bool,
    pub text: String,
    pub created_at: i64,
    pub expires_at: i64,
}

fn hkdf_sha256(ikm: &[u8], salt: &[u8], info: &[u8]) -> [u8; 32] {
    // RFC 5869 HKDF with SHA-256, single 32-byte output block.
    let mut extract = <Hmac<Sha256> as Mac>::new_from_slice(salt).expect("hmac key");
    extract.update(ikm);
    let prk = extract.finalize().into_bytes();
    let mut expand = <Hmac<Sha256> as Mac>::new_from_slice(&prk).expect("hmac key");
    expand.update(info);
    expand.update(&[1u8]);
    expand.finalize().into_bytes().into()
}

fn message_key(
    ephemeral_shared: &[u8; 32],
    static_shared: &[u8; 32],
    pairing_token_hash: &str,
    pairing_id: &str,
) -> [u8; 32] {
    let mut ikm = Vec::with_capacity(64);
    ikm.extend_from_slice(ephemeral_shared);
    ikm.extend_from_slice(static_shared);
    hkdf_sha256(
        &ikm,
        pairing_token_hash.as_bytes(),
        format!("dominion-relay-v1|{pairing_id}").as_bytes(),
    )
}

/// A paired endpoint: identity + peer public key + the pairing secret
/// hash both sides derived from the QR token.
#[derive(Clone)]
pub struct PairedEndpoint {
    pub identity: DeviceIdentity,
    pub peer_id: String,
    pub peer_public_key: [u8; 32],
    pub pairing_id: String,
    pub pairing_token_hash: String,
}

impl PairedEndpoint {
    pub fn new(
        identity: DeviceIdentity,
        peer_id: String,
        peer_public_key_b64: &str,
        pairing_id: String,
        pairing_token: &str,
    ) -> Result<Self, String> {
        let peer_bytes = unb64(peer_public_key_b64)?;
        let peer_public_key: [u8; 32] = peer_bytes
            .try_into()
            .map_err(|_| "상대 기기 공개키 길이가 맞지 않습니다.".to_string())?;
        Ok(Self {
            identity,
            peer_id,
            peer_public_key,
            pairing_id,
            pairing_token_hash: sha256_hex(pairing_token.as_bytes()),
        })
    }

    pub fn seal(&self, message: &RelayMessage) -> Result<Envelope, String> {
        let ephemeral = StaticSecret::random();
        let peer = PublicKey::from(self.peer_public_key);
        let ephemeral_shared = ephemeral.diffie_hellman(&peer);
        let static_shared = self.identity.secret.diffie_hellman(&peer);
        if ephemeral_shared.as_bytes() == &[0u8; 32] || static_shared.as_bytes() == &[0u8; 32] {
            return Err("상대 공개키가 유효하지 않습니다.".into());
        }
        let key = message_key(
            ephemeral_shared.as_bytes(),
            static_shared.as_bytes(),
            &self.pairing_token_hash,
            &self.pairing_id,
        );
        let mut envelope = Envelope {
            id: message.id.clone(),
            pairing_id: self.pairing_id.clone(),
            from_device: self.identity.device_id.clone(),
            to_device: self.peer_id.clone(),
            ephemeral_public_key: b64(PublicKey::from(&ephemeral).as_bytes()),
            nonce: b64(&random_bytes::<12>()),
            ciphertext: String::new(),
            created_at: message.created_at,
            expires_at: message.expires_at,
            seq: 0,
        };
        let nonce_bytes = unb64(&envelope.nonce)?;
        let plaintext = serde_json::to_vec(message).map_err(|e| e.to_string())?;
        let ciphertext = ChaCha20Poly1305::new((&key).into())
            .encrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: &plaintext,
                    aad: &envelope.aad(),
                },
            )
            .map_err(|_| "암호화에 실패했습니다.".to_string())?;
        envelope.ciphertext = b64(&ciphertext);
        Ok(envelope)
    }

    pub fn open(&self, envelope: &Envelope) -> Result<RelayMessage, String> {
        if envelope.pairing_id != self.pairing_id
            || envelope.to_device != self.identity.device_id
            || envelope.from_device != self.peer_id
        {
            return Err("이 페어링의 봉투가 아닙니다.".into());
        }
        if envelope.expires_at < now_seconds() {
            return Err("만료된 봉투라 열지 않습니다.".into());
        }
        let ephemeral_bytes = unb64(&envelope.ephemeral_public_key)?;
        let ephemeral_key: [u8; 32] = ephemeral_bytes
            .try_into()
            .map_err(|_| "임시 공개키 길이가 맞지 않습니다.".to_string())?;
        let peer = PublicKey::from(self.peer_public_key);
        let ephemeral_shared = self
            .identity
            .secret
            .diffie_hellman(&PublicKey::from(ephemeral_key));
        let static_shared = self.identity.secret.diffie_hellman(&peer);
        if ephemeral_shared.as_bytes() == &[0u8; 32] || static_shared.as_bytes() == &[0u8; 32] {
            return Err("봉투의 키가 유효하지 않습니다.".into());
        }
        let key = message_key(
            ephemeral_shared.as_bytes(),
            static_shared.as_bytes(),
            &self.pairing_token_hash,
            &self.pairing_id,
        );
        let nonce_bytes = unb64(&envelope.nonce)?;
        if nonce_bytes.len() != 12 {
            return Err("봉투 nonce 길이가 맞지 않습니다.".into());
        }
        let ciphertext = unb64(&envelope.ciphertext)?;
        let plaintext = ChaCha20Poly1305::new((&key).into())
            .decrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: &ciphertext,
                    aad: &envelope.aad(),
                },
            )
            .map_err(|_| "봉투 인증에 실패했습니다. 변조됐거나 다른 페어링의 봉투입니다.".to_string())?;
        let message: RelayMessage =
            serde_json::from_slice(&plaintext).map_err(|_| "봉투 내용이 깨졌습니다.".to_string())?;
        if message.id != envelope.id || message.expires_at != envelope.expires_at {
            return Err("봉투 겉면과 속 내용이 다릅니다.".into());
        }
        if message.expires_at < now_seconds() {
            return Err("만료된 지시라 실행하지 않습니다.".into());
        }
        Ok(message)
    }
}

// ---------------------------------------------------------------------------
// Relay server: blind mailbox. Stores ciphertext only, in SQLite, bounded.
//
// Pairings, mailbox envelopes, per-pairing sequence counters and the
// wake outbox all live in one SQLite database, so a relay restart loses
// nothing: claimed pairings stay claimed, unclaimed offers stay claimable
// until expiry, and undelivered envelopes stay deliverable with their
// original seq (never reused, so client cursors stay valid).
//
// Push is a wake signal, never content: posting an envelope writes a
// `wake_outbox` record (recipient + pending count + latest seq) in the
// same transaction as the envelope, then wakes long-pollers. A phone or
// desktop either long-polls `/wake` (count only, no ciphertext) and then
// fetches envelopes, or long-polls the envelopes endpoint directly; both
// wait on the same notify instead of busy-polling. A real APNs/FCM push,
// when added, carries exactly the wake payload: a count, nothing else.
// ---------------------------------------------------------------------------

#[derive(Clone, Default)]
struct PairingRecord {
    desktop_id: String,
    desktop_public_key: String,
    desktop_token_hash: String,
    pairing_token_hash: String,
    expires_at: i64,
    phone_id: Option<String>,
    phone_public_key: Option<String>,
    phone_token_hash: Option<String>,
    next_seq: u64,
}

const RELAY_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS relay_pairings (
    pairing_id TEXT PRIMARY KEY,
    desktop_id TEXT NOT NULL,
    desktop_public_key TEXT NOT NULL,
    desktop_token_hash TEXT NOT NULL,
    pairing_token_hash TEXT NOT NULL,
    expires_at INTEGER NOT NULL,
    phone_id TEXT,
    phone_public_key TEXT,
    phone_token_hash TEXT,
    next_seq INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS relay_envelopes (
    pairing_id TEXT NOT NULL,
    seq INTEGER NOT NULL,
    id TEXT NOT NULL,
    from_device TEXT NOT NULL,
    to_device TEXT NOT NULL,
    ephemeral_public_key TEXT NOT NULL,
    nonce TEXT NOT NULL,
    ciphertext TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    PRIMARY KEY (pairing_id, seq),
    UNIQUE (pairing_id, id)
);
CREATE TABLE IF NOT EXISTS relay_wake_outbox (
    pairing_id TEXT NOT NULL,
    to_device TEXT NOT NULL,
    pending_count INTEGER NOT NULL DEFAULT 0,
    latest_seq INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (pairing_id, to_device)
);
";
#[derive(Clone)]
pub struct RelayServerState {
    db: Arc<Mutex<rusqlite::Connection>>,
    /// Woken whenever an envelope lands; long-pollers wait on this
    /// instead of sleep-polling the mailbox.
    wake: Arc<tokio::sync::Notify>,
}

impl Default for RelayServerState {
    fn default() -> Self {
        Self::new()
    }
}

impl RelayServerState {
    /// Ephemeral relay (tests, throwaway local runs): same SQLite schema
    /// in memory, nothing survives the process.
    pub fn new() -> Self {
        let conn = rusqlite::Connection::open_in_memory().expect("중계 메모리 저장소 열기 실패");
        Self::from_connection(conn).expect("중계 메모리 저장소 초기화 실패")
    }

    /// Persistent relay: pairings and mailbox survive restarts in the
    /// SQLite file at `path` (parent directories are created).
    pub fn open(path: impl AsRef<FsPath>) -> Result<Self, String> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("중계 저장 폴더를 만들지 못했습니다: {e}"))?;
            }
        }
        let conn = rusqlite::Connection::open(path)
            .map_err(|e| format!("중계 저장소를 열지 못했습니다({}): {e}", path.display()))?;
        Self::from_connection(conn)
    }

    fn from_connection(conn: rusqlite::Connection) -> Result<Self, String> {
        // WAL + FULL sync: a committed envelope/pairing survives a crash,
        // not just a clean shutdown. (:memory: ignores journal_mode.)
        conn.execute_batch(&format!(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; {RELAY_SCHEMA}"
        ))
        .map_err(|e| format!("중계 저장소 초기화 실패: {e}"))?;
        prune(&conn, now_seconds()).map_err(|_| "중계 저장소 정리 실패".to_string())?;
        Ok(Self {
            db: Arc::new(Mutex::new(conn)),
            wake: Arc::new(tokio::sync::Notify::new()),
        })
    }

    /// Test/ops introspection: everything the relay holds, serialized.
    /// Used to prove no plaintext is at rest.
    pub fn dump_json(&self) -> String {
        let conn = self.db.lock().unwrap();
        let mut mailboxes: BTreeMap<String, Vec<Envelope>> = BTreeMap::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT pairing_id, seq, id, from_device, to_device, ephemeral_public_key,
                    nonce, ciphertext, created_at, expires_at
             FROM relay_envelopes ORDER BY pairing_id, seq",
        ) {
            if let Ok(rows) = stmt.query_map([], envelope_from_row) {
                for envelope in rows.flatten() {
                    mailboxes
                        .entry(envelope.pairing_id.clone())
                        .or_default()
                        .push(envelope);
                }
            }
        }
        serde_json::to_string(&mailboxes).unwrap_or_default()
    }

    pub fn envelope_count(&self) -> usize {
        let conn = self.db.lock().unwrap();
        conn.query_row("SELECT COUNT(*) FROM relay_envelopes", [], |row| {
            row.get::<_, i64>(0)
        })
        .map(|count| count.max(0) as usize)
        .unwrap_or(0)
    }
}

fn envelope_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Envelope> {
    Ok(Envelope {
        pairing_id: row.get(0)?,
        seq: row.get::<_, i64>(1)?.max(0) as u64,
        id: row.get(2)?,
        from_device: row.get(3)?,
        to_device: row.get(4)?,
        ephemeral_public_key: row.get(5)?,
        nonce: row.get(6)?,
        ciphertext: row.get(7)?,
        created_at: row.get(8)?,
        expires_at: row.get(9)?,
    })
}

fn db_error() -> Response {
    error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "중계 저장소 오류입니다. 잠시 뒤 다시 시도하십시오.",
    )
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "ok": false, "error": message }))).into_response()
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::to_string)
}

/// Which side of the pairing is calling, proven by its relay token.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    Desktop,
    Phone,
}

fn load_pairing(
    conn: &rusqlite::Connection,
    pairing_id: &str,
) -> Result<Option<PairingRecord>, Response> {
    use rusqlite::OptionalExtension;
    conn.query_row(
        "SELECT desktop_id, desktop_public_key, desktop_token_hash, pairing_token_hash,
                expires_at, phone_id, phone_public_key, phone_token_hash, next_seq
         FROM relay_pairings WHERE pairing_id = ?1",
        rusqlite::params![pairing_id],
        |row| {
            Ok(PairingRecord {
                desktop_id: row.get(0)?,
                desktop_public_key: row.get(1)?,
                desktop_token_hash: row.get(2)?,
                pairing_token_hash: row.get(3)?,
                expires_at: row.get(4)?,
                phone_id: row.get(5)?,
                phone_public_key: row.get(6)?,
                phone_token_hash: row.get(7)?,
                next_seq: row.get::<_, i64>(8)?.max(0) as u64,
            })
        },
    )
    .optional()
    .map_err(|_| db_error())
}

fn authenticate(
    conn: &rusqlite::Connection,
    pairing_id: &str,
    headers: &HeaderMap,
) -> Result<(Side, PairingRecord), Response> {
    let record = load_pairing(conn, pairing_id)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "페어링을 찾을 수 없습니다."))?;
    let token = bearer(headers)
        .ok_or_else(|| error(StatusCode::UNAUTHORIZED, "중계 토큰이 필요합니다."))?;
    let hash = sha256_hex(token.as_bytes());
    if ct_eq(&hash, &record.desktop_token_hash) {
        return Ok((Side::Desktop, record));
    }
    if let Some(phone_hash) = &record.phone_token_hash {
        if ct_eq(&hash, phone_hash) {
            return Ok((Side::Phone, record));
        }
    }
    Err(error(StatusCode::UNAUTHORIZED, "중계 토큰이 맞지 않습니다."))
}

fn prune(conn: &rusqlite::Connection, now: i64) -> Result<(), Response> {
    // Expired envelopes go; unclaimed pairings die at expiry, claimed
    // ones live on. Wake counts are recomputed from what remains.
    conn.execute(
        "DELETE FROM relay_envelopes WHERE expires_at < ?1",
        rusqlite::params![now],
    )
    .map_err(|_| db_error())?;
    conn.execute(
        "DELETE FROM relay_envelopes WHERE pairing_id IN
            (SELECT pairing_id FROM relay_pairings
             WHERE phone_id IS NULL AND expires_at < ?1)",
        rusqlite::params![now],
    )
    .map_err(|_| db_error())?;
    conn.execute(
        "DELETE FROM relay_wake_outbox WHERE pairing_id IN
            (SELECT pairing_id FROM relay_pairings
             WHERE phone_id IS NULL AND expires_at < ?1)",
        rusqlite::params![now],
    )
    .map_err(|_| db_error())?;
    conn.execute(
        "DELETE FROM relay_pairings WHERE phone_id IS NULL AND expires_at < ?1",
        rusqlite::params![now],
    )
    .map_err(|_| db_error())?;
    conn.execute(
        "UPDATE relay_wake_outbox SET pending_count = (
            SELECT COUNT(*) FROM relay_envelopes
            WHERE relay_envelopes.pairing_id = relay_wake_outbox.pairing_id
              AND relay_envelopes.to_device = relay_wake_outbox.to_device)",
        [],
    )
    .map_err(|_| db_error())?;
    Ok(())
}

fn me_of(side: Side, record: &PairingRecord) -> String {
    match side {
        Side::Desktop => record.desktop_id.clone(),
        Side::Phone => record.phone_id.clone().unwrap_or_default(),
    }
}

/// Desktop registers a pairing offer. It sends only the token *hash*;
/// the token itself travels exclusively inside the QR code.
async fn create_pairing(
    State(state): State<RelayServerState>,
    Json(body): Json<Value>,
) -> Response {
    let pairing_id = body["pairingId"].as_str().unwrap_or("");
    let desktop_id = body["desktopId"].as_str().unwrap_or("");
    let desktop_public_key = body["desktopPublicKey"].as_str().unwrap_or("");
    let pairing_token_hash = body["pairingTokenHash"].as_str().unwrap_or("");
    let expires_at = body["expiresAt"].as_i64().unwrap_or(0);
    let now = now_seconds();
    if pairing_id.is_empty()
        || desktop_id.is_empty()
        || unb64(desktop_public_key).map(|v| v.len()) != Ok(32)
        || pairing_token_hash.len() != 64
        || expires_at <= now
        || expires_at > now + PAIRING_TTL_SECONDS + 60
    {
        return error(StatusCode::BAD_REQUEST, "페어링 등록 내용이 맞지 않습니다.");
    }
    let relay_token = b64(&random_bytes::<32>());
    let conn = state.db.lock().unwrap();
    if let Err(response) = prune(&conn, now) {
        return response;
    }
    match load_pairing(&conn, pairing_id) {
        Ok(Some(_)) => return error(StatusCode::CONFLICT, "이미 있는 페어링 번호입니다."),
        Ok(None) => {}
        Err(response) => return response,
    }
    if conn
        .execute(
            "INSERT INTO relay_pairings
                (pairing_id, desktop_id, desktop_public_key, desktop_token_hash,
                 pairing_token_hash, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                pairing_id,
                desktop_id,
                desktop_public_key,
                sha256_hex(relay_token.as_bytes()),
                pairing_token_hash,
                expires_at,
            ],
        )
        .is_err()
    {
        return db_error();
    }
    Json(json!({ "ok": true, "relayToken": relay_token })).into_response()
}

/// Phone claims the pairing by presenting the QR token. Single use: a
/// second claim, a wrong token, or an expired offer is refused.
async fn claim_pairing(State(state): State<RelayServerState>, Json(body): Json<Value>) -> Response {
    let pairing_id = body["pairingId"].as_str().unwrap_or("");
    let pairing_token = body["pairingToken"].as_str().unwrap_or("");
    let phone_id = body["phoneId"].as_str().unwrap_or("");
    let phone_public_key = body["phonePublicKey"].as_str().unwrap_or("");
    if phone_id.is_empty() || unb64(phone_public_key).map(|v| v.len()) != Ok(32) {
        return error(StatusCode::BAD_REQUEST, "폰 정보가 맞지 않습니다.");
    }
    let conn = state.db.lock().unwrap();
    if let Err(response) = prune(&conn, now_seconds()) {
        return response;
    }
    let record = match load_pairing(&conn, pairing_id) {
        Ok(Some(record)) => record,
        Ok(None) => {
            return error(
                StatusCode::NOT_FOUND,
                "페어링을 찾을 수 없거나 만료됐습니다.",
            )
        }
        Err(response) => return response,
    };
    if record.phone_id.is_some() {
        return error(StatusCode::CONFLICT, "이미 사용된 페어링입니다. 새 QR이 필요합니다.");
    }
    if !ct_eq(&sha256_hex(pairing_token.as_bytes()), &record.pairing_token_hash) {
        return error(StatusCode::UNAUTHORIZED, "페어링 토큰이 맞지 않습니다.");
    }
    let relay_token = b64(&random_bytes::<32>());
    // The pairing token has done its job; forget even its hash so a relay
    // compromise later cannot be used to derive message keys.
    if conn
        .execute(
            "UPDATE relay_pairings
             SET phone_id = ?1, phone_public_key = ?2, phone_token_hash = ?3,
                 pairing_token_hash = ''
             WHERE pairing_id = ?4 AND phone_id IS NULL",
            rusqlite::params![
                phone_id,
                phone_public_key,
                sha256_hex(relay_token.as_bytes()),
                pairing_id,
            ],
        )
        .is_err()
    {
        return db_error();
    }
    Json(json!({
        "ok": true,
        "relayToken": relay_token,
        "desktopId": record.desktop_id,
        "desktopPublicKey": record.desktop_public_key,
    }))
    .into_response()
}

/// Either side asks who the peer is (desktop learns the phone key here;
/// the phone already has the desktop key from the QR code).
async fn pairing_status(
    State(state): State<RelayServerState>,
    Path(pairing_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let conn = state.db.lock().unwrap();
    let (side, record) = match authenticate(&conn, &pairing_id, &headers) {
        Ok(pair) => pair,
        Err(response) => return response,
    };
    let (peer_id, peer_public_key) = match side {
        Side::Desktop => (record.phone_id.clone(), record.phone_public_key.clone()),
        Side::Phone => (
            Some(record.desktop_id.clone()),
            Some(record.desktop_public_key.clone()),
        ),
    };
    Json(json!({
        "ok": true,
        "claimed": record.phone_id.is_some(),
        "peerId": peer_id,
        "peerPublicKey": peer_public_key,
    }))
    .into_response()
}

async fn post_envelope(
    State(state): State<RelayServerState>,
    Path(pairing_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Err(message) = Envelope::validate_ciphertext_only(&body) {
        return error(StatusCode::BAD_REQUEST, &message);
    }
    let envelope: Envelope = match serde_json::from_value(body) {
        Ok(envelope) => envelope,
        Err(_) => return error(StatusCode::BAD_REQUEST, "봉투 형식이 맞지 않습니다."),
    };
    if envelope.pairing_id != pairing_id
        || envelope.ciphertext.len() > MAX_ENVELOPE_BYTES
        || unb64(&envelope.ciphertext).is_err()
        || unb64(&envelope.ephemeral_public_key).map(|v| v.len()) != Ok(32)
        || unb64(&envelope.nonce).map(|v| v.len()) != Ok(12)
        || envelope.expires_at < now_seconds()
        || envelope.expires_at > now_seconds() + ENVELOPE_TTL_SECONDS + 60
    {
        return error(StatusCode::BAD_REQUEST, "봉투 내용이 허용 범위를 벗어났습니다.");
    }
    let seq = {
        let mut conn = state.db.lock().unwrap();
        // Envelope + seq counter + wake outbox commit together or not at
        // all: a crash mid-post can neither lose a delivered envelope
        // nor reuse its seq after restart.
        let tx = match conn.transaction() {
            Ok(tx) => tx,
            Err(_) => return db_error(),
        };
        let (side, record) = match authenticate(&tx, &pairing_id, &headers) {
            Ok(pair) => pair,
            Err(response) => return response,
        };
        let (expected_from, expected_to) = match side {
            Side::Desktop => (record.desktop_id.clone(), record.phone_id.clone()),
            Side::Phone => (
                record.phone_id.clone().unwrap_or_default(),
                Some(record.desktop_id.clone()),
            ),
        };
        if record.phone_id.is_none() {
            return error(StatusCode::CONFLICT, "아직 폰이 페어링되지 않았습니다.");
        }
        if envelope.from_device != expected_from
            || Some(envelope.to_device.clone()) != expected_to
        {
            return error(StatusCode::FORBIDDEN, "보내는 쪽과 받는 쪽이 페어링과 다릅니다.");
        }
        use rusqlite::OptionalExtension;
        let held = tx.query_row(
            "SELECT seq FROM relay_envelopes WHERE pairing_id = ?1 AND id = ?2",
            rusqlite::params![pairing_id, envelope.id],
            |row| row.get::<_, i64>(0),
        )
        .optional();
        match held {
            Ok(Some(seq)) => {
                // Idempotent re-send: same envelope id is stored once.
                return Json(json!({ "ok": true, "duplicate": true, "seq": seq.max(0) }))
                    .into_response();
            }
            Ok(None) => {}
            Err(_) => return db_error(),
        }
        let held_count: i64 = match tx.query_row(
            "SELECT COUNT(*) FROM relay_envelopes WHERE pairing_id = ?1",
            rusqlite::params![pairing_id],
            |row| row.get(0),
        ) {
            Ok(count) => count,
            Err(_) => return db_error(),
        };
        if held_count >= MAX_MAILBOX_ENVELOPES as i64 {
            return error(StatusCode::TOO_MANY_REQUESTS, "우체통이 가득 찼습니다.");
        }
        let seq = record.next_seq + 1;
        let stored = tx.execute(
            "INSERT INTO relay_envelopes
                (pairing_id, seq, id, from_device, to_device, ephemeral_public_key,
                 nonce, ciphertext, created_at, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            rusqlite::params![
                pairing_id,
                seq as i64,
                envelope.id,
                envelope.from_device,
                envelope.to_device,
                envelope.ephemeral_public_key,
                envelope.nonce,
                envelope.ciphertext,
                envelope.created_at,
                envelope.expires_at,
            ],
        );
        if stored.is_err()
            || tx
                .execute(
                    "UPDATE relay_pairings SET next_seq = ?1 WHERE pairing_id = ?2",
                    rusqlite::params![seq as i64, pairing_id],
                )
                .is_err()
            || tx
                .execute(
                    "INSERT INTO relay_wake_outbox
                        (pairing_id, to_device, pending_count, latest_seq, updated_at)
                     VALUES (?1, ?2, 1, ?3, ?4)
                     ON CONFLICT(pairing_id, to_device) DO UPDATE SET
                        pending_count = pending_count + 1,
                        latest_seq = excluded.latest_seq,
                        updated_at = excluded.updated_at",
                    rusqlite::params![
                        pairing_id,
                        envelope.to_device,
                        seq as i64,
                        now_seconds(),
                    ],
                )
                .is_err()
            || tx.commit().is_err()
        {
            return db_error();
        }
        seq
    };
    // Wake signal only: long-pollers re-read the mailbox/outbox; the
    // signal itself carries no content.
    state.wake.notify_waiters();
    Json(json!({ "ok": true, "duplicate": false, "seq": seq })).into_response()
}

#[derive(Deserialize)]
struct PollQuery {
    #[serde(default)]
    after: u64,
    #[serde(default)]
    wait: u64,
}

fn pending_envelopes(
    conn: &rusqlite::Connection,
    pairing_id: &str,
    me: &str,
    after: u64,
) -> Result<Vec<Envelope>, Response> {
    let mut stmt = conn
        .prepare(
            "SELECT pairing_id, seq, id, from_device, to_device, ephemeral_public_key,
                    nonce, ciphertext, created_at, expires_at
             FROM relay_envelopes
             WHERE pairing_id = ?1 AND to_device = ?2 AND seq > ?3
             ORDER BY seq",
        )
        .map_err(|_| db_error())?;
    let rows = stmt
        .query_map(
            rusqlite::params![pairing_id, me, after as i64],
            envelope_from_row,
        )
        .map_err(|_| db_error())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|_| db_error())
}

/// (wake?, pending count, latest seq) from the wake outbox record.
fn wake_status(
    conn: &rusqlite::Connection,
    pairing_id: &str,
    me: &str,
    after: u64,
) -> Result<(bool, i64, i64), Response> {
    use rusqlite::OptionalExtension;
    let row = conn
        .query_row(
            "SELECT pending_count, latest_seq FROM relay_wake_outbox
             WHERE pairing_id = ?1 AND to_device = ?2",
            rusqlite::params![pairing_id, me],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
        )
        .optional()
        .map_err(|_| db_error())?;
    let (pending, latest) = row.unwrap_or((0, 0));
    Ok((pending > 0 && latest > after as i64, pending, latest))
}

/// Long-poll the mailbox for envelopes addressed to the caller.
/// Outbound-only: the desktop/phone initiate every connection. Waits on
/// the wake notify, so a posted envelope is delivered immediately.
async fn poll_envelopes(
    State(state): State<RelayServerState>,
    Path(pairing_id): Path<String>,
    Query(query): Query<PollQuery>,
    headers: HeaderMap,
) -> Response {
    let wait = query.wait.min(25);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(wait);
    loop {
        // Register for the wake signal before checking, so an envelope
        // landing between check and wait cannot be missed.
        let notified = state.wake.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        {
            let conn = state.db.lock().unwrap();
            if let Err(response) = prune(&conn, now_seconds()) {
                return response;
            }
            let (side, record) = match authenticate(&conn, &pairing_id, &headers) {
                Ok(pair) => pair,
                Err(response) => return response,
            };
            let me = me_of(side, &record);
            let envelopes = match pending_envelopes(&conn, &pairing_id, &me, query.after) {
                Ok(envelopes) => envelopes,
                Err(response) => return response,
            };
            if !envelopes.is_empty() || wait == 0 {
                let next_after = envelopes.last().map(|e| e.seq).unwrap_or(query.after);
                return Json(json!({
                    "ok": true,
                    "envelopes": envelopes,
                    "nextAfter": next_after,
                }))
                .into_response();
            }
        }
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            return Json(json!({ "ok": true, "envelopes": [], "nextAfter": query.after }))
                .into_response();
        }
        let _ = tokio::time::timeout(remaining, notified).await;
    }
}

/// Long-poll the wake outbox: returns as soon as something is pending
/// for the caller past `after`. Count and latest seq only — this is the
/// payload a future APNs/FCM push would carry, never message content.
/// The caller then fetches the envelopes themselves.
async fn wait_wake(
    State(state): State<RelayServerState>,
    Path(pairing_id): Path<String>,
    Query(query): Query<PollQuery>,
    headers: HeaderMap,
) -> Response {
    let wait = query.wait.min(25);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(wait);
    loop {
        let notified = state.wake.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        {
            let conn = state.db.lock().unwrap();
            if let Err(response) = prune(&conn, now_seconds()) {
                return response;
            }
            let (side, record) = match authenticate(&conn, &pairing_id, &headers) {
                Ok(pair) => pair,
                Err(response) => return response,
            };
            let me = me_of(side, &record);
            let (wake, pending, latest) =
                match wake_status(&conn, &pairing_id, &me, query.after) {
                    Ok(status) => status,
                    Err(response) => return response,
                };
            if wake || wait == 0 {
                return Json(json!({
                    "ok": true,
                    "wake": wake,
                    "pending": pending,
                    "latestSeq": latest,
                }))
                .into_response();
            }
        }
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            return Json(json!({
                "ok": true,
                "wake": false,
                "pending": 0,
                "latestSeq": query.after,
            }))
            .into_response();
        }
        let _ = tokio::time::timeout(remaining, notified).await;
    }
}

/// Acknowledge handled envelopes; the relay drops them (it keeps nothing
/// it does not have to) and settles the wake outbox record.
async fn ack_envelopes(
    State(state): State<RelayServerState>,
    Path(pairing_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let through = body["throughSeq"].as_u64().unwrap_or(0);
    let mut conn = state.db.lock().unwrap();
    let tx = match conn.transaction() {
        Ok(tx) => tx,
        Err(_) => return db_error(),
    };
    let (side, record) = match authenticate(&tx, &pairing_id, &headers) {
        Ok(pair) => pair,
        Err(response) => return response,
    };
    let me = me_of(side, &record);
    let removed = match tx.execute(
        "DELETE FROM relay_envelopes
         WHERE pairing_id = ?1 AND to_device = ?2 AND seq <= ?3",
        rusqlite::params![pairing_id, me, through as i64],
    ) {
        Ok(removed) => removed,
        Err(_) => return db_error(),
    };
    if tx
        .execute(
            "UPDATE relay_wake_outbox SET
                pending_count = (
                    SELECT COUNT(*) FROM relay_envelopes
                    WHERE pairing_id = ?1 AND to_device = ?2),
                updated_at = ?3
             WHERE pairing_id = ?1 AND to_device = ?2",
            rusqlite::params![pairing_id, me, now_seconds()],
        )
        .is_err()
        || tx.commit().is_err()
    {
        return db_error();
    }
    Json(json!({ "ok": true, "removed": removed })).into_response()
}

/// The standalone relay server. Deploy this on a public host; it holds
/// only ciphertext and token hashes. It is never mounted on the desktop
/// gateway (that would be the public-exposure shape the blueprint bans).
pub fn relay_server_router(state: RelayServerState) -> Router {
    Router::new()
        .route("/relay/v1/health", get(|| async { Json(json!({ "ok": true })) }))
        .route("/relay/v1/pairings", post(create_pairing))
        .route("/relay/v1/pairings/claim", post(claim_pairing))
        .route("/relay/v1/pairings/:pairing_id", get(pairing_status))
        .route(
            "/relay/v1/pairings/:pairing_id/envelopes",
            post(post_envelope).get(poll_envelopes),
        )
        .route("/relay/v1/pairings/:pairing_id/wake", get(wait_wake))
        .route("/relay/v1/pairings/:pairing_id/ack", post(ack_envelopes))
        .with_state(state)
}

// ---------------------------------------------------------------------------
// Outbound client (desktop and phone share this)
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct RelayClient {
    http: reqwest::Client,
    relay_url: String,
    pairing_id: String,
    relay_token: String,
}

impl RelayClient {
    fn new(relay_url: &str, pairing_id: String, relay_token: String) -> Result<Self, String> {
        validate_relay_url(relay_url)?;
        Ok(Self {
            http: reqwest::Client::new(),
            relay_url: relay_url.trim().trim_end_matches('/').to_string(),
            pairing_id,
            relay_token,
        })
    }

    pub fn relay_token(&self) -> &str {
        &self.relay_token
    }

    /// Desktop side: create the offer, register its hash at the relay,
    /// return the QR payload to display plus the outbound client.
    pub async fn desktop_create_pairing(
        relay_url: &str,
        identity: &DeviceIdentity,
    ) -> Result<(PairingOffer, RelayClient), String> {
        validate_relay_url(relay_url)?;
        let pairing_id = format!("pair-{}", b64(&random_bytes::<16>()));
        let pairing_token = b64(&random_bytes::<32>());
        let offer = PairingOffer {
            relay_url: relay_url.trim().trim_end_matches('/').to_string(),
            desktop_id: identity.device_id.clone(),
            desktop_public_key: identity.public_key_b64(),
            pairing_id: pairing_id.clone(),
            pairing_token: pairing_token.clone(),
            expires_at: now_seconds() + PAIRING_TTL_SECONDS,
        };
        let http = reqwest::Client::new();
        let response = http
            .post(format!("{}/relay/v1/pairings", offer.relay_url))
            .json(&json!({
                "pairingId": pairing_id,
                "desktopId": identity.device_id,
                "desktopPublicKey": identity.public_key_b64(),
                "pairingTokenHash": sha256_hex(pairing_token.as_bytes()),
                "expiresAt": offer.expires_at,
            }))
            .send()
            .await
            .map_err(|e| format!("중계 서버에 닿지 못했습니다: {e}"))?;
        let body: Value = response.json().await.map_err(|e| e.to_string())?;
        let relay_token = body["relayToken"]
            .as_str()
            .ok_or_else(|| body["error"].as_str().unwrap_or("페어링 등록 실패").to_string())?
            .to_string();
        let client = RelayClient::new(relay_url, pairing_id, relay_token)?;
        Ok((offer, client))
    }

    /// Phone side: claim with the scanned QR payload.
    pub async fn phone_claim_pairing(
        offer: &PairingOffer,
        phone: &DeviceIdentity,
    ) -> Result<RelayClient, String> {
        validate_relay_url(&offer.relay_url)?;
        let http = reqwest::Client::new();
        let response = http
            .post(format!("{}/relay/v1/pairings/claim", offer.relay_url))
            .json(&json!({
                "pairingId": offer.pairing_id,
                "pairingToken": offer.pairing_token,
                "phoneId": phone.device_id,
                "phonePublicKey": phone.public_key_b64(),
            }))
            .send()
            .await
            .map_err(|e| format!("중계 서버에 닿지 못했습니다: {e}"))?;
        let body: Value = response.json().await.map_err(|e| e.to_string())?;
        let relay_token = body["relayToken"]
            .as_str()
            .ok_or_else(|| body["error"].as_str().unwrap_or("페어링 실패").to_string())?
            .to_string();
        RelayClient::new(&offer.relay_url, offer.pairing_id.clone(), relay_token)
    }

    /// Rebuild a client from persisted pairing state (desktop restart).
    pub fn restore(relay_url: &str, pairing_id: String, relay_token: String) -> Result<Self, String> {
        Self::new(relay_url, pairing_id, relay_token)
    }

    pub async fn peer(&self) -> Result<Option<(String, String)>, String> {
        let body = self
            .get_json(&format!("/relay/v1/pairings/{}", self.pairing_id))
            .await?;
        match (body["peerId"].as_str(), body["peerPublicKey"].as_str()) {
            (Some(id), Some(key)) => Ok(Some((id.to_string(), key.to_string()))),
            _ => Ok(None),
        }
    }

    pub async fn send(&self, envelope: &Envelope) -> Result<Value, String> {
        let response = self
            .http
            .post(format!(
                "{}/relay/v1/pairings/{}/envelopes",
                self.relay_url, self.pairing_id
            ))
            .bearer_auth(&self.relay_token)
            .json(envelope)
            .send()
            .await
            .map_err(|e| format!("중계 전송 실패: {e}"))?;
        let body: Value = response.json().await.map_err(|e| e.to_string())?;
        if body["ok"] != true {
            return Err(body["error"].as_str().unwrap_or("중계 전송 거부").to_string());
        }
        Ok(body)
    }

    pub async fn poll(&self, after: u64, wait_seconds: u64) -> Result<(Vec<Envelope>, u64), String> {
        let body = self
            .get_json(&format!(
                "/relay/v1/pairings/{}/envelopes?after={after}&wait={wait_seconds}",
                self.pairing_id
            ))
            .await?;
        let envelopes: Vec<Envelope> =
            serde_json::from_value(body["envelopes"].clone()).map_err(|e| e.to_string())?;
        Ok((envelopes, body["nextAfter"].as_u64().unwrap_or(after)))
    }

    /// Long-poll the wake outbox (push-as-wake-signal): resolves when
    /// envelopes past `after` are pending for this device. The reply is
    /// a count + latest seq only; fetch content with `poll` afterwards.
    pub async fn wait_for_wake(&self, after: u64, wait_seconds: u64) -> Result<Value, String> {
        self.get_json(&format!(
            "/relay/v1/pairings/{}/wake?after={after}&wait={wait_seconds}",
            self.pairing_id
        ))
        .await
    }

    pub async fn ack(&self, through_seq: u64) -> Result<(), String> {
        let response = self
            .http
            .post(format!(
                "{}/relay/v1/pairings/{}/ack",
                self.relay_url, self.pairing_id
            ))
            .bearer_auth(&self.relay_token)
            .json(&json!({ "throughSeq": through_seq }))
            .send()
            .await
            .map_err(|e| format!("중계 확인 실패: {e}"))?;
        let body: Value = response.json().await.map_err(|e| e.to_string())?;
        if body["ok"] != true {
            return Err(body["error"].as_str().unwrap_or("중계 확인 거부").to_string());
        }
        Ok(())
    }

    async fn get_json(&self, path: &str) -> Result<Value, String> {
        let response = self
            .http
            .get(format!("{}{path}", self.relay_url))
            .bearer_auth(&self.relay_token)
            .send()
            .await
            .map_err(|e| format!("중계 조회 실패: {e}"))?;
        let body: Value = response.json().await.map_err(|e| e.to_string())?;
        if body["ok"] != true {
            return Err(body["error"].as_str().unwrap_or("중계 조회 거부").to_string());
        }
        Ok(body)
    }
}
