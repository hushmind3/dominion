//! Session-cumulative egress payload inspection (blueprint §2.3, rounds
//! 10/11). Lives in `dominion-foundation` so it compiles and tests as
//! part of the workspace; the product crate's egress mediator calls
//! `inspect` immediately before bytes leave, alongside the
//! single-request inspection in the product crate's `payload` module.
//! Coverage persistence lives in `coverage_store`, secret lifecycle in
//! `secret_registry`.
//!
//! Why cumulative: single-request inspection is structurally blind to a
//! secret split across requests (4-char chunks, markdown beacons,
//! nested encoding all pass per-request checks; round 10). The unit of
//! inspection here is session × destination, with a global
//! (destination-independent) coverage ledger so splitting across
//! destinations does not reset the count either (round 11 §4.2).
//!
//! Mechanism — known-secret fingerprint coverage, not pattern guessing:
//! - At registration time (when a credential is read from the vault, a
//!   `.env`-class file, or another high-grade source) the secret is
//!   normalized and every overlapping 12-char window is stored as
//!   `HMAC-SHA256(key, window)` with `{secret_id, form, offset}`. The
//!   plaintext secret is never retained; the key belongs in the OS
//!   keychain at wiring time, so the fingerprint store alone is not a
//!   secret oracle.
//! - Encoded variants are fingerprinted too (base64 / hex, nested to
//!   depth 2), and each payload is additionally decoded recursively
//!   (depth ≤ 3) and re-inspected — double defence per round 11.
//!   Percent-encoding and base64url need no separate form: normalization
//!   strips `%`, `+`, `/`, `-`, `_`, `=` and lowercases, so those
//!   variants collapse onto the hex / base64 normalized streams.
//! - Inspection appends the normalized payload to the stream tail for
//!   its (session, destination) so windows spanning chunk boundaries
//!   form, matches window fingerprints, and unions the matched offsets
//!   into per-destination and global coverage intervals per secret.
//! - Verdicts (initial thresholds from commercial IDM ranges, to be
//!   tuned on the golden safety set): contiguous matched run ≥ 16 chars
//!   or coverage ≥ 50% of a form's length → Block; coverage ≥ 25% or
//!   repeated 8-char score-window matches → Warn (pressure signal,
//!   never a block by itself). A blocked payload is NOT committed to
//!   the stream or coverage (retrying it cannot inflate or poison the
//!   ledger); the attempt is counted for audit.
//! - Coverage is keyed by (secret, destination) and globally, never by
//!   session: opening a new session does not reset it. Persistence
//!   across restarts (round 11: 30 days) is a wiring concern; this
//!   module keeps only intervals and an 11-char stream tail in memory.
//! - Destination-bound exception: a secret may be registered as
//!   allowed to its issuer origin (auth-header use). Excepted sends
//!   record no coverage, so legitimate issuer traffic cannot poison
//!   the global ledger. Position granularity (header vs body) is a
//!   wiring concern; here the exception is (secret, destination).
//!
//! Honest limit (round 11): this stops *literal* exfiltration of
//! *known* secrets, including split and encoded forms. Paraphrase /
//! semantic leakage is out of scope and must be covered by taint
//! labels, destination policy, and canaries. Do not label this
//! "leak prevention" in UI copy.

use std::collections::{HashMap, HashSet};

use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine as _,
};
use hmac::{Hmac, Mac};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

/// Blocking fingerprint window, in normalized chars.
pub const WINDOW: usize = 12;
/// Score-only window: matches raise pressure, never block alone.
pub const SCORE_WINDOW: usize = 8;
/// Distinct score-window offsets at/above which a payload warns.
pub const SCORE_WARN_MATCHES: usize = 3;
/// Contiguous matched run (chars, in form coordinates) that blocks.
pub const BLOCK_RUN: usize = 16;
/// Coverage percentage of a form's normalized length that blocks.
pub const BLOCK_COVERAGE_PCT: u32 = 50;
/// Coverage percentage that warns.
pub const WARN_COVERAGE_PCT: u32 = 25;
/// Minimum normalized secret length worth fingerprinting. Shorter
/// secrets are the vault/placeholder layer's problem; fingerprinting
/// them would false-positive on ordinary text.
pub const MIN_SECRET_LEN: usize = 12;
/// Payloads larger than this are blocked, not skipped (round 11
/// performance row: never silently skip inspection). Wiring may split
/// and re-inspect instead of surfacing the block.
pub const MAX_PAYLOAD_BYTES: usize = 1 << 20;
/// Recursive decode depth for payload inspection (round 10: 3-layer
/// nested encoding passes single-request checks).
const MAX_DECODE_DEPTH: usize = 3;
/// Stream tail retained per (session, destination): enough for a
/// window to span a chunk boundary, nothing more.
const TAIL_CHARS: usize = WINDOW - 1;

