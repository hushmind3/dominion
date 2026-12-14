//! Tool-call admission store: argument bytes held server-side, one
//! linearization point at commit, crash ambiguity kept explicit.
//!
//! Why this exists (blueprint §16, research round 14): approving a digest
//! of tool arguments is not enough. If the executor later receives the
//! arguments again from the agent, what runs can differ from what was
//! approved. So admission stores the normalized argument bytes themselves;
//! `commit` takes no arguments and hands the executor exactly the stored
//! bytes. The SHA-256 digest is for tamper/mismatch detection and audit,
//! not as the thing being approved.
//!
//! State machine (single-owner, callers serialize with their own lock so
//! admission, revocation and commit share one serial order):
//!
//! ```text
//!            admit
//!              │
//!              ▼
//!          Admitted ──revoke/expire──▶ Revoked / Expired   (never runs)
//!              │
//!           commit   ← the one linearization point (CAS Admitted→Committed)
//!              ▼
//!          Committed ──finish──▶ Succeeded / Failed
//!              │
//!              └──crash/timeout──▶ Unknown ──probe──▶ Succeeded / Failed
//! ```
//!
//! * Before commit, revocation wins. After commit, the call may already
//!   have effects; only compensation is possible, never revocation.
//! * `Unknown` is not failure. A crash or timeout after commit means the
//!   effect may or may not have happened. The only exit is a probe result
//!   (`resolve_unknown`); re-committing an Unknown entry is rejected, so
//!   automatic re-execution cannot double-apply a side effect.
//! * Admission carries a client idempotency key: retrying the same admit
//!   returns the same entry; reusing the key with different tool/bytes is
//!   a conflict.
//! * Entries expire while still `Admitted` (time injected, deterministic
//!   under test). Committed/Unknown entries never expire away: an
//!   unresolved Unknown must stay visible until probed.
//! * On restart, entries are not resurrected implicitly: this store is
//!   in-memory, and a caller restoring from a journal must re-admit or
//!   mark committed-but-unfinished entries Unknown — never Admitted.

use std::collections::HashMap;

use sha2::{Digest, Sha256};

pub type AdmissionId = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmissionState {
    /// Stored and approved, not yet committed. Revocable, expirable.
    Admitted,
    /// Commit CAS won; executor holds the stored bytes. Not revocable.
    Committed,
    Succeeded,
    Failed,
    /// Committed, then crash/timeout: effect may or may not have happened.
    /// Only a probe resolves this. Never auto-re-execute.
    Unknown,
    Revoked,
    Expired,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdmissionError {
    UnknownAdmission(AdmissionId),
    /// Same idempotency key reused with different tool or argument bytes.
    IdempotencyConflict,
    /// Commit attempted on an entry that is not Admitted. Carries the
    /// current state so callers can distinguish "already committed"
    /// (do not run again) from "revoked/expired" (must not run).
    NotAdmitted { state: AdmissionState },
    /// Revoke attempted after the commit linearization point.
    AlreadyCommitted { state: AdmissionState },
    /// finish/mark_unknown attempted from a state that cannot reach it.
    InvalidTransition { state: AdmissionState },
    /// Stored bytes no longer match their admission digest. Fail-closed:
    /// commit refuses to hand out bytes that differ from what was admitted.
    DigestMismatch,
    EmptyToolName,
    /// Argument bytes exceed the store cap; admission refuses oversized
    /// payloads instead of pinning unbounded memory.
    ArgsTooLarge { len: usize, cap: usize },
}

/// Outcome of probing the outside world for an Unknown entry's effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeOutcome {
    /// Probe confirms the effect happened.
    Applied,
    /// Probe confirms the effect did not happen; a fresh admission may
    /// be issued by the caller if still wanted.
    NotApplied,
    /// Probe could not tell. Entry stays Unknown.
    StillUnknown,
}

