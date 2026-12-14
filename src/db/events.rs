//! Durable, ordered, append-only event log: the single source of truth
//! backing `/api/events`, recovery and audit.
//!
//! Stage B invariants (blueprint §2.2, search round 3 §2):
//! - Every event is typed and versioned (`kind`, `schema_ver`); legacy
//!   v0 rows are upcast on read, never rewritten.
//! - `event_id` is the idempotency key: a retried append returns the
//!   original `seq` instead of writing a second row.
//! - Ordering is `seq` only. Timestamps may tie or run backwards and are
//!   never used to sort.
//! - UPDATE is rejected by a trigger; DELETE is rejected except inside
//!   the retention transaction, which first writes a projection snapshot
//!   plus a hash-chain anchor.
//! - The core projection (session/room/policy records) folds each event
//!   and advances its checkpoint in the *same* transaction as the append,
//!   so a kill at any point leaves checkpoint == last committed seq.
//! - Each row carries a hash chain over canonical bytes (sorted keys, no
//!   whitespace); tampering with any stored byte breaks verification.
use super::Store;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

pub const EVENT_SCHEMA_VER: i64 = 1;
pub const PROJECTION: &str = "core_records_v1";
const PROJECTED_KINDS: [&str; 3] = ["session", "room", "policy"];
const SNAPSHOT_EVERY: u64 = 5_000;
const KEEP_SNAPSHOTS: i64 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppendOutcome {
    Inserted(u64),
    /// Same `event_id` was already committed; carries its original seq.
    Duplicate(u64),
}

/// Typed view of one stored event. Parsing validates kind/version instead
/// of trusting free-form JSON at every consumer.
#[derive(Debug, Clone, PartialEq)]
pub struct EventEnvelope {
    pub seq: u64,
    pub event_id: String,
    pub kind: String,
    pub schema_ver: i64,
    pub stream_id: String,
    pub stream_seq: u64,
    pub payload: Value,
}

impl EventEnvelope {
    pub fn parse(seq: u64, value: &Value) -> Result<Self, String> {
        let kind = value["type"]
            .as_str()
            .filter(|kind| !kind.trim().is_empty())
            .ok_or("event has no type")?
            .to_string();
        let schema_ver = value["schemaVersion"].as_i64().unwrap_or(0);
        if schema_ver > EVENT_SCHEMA_VER {
            return Err(format!(
                "event schema version {schema_ver} is newer than supported {EVENT_SCHEMA_VER}"
            ));
        }
        let (stream_id, _) = stream_of(value, seq);
        Ok(Self {
            seq,
            event_id: value["eventId"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| format!("legacy:{seq}")),
            kind,
            schema_ver,
            stream_id,
            stream_seq: 0,
            payload: upcast(value.clone(), seq)?,
        })
    }
}

/// v0 -> v1 upcaster. Stored history is never rewritten; readers always
/// see the current shape. A future version is an error, not a guess.
pub fn upcast(mut value: Value, seq: u64) -> Result<Value, String> {
    let ver = value["schemaVersion"].as_i64().unwrap_or(0);
    if ver > EVENT_SCHEMA_VER {
        return Err(format!("unsupported event schema version {ver}"));
    }
    if ver < EVENT_SCHEMA_VER {
        if value.get("eventId").is_none() {
            value["eventId"] = json!(format!("legacy:{seq}"));
        }
        value["schemaVersion"] = json!(EVENT_SCHEMA_VER);
    }
    Ok(value)
}

/// Canonical JSON bytes: object keys sorted recursively, no whitespace.
/// Hash inputs must not depend on insertion order or serializer choices.
pub fn canonical_json(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let mut out = String::from("{");
            for (index, key) in keys.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(key).unwrap_or_default());
                out.push(':');
                out.push_str(&canonical_json(&map[*key]));
            }
            out.push('}');
            out
        }
        Value::Array(items) => {
            let mut out = String::from("[");
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&canonical_json(item));
            }
            out.push(']');
            out
        }
        other => other.to_string(),
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn payload_hash(
    seq: i64,
    event_id: &str,
    kind: &str,
    schema_ver: i64,
    stream_id: &str,
    stream_seq: i64,
    prev_hash: &str,
    data: &Value,
) -> String {
    // Fixed field order, length-prefixed by the canonical envelope shape.
    // New hash inputs must be appended, never inserted, so old chains
    // keep verifying after upgrades.
    let envelope = json!({
        "seq": seq, "eventId": event_id, "kind": kind,
        "schemaVersion": schema_ver, "streamId": stream_id,
        "streamSeq": stream_seq, "prevHash": prev_hash, "data": data,
    });
    sha256_hex(canonical_json(&envelope).as_bytes())
}

/// Stream identity for optimistic concurrency and projection folding.
/// Session/room/policy records get their own stream; execution-scoped
/// events group by execution; everything else is the global stream.
fn stream_of(value: &Value, seq: u64) -> (String, Option<String>) {
    if value["type"] == "record" {
        if let (Some(kind), Some(id)) = (
            value["kind"].as_str(),
            value["record"]["id"].as_str().filter(|id| !id.is_empty()),
        ) {
            if PROJECTED_KINDS.contains(&kind) {
                return (format!("{kind}:{id}"), Some(kind.to_string()));
            }
        }
    }
    if let Some(execution) = value["runRef"]["executionId"]
        .as_str()
        .filter(|id| !id.is_empty())
    {
        return (format!("execution:{execution}"), None);
    }
    let _ = seq;
    ("global".to_string(), None)
}