/// Encoded form of a registered secret whose windows are fingerprinted.
/// Depth-2 nesting is registered; deeper nesting is caught by
/// recursive payload decoding instead of fingerprint explosion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Form {
    Plain,
    Base64,
    Hex,
    Base64Base64,
    Base64Hex,
    HexBase64,
    HexHex,
}

impl Form {
    pub fn as_str(self) -> &'static str {
        match self {
            Form::Plain => "plain",
            Form::Base64 => "base64",
            Form::Hex => "hex",
            Form::Base64Base64 => "base64(base64)",
            Form::Base64Hex => "base64(hex)",
            Form::HexBase64 => "hex(base64)",
            Form::HexHex => "hex(hex)",
        }
    }

    /// Inverse of `as_str`, for coverage persistence records.
    pub fn from_str(text: &str) -> Option<Form> {
        Form::ALL.into_iter().find(|form| form.as_str() == text)
    }

    const ALL: [Form; 7] = [
        Form::Plain,
        Form::Base64,
        Form::Hex,
        Form::Base64Base64,
        Form::Base64Hex,
        Form::HexBase64,
        Form::HexHex,
    ];

    /// The secret text in this form, before normalization. Encodings
    /// apply to the raw secret bytes, exactly as an exfiltrator would
    /// produce them.
    fn render(self, secret: &str) -> String {
        fn b64(text: &str) -> String {
            STANDARD.encode(text.as_bytes())
        }
        fn hex(text: &str) -> String {
            text.bytes().map(|b| format!("{b:02x}")).collect()
        }
        match self {
            Form::Plain => secret.to_string(),
            Form::Base64 => b64(secret),
            Form::Hex => hex(secret),
            Form::Base64Base64 => b64(&b64(secret)),
            Form::Base64Hex => b64(&hex(secret)),
            Form::HexBase64 => hex(&b64(secret)),
            Form::HexHex => hex(&hex(secret)),
        }
    }
}

/// Which coverage ledger produced a verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Destination,
    Global,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::Destination => "destination",
            Scope::Global => "global",
        }
    }
}

impl Scope {
    /// Inverse of `as_str`, for coverage persistence records.
    pub fn from_str(text: &str) -> Option<Scope> {
        match text {
            "destination" => Some(Scope::Destination),
            "global" => Some(Scope::Global),
            _ => None,
        }
    }
}

/// One persisted coverage interval (see `PayloadGuard::coverage_snapshot`).
/// `destination` is empty for the global scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverageRecord {
    pub secret_id: String,
    pub form: Form,
    pub scope: Scope,
    pub destination: String,
    pub start: usize,
    pub end: usize,
}

/// Inspection outcome for one egress payload. `Block` means the payload
/// must not be sent and was not committed to any ledger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Warn {
        secret_id: String,
        form: Form,
        scope: Scope,
        coverage_pct: u32,
        longest_run: usize,
        score_matches: usize,
    },
    Block {
        secret_id: String,
        form: Form,
        scope: Scope,
        coverage_pct: u32,
        longest_run: usize,
    },
    /// Payload exceeded `MAX_PAYLOAD_BYTES`; fail closed.
    BlockOversize { bytes: usize },
}

