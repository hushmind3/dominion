//! Known-secret registry: lifecycle metadata over `PayloadGuard`
//! fingerprint registration (blueprint §2.3 rounds 10/11).
//!
//! The guard knows fingerprints; the registry knows *which* secrets
//! exist, where they came from, where they may legitimately go, and
//! whether they are still live. Plaintext secrets pass through
//! `register`/`rotate` exactly once and are never retained here or in
//! the guard. Metadata persistence (`save_metadata`/`load_metadata`)
//! stores ids, sources, issuer destinations, and timestamps only —
//! safe to keep next to the coverage store.
//!
//! Rotation semantics: rotating an id replaces its fingerprints in
//! the guard but keeps accumulated coverage (what already left does
//! not un-leave). Retiring an id keeps fingerprints registered on
//! purpose: a retired secret leaking is still a leak, and the old
//! value often stays valid somewhere. Retirement only stops the
//! registry from treating the id as current for issuer exceptions
//! added later.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

use crate::payload_session::{PayloadGuard, RegisterError};

/// Where a known secret was learned from. Higher-grade sources are
/// registered; model output is never a source (a model quoting a
/// secret back is the thing being defended against, not a registry
/// input).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretSource {
    Vault,
    EnvFile,
    CredentialFile,
    UserProvided,
    ProviderIssued,
}

impl SecretSource {
    pub fn as_str(self) -> &'static str {
        match self {
            SecretSource::Vault => "vault",
            SecretSource::EnvFile => "env-file",
            SecretSource::CredentialFile => "credential-file",
            SecretSource::UserProvided => "user-provided",
            SecretSource::ProviderIssued => "provider-issued",
        }
    }

    pub fn from_str(text: &str) -> Option<SecretSource> {
        match text {
            "vault" => Some(SecretSource::Vault),
            "env-file" => Some(SecretSource::EnvFile),
            "credential-file" => Some(SecretSource::CredentialFile),
            "user-provided" => Some(SecretSource::UserProvided),
            "provider-issued" => Some(SecretSource::ProviderIssued),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretStatus {
    Active,
    Retired,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretRecord {
    pub secret_id: String,
    pub source: SecretSource,
    /// Destination the secret may legitimately be sent to (its
    /// issuer origin, e.g. an API base URL). Empty = nowhere.
    pub issuer_destination: String,
    pub status: SecretStatus,
    pub registered_at: u64,
    pub rotated_at: u64,
    pub rotations: u32,
    /// Blocking fingerprints currently registered in the guard.
    pub fingerprints: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RegistryError {
    TooShort { normalized_len: usize },
    UnknownSecret { secret_id: String },
}

impl From<RegisterError> for RegistryError {
    fn from(error: RegisterError) -> Self {
        match error {
            RegisterError::TooShort { normalized_len } => {
                RegistryError::TooShort { normalized_len }
            }
        }
    }
}

#[derive(Default)]
pub struct SecretRegistry {
    records: HashMap<String, SecretRecord>,
}

impl SecretRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a secret's fingerprints and metadata. The plaintext
    /// is consumed by the guard and not retained. Re-registering an
    /// existing id is a rotation (see `rotate`).
    pub fn register(
        &mut self,
        guard: &mut PayloadGuard,
        secret_id: &str,
        secret: &str,
        source: SecretSource,
        issuer_destination: &str,
        now_secs: u64,
    ) -> Result<usize, RegistryError> {
        if self.records.contains_key(secret_id) {
            return self.rotate(guard, secret_id, secret, now_secs);
        }
        let fingerprints = guard.register_secret(secret_id, secret)?;
        if !issuer_destination.is_empty() {
            guard.allow_destination(secret_id, issuer_destination);
        }
        self.records.insert(
            secret_id.to_string(),
            SecretRecord {
                secret_id: secret_id.to_string(),
                source,
                issuer_destination: issuer_destination.to_string(),
                status: SecretStatus::Active,
                registered_at: now_secs,
                rotated_at: now_secs,
                rotations: 0,
                fingerprints,
            },
        );
        Ok(fingerprints)
    }

    /// Replace a secret's value (key rotation). Fingerprints swap in
    /// the guard; coverage and issuer exception carry over.
    pub fn rotate(
        &mut self,
        guard: &mut PayloadGuard,
        secret_id: &str,
        new_secret: &str,
        now_secs: u64,
    ) -> Result<usize, RegistryError> {
        if !self.records.contains_key(secret_id) {
            return Err(RegistryError::UnknownSecret {
                secret_id: secret_id.to_string(),
            });
        }
        let fingerprints = guard.register_secret(secret_id, new_secret)?;
        let record = self.records.get_mut(secret_id).expect("checked above");
        record.fingerprints = fingerprints;
        record.rotated_at = now_secs;
        record.rotations += 1;
        record.status = SecretStatus::Active;
        Ok(fingerprints)
    }

    /// Mark retired. Fingerprints stay registered (see module docs);
    /// only the lifecycle flag changes.
    pub fn retire(&mut self, secret_id: &str) -> Result<(), RegistryError> {
        match self.records.get_mut(secret_id) {
            Some(record) => {
                record.status = SecretStatus::Retired;
                Ok(())
            }
            None => Err(RegistryError::UnknownSecret {
                secret_id: secret_id.to_string(),
            }),
        }
    }

    pub fn record(&self, secret_id: &str) -> Option<&SecretRecord> {
        self.records.get(secret_id)
    }

    pub fn active_count(&self) -> usize {
        self.records
            .values()
            .filter(|record| record.status == SecretStatus::Active)
            .count()
    }

    pub fn records_sorted(&self) -> Vec<&SecretRecord> {
        let mut records: Vec<&SecretRecord> = self.records.values().collect();
        records.sort_by(|a, b| a.secret_id.cmp(&b.secret_id));
        records
    }

    /// Persist metadata only (no secret material, no fingerprints).
    /// Fingerprints are rebuilt by re-registering from the vault at
    /// startup; metadata tells the mediator what to expect and which
    /// issuer exceptions to re-apply.
    pub fn save_metadata(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let tmp = path.with_extension("tmp");
        {
            let mut file = fs::File::create(&tmp)?;
            writeln!(file, "dominion-secrets-v1")?;
            for record in self.records_sorted() {
                writeln!(
                    file,
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    escape(&record.secret_id),
                    record.source.as_str(),
                    escape(&record.issuer_destination),
                    match record.status {
                        SecretStatus::Active => "active",
                        SecretStatus::Retired => "retired",
                    },
                    record.registered_at,
                    record.rotated_at,
                    record.rotations,
                    record.fingerprints
                )?;
            }
            file.sync_data()?;
        }
        fs::rename(&tmp, path)
    }

    /// Load metadata. Fingerprint counts come back as recorded;
    /// callers re-register values from the vault to rebuild the guard
    /// and should treat a count mismatch as a rotation signal.
    pub fn load_metadata(path: &Path) -> io::Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Self::new())
            }
            Err(error) => return Err(error),
        };
        let mut registry = Self::new();
        for line in text.lines() {
            if line.is_empty() || line == "dominion-secrets-v1" {
                continue;
            }
            if let Some(record) = parse_record(line) {
                registry.records.insert(record.secret_id.clone(), record);
            }
        }
        Ok(registry)
    }
}