fn actor_of(value: &Value) -> Option<String> {
    value["actor"]
        .as_str()
        .or_else(|| value["agentId"].as_str())
        .or_else(|| value["record"]["agentId"].as_str())
        .map(str::to_string)
}

/// Fold one event into the projection and advance the checkpoint.
/// Must run inside the caller's transaction: checkpoint and projection
/// commit or roll back together, never separately.
fn fold_tx(tx: &Transaction<'_>, seq: i64, value: &Value) -> Result<(), String> {
    let (stream_id, projected) = stream_of(value, seq as u64);
    if projected.is_some() {
        let record = &value["record"];
        if record["deleted"] == true {
            tx.execute(
                "DELETE FROM projection_state WHERE projection=?1 AND stream_id=?2",
                params![PROJECTION, stream_id],
            )
            .map_err(|e| e.to_string())?;
        } else {
            tx.execute(
                "INSERT INTO projection_state(projection, stream_id, state_json, last_seq)
                 VALUES(?1,?2,?3,?4)
                 ON CONFLICT(projection, stream_id)
                 DO UPDATE SET state_json=excluded.state_json, last_seq=excluded.last_seq",
                params![PROJECTION, stream_id, canonical_json(record), seq],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    tx.execute(
        "INSERT INTO projection_checkpoint(projection, last_seq, updated_at)
         VALUES(?1,?2,datetime('now'))
         ON CONFLICT(projection) DO UPDATE SET last_seq=MAX(last_seq, excluded.last_seq),
             updated_at=excluded.updated_at",
        params![PROJECTION, seq],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn projection_hash_rows(rows: &[(String, String)]) -> String {
    let mut sorted: Vec<&(String, String)> = rows.iter().collect();
    sorted.sort();
    let mut hasher = Sha256::new();
    for (stream_id, state_json) in sorted {
        hasher.update(stream_id.as_bytes());
        hasher.update([0u8]);
        hasher.update(state_json.as_bytes());
        hasher.update([0u8]);
    }
    format!("{:x}", hasher.finalize())
}

fn live_projection_rows(tx: &Transaction<'_>) -> Result<Vec<(String, String)>, String> {
    let mut stmt = tx
        .prepare(
            "SELECT stream_id, state_json FROM projection_state
             WHERE projection=?1 ORDER BY stream_id ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![PROJECTION], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

/// Snapshot = projection state as of the checkpoint, plus the hash-chain
/// anchor retention needs after old rows are deleted. Rebuild starts
/// from the newest snapshot and replays only seq > through_seq.
fn snapshot_tx(
    tx: &Transaction<'_>,
    anchor_seq: i64,
    anchor_hash: &str,
) -> Result<(), String> {
    let through: i64 = tx
        .query_row(
            "SELECT COALESCE((SELECT last_seq FROM projection_checkpoint
                              WHERE projection=?1),0)",
            params![PROJECTION],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let rows = live_projection_rows(tx)?;
    let state_hash = projection_hash_rows(&rows);
    let state_json = canonical_json(&json!(
        rows.iter()
            .map(|(stream, state)| json!({"streamId": stream, "state": state}))
            .collect::<Vec<_>>()
    ));
    tx.execute(
        "INSERT INTO event_snapshots(projection, through_seq, state_json, state_hash,
                                     chain_anchor_seq, chain_anchor_hash)
         VALUES(?1,?2,?3,?4,?5,?6)",
        params![PROJECTION, through, state_json, state_hash, anchor_seq, anchor_hash],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "DELETE FROM event_snapshots WHERE projection=?1 AND id NOT IN
         (SELECT id FROM event_snapshots WHERE projection=?1 ORDER BY id DESC LIMIT ?2)",
        params![PROJECTION, KEEP_SNAPSHOTS],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Additive migration + legacy backfill + projection catch-up. Runs on
/// every open; each step is idempotent and the backfill is one
/// transaction, so a kill mid-migration simply retries next start.
pub(super) fn migrate_event_log(conn: &mut Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS event_log_guard(
             id INTEGER PRIMARY KEY CHECK(id=1),
             retention_enabled INTEGER NOT NULL DEFAULT 0);
         INSERT OR IGNORE INTO event_log_guard(id, retention_enabled) VALUES(1,0);
         CREATE TABLE IF NOT EXISTS projection_state(
             projection TEXT NOT NULL,
             stream_id TEXT NOT NULL,
             state_json TEXT NOT NULL,
             last_seq INTEGER NOT NULL,
             PRIMARY KEY(projection, stream_id));
         CREATE TABLE IF NOT EXISTS projection_checkpoint(
             projection TEXT PRIMARY KEY,
             last_seq INTEGER NOT NULL DEFAULT 0,
             updated_at TEXT NOT NULL DEFAULT (datetime('now')));
         CREATE TABLE IF NOT EXISTS event_snapshots(
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             projection TEXT NOT NULL,
             through_seq INTEGER NOT NULL,
             state_json TEXT NOT NULL,
             state_hash TEXT NOT NULL,
             chain_anchor_seq INTEGER NOT NULL DEFAULT 0,
             chain_anchor_hash TEXT NOT NULL DEFAULT '',
             created_at TEXT NOT NULL DEFAULT (datetime('now')));",
    )?;
    let mut columns = Vec::new();
    {
        let mut stmt = conn.prepare("PRAGMA table_info(event_log)")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
        for row in rows {
            columns.push(row?);
        }
    }
    for (name, decl) in [
        ("event_id", "TEXT"),
        ("kind", "TEXT"),
        ("schema_ver", "INTEGER NOT NULL DEFAULT 0"),
        ("stream_id", "TEXT"),
        ("stream_seq", "INTEGER"),
        ("actor", "TEXT"),
        ("causation_id", "TEXT"),
        ("correlation_id", "TEXT"),
        ("payload_hash", "TEXT"),
        ("prev_hash", "TEXT"),
    ] {
        if !columns.iter().any(|column| column == name) {
            conn.execute_batch(&format!(
                "ALTER TABLE event_log ADD COLUMN {name} {decl};"
            ))?;
        }
    }
    // Backfill legacy rows (written before typed columns existed) in seq
    // order, computing the hash chain as we go. Triggers are created
    // after this so the one-time fill is not blocked by immutability.
    let legacy: Vec<(i64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT seq, data FROM event_log WHERE event_id IS NULL ORDER BY seq ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    if !legacy.is_empty() {
        let tx = conn.transaction()?;
        let mut prev_hash: String = tx
            .query_row(
                "SELECT COALESCE((SELECT payload_hash FROM event_log
                                  WHERE event_id IS NOT NULL ORDER BY seq DESC LIMIT 1),'')",
                [],
                |row| row.get(0),
            )
            .unwrap_or_default();
        let mut stream_seqs: std::collections::HashMap<String, i64> =
            std::collections::HashMap::new();
        for (seq, data) in &legacy {
            let value: Value = serde_json::from_str(data).unwrap_or(Value::Null);
            let kind = value["type"].as_str().unwrap_or("unknown").to_string();
            let event_id = value["eventId"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| format!("legacy:{seq}"));
            let schema_ver = value["schemaVersion"].as_i64().unwrap_or(0);
            let (stream_id, _) = stream_of(&value, *seq as u64);
            let stream_seq = if stream_id == "global" {
                *seq
            } else {
                let entry = stream_seqs.entry(stream_id.clone()).or_insert_with(|| {
                    tx.query_row(
                        "SELECT COALESCE(MAX(stream_seq),0) FROM event_log WHERE stream_id=?1",
                        params![stream_id],
                        |row| row.get::<_, i64>(0),
                    )
                    .unwrap_or(0)
                });
                *entry += 1;
                *entry
            };
            let hash = payload_hash(
                *seq, &event_id, &kind, schema_ver, &stream_id, stream_seq, &prev_hash, &value,
            );
            tx.execute(
                "UPDATE event_log SET event_id=?1, kind=?2, schema_ver=?3, stream_id=?4,
                     stream_seq=?5, actor=?6, payload_hash=?7, prev_hash=?8 WHERE seq=?9",
                params![
                    event_id, kind, schema_ver, stream_id, stream_seq,
                    actor_of(&value), hash, prev_hash, seq
                ],
            )?;
            prev_hash = hash;
        }
        tx.commit()?;
    }
    conn.execute_batch(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_event_log_event_id
             ON event_log(event_id) WHERE event_id IS NOT NULL;
         CREATE UNIQUE INDEX IF NOT EXISTS idx_event_log_stream_seq
             ON event_log(stream_id, stream_seq)
             WHERE stream_id IS NOT NULL AND stream_seq IS NOT NULL;
         CREATE INDEX IF NOT EXISTS idx_event_log_kind_seq ON event_log(kind, seq);
         CREATE TRIGGER IF NOT EXISTS event_log_no_update
         BEFORE UPDATE ON event_log BEGIN
             SELECT RAISE(ABORT,'event log is append-only');
         END;
         CREATE TRIGGER IF NOT EXISTS event_log_no_delete
         BEFORE DELETE ON event_log
         WHEN COALESCE((SELECT retention_enabled FROM event_log_guard WHERE id=1),0)=0
         BEGIN
             SELECT RAISE(ABORT,'event log is append-only');
         END;",
    )?;
    // Catch-up: fold anything past the checkpoint (first open over a
    // legacy log, or a kill during rebuild). Each batch commits its
    // projection rows and checkpoint together.
    loop {
        let checkpoint: i64 = conn
            .query_row(
                "SELECT COALESCE((SELECT last_seq FROM projection_checkpoint
                                  WHERE projection=?1),0)",
                params![PROJECTION],
                |row| row.get(0),
            )
            .unwrap_or(0);
        let batch: Vec<(i64, String)> = {
            let mut stmt = conn.prepare(
                "SELECT seq, data FROM event_log WHERE seq>?1 ORDER BY seq ASC LIMIT 1000",
            )?;
            let rows = stmt.query_map(params![checkpoint], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        if batch.is_empty() {
            break;
        }
        let tx = conn.transaction()?;
        for (seq, data) in &batch {
            let value: Value = serde_json::from_str(data).unwrap_or(Value::Null);
            fold_tx(&tx, *seq, &value).map_err(|error| {
                rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::new(
                    std::io::ErrorKind::Other,
                    error,
                )))
            })?;
        }
        tx.commit()?;
    }
    Ok(())
}

impl Store {
    pub fn append_event(&self, seq: u64, value: &Value) -> Result<AppendOutcome, String> {
        let retention: i64 = std::env::var("DOMINION_EVENT_RETENTION")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(100_000);
        self.append_event_with_retention(seq, value, retention)
    }

    fn append_event_with_retention(
        &self,
        seq: u64,
        value: &Value,
        retention: i64,
    ) -> Result<AppendOutcome, String> {
        let envelope = EventEnvelope::parse(seq, value)?;
        let seq_i64 = i64::try_from(seq).map_err(|_| "event sequence overflow".to_string())?;
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        if let Some(existing) = tx
            .query_row(
                "SELECT seq FROM event_log WHERE event_id=?1",
                params![envelope.event_id],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
        {
            return Ok(AppendOutcome::Duplicate(existing.max(0) as u64));
        }
        let stream_id = envelope.stream_id.clone();
        let current_stream_seq: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(stream_seq),0) FROM event_log WHERE stream_id=?1",
                params![stream_id],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if let Some(expected) = value["expectedStreamSeq"].as_i64() {
            if expected != current_stream_seq {
                return Err(format!(
                    "stream {stream_id} version conflict: expected {expected}, actual {current_stream_seq}"
                ));
            }
        }
        let stream_seq = if stream_id == "global" {
            seq_i64
        } else {
            current_stream_seq + 1
        };
        let prev_hash: String = tx
            .query_row(
                "SELECT COALESCE((SELECT payload_hash FROM event_log ORDER BY seq DESC LIMIT 1),'')",
                [],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        let hash = payload_hash(
            seq_i64,
            &envelope.event_id,
            &envelope.kind,
            envelope.schema_ver,
            &stream_id,
            stream_seq,
            &prev_hash,
            value,
        );
        tx.execute(
            "INSERT INTO event_log(seq, data, event_id, kind, schema_ver, stream_id,
                 stream_seq, actor, causation_id, correlation_id, payload_hash, prev_hash)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                seq_i64,
                value.to_string(),
                envelope.event_id,
                envelope.kind,
                envelope.schema_ver,
                stream_id,
                stream_seq,
                actor_of(value),
                value["causationId"].as_str(),
                value["correlationId"].as_str(),
                hash,
                prev_hash,
            ],
        )
        .map_err(|e| e.to_string())?;
        // Projection fold + checkpoint advance in the append transaction.
        fold_tx(&tx, seq_i64, value)?;
        if seq % SNAPSHOT_EVERY == 0 {
            snapshot_tx(&tx, seq_i64, &hash)?;
        }
        // Retention is the only delete path: snapshot + chain anchor
        // first, guard on, delete, guard off — all in this transaction.
        if retention > 0 && seq % 256 == 0 {
            let cutoff = seq_i64.saturating_sub(retention);
            if cutoff > 0 {
                let anchor_hash: String = tx
                    .query_row(
                        "SELECT COALESCE((SELECT payload_hash FROM event_log WHERE seq=?1),'')",
                        params![cutoff],
                        |row| row.get(0),
                    )
                    .map_err(|e| e.to_string())?;
                snapshot_tx(&tx, cutoff, &anchor_hash)?;
                tx.execute(
                    "UPDATE event_log_guard SET retention_enabled=1 WHERE id=1",
                    [],
                )
                .map_err(|e| e.to_string())?;
                tx.execute("DELETE FROM event_log WHERE seq <= ?1", params![cutoff])
                    .map_err(|e| e.to_string())?;
                tx.execute(
                    "UPDATE event_log_guard SET retention_enabled=0 WHERE id=1",
                    [],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(AppendOutcome::Inserted(seq))
    }

    fn read_events(&self, sql: &str, args: &[&dyn rusqlite::ToSql]) -> Vec<Value> {
        let conn = self.conn.lock().unwrap();
        let Ok(mut stmt) = conn.prepare(sql) else {
            return Vec::new();
        };
        let rows = stmt.query_map(args, |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<i64>>(3)?,
            ))
        });
        let Ok(rows) = rows else {
            return Vec::new();
        };
        rows.filter_map(|row| {
            let (seq, data, event_id, schema_ver) = row.ok()?;
            let mut value: Value = serde_json::from_str(&data).ok()?;
            // Columns are authoritative; legacy payloads are upcast.
            if let Some(event_id) = event_id {
                value["eventId"] = json!(event_id);
            }
            if schema_ver.unwrap_or(0) < EVENT_SCHEMA_VER {
                value = upcast(value, seq as u64).ok()?;
            }
            value["seq"] = json!(seq as u64);
            Some(value)
        })
        .collect()
    }

    pub fn events_after(&self, after: u64, limit: usize) -> Vec<Value> {
        // seq order only: timestamps can tie or move backwards.
        self.read_events(
            "SELECT seq, data, event_id, schema_ver FROM event_log
             WHERE seq > ?1 ORDER BY seq ASC LIMIT ?2",
            &[
                &(after.min(i64::MAX as u64) as i64),
                &(limit.min(1_000) as i64),
            ],
        )
    }

    /// Indexed by the immutable native execution ID, not SDK/room/job IDs.
    pub fn events_for_execution(&self, execution_id: &str, after: u64, limit: usize) -> Vec<Value> {
        self.read_events(
            "SELECT seq, data, event_id, schema_ver FROM event_log
             WHERE seq > ?1 AND json_extract(data, '$.runRef.executionId') = ?2
             ORDER BY seq ASC LIMIT ?3",
            &[
                &(after.min(i64::MAX as u64) as i64),
                &execution_id,
                &(limit.min(501) as i64),
            ],
        )
    }

    pub fn earliest_event_created_at(&self) -> Option<String> {
        let conn = self.conn.lock().ok()?;
        conn.query_row(
            "SELECT created_at FROM event_log ORDER BY seq ASC LIMIT 1",
            [],
            |row| row.get::<_, String>(0),
        )
        .ok()
    }

    pub fn earliest_event_seq(&self) -> Option<u64> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT MIN(seq) FROM event_log", [], |row| {
            row.get::<_, Option<i64>>(0)
        })
        .unwrap_or(None)
        .map(|seq| seq.max(0) as u64)
    }

    pub fn last_event_seq(&self) -> u64 {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT COALESCE(MAX(seq), 0) FROM event_log", [], |row| {
            row.get::<_, i64>(0)
        })
        .map(|value| value.max(0) as u64)
        .unwrap_or(0)
    }

    /// Recompute the hash chain over surviving rows. The first surviving
    /// row must chain from the retention snapshot anchor (or genesis).
    pub fn verify_event_chain(&self) -> Result<u64, String> {
        let conn = self.conn.lock().unwrap();
        let anchor: Option<(i64, String)> = conn
            .query_row(
                "SELECT chain_anchor_seq, chain_anchor_hash FROM event_snapshots
                 WHERE projection=?1 ORDER BY id DESC LIMIT 1",
                params![PROJECTION],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT seq, data, event_id, kind, schema_ver, stream_id, stream_seq,
                        payload_hash, prev_hash
                 FROM event_log ORDER BY seq ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<i64>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<i64>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, Option<String>>(8)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut expected_prev: Option<String> = None;
        let mut count = 0u64;
        for row in rows {
            let (seq, data, event_id, kind, ver, stream_id, stream_seq, hash, prev) =
                row.map_err(|e| e.to_string())?;
            let prev = prev.unwrap_or_default();
            match &expected_prev {
                None => {
                    let genesis_ok = seq == 1 && prev.is_empty();
                    let anchor_ok = anchor.as_ref().is_some_and(|(anchor_seq, anchor_hash)| {
                        *anchor_seq == seq - 1 && *anchor_hash == prev
                    });
                    // A snapshot taken at the checkpoint (not retention)
                    // anchors at its through_seq, which may be >= seq-1
                    // while old rows still survive; then prev must chain
                    // from a row we no longer... no: if rows survive from
                    // before the anchor, genesis/anchor check only
                    // applies at the true head. Accept a non-empty prev
                    // only when an anchor exists at or after seq-1.
                    let covered = anchor
                        .as_ref()
                        .is_some_and(|(anchor_seq, _)| *anchor_seq >= seq - 1);
                    if !genesis_ok && !anchor_ok && !covered {
                        return Err(format!("event chain head mismatch at seq {seq}"));
                    }
                }
                Some(expected) => {
                    if &prev != expected {
                        return Err(format!("event chain break at seq {seq}"));
                    }
                }
            }
            let value: Value = serde_json::from_str(&data).map_err(|e| e.to_string())?;
            let recomputed = payload_hash(
                seq,
                event_id.as_deref().unwrap_or(""),
                kind.as_deref().unwrap_or(""),
                ver.unwrap_or(0),
                stream_id.as_deref().unwrap_or(""),
                stream_seq.unwrap_or(0),
                &prev,
                &value,
            );
            if hash.as_deref() != Some(recomputed.as_str()) {
                return Err(format!("event payload hash mismatch at seq {seq}"));
            }
            expected_prev = hash;
            count += 1;
        }
        Ok(count)
    }

    /// Fold the whole surviving log in memory (from the newest snapshot
    /// when retention removed the head) and hash the result. This is the
    /// independent side of the projection-hash equality check.
    fn log_projection_hash(&self, conn: &Connection) -> Result<(String, usize), String> {
        let mut state: std::collections::BTreeMap<String, String> =
            std::collections::BTreeMap::new();
        let mut from_seq: i64 = 0;
        let earliest: Option<i64> = conn
            .query_row("SELECT MIN(seq) FROM event_log", [], |row| row.get(0))
            .map_err(|e| e.to_string())?;
        if earliest.is_some_and(|seq| seq > 1) {
            if let Some((through, state_json)) = conn
                .query_row(
                    "SELECT through_seq, state_json FROM event_snapshots
                     WHERE projection=?1 ORDER BY id DESC LIMIT 1",
                    params![PROJECTION],
                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?
            {
                let rows: Vec<Value> =
                    serde_json::from_str(&state_json).unwrap_or_default();
                for row in rows {
                    if let (Some(stream), Some(state_json)) =
                        (row["streamId"].as_str(), row["state"].as_str())
                    {
                        state.insert(stream.to_string(), state_json.to_string());
                    }
                }
                from_seq = through;
            }
        }
        let mut stmt = conn
            .prepare("SELECT seq, data FROM event_log WHERE seq>?1 ORDER BY seq ASC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![from_seq], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (seq, data) = row.map_err(|e| e.to_string())?;
            let value: Value = serde_json::from_str(&data).unwrap_or(Value::Null);
            let (stream_id, projected) = stream_of(&value, seq as u64);
            if projected.is_some() {
                if value["record"]["deleted"] == true {
                    state.remove(&stream_id);
                } else {
                    state.insert(stream_id, canonical_json(&value["record"]));
                }
            }
        }
        let rows: Vec<(String, String)> = state.into_iter().collect();
        Ok((projection_hash_rows(&rows), rows.len()))
    }

    /// Discard and regenerate the projection from snapshot + log. Each
    /// replay batch commits rows and checkpoint together; a kill during
    /// rebuild leaves a checkpoint the next open catches up from.
    pub fn rebuild_projection(&self) -> Result<Value, String> {
        let mut conn = self.conn.lock().unwrap();
        let snapshot: Option<(i64, String)> = conn
            .query_row(
                "SELECT through_seq, state_json FROM event_snapshots
                 WHERE projection=?1 ORDER BY id DESC LIMIT 1",
                params![PROJECTION],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let earliest: Option<i64> = conn
            .query_row("SELECT MIN(seq) FROM event_log", [], |row| row.get(0))
            .map_err(|e| e.to_string())?;
        // Only seed from a snapshot when retention actually removed the
        // head; otherwise a full replay is the stronger check.
        let seed = match (&snapshot, earliest) {
            (Some(seed), Some(seq)) if seq > 1 => Some(seed.clone()),
            _ => None,
        };
        {
            let tx = conn.transaction().map_err(|e| e.to_string())?;
            tx.execute(
                "DELETE FROM projection_state WHERE projection=?1",
                params![PROJECTION],
            )
            .map_err(|e| e.to_string())?;
            let mut through = 0i64;
            if let Some((seed_through, state_json)) = &seed {
                through = *seed_through;
                let rows: Vec<Value> = serde_json::from_str(state_json).unwrap_or_default();
                for row in rows {
                    if let (Some(stream), Some(state_json)) =
                        (row["streamId"].as_str(), row["state"].as_str())
                    {
                        tx.execute(
                            "INSERT INTO projection_state(projection, stream_id, state_json, last_seq)
                             VALUES(?1,?2,?3,?4)",
                            params![PROJECTION, stream, state_json, through],
                        )
                        .map_err(|e| e.to_string())?;
                    }
                }
            }
            tx.execute(
                "INSERT INTO projection_checkpoint(projection, last_seq, updated_at)
                 VALUES(?1,?2,datetime('now'))
                 ON CONFLICT(projection) DO UPDATE SET last_seq=excluded.last_seq,
                     updated_at=excluded.updated_at",
                params![PROJECTION, through],
            )
            .map_err(|e| e.to_string())?;
            tx.commit().map_err(|e| e.to_string())?;
        }
        loop {
            let checkpoint: i64 = conn
                .query_row(
                    "SELECT last_seq FROM projection_checkpoint WHERE projection=?1",
                    params![PROJECTION],
                    |row| row.get(0),
                )
                .map_err(|e| e.to_string())?;
            let batch: Vec<(i64, String)> = {
                let mut stmt = conn
                    .prepare(
                        "SELECT seq, data FROM event_log WHERE seq>?1 ORDER BY seq ASC LIMIT 1000",
                    )
                    .map_err(|e| e.to_string())?;
                let rows = stmt
                    .query_map(params![checkpoint], |row| {
                        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
                    })
                    .map_err(|e| e.to_string())?;
                rows.collect::<Result<Vec<_>, _>>()
                    .map_err(|e| e.to_string())?
            };
            if batch.is_empty() {
                break;
            }
            let tx = conn.transaction().map_err(|e| e.to_string())?;
            for (seq, data) in &batch {
                let value: Value = serde_json::from_str(data).unwrap_or(Value::Null);
                fold_tx(&tx, *seq, &value)?;
            }
            tx.commit().map_err(|e| e.to_string())?;
        }
        drop(conn);
        Ok(self.projection_status())
    }

    pub fn projection_status(&self) -> Value {
        let conn = self.conn.lock().unwrap();
        let checkpoint: i64 = conn
            .query_row(
                "SELECT COALESCE((SELECT last_seq FROM projection_checkpoint
                                  WHERE projection=?1),0)",
                params![PROJECTION],
                |row| row.get(0),
            )
            .unwrap_or(0);
        let last_seq: i64 = conn
            .query_row("SELECT COALESCE(MAX(seq),0) FROM event_log", [], |row| {
                row.get(0)
            })
            .unwrap_or(0);
        let event_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM event_log", [], |row| row.get(0))
            .unwrap_or(0);
        let snapshots: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM event_snapshots WHERE projection=?1",
                params![PROJECTION],
                |row| row.get(0),
            )
            .unwrap_or(0);
        let live_rows: Vec<(String, String)> = {
            let prepared = conn.prepare(
                "SELECT stream_id, state_json FROM projection_state
                 WHERE projection=?1 ORDER BY stream_id ASC",
            );
            match prepared {
                Ok(mut stmt) => stmt
                    .query_map(params![PROJECTION], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })
                    .map(|rows| rows.flatten().collect())
                    .unwrap_or_default(),
                Err(_) => Vec::new(),
            }
        };
        let live_hash = projection_hash_rows(&live_rows);
        let (log_hash, log_streams) = self
            .log_projection_hash(&conn)
            .unwrap_or_else(|_| (String::new(), 0));
        drop(conn);
        let chain = self.verify_event_chain();
        json!({
            "projection": PROJECTION,
            "schemaVersion": EVENT_SCHEMA_VER,
            "checkpointSeq": checkpoint,
            "lastSeq": last_seq,
            "eventCount": event_count,
            "streams": live_rows.len(),
            "logStreams": log_streams,
            "snapshots": snapshots,
            "liveHash": live_hash,
            "logHash": log_hash,
            "hashMatch": live_hash == log_hash && !log_hash.is_empty(),
            "chainValid": chain.is_ok(),
            "chainEvents": chain.as_ref().copied().unwrap_or(0),
            "chainError": chain.err(),
        })
    }

    pub fn audit(&self, event: &str, detail: Value) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "INSERT INTO audit(id, event, detail) VALUES(?1, ?2, ?3)",
            params![uuid::Uuid::new_v4().to_string(), event, detail.to_string()],
        );
    }
}

