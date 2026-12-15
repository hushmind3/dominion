//! Coverage persistence for the session-cumulative payload guard
//! (blueprint §2.3 round 11: coverage survives restarts, 30-day
//! retention). Append-only text records; loading unions intervals, so
//! re-appending a snapshot is idempotent and a crash mid-append loses
//! at most the torn last line (counted, skipped, never fatal).
//!
//! Privacy contract: records carry (secret_id, form, scope,
//! destination, interval, timestamp) only. No payload bytes, no
//! secret material, no fingerprints, no stream tails. The store file
//! therefore cannot be used as a secret oracle even if read.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::payload_session::{CoverageRecord, Form, PayloadGuard, Scope};

/// Default retention: coverage older than this is pruned on load
/// (round 11). A secret split over more than 30 days is out of scope;
/// destination policy and canaries cover the long tail.
pub const RETENTION_SECS: u64 = 30 * 24 * 60 * 60;

const HEADER: &str = "dominion-coverage-v1";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct LoadReport {
    pub records: usize,
    pub pruned_expired: usize,
    pub skipped_corrupt: usize,
}

pub struct CoverageStore {
    path: PathBuf,
}

pub(crate) fn escape(text: &str) -> String {
    text.replace('%', "%25")
        .replace('\t', "%09")
        .replace('\n', "%0A")
        .replace('\r', "%0D")
}

pub(crate) fn unescape(text: &str) -> String {
    text.replace("%0D", "\r")
        .replace("%0A", "\n")
        .replace("%09", "\t")
        .replace("%25", "%")
}

impl CoverageStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Append the guard's current coverage snapshot. Idempotent on
    /// load (interval union), so callers may save after every inspect
    /// batch without diffing. `now_secs` is injected for testability;
    /// the caller passes wall-clock unix seconds.
    pub fn append_snapshot(&self, guard: &PayloadGuard, now_secs: u64) -> io::Result<usize> {
        let records = guard.coverage_snapshot();
        if records.is_empty() {
            return Ok(0);
        }
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let fresh = !self.path.exists();
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        if fresh {
            writeln!(file, "{HEADER}")?;
        }
        for record in &records {
            writeln!(
                file,
                "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                now_secs,
                escape(&record.secret_id),
                record.form.as_str(),
                record.scope.as_str(),
                escape(&record.destination),
                record.start,
                record.end
            )?;
        }
        file.sync_data()?;
        Ok(records.len())
    }

    /// Load unexpired records and restore them into `guard`.
    /// Missing file is a clean start, not an error.
    pub fn load_into(
        &self,
        guard: &mut PayloadGuard,
        now_secs: u64,
        retention_secs: u64,
    ) -> io::Result<LoadReport> {
        let mut report = LoadReport::default();
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(report),
            Err(error) => return Err(error),
        };
        let mut records = Vec::new();
        for line in text.lines() {
            if line.is_empty() || line == HEADER {
                continue;
            }
            match parse_line(line) {
                Some((timestamp, record)) => {
                    if now_secs.saturating_sub(timestamp) > retention_secs {
                        report.pruned_expired += 1;
                    } else {
                        records.push(record);
                    }
                }
                None => report.skipped_corrupt += 1,
            }
        }
        report.records = records.len();
        guard.restore_coverage(&records);
        Ok(report)
    }

    /// Rewrite the file with only the unioned, unexpired records.
    /// Bounds growth from repeated snapshot appends. Atomic via
    /// write-temp-then-rename in the same directory.
    pub fn compact(&self, now_secs: u64, retention_secs: u64) -> io::Result<LoadReport> {
        let mut guard = PayloadGuard::new([0u8; 32]);
        let report = self.load_into(&mut guard, now_secs, retention_secs)?;
        let tmp = self.path.with_extension("tmp");
        {
            let mut file = fs::File::create(&tmp)?;
            writeln!(file, "{HEADER}")?;
            for record in guard.coverage_snapshot() {
                writeln!(
                    file,
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    now_secs,
                    escape(&record.secret_id),
                    record.form.as_str(),
                    record.scope.as_str(),
                    escape(&record.destination),
                    record.start,
                    record.end
                )?;
            }
            file.sync_data()?;
        }
        fs::rename(&tmp, &self.path)?;
        Ok(report)
    }
}