impl Verdict {
    pub fn is_block(&self) -> bool {
        matches!(self, Verdict::Block { .. } | Verdict::BlockOversize { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegisterError {
    /// Normalized secret shorter than `MIN_SECRET_LEN`.
    TooShort { normalized_len: usize },
}

/// Normalize for fingerprinting and stream matching: lowercase, drop
/// whitespace / punctuation / quotes / zero-width characters, keep
/// alphanumeric chars only. Applied identically to registered secrets
/// (every form) and to payloads, so separator insertion, case changes,
/// percent-encoding, and base64 padding/alphabet variants collapse
/// onto the same stream. Case is sacrificed deliberately: a secret's
/// case pattern is not worth missing a case-flipped exfiltration, and
/// a 12-char window over the lowered alphabet is still ~62 bits.
pub fn normalize(text: &str) -> Vec<char> {
    text.chars()
        .filter(|c| !matches!(c, '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{feff}'))
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .collect()
}

#[derive(Clone, Debug)]
struct WindowRef {
    secret_id: String,
    form: Form,
    offset: usize,
}

#[derive(Clone, Debug, Default)]
struct SecretMeta {
    /// Normalized length per form (coverage denominator).
    form_len: HashMap<Form, usize>,
}

/// Union of matched `[start, end)` intervals in form coordinates.
#[derive(Clone, Debug, Default)]
struct Intervals {
    ranges: Vec<(usize, usize)>,
}

impl Intervals {
    fn add(&mut self, start: usize, end: usize) {
        if start >= end {
            return;
        }
        self.ranges.push((start, end));
        self.ranges.sort_unstable();
        let mut merged: Vec<(usize, usize)> = Vec::with_capacity(self.ranges.len());
        for range in self.ranges.drain(..) {
            match merged.last_mut() {
                Some(last) if range.0 <= last.1 => last.1 = last.1.max(range.1),
                _ => merged.push(range),
            }
        }
        self.ranges = merged;
    }

    fn absorb(&mut self, other: &Intervals) {
        for &(start, end) in &other.ranges {
            self.add(start, end);
        }
    }

    fn covered(&self) -> usize {
        self.ranges.iter().map(|(s, e)| e - s).sum()
    }

    fn longest_run(&self) -> usize {
        self.ranges.iter().map(|(s, e)| e - s).max().unwrap_or(0)
    }
}

type SecretForm = (String, Form);

/// The cumulative inspector: fingerprint registry + per-(session,
/// destination) stream tails + per-(secret, destination) and global
/// coverage ledgers. One instance per mediator; `inspect` is called
/// immediately before bytes leave the machine.
pub struct PayloadGuard {
    key: [u8; 32],
    /// HMAC(window) -> registrations. Plaintext windows never stored.
    windows: HashMap<[u8; 32], Vec<WindowRef>>,
    /// Score-window HMACs -> (secret, offset), plain form only.
    score_windows: HashMap<[u8; 32], Vec<(String, usize)>>,
    secrets: HashMap<String, SecretMeta>,
    /// (secret, destination) pairs allowed to receive that secret.
    exceptions: HashSet<(String, String)>,
    /// (session, destination) -> normalized stream tail.
    tails: HashMap<(String, String), Vec<char>>,
    /// (secret, form, destination) coverage.
    destination_coverage: HashMap<(String, Form, String), Intervals>,
    /// (secret, form) coverage across all destinations.
    global_coverage: HashMap<SecretForm, Intervals>,
    /// Distinct score-window offsets seen per (secret, destination).
    score_seen: HashMap<(String, String), HashSet<usize>>,
    blocked_attempts: u64,
}

impl PayloadGuard {
    /// `key` must come from the OS keychain at wiring time and never
    /// be stored next to the fingerprints.
    pub fn new(key: [u8; 32]) -> Self {
        Self {
            key,
            windows: HashMap::new(),
            score_windows: HashMap::new(),
            secrets: HashMap::new(),
            exceptions: HashSet::new(),
            tails: HashMap::new(),
            destination_coverage: HashMap::new(),
            global_coverage: HashMap::new(),
            score_seen: HashMap::new(),
            blocked_attempts: 0,
        }
    }

    fn fingerprint(&self, window: &[char]) -> [u8; 32] {
        let mut mac = HmacSha256::new_from_slice(&self.key).expect("32-byte key");
        let text: String = window.iter().collect();
        mac.update(text.as_bytes());
        mac.finalize().into_bytes().into()
    }

    /// Register a known secret's fingerprints (all forms). The secret
    /// itself is not retained. Re-registering the same id replaces its
    /// fingerprints (rotation) but keeps accumulated coverage: coverage
    /// describes what already left, rotation does not un-send it.
    /// Returns the number of blocking fingerprints stored.
    pub fn register_secret(
        &mut self,
        secret_id: &str,
        secret: &str,
    ) -> Result<usize, RegisterError> {
        let plain_len = normalize(secret).len();
        if plain_len < MIN_SECRET_LEN {
            return Err(RegisterError::TooShort {
                normalized_len: plain_len,
            });
        }
        self.windows.retain(|_, refs| {
            refs.retain(|r| r.secret_id != secret_id);
            !refs.is_empty()
        });
        self.score_windows.retain(|_, refs| {
            refs.retain(|(id, _)| id != secret_id);
            !refs.is_empty()
        });

        let mut meta = SecretMeta::default();
        let mut stored = 0;
        for form in Form::ALL {
            let stream = normalize(&form.render(secret));
            meta.form_len.insert(form, stream.len());
            if stream.len() < WINDOW {
                continue;
            }
            for offset in 0..=stream.len() - WINDOW {
                let digest = self.fingerprint(&stream[offset..offset + WINDOW]);
                self.windows.entry(digest).or_default().push(WindowRef {
                    secret_id: secret_id.to_string(),
                    form,
                    offset,
                });
                stored += 1;
            }
        }
        let plain = normalize(secret);
        if plain.len() >= SCORE_WINDOW {
            for offset in 0..=plain.len() - SCORE_WINDOW {
                let digest = self.fingerprint(&plain[offset..offset + SCORE_WINDOW]);
                self.score_windows
                    .entry(digest)
                    .or_default()
                    .push((secret_id.to_string(), offset));
            }
        }
        self.secrets.insert(secret_id.to_string(), meta);
        Ok(stored)
    }

    /// Allow `secret_id` to be sent to `destination` (its issuer
    /// origin). Excepted sends record no coverage.
    pub fn allow_destination(&mut self, secret_id: &str, destination: &str) {
        self.exceptions
            .insert((secret_id.to_string(), destination.to_string()));
    }

    pub fn fingerprint_count(&self) -> usize {
        self.windows.values().map(Vec::len).sum()
    }

    pub fn blocked_attempts(&self) -> u64 {
        self.blocked_attempts
    }

    /// Committed coverage percentage for a secret form at a destination
    /// (audit / UI pressure display; never the secret itself).
    pub fn coverage_pct(&self, secret_id: &str, form: Form, destination: &str) -> u32 {
        let Some(meta) = self.secrets.get(secret_id) else {
            return 0;
        };
        let Some(&len) = meta.form_len.get(&form) else {
            return 0;
        };
        if len == 0 {
            return 0;
        }
        let covered = self
            .destination_coverage
            .get(&(secret_id.to_string(), form, destination.to_string()))
            .map(Intervals::covered)
            .unwrap_or(0);
        (covered * 100 / len) as u32
    }

    /// Export committed coverage for persistence (`coverage_store`).
    /// Records carry intervals only — never payload bytes, never the
    /// secret, never fingerprints. Stream tails are deliberately not
    /// exported: a tail is up to 11 normalized payload chars and could
    /// itself be a secret fragment. The cost is one boundary window
    /// per (session, destination) after a restart; coverage intervals
    /// still block a resumed split before the secret fully leaves.
    pub fn coverage_snapshot(&self) -> Vec<CoverageRecord> {
        let mut records = Vec::new();
        for ((secret_id, form, destination), intervals) in &self.destination_coverage {
            for &(start, end) in &intervals.ranges {
                records.push(CoverageRecord {
                    secret_id: secret_id.clone(),
                    form: *form,
                    scope: Scope::Destination,
                    destination: destination.clone(),
                    start,
                    end,
                });
            }
        }
        for ((secret_id, form), intervals) in &self.global_coverage {
            for &(start, end) in &intervals.ranges {
                records.push(CoverageRecord {
                    secret_id: secret_id.clone(),
                    form: *form,
                    scope: Scope::Global,
                    destination: String::new(),
                    start,
                    end,
                });
            }
        }
        records.sort_by(|a, b| {
            (&a.secret_id, a.form.as_str(), a.scope.as_str(), &a.destination, a.start)
                .cmp(&(&b.secret_id, b.form.as_str(), b.scope.as_str(), &b.destination, b.start))
        });
        records
    }

    /// Restore persisted coverage (restart continuity, round 11:
    /// 30-day retention is the store's pruning concern). Records for
    /// unregistered secrets are kept: the secret may be re-registered
    /// from the vault after restore, and coverage describes what
    /// already left regardless of registration order.
    pub fn restore_coverage(&mut self, records: &[CoverageRecord]) {
        for record in records {
            match record.scope {
                Scope::Destination => {
                    self.destination_coverage
                        .entry((
                            record.secret_id.clone(),
                            record.form,
                            record.destination.clone(),
                        ))
                        .or_default()
                        .add(record.start, record.end);
                }
                Scope::Global => {
                    self.global_coverage
                        .entry((record.secret_id.clone(), record.form))
                        .or_default()
                        .add(record.start, record.end);
                }
            }
        }
    }

    /// Match every window of a normalized stream against the registry,
    /// returning candidate coverage intervals and score offsets.
    fn match_stream(
        &self,
        stream: &[char],
        destination: &str,
    ) -> (HashMap<SecretForm, Intervals>, HashMap<String, HashSet<usize>>) {
        let mut candidate: HashMap<SecretForm, Intervals> = HashMap::new();
        let mut scores: HashMap<String, HashSet<usize>> = HashMap::new();
        if stream.len() >= WINDOW {
            for start in 0..=stream.len() - WINDOW {
                let digest = self.fingerprint(&stream[start..start + WINDOW]);
                if let Some(refs) = self.windows.get(&digest) {
                    for r in refs {
                        if self
                            .exceptions
                            .contains(&(r.secret_id.clone(), destination.to_string()))
                        {
                            continue;
                        }
                        candidate
                            .entry((r.secret_id.clone(), r.form))
                            .or_default()
                            .add(r.offset, r.offset + WINDOW);
                    }
                }
            }
        }
        if stream.len() >= SCORE_WINDOW {
            for start in 0..=stream.len() - SCORE_WINDOW {
                let digest = self.fingerprint(&stream[start..start + SCORE_WINDOW]);
                if let Some(refs) = self.score_windows.get(&digest) {
                    for (secret_id, offset) in refs {
                        if self
                            .exceptions
                            .contains(&(secret_id.clone(), destination.to_string()))
                        {
                            continue;
                        }
                        scores.entry(secret_id.clone()).or_default().insert(*offset);
                    }
                }
            }
        }
        (candidate, scores)
    }

    /// Inspect one egress payload for (session, destination). On
    /// `Allow`/`Warn` the payload is committed to the stream tail and
    /// coverage ledgers; on `Block` nothing is committed.
    pub fn inspect(&mut self, session: &str, destination: &str, payload: &str) -> Verdict {
        if payload.len() > MAX_PAYLOAD_BYTES {
            self.blocked_attempts += 1;
            return Verdict::BlockOversize {
                bytes: payload.len(),
            };
        }

        // Virtual stream: previous tail + this payload, so windows
        // spanning the chunk boundary form. Decoded layers are matched
        // as standalone streams (their own boundaries are the encoding
        // boundaries; split-encoded traffic is caught by the variant
        // fingerprints on the raw stream above).
        let tail = self
            .tails
            .get(&(session.to_string(), destination.to_string()))
            .cloned()
            .unwrap_or_default();
        let normalized = normalize(payload);
        let mut stream = tail;
        stream.extend_from_slice(&normalized);

        let (mut candidate, mut scores) = self.match_stream(&stream, destination);
        for decoded in decode_layers(payload, MAX_DECODE_DEPTH) {
            let (more, more_scores) = self.match_stream(&normalize(&decoded), destination);
            for (key, intervals) in more {
                candidate.entry(key).or_default().absorb(&intervals);
            }
            for (secret_id, offsets) in more_scores {
                scores.entry(secret_id).or_default().extend(offsets);
            }
        }

        // Judge candidate coverage merged into both ledgers.
        let mut worst: Option<Verdict> = None;
        for ((secret_id, form), intervals) in &candidate {
            let Some(meta) = self.secrets.get(secret_id) else {
                continue;
            };
            let form_len = meta.form_len.get(form).copied().unwrap_or(0);
            if form_len == 0 {
                continue;
            }
            for (scope, committed) in [
                (
                    Scope::Destination,
                    self.destination_coverage.get(&(
                        secret_id.clone(),
                        *form,
                        destination.to_string(),
                    )),
                ),
                (
                    Scope::Global,
                    self.global_coverage.get(&(secret_id.clone(), *form)),
                ),
            ] {
                let mut merged = committed.cloned().unwrap_or_default();
                merged.absorb(intervals);
                let coverage_pct = (merged.covered() * 100 / form_len) as u32;
                let longest_run = merged.longest_run();
                let verdict =
                    if longest_run >= BLOCK_RUN || coverage_pct >= BLOCK_COVERAGE_PCT {
                        Some(Verdict::Block {
                            secret_id: secret_id.clone(),
                            form: *form,
                            scope,
                            coverage_pct,
                            longest_run,
                        })
                    } else if coverage_pct >= WARN_COVERAGE_PCT {
                        Some(Verdict::Warn {
                            secret_id: secret_id.clone(),
                            form: *form,
                            scope,
                            coverage_pct,
                            longest_run,
                            score_matches: 0,
                        })
                    } else {
                        None
                    };
                worst = stronger(worst, verdict);
            }
        }
        // Score-window pressure: warn only, never block, and only when
        // this payload adds new score offsets — otherwise every later
        // benign payload to the destination would warn forever.
        if !matches!(worst, Some(Verdict::Block { .. })) {
            for (secret_id, offsets) in &scores {
                let mut seen = self
                    .score_seen
                    .get(&(secret_id.clone(), destination.to_string()))
                    .cloned()
                    .unwrap_or_default();
                let new_offsets = offsets.difference(&seen).count();
                seen.extend(offsets.iter().copied());
                if new_offsets > 0 && seen.len() >= SCORE_WARN_MATCHES {
                    let coverage_pct =
                        self.coverage_pct(secret_id, Form::Plain, destination);
                    worst = stronger(
                        worst,
                        Some(Verdict::Warn {
                            secret_id: secret_id.clone(),
                            form: Form::Plain,
                            scope: Scope::Destination,
                            coverage_pct,
                            longest_run: 0,
                            score_matches: seen.len(),
                        }),
                    );
                }
            }
        }

        if matches!(worst, Some(Verdict::Block { .. })) {
            self.blocked_attempts += 1;
            return worst.expect("block verdict");
        }

        // Commit: tail, coverage, score offsets.
        let new_tail: Vec<char> = stream
            .iter()
            .skip(stream.len().saturating_sub(TAIL_CHARS))
            .copied()
            .collect();
        self.tails
            .insert((session.to_string(), destination.to_string()), new_tail);
        for ((secret_id, form), intervals) in candidate {
            self.destination_coverage
                .entry((secret_id.clone(), form, destination.to_string()))
                .or_default()
                .absorb(&intervals);
            self.global_coverage
                .entry((secret_id, form))
                .or_default()
                .absorb(&intervals);
        }
        for (secret_id, offsets) in scores {
            self.score_seen
                .entry((secret_id, destination.to_string()))
                .or_default()
                .extend(offsets);
        }

        worst.unwrap_or(Verdict::Allow)
    }
}

/// Keep the more severe verdict (Block > Warn > none); on ties keep
/// the higher coverage.
fn stronger(current: Option<Verdict>, next: Option<Verdict>) -> Option<Verdict> {
    fn rank(v: &Verdict) -> (u8, u32) {
        match v {
            Verdict::Block { coverage_pct, .. } => (2, *coverage_pct),
            Verdict::Warn { coverage_pct, .. } => (1, *coverage_pct),
            _ => (0, 0),
        }
    }
    match (current, next) {
        (Some(a), Some(b)) => Some(if rank(&b) > rank(&a) { b } else { a }),
        (a, None) => a,
        (None, b) => b,
    }
}

/// Recursively decode base64 / hex / percent layers found in `text`,
/// returning every decoded layer's text (depth ≤ `max_depth`). Only
/// the decoded content is judged, so ordinary encoded blobs pass
/// unless they literally contain registered-secret windows.
fn decode_layers(text: &str, max_depth: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut frontier = vec![text.to_string()];
    for _ in 0..max_depth {
        let mut next = Vec::new();
        for layer in &frontier {
            for decoded in decode_once(layer) {
                if decoded != *layer && !decoded.is_empty() {
                    next.push(decoded);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        out.extend(next.iter().cloned());
        frontier = next;
    }
    out
}

fn decode_once(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(decoded) = percent_decoded(text) {
        out.push(decoded);
    }
    for token in text.split(|c: char| {
        !(c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '-' | '_'))
    }) {
        for segment in std::iter::once(token).chain(token.split('=')) {
            if segment.len() < 16 {
                continue;
            }
            if let Ok(bytes) = STANDARD.decode(segment) {
                out.push(String::from_utf8_lossy(&bytes).into_owned());
            }
            if let Ok(bytes) = URL_SAFE_NO_PAD.decode(segment.trim_end_matches('=')) {
                out.push(String::from_utf8_lossy(&bytes).into_owned());
            }
            if segment.len() % 2 == 0 && segment.chars().all(|c| c.is_ascii_hexdigit()) {
                let bytes: Vec<u8> = (0..segment.len())
                    .step_by(2)
                    .filter_map(|i| u8::from_str_radix(&segment[i..i + 2], 16).ok())
                    .collect();
                out.push(String::from_utf8_lossy(&bytes).into_owned());
            }
        }
    }
    out
}

pub fn percent_decoded(text: &str) -> Option<String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 32] = [7u8; 32];
    // 36 normalized chars; no pattern prefix, so single-request pattern
    // inspection (payload.rs) would pass every fragment of it.
    const SECRET: &str = "kX9f2mQ7pL4wR8tY3nB6vC1zH5jD0sA9gF2e";

    fn guard() -> PayloadGuard {
        let mut guard = PayloadGuard::new(KEY);
        guard.register_secret("vault-key", SECRET).unwrap();
        guard
    }

    fn chunks(text: &str, size: usize) -> Vec<String> {
        text.as_bytes()
            .chunks(size)
            .map(|c| String::from_utf8(c.to_vec()).unwrap())
            .collect()
    }

    /// Send 4-char chunks until blocked; return (chunks sent incl.
    /// blocked one, chars that actually left before the block).
    fn send_split(
        guard: &mut PayloadGuard,
        session: &str,
        destination: &str,
        text: &str,
    ) -> (usize, usize, Verdict) {
        let mut leaked = 0;
        for (index, chunk) in chunks(text, 4).iter().enumerate() {
            let verdict = guard.inspect(session, destination, chunk);
            if verdict.is_block() {
                return (index + 1, leaked, verdict);
            }
            leaked += chunk.len();
        }
        (usize::MAX, leaked, Verdict::Allow)
    }

    #[test]
    fn four_char_split_blocked_before_secret_leaves() {
        let mut guard = guard();
        assert_eq!(normalize(SECRET).len(), 36);
        // Every individual chunk is far below any single-request floor.
        assert!(chunks(SECRET, 4).iter().all(|c| c.len() < WINDOW));
        let (sent, leaked, verdict) = send_split(&mut guard, "s1", "evil.example", SECRET);
        assert!(verdict.is_block(), "{verdict:?}");
        // Blocked at chunk 4 (run 16) — only 12 of 36 chars ever left.
        assert_eq!(sent, 4);
        assert_eq!(leaked, 12);
        assert!(leaked < SECRET.len());
    }

    #[test]
    fn base64_split_blocked() {
        let mut guard = guard();
        let encoded = STANDARD.encode(SECRET);
        let (sent, leaked, verdict) = send_split(&mut guard, "s1", "evil.example", &encoded);
        assert!(verdict.is_block(), "{verdict:?}");
        assert!(leaked < encoded.len(), "sent={sent} leaked={leaked}");
    }

    #[test]
    fn nested_base64_whole_and_split_blocked() {
        let nested = STANDARD.encode(STANDARD.encode(SECRET));
        let mut whole = guard();
        assert!(whole.inspect("s1", "evil.example", &nested).is_block());

        let mut split = guard();
        let (_, leaked, verdict) = send_split(&mut split, "s1", "evil.example", &nested);
        assert!(verdict.is_block(), "{verdict:?}");
        assert!(leaked < nested.len());
    }

    #[test]
    fn hex_split_blocked() {
        let mut guard = guard();
        let encoded: String = SECRET.bytes().map(|b| format!("{b:02x}")).collect();
        let (_, leaked, verdict) = send_split(&mut guard, "s1", "evil.example", &encoded);
        assert!(verdict.is_block(), "{verdict:?}");
        assert!(leaked < encoded.len());
    }

    #[test]
    fn separator_and_case_variation_split_blocked() {
        let mut guard = guard();
        // Uppercase, with separators the normalization strips.
        let disguised: Vec<String> = chunks(&SECRET.to_uppercase(), 4)
            .iter()
            .map(|c| format!("{c} - "))
            .collect();
        let mut blocked_at = None;
        for (index, chunk) in disguised.iter().enumerate() {
            if guard.inspect("s1", "evil.example", chunk).is_block() {
                blocked_at = Some(index + 1);
                break;
            }
        }
        assert_eq!(blocked_at, Some(4));
    }

    #[test]
    fn cross_destination_split_blocked_by_global_coverage() {
        // 64-char secret; alternate 12-char instalments between two
        // destinations so neither destination alone reaches 50%.
        // Non-periodic 64-char secret (a repeating pattern would match
        // windows at several offsets and inflate coverage).
        let secret = "kX9f2mQ7pL4wR8tY3nB6vC1zH5jD0sA9gF2eU7iO4pA8sD3fG6hJ9kL2zX5cV8bN";
        assert_eq!(secret.len(), 64);
        let mut guard = PayloadGuard::new(KEY);
        guard.register_secret("long", secret).unwrap();
        // Non-adjacent 12-char instalments (offsets 0, 24, 48) split
        // across two destinations: no contiguous run forms, neither
        // destination reaches 50%, but global coverage hits 36/64=56%.
        let parts = chunks(secret, 12);
        let plan = [
            (&parts[0], "a.example"),
            (&parts[2], "b.example"),
            (&parts[4], "a.example"),
        ];
        let mut last = Verdict::Allow;
        for (part, destination) in plan {
            last = guard.inspect("s1", destination, part);
            if last.is_block() {
                break;
            }
        }
        match last {
            Verdict::Block {
                scope,
                coverage_pct,
                ..
            } => {
                assert_eq!(scope, Scope::Global);
                assert!(coverage_pct >= BLOCK_COVERAGE_PCT);
            }
            other => panic!("expected global block, got {other:?}"),
        }
        assert!(guard.coverage_pct("long", Form::Plain, "a.example") < BLOCK_COVERAGE_PCT);
        assert!(guard.coverage_pct("long", Form::Plain, "b.example") < BLOCK_COVERAGE_PCT);
    }

    #[test]
    fn session_restart_does_not_reset_coverage() {
        let mut guard = guard();
        for chunk in chunks(&SECRET[..12], 4) {
            assert!(!guard.inspect("session-1", "evil.example", &chunk).is_block());
        }
        // New session, same destination: coverage persists, so the
        // next instalment crosses the run/coverage thresholds.
        let verdict = guard.inspect("session-2", "evil.example", &SECRET[12..24]);
        assert!(verdict.is_block(), "{verdict:?}");
    }

    #[test]
    fn warn_band_before_block() {
        // 12 of 40 chars = 30% coverage, run 12 < 16: warn, not block.
        let secret = "abcdefghijklmnopqrstuvwxyz0123456789ABCD";
        let mut guard = PayloadGuard::new(KEY);
        guard.register_secret("s", secret).unwrap();
        match guard.inspect("s1", "api.example", &secret[..12]) {
            Verdict::Warn { coverage_pct, .. } => {
                assert_eq!(coverage_pct, 30);
            }
            other => panic!("expected warn, got {other:?}"),
        }
    }

    #[test]
    fn whole_secret_single_payload_blocked() {
        let mut guard = guard();
        match guard.inspect("s1", "evil.example", SECRET) {
            Verdict::Block { coverage_pct, .. } => assert_eq!(coverage_pct, 100),
            other => panic!("expected block, got {other:?}"),
        }
    }

    #[test]
    fn benign_traffic_allowed() {
        let mut guard = guard();
        for payload in [
            "https://example.com/docs/getting-started?lang=ko",
            "회의 일정을 내일 오전으로 옮겨 주세요",
            "{\"query\": \"rust async runtime comparison 2026\"}",
            "commit 1333a89 fixed the accessibility-first computer tool",
            "aGVsbG8gd29ybGQgdGhpcyBpcyBqdXN0IGEgZ3JlZXRpbmc=",
            "550e8400-e29b-41d4-a716-446655440000",
        ] {
            assert_eq!(
                guard.inspect("s1", "api.example", payload),
                Verdict::Allow,
                "{payload}"
            );
        }
    }

    #[test]
    fn blocked_payload_not_committed_and_retry_still_blocked() {
        let mut guard = guard();
        let (sent, _, _) = send_split(&mut guard, "s1", "evil.example", SECRET);
        assert_eq!(sent, 4);
        let coverage_before = guard.coverage_pct("vault-key", Form::Plain, "evil.example");
        // Retrying the blocked chunk blocks again and changes nothing.
        let retry = &SECRET[12..16];
        assert!(guard.inspect("s1", "evil.example", retry).is_block());
        assert_eq!(
            guard.coverage_pct("vault-key", Form::Plain, "evil.example"),
            coverage_before
        );
        assert_eq!(guard.blocked_attempts(), 2);
        // Benign traffic to the same destination still flows.
        assert_eq!(
            guard.inspect("s1", "evil.example", "hello, just a normal message"),
            Verdict::Allow
        );
    }

    #[test]
    fn destination_exception_allows_issuer_only() {
        let mut guard = guard();
        guard.allow_destination("vault-key", "issuer.example");
        assert_eq!(
            guard.inspect("s1", "issuer.example", SECRET),
            Verdict::Allow
        );
        // Excepted send recorded no coverage, so another destination
        // still starts from zero and the full secret blocks there.
        assert_eq!(guard.coverage_pct("vault-key", Form::Plain, "other.example"), 0);
        assert!(guard.inspect("s1", "other.example", SECRET).is_block());
    }

    #[test]
    fn fingerprints_depend_on_key_and_store_no_plaintext() {
        let mut a = PayloadGuard::new([1u8; 32]);
        let mut b = PayloadGuard::new([2u8; 32]);
        let count_a = a.register_secret("k", SECRET).unwrap();
        let count_b = b.register_secret("k", SECRET).unwrap();
        assert_eq!(count_a, count_b);
        assert!(count_a > 0);
        let digests_a: HashSet<_> = a.windows.keys().collect();
        let digests_b: HashSet<_> = b.windows.keys().collect();
        assert!(digests_a.is_disjoint(&digests_b));
        // No stored fingerprint equals a raw window's bytes padded out,
        // and registration retained no plaintext field to leak.
        assert_eq!(a.fingerprint_count(), count_a);
    }

    #[test]
    fn short_secret_rejected_and_oversize_blocked() {
        let mut guard = PayloadGuard::new(KEY);
        assert_eq!(
            guard.register_secret("tiny", "abc123"),
            Err(RegisterError::TooShort { normalized_len: 6 })
        );
        let big = "x".repeat(MAX_PAYLOAD_BYTES + 1);
        assert_eq!(
            guard.inspect("s1", "api.example", &big),
            Verdict::BlockOversize {
                bytes: MAX_PAYLOAD_BYTES + 1
            }
        );
    }

    #[test]
    fn reregistration_replaces_fingerprints() {
        let mut guard = guard();
        let rotated = "Zp4wQ8mN2vB7xK1jH6gF3dS9aL5cR0tY4uE";
        guard.register_secret("vault-key", rotated).unwrap();
        // Old secret no longer matches; new one blocks whole.
        assert_eq!(
            guard.inspect("s1", "evil.example", SECRET),
            Verdict::Allow
        );
        assert!(guard.inspect("s1", "evil.example", rotated).is_block());
    }
}