struct Entry {
    tool: String,
    args: Vec<u8>,
    digest: [u8; 32],
    state: AdmissionState,
    expires_at_ms: u64,
    unknown_since_ms: Option<u64>,
    probe_attempts: u32,
    next_probe_at_ms: Option<u64>,
    review_required: bool,
}

/// A due reconciliation probe for an Unknown entry. Claiming advances
/// the schedule so a periodic tick cannot re-fire the same probe in a
/// storm; only `resolve_unknown` records what the probe found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeDue {
    pub id: AdmissionId,
    pub tool: String,
    /// Exact admitted argument bytes, so a tool-specific prober can
    /// read back the intended effect without asking the model again.
    pub args: Vec<u8>,
    pub attempts: u32,
    pub unknown_since_ms: u64,
}

/// Backoff between reconciliation probes: fast first check (most
/// timeouts settle in seconds), then widening, capped. After the last
/// step the entry parks for a person instead of probing forever.
pub const PROBE_BACKOFF_MS: [u64; 5] = [5_000, 15_000, 45_000, 135_000, 300_000];

/// What `commit` hands the executor: exactly the admitted bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedCall {
    pub id: AdmissionId,
    pub tool: String,
    pub args: Vec<u8>,
    pub digest: [u8; 32],
}

pub struct AdmissionStore {
    entries: HashMap<AdmissionId, Entry>,
    by_key: HashMap<String, AdmissionId>,
    next_id: AdmissionId,
    args_cap: usize,
}

fn digest_of(tool: &str, args: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(tool.as_bytes());
    h.update([0u8]);
    h.update(args);
    h.finalize().into()
}

impl AdmissionStore {
    pub fn new(args_cap: usize) -> Self {
        Self {
            entries: HashMap::new(),
            by_key: HashMap::new(),
            next_id: 1,
            args_cap,
        }
    }