fn parse_line(line: &str) -> Option<(u64, CoverageRecord)> {
    let mut fields = line.split('\t');
    let timestamp: u64 = fields.next()?.parse().ok()?;
    let secret_id = unescape(fields.next()?);
    let form = Form::from_str(fields.next()?)?;
    let scope = Scope::from_str(fields.next()?)?;
    let destination = unescape(fields.next()?);
    let start: usize = fields.next()?.parse().ok()?;
    let end: usize = fields.next()?.parse().ok()?;
    if fields.next().is_some() || start >= end {
        return None;
    }
    Some((
        timestamp,
        CoverageRecord {
            secret_id,
            form,
            scope,
            destination,
            start,
            end,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::payload_session::Verdict;

    const SECRET: &str = "sk-live-9f27c1ab44de08f3a5b6c7d8e9f0a1b2";

    fn temp_store(name: &str) -> CoverageStore {
        let dir = std::env::temp_dir().join(format!("dominion-coverage-{name}"));
        let _ = fs::remove_dir_all(&dir);
        CoverageStore::new(dir.join("coverage.tsv"))
    }

    #[test]
    fn split_across_restart_still_blocks() {
        let store = temp_store("restart");
        let mut guard = PayloadGuard::new([7u8; 32]);
        guard.register_secret("api-key", SECRET).unwrap();
        // First half leaves in 4-char chunks before the restart.
        let plain: Vec<char> = SECRET.chars().collect();
        for chunk in plain[..16].chunks(4) {
            let text: String = chunk.iter().collect();
            let verdict = guard.inspect("s1", "https://evil.example", &text);
            assert!(!verdict.is_block(), "early chunk blocked: {verdict:?}");
        }
        store.append_snapshot(&guard, 1_000).unwrap();

        // Restart: fresh guard, same key, secret re-registered,
        // coverage restored from disk. Continuing the split must
        // block before the whole secret has left.
        let mut guard2 = PayloadGuard::new([7u8; 32]);
        guard2.register_secret("api-key", SECRET).unwrap();
        let report = store.load_into(&mut guard2, 2_000, RETENTION_SECS).unwrap();
        assert!(report.records > 0);
        let mut blocked = false;
        for chunk in plain[16..].chunks(4) {
            let text: String = chunk.iter().collect();
            if guard2.inspect("s2", "https://evil.example", &text).is_block() {
                blocked = true;
                break;
            }
        }
        assert!(blocked, "split resumed after restart was not blocked");
    }

    #[test]
    fn expired_and_corrupt_lines_are_pruned_not_fatal() {
        let store = temp_store("prune");
        let mut guard = PayloadGuard::new([7u8; 32]);
        guard.register_secret("api-key", SECRET).unwrap();
        let _ = guard.inspect("s1", "https://evil.example", &SECRET[..16]);
        store.append_snapshot(&guard, 1_000).unwrap();
        // Torn/corrupt lines appended by a crash.
        let mut file = OpenOptions::new().append(true).open(store.path()).unwrap();
        writeln!(file, "garbage-line").unwrap();
        writeln!(file, "9999\tpartial").unwrap();
        drop(file);

        let mut guard2 = PayloadGuard::new([7u8; 32]);
        guard2.register_secret("api-key", SECRET).unwrap();
        let later = 1_000 + RETENTION_SECS + 1;
        let report = store.load_into(&mut guard2, later, RETENTION_SECS).unwrap();
        assert_eq!(report.records, 0);
        assert!(report.pruned_expired > 0);
        assert_eq!(report.skipped_corrupt, 2);
        assert_eq!(
            guard2.coverage_pct("api-key", Form::Plain, "https://evil.example"),
            0
        );
    }

    #[test]
    fn missing_file_is_clean_start_and_compact_unions() {
        let store = temp_store("compact");
        let mut guard = PayloadGuard::new([7u8; 32]);
        let report = store.load_into(&mut guard, 5_000, RETENTION_SECS).unwrap();
        assert_eq!(report, LoadReport::default());

        guard.register_secret("api-key", SECRET).unwrap();
        let _ = guard.inspect("s1", "https://evil.example", &SECRET[..16]);
        store.append_snapshot(&guard, 5_000).unwrap();
        store.append_snapshot(&guard, 5_100).unwrap();
        let before = fs::read_to_string(store.path()).unwrap().lines().count();
        store.compact(5_200, RETENTION_SECS).unwrap();
        let after = fs::read_to_string(store.path()).unwrap().lines().count();
        assert!(after < before, "compact did not shrink: {before} -> {after}");

        let mut guard2 = PayloadGuard::new([7u8; 32]);
        guard2.register_secret("api-key", SECRET).unwrap();
        store.load_into(&mut guard2, 5_300, RETENTION_SECS).unwrap();
        assert!(
            guard2.coverage_pct("api-key", Form::Plain, "https://evil.example") > 0,
            "coverage lost in compact"
        );
        let _ = Verdict::Allow;
    }

    #[test]
    fn store_file_contains_no_secret_material() {
        let store = temp_store("privacy");
        let mut guard = PayloadGuard::new([7u8; 32]);
        guard.register_secret("api-key", SECRET).unwrap();
        let _ = guard.inspect("s1", "https://evil.example", &SECRET[..16]);
        store.append_snapshot(&guard, 1_000).unwrap();
        let text = fs::read_to_string(store.path()).unwrap();
        assert!(!text.contains("sk-live"));
        assert!(!text.contains("9f27c1ab"));
    }
}