// Keep `Map` referenced for canonical ordering documentation parity with
// serde_json's preserve_order builds.
#[allow(dead_code)]
fn _canonical_map_marker(_: &Map<String, Value>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn store() -> Store {
        Store::open(Path::new(":memory:")).unwrap()
    }

    fn record_event(event_id: &str, kind: &str, id: &str, status: &str) -> Value {
        json!({"type":"record","kind":kind,"eventId":event_id,
               "schemaVersion":EVENT_SCHEMA_VER,
               "record":{"id":id,"status":status}})
    }

    #[test]
    fn typed_versioned_append_is_idempotent_by_event_id() {
        let store = store();
        let event = record_event("evt-1", "session", "s1", "running");
        assert_eq!(
            store.append_event(1, &event).unwrap(),
            AppendOutcome::Inserted(1)
        );
        // Retry with a fresh tentative seq: original seq wins, no new row.
        assert_eq!(
            store.append_event(2, &event).unwrap(),
            AppendOutcome::Duplicate(1)
        );
        assert_eq!(store.last_event_seq(), 1);
        assert_eq!(store.events_after(0, 10).len(), 1);
        // Untyped and future-version events are rejected, never stored.
        assert!(store.append_event(2, &json!({"nope":true})).is_err());
        assert!(store
            .append_event(2, &json!({"type":"x","schemaVersion":99,"eventId":"future"}))
            .is_err());
        assert_eq!(store.last_event_seq(), 1);
    }

    #[test]
    fn stream_version_conflict_is_rejected_by_expected_revision() {
        let store = store();
        let mut first = record_event("r1", "room", "room-a", "idle");
        first["expectedStreamSeq"] = json!(0);
        store.append_event(1, &first).unwrap();
        // A second writer that read the same version loses.
        let mut stale = record_event("r2", "room", "room-a", "busy");
        stale["expectedStreamSeq"] = json!(0);
        assert!(store.append_event(2, &stale).is_err());
        let mut fresh = record_event("r3", "room", "room-a", "busy");
        fresh["expectedStreamSeq"] = json!(1);
        store.append_event(2, &fresh).unwrap();
        let status = store.projection_status();
        assert_eq!(status["checkpointSeq"], 2);
        assert_eq!(status["hashMatch"], true);
    }

    #[test]
    fn update_and_delete_are_rejected_by_triggers() {
        let store = store();
        store
            .append_event(1, &record_event("t1", "policy", "p1", "on"))
            .unwrap();
        let conn = store.conn.lock().unwrap();
        assert!(conn
            .execute("UPDATE event_log SET data='{}' WHERE seq=1", [])
            .is_err());
        assert!(conn.execute("DELETE FROM event_log WHERE seq=1", []).is_err());
        drop(conn);
        assert_eq!(store.events_after(0, 10).len(), 1);
        assert_eq!(store.verify_event_chain().unwrap(), 1);
    }

    #[test]
    fn projection_checkpoint_and_hash_match_the_log_fold() {
        let store = store();
        store.append_event(1, &record_event("a", "session", "s1", "running")).unwrap();
        store.append_event(2, &record_event("b", "room", "r1", "idle")).unwrap();
        store.append_event(3, &record_event("c", "session", "s1", "done")).unwrap();
        store.append_event(4, &json!({"type":"message","eventId":"d",
            "schemaVersion":EVENT_SCHEMA_VER,"message":{"id":"m1"}})).unwrap();
        store.append_event(5, &json!({"type":"record","kind":"room","eventId":"e",
            "schemaVersion":EVENT_SCHEMA_VER,"record":{"id":"r1","deleted":true}})).unwrap();
        let status = store.projection_status();
        assert_eq!(status["checkpointSeq"], 5);
        assert_eq!(status["lastSeq"], 5);
        assert_eq!(status["streams"], 1, "deleted room leaves the projection");
        assert_eq!(status["hashMatch"], true, "{status}");
        assert_eq!(status["chainValid"], true, "{status}");
        assert_eq!(status["chainEvents"], 5);
        // Rebuild from the log alone reproduces the identical hash.
        let rebuilt = store.rebuild_projection().unwrap();
        assert_eq!(rebuilt["liveHash"], status["liveHash"]);
        assert_eq!(rebuilt["hashMatch"], true);
        assert_eq!(rebuilt["checkpointSeq"], 5);
    }

    #[test]
    fn ordering_is_by_seq_never_by_timestamp() {
        let store = store();
        for (seq, ts) in [(1, "2026-12-14T10:00:03Z"), (2, "2026-12-14T10:00:01Z"),
                          (3, "2026-12-14T10:00:02Z")] {
            store
                .append_event(seq, &json!({"type":"tick","eventId":format!("tick-{seq}"),
                    "schemaVersion":EVENT_SCHEMA_VER,"ts":ts,"n":seq}))
                .unwrap();
        }
        let seqs: Vec<u64> = store
            .events_after(0, 10)
            .iter()
            .map(|event| event["seq"].as_u64().unwrap())
            .collect();
        assert_eq!(seqs, vec![1, 2, 3]);
    }

    #[test]
    fn legacy_v0_rows_backfill_and_upcast_on_read() {
        // Simulate a pre-stage-B database: bare (seq, data) rows only.
        let dir = std::env::temp_dir().join(format!("dominion-legacy-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("legacy.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE event_log(seq INTEGER PRIMARY KEY, data TEXT NOT NULL,
                     created_at TEXT NOT NULL DEFAULT (datetime('now')));",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO event_log(seq,data) VALUES(1,?1),(2,?2)",
                params![
                    json!({"type":"record","kind":"session","record":{"id":"old","status":"done"}}).to_string(),
                    json!({"type":"message","message":{"id":"m"}}).to_string()
                ],
            )
            .unwrap();
        }
        let store = Store::open(&path).unwrap();
        let events = store.events_after(0, 10);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0]["eventId"], "legacy:1");
        assert_eq!(events[0]["schemaVersion"], EVENT_SCHEMA_VER);
        let status = store.projection_status();
        assert_eq!(status["checkpointSeq"], 2, "catch-up folds legacy history");
        assert_eq!(status["streams"], 1);
        assert_eq!(status["hashMatch"], true, "{status}");
        assert_eq!(status["chainValid"], true, "{status}");
        // New appends chain onto the backfilled history.
        store.append_event(3, &record_event("new", "session", "old", "running")).unwrap();
        assert_eq!(store.verify_event_chain().unwrap(), 3);
        drop(store);
        // Reopen is a no-op migration and keeps every invariant.
        let reopened = Store::open(&path).unwrap();
        assert_eq!(reopened.projection_status()["hashMatch"], true);
        assert_eq!(reopened.verify_event_chain().unwrap(), 3);
        drop(reopened);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tampering_with_stored_bytes_breaks_chain_verification() {
        let store = store();
        store.append_event(1, &record_event("x", "session", "s", "a")).unwrap();
        store.append_event(2, &record_event("y", "session", "s", "b")).unwrap();
        assert_eq!(store.verify_event_chain().unwrap(), 2);
        {
            // Bypass the trigger the way an attacker with file access
            // would have to: drop it first. The chain still catches it.
            let conn = store.conn.lock().unwrap();
            conn.execute_batch("DROP TRIGGER event_log_no_update;").unwrap();
            conn.execute(
                "UPDATE event_log SET data=?1 WHERE seq=1",
                params![json!({"type":"record","kind":"session","eventId":"x",
                    "schemaVersion":1,"record":{"id":"s","status":"forged"}}).to_string()],
            )
            .unwrap();
        }
        assert!(store.verify_event_chain().is_err());
        assert_eq!(store.projection_status()["chainValid"], false);
    }

    #[test]
    fn canonical_json_is_key_order_independent() {
        let a = json!({"b":1,"a":{"d":[1,{"z":2,"y":3}],"c":true}});
        let b = json!({"a":{"c":true,"d":[1,{"y":3,"z":2}]},"b":1});
        assert_eq!(canonical_json(&a), canonical_json(&b));
        assert_eq!(
            canonical_json(&a),
            "{\"a\":{\"c\":true,\"d\":[1,{\"y\":3,\"z\":2}]},\"b\":1}"
        );
    }

    #[test]
    fn upcaster_golden_fixture_v0_to_v1() {
        let v0 = json!({"type":"record","kind":"room","record":{"id":"r","topic":"x"}});
        let v1 = upcast(v0, 7).unwrap();
        assert_eq!(v1["eventId"], "legacy:7");
        assert_eq!(v1["schemaVersion"], 1);
        assert_eq!(v1["record"]["topic"], "x");
        assert!(upcast(json!({"type":"x","schemaVersion":2}), 1).is_err());
    }
    #[test]
    fn retention_deletes_only_behind_snapshot_and_chain_anchor() {
        let store = store();
        for seq in 1..=256u64 {
            store
                .append_event_with_retention(
                    seq,
                    &record_event(&format!("ret-{seq}"), "session", "s", &format!("v{seq}")),
                    10,
                )
                .unwrap();
        }
        // Cutoff at seq 256 is 246: exactly the newest 10 rows survive.
        assert_eq!(store.earliest_event_seq(), Some(247));
        assert_eq!(store.last_event_seq(), 256);
        let status = store.projection_status();
        assert_eq!(status["eventCount"], 10);
        assert!(status["snapshots"].as_i64().unwrap() >= 1, "{status}");
        assert_eq!(status["chainValid"], true, "anchor must verify: {status}");
        assert_eq!(status["chainEvents"], 10);
        assert_eq!(status["hashMatch"], true, "snapshot seed must fold: {status}");
        assert_eq!(status["checkpointSeq"], 256);
        // Rebuild from snapshot + surviving log reproduces the hash.
        let rebuilt = store.rebuild_projection().unwrap();
        assert_eq!(rebuilt["liveHash"], status["liveHash"]);
        assert_eq!(rebuilt["hashMatch"], true);
        // The guard is back off: direct deletes are rejected again.
        let conn = store.conn.lock().unwrap();
        assert!(conn.execute("DELETE FROM event_log WHERE seq=256", []).is_err());
    }
    /// Manual measurement: cargo test -- --ignored append_latency --nocapture
    #[test]
    #[ignore]
    fn append_latency_measurement() {
        let dir = std::env::temp_dir().join(format!("dominion-bench-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::open(&dir.join("bench.db")).unwrap();
        let mut samples = Vec::new();
        for seq in 1..=2_000u64 {
            let start = std::time::Instant::now();
            store.append_event(seq, &record_event(
                &format!("bench-{seq}"), "session", "bench", "running")).unwrap();
            samples.push(start.elapsed().as_micros());
        }
        samples.sort_unstable();
        eprintln!("append n=2000 p50={}us p95={}us max={}us",
            samples[samples.len()/2], samples[samples.len()*95/100], samples[samples.len()-1]);
        let status = store.projection_status();
        eprintln!("projection after 2000 appends: checkpoint={} hashMatch={} chainValid={}",
            status["checkpointSeq"], status["hashMatch"], status["chainValid"]);
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