    /// Store normalized argument bytes and return the admission id.
    /// `ttl_ms` bounds how long the entry may sit Admitted before it can
    /// be expired by `sweep_expired`.
    pub fn admit(
        &mut self,
        idempotency_key: &str,
        tool: &str,
        args: Vec<u8>,
        now_ms: u64,
        ttl_ms: u64,
    ) -> Result<AdmissionId, AdmissionError> {
        if tool.is_empty() {
            return Err(AdmissionError::EmptyToolName);
        }
        if args.len() > self.args_cap {
            return Err(AdmissionError::ArgsTooLarge {
                len: args.len(),
                cap: self.args_cap,
            });
        }
        let digest = digest_of(tool, &args);
        if let Some(&id) = self.by_key.get(idempotency_key) {
            let e = &self.entries[&id];
            if e.tool == tool && e.digest == digest {
                return Ok(id);
            }
            return Err(AdmissionError::IdempotencyConflict);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.entries.insert(
            id,
            Entry {
                tool: tool.to_string(),
                args,
                digest,
                state: AdmissionState::Admitted,
                expires_at_ms: now_ms.saturating_add(ttl_ms),
                unknown_since_ms: None,
                probe_attempts: 0,
                next_probe_at_ms: None,
                review_required: false,
            },
        );
        self.by_key.insert(idempotency_key.to_string(), id);
        Ok(id)
    }

    pub fn state(&self, id: AdmissionId) -> Option<AdmissionState> {
        self.entries.get(&id).map(|e| e.state)
    }

    pub fn digest(&self, id: AdmissionId) -> Option<[u8; 32]> {
        self.entries.get(&id).map(|e| e.digest)
    }

    /// The linearization point. Succeeds exactly once per entry, only
    /// from Admitted, and returns the stored bytes — the executor must
    /// run these and nothing else. A second commit (retry, double-click,
    /// replay after restart) is rejected with the current state.
    pub fn commit(&mut self, id: AdmissionId) -> Result<CommittedCall, AdmissionError> {
        let e = self
            .entries
            .get_mut(&id)
            .ok_or(AdmissionError::UnknownAdmission(id))?;
        if e.state != AdmissionState::Admitted {
            return Err(AdmissionError::NotAdmitted { state: e.state });
        }
        if digest_of(&e.tool, &e.args) != e.digest {
            return Err(AdmissionError::DigestMismatch);
        }
        e.state = AdmissionState::Committed;
        Ok(CommittedCall {
            id,
            tool: e.tool.clone(),
            args: e.args.clone(),
            digest: e.digest,
        })
    }

    /// Revoke before commit. After commit this always fails: the effect
    /// may exist, so the caller must compensate, not pretend it never ran.
    pub fn revoke(&mut self, id: AdmissionId) -> Result<(), AdmissionError> {
        let e = self
            .entries
            .get_mut(&id)
            .ok_or(AdmissionError::UnknownAdmission(id))?;
        match e.state {
            AdmissionState::Admitted => {
                e.state = AdmissionState::Revoked;
                Ok(())
            }
            AdmissionState::Revoked | AdmissionState::Expired => Ok(()),
            state => Err(AdmissionError::AlreadyCommitted { state }),
        }
    }

    /// Record a definite outcome for a committed call.
    pub fn finish(&mut self, id: AdmissionId, succeeded: bool) -> Result<(), AdmissionError> {
        let e = self
            .entries
            .get_mut(&id)
            .ok_or(AdmissionError::UnknownAdmission(id))?;
        if e.state != AdmissionState::Committed {
            return Err(AdmissionError::InvalidTransition { state: e.state });
        }
        e.state = if succeeded {
            AdmissionState::Succeeded
        } else {
            AdmissionState::Failed
        };
        Ok(())
    }

    /// Crash/timeout after commit: outcome unknown, not failed.
    pub fn mark_unknown(&mut self, id: AdmissionId, now_ms: u64) -> Result<(), AdmissionError> {
        let e = self
            .entries
            .get_mut(&id)
            .ok_or(AdmissionError::UnknownAdmission(id))?;
        if e.state != AdmissionState::Committed {
            return Err(AdmissionError::InvalidTransition { state: e.state });
        }
        e.state = AdmissionState::Unknown;
        e.unknown_since_ms = Some(now_ms);
        e.next_probe_at_ms = Some(now_ms.saturating_add(PROBE_BACKOFF_MS[0]));
        Ok(())
    }

    /// The only exit from Unknown. StillUnknown leaves the entry parked;
    /// there is deliberately no path back to Admitted/Committed.
    pub fn resolve_unknown(
        &mut self,
        id: AdmissionId,
        outcome: ProbeOutcome,
        now_ms: u64,
    ) -> Result<AdmissionState, AdmissionError> {
        let e = self
            .entries
            .get_mut(&id)
            .ok_or(AdmissionError::UnknownAdmission(id))?;
        if e.state != AdmissionState::Unknown {
            return Err(AdmissionError::InvalidTransition { state: e.state });
        }
        match outcome {
            ProbeOutcome::Applied => {
                e.state = AdmissionState::Succeeded;
                e.next_probe_at_ms = None;
            }
            ProbeOutcome::NotApplied => {
                e.state = AdmissionState::Failed;
                e.next_probe_at_ms = None;
            }
            ProbeOutcome::StillUnknown => {
                e.probe_attempts += 1;
                if (e.probe_attempts as usize) >= PROBE_BACKOFF_MS.len() {
                    // Evidence never arrived: park for a person. The
                    // entry stays Unknown — never guessed, never retried.
                    e.review_required = true;
                    e.next_probe_at_ms = None;
                } else {
                    e.next_probe_at_ms = Some(
                        now_ms.saturating_add(PROBE_BACKOFF_MS[e.probe_attempts as usize]),
                    );
                }
            }
        }
        Ok(e.state)
    }

    /// Claim probes due at `now_ms`. Each claim pushes that entry's
    /// next probe out by its current backoff step, so the 30s
    /// maintenance tick surfaces each due probe exactly once per
    /// window instead of storming. Review-parked entries never claim.
    pub fn claim_due_probes(&mut self, now_ms: u64) -> Vec<ProbeDue> {
        let mut due = Vec::new();
        for (&id, e) in self.entries.iter_mut() {
            if e.state != AdmissionState::Unknown || e.review_required {
                continue;
            }
            if e.next_probe_at_ms.is_some_and(|at| at <= now_ms) {
                let step = PROBE_BACKOFF_MS
                    [(e.probe_attempts as usize).min(PROBE_BACKOFF_MS.len() - 1)];
                e.next_probe_at_ms = Some(now_ms.saturating_add(step));
                due.push(ProbeDue {
                    id,
                    tool: e.tool.clone(),
                    args: e.args.clone(),
                    attempts: e.probe_attempts,
                    unknown_since_ms: e.unknown_since_ms.unwrap_or(now_ms),
                });
            }
        }
        due.sort_by_key(|d| d.id);
        due
    }

    /// Unknown entries parked for a person after probe backoff ran out.
    pub fn review_required_ids(&self) -> Vec<AdmissionId> {
        let mut ids: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, e)| e.state == AdmissionState::Unknown && e.review_required)
            .map(|(&id, _)| id)
            .collect();
        ids.sort_unstable();
        ids
    }

    /// Expire entries still Admitted past their deadline. Committed and
    /// Unknown entries are never swept: unresolved effects stay visible.
    /// Returns how many entries expired.
    pub fn sweep_expired(&mut self, now_ms: u64) -> usize {
        let mut n = 0;
        for e in self.entries.values_mut() {
            if e.state == AdmissionState::Admitted && now_ms >= e.expires_at_ms {
                e.state = AdmissionState::Expired;
                n += 1;
            }
        }
        n
    }

    /// Ids currently Unknown, for probe scheduling / operator visibility.
    pub fn unknown_ids(&self) -> Vec<AdmissionId> {
        let mut ids: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, e)| e.state == AdmissionState::Unknown)
            .map(|(&id, _)| id)
            .collect();
        ids.sort_unstable();
        ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> AdmissionStore {
        AdmissionStore::new(1024)
    }

    #[test]
    fn commit_hands_out_exactly_the_admitted_bytes_once() {
        let mut s = store();
        let id = s
            .admit("k1", "shell_exec", b"{\"cmd\":\"ls\"}".to_vec(), 0, 60_000)
            .unwrap();
        let call = s.commit(id).unwrap();
        assert_eq!(call.tool, "shell_exec");
        assert_eq!(call.args, b"{\"cmd\":\"ls\"}");
        // Second commit: rejected, never runs twice.
        assert_eq!(
            s.commit(id),
            Err(AdmissionError::NotAdmitted {
                state: AdmissionState::Committed
            })
        );
    }

    #[test]
    fn revoke_wins_before_commit_and_loses_after() {
        let mut s = store();
        let a = s.admit("a", "t", vec![1], 0, 60_000).unwrap();
        s.revoke(a).unwrap();
        assert_eq!(
            s.commit(a),
            Err(AdmissionError::NotAdmitted {
                state: AdmissionState::Revoked
            })
        );
        let b = s.admit("b", "t", vec![2], 0, 60_000).unwrap();
        s.commit(b).unwrap();
        assert_eq!(
            s.revoke(b),
            Err(AdmissionError::AlreadyCommitted {
                state: AdmissionState::Committed
            })
        );
    }

    #[test]
    fn unknown_only_resolves_via_probe_and_never_recommits() {
        let mut s = store();
        let id = s.admit("k", "pay", vec![9], 0, 60_000).unwrap();
        s.commit(id).unwrap();
        s.mark_unknown(id, 0).unwrap();
        assert_eq!(s.unknown_ids(), vec![id]);
        // No auto re-execution path.
        assert_eq!(
            s.commit(id),
            Err(AdmissionError::NotAdmitted {
                state: AdmissionState::Unknown
            })
        );
        assert_eq!(
            s.finish(id, true),
            Err(AdmissionError::InvalidTransition {
                state: AdmissionState::Unknown
            })
        );
        assert_eq!(
            s.resolve_unknown(id, ProbeOutcome::StillUnknown, 0).unwrap(),
            AdmissionState::Unknown
        );
        assert_eq!(
            s.resolve_unknown(id, ProbeOutcome::Applied, 0).unwrap(),
            AdmissionState::Succeeded
        );
        assert!(s.unknown_ids().is_empty());
    }

    #[test]
    fn idempotent_admit_and_conflict() {
        let mut s = store();
        let a = s.admit("k", "t", vec![1, 2], 0, 60_000).unwrap();
        let b = s.admit("k", "t", vec![1, 2], 5, 60_000).unwrap();
        assert_eq!(a, b);
        assert_eq!(
            s.admit("k", "t", vec![3], 5, 60_000),
            Err(AdmissionError::IdempotencyConflict)
        );
        assert_eq!(
            s.admit("k", "other", vec![1, 2], 5, 60_000),
            Err(AdmissionError::IdempotencyConflict)
        );
    }

    #[test]
    fn expiry_only_touches_admitted() {
        let mut s = store();
        let a = s.admit("a", "t", vec![1], 0, 100).unwrap();
        let b = s.admit("b", "t", vec![2], 0, 100).unwrap();
        let c = s.admit("c", "t", vec![3], 0, 100).unwrap();
        s.commit(b).unwrap();
        s.commit(c).unwrap();
        s.mark_unknown(c, 0).unwrap();
        assert_eq!(s.sweep_expired(100), 1);
        assert_eq!(s.state(a), Some(AdmissionState::Expired));
        assert_eq!(s.state(b), Some(AdmissionState::Committed));
        assert_eq!(s.state(c), Some(AdmissionState::Unknown));
    }

    #[test]
    fn finish_requires_committed_and_caps_enforced() {
        let mut s = store();
        let id = s.admit("k", "t", vec![1], 0, 60_000).unwrap();
        assert!(s.finish(id, true).is_err());
        s.commit(id).unwrap();
        s.finish(id, false).unwrap();
        assert_eq!(s.state(id), Some(AdmissionState::Failed));
        assert_eq!(
            s.admit("big", "t", vec![0u8; 1025], 0, 1),
            Err(AdmissionError::ArgsTooLarge {
                len: 1025,
                cap: 1024
            })
        );
        assert_eq!(
            s.admit("e", "", vec![], 0, 1),
            Err(AdmissionError::EmptyToolName)
        );
        assert_eq!(
            s.commit(999),
            Err(AdmissionError::UnknownAdmission(999))
        );
    }
    #[test]
    fn probe_schedule_backs_off_then_parks_for_a_person() {
        let mut s = store();
        let id = s.admit("k", "pay", vec![9], 0, 60_000).unwrap();
        s.commit(id).unwrap();
        s.mark_unknown(id, 1_000).unwrap();
        // Not due before the first backoff step; due exactly at it.
        assert!(s.claim_due_probes(5_999).is_empty());
        let due = s.claim_due_probes(6_000);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].tool, "pay");
        // Claiming advances the schedule: same tick cannot re-fire.
        assert!(s.claim_due_probes(6_000).is_empty());
        // Still-unknown probes widen the backoff, then park for review.
        let mut now = 6_000;
        for _ in 0..PROBE_BACKOFF_MS.len() {
            s.resolve_unknown(id, ProbeOutcome::StillUnknown, now).unwrap();
            now += 400_000;
        }
        assert_eq!(s.state(id), Some(AdmissionState::Unknown));
        assert_eq!(s.review_required_ids(), vec![id]);
        assert!(s.claim_due_probes(now + 10_000_000).is_empty());
        // A person with evidence can still resolve a parked entry.
        assert_eq!(
            s.resolve_unknown(id, ProbeOutcome::NotApplied, now).unwrap(),
            AdmissionState::Failed
        );
        assert!(s.review_required_ids().is_empty());
    }
}