fn escape(text: &str) -> String {
    text.replace('%', "%25")
        .replace('\t', "%09")
        .replace('\n', "%0A")
        .replace('\r', "%0D")
}

fn unescape(text: &str) -> String {
    text.replace("%0D", "\r")
        .replace("%0A", "\n")
        .replace("%09", "\t")
        .replace("%25", "%")
}

fn parse_record(line: &str) -> Option<SecretRecord> {
    let mut fields = line.split('\t');
    let secret_id = unescape(fields.next()?);
    let source = SecretSource::from_str(fields.next()?)?;
    let issuer_destination = unescape(fields.next()?);
    let status = match fields.next()? {
        "active" => SecretStatus::Active,
        "retired" => SecretStatus::Retired,
        _ => return None,
    };
    let registered_at: u64 = fields.next()?.parse().ok()?;
    let rotated_at: u64 = fields.next()?.parse().ok()?;
    let rotations: u32 = fields.next()?.parse().ok()?;
    let fingerprints: usize = fields.next()?.parse().ok()?;
    Some(SecretRecord {
        secret_id,
        source,
        issuer_destination,
        status,
        registered_at,
        rotated_at,
        rotations,
        fingerprints,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "sk-live-9f27c1ab44de08f3a5b6c7d8e9f0a1b2";
    const ROTATED: &str = "sk-live-77aa10bc92de41f08c3d5e6f7a8b9c0d";

    #[test]
    fn register_rotate_retire_lifecycle() {
        let mut guard = PayloadGuard::new([3u8; 32]);
        let mut registry = SecretRegistry::new();
        let count = registry
            .register(
                &mut guard,
                "api-key",
                SECRET,
                SecretSource::Vault,
                "https://api.example.com",
                1_000,
            )
            .unwrap();
        assert!(count > 0);
        assert_eq!(registry.active_count(), 1);

        // Issuer destination is excepted; other destinations block.
        let verdict = guard.inspect("s1", "https://api.example.com", SECRET);
        assert!(!verdict.is_block());
        let verdict = guard.inspect("s1", "https://evil.example", SECRET);
        assert!(verdict.is_block());

        registry.rotate(&mut guard, "api-key", ROTATED, 2_000).unwrap();
        let record = registry.record("api-key").unwrap();
        assert_eq!(record.rotations, 1);
        assert_eq!(record.rotated_at, 2_000);
        // New value is fingerprinted now.
        let verdict = guard.inspect("s1", "https://evil.example", ROTATED);
        assert!(verdict.is_block());

        registry.retire("api-key").unwrap();
        assert_eq!(registry.active_count(), 0);
        // Retired secret still blocks: fingerprints stay registered.
        let verdict = guard.inspect("s1", "https://evil.example", ROTATED);
        assert!(verdict.is_block());

        assert_eq!(
            registry.rotate(&mut guard, "nope", ROTATED, 3_000),
            Err(RegistryError::UnknownSecret {
                secret_id: "nope".to_string()
            })
        );
    }

    #[test]
    fn short_secret_rejected_and_metadata_roundtrip() {
        let mut guard = PayloadGuard::new([3u8; 32]);
        let mut registry = SecretRegistry::new();
        assert!(matches!(
            registry.register(&mut guard, "pin", "1234", SecretSource::UserProvided, "", 1),
            Err(RegistryError::TooShort { .. })
        ));
        registry
            .register(
                &mut guard,
                "api-key",
                SECRET,
                SecretSource::EnvFile,
                "https://api.example.com",
                1_000,
            )
            .unwrap();

        let dir = std::env::temp_dir().join("dominion-secret-registry-test");
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("secrets.tsv");
        registry.save_metadata(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("sk-live"), "metadata leaked secret material");
        let loaded = SecretRegistry::load_metadata(&path).unwrap();
        assert_eq!(loaded.records_sorted(), registry.records_sorted());
        let missing = SecretRegistry::load_metadata(&dir.join("absent.tsv")).unwrap();
        assert_eq!(missing.active_count(), 0);
    }
}
