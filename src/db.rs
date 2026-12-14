use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicU64, Ordering};
/// Every live or restored database incarnation receives its own in-process
/// cache epoch; two independent SQLite stores must never share recall scores.
static NEXT_CACHE_EPOCH:AtomicU64=AtomicU64::new(1);
fn fresh_cache_epoch()->u64{
    NEXT_CACHE_EPOCH.fetch_add(1,Ordering::Relaxed)
}

pub use events::{canonical_json, AppendOutcome, EVENT_SCHEMA_VER};
mod sdk_sources;
mod room_cursor;
mod room_events;
mod team_dag;
mod messages; mod tombstone; mod memory_erasure;
mod sessions;
mod backup;
/// Single schema version shared by open, restore and backup paths.
pub(super) const SCHEMA_VERSION: i64 = 1;
mod events;
mod secrets;
mod usage;
mod jobs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinalizeOutcome {
    Applied,
    AlreadyApplied,
    Conflict,
}

fn upsert_tx(
    tx: &rusqlite::Transaction<'_>,
    kind: &str,
    value: &Value,
) -> Result<(), String> {
    let id = value["id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or_else(|| format!("{kind} record has no id"))?;
    tx.execute(
        "INSERT INTO records(kind, id, data) VALUES(?1, ?2, ?3)
         ON CONFLICT(kind, id) DO UPDATE SET data=excluded.data, updated_at=datetime('now')",
        params![kind, id, value.to_string()],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

fn insert_memory_transition_tx(tx:&rusqlite::Transaction<'_>,event:&Value)->Result<(),String>{
    tx.execute("INSERT OR IGNORE INTO memory_transitions(id,partition_key,agent_id,memory_key,from_memory_id,to_memory_id,occurred_at,transition_kind,source_message_ids,evidence_quote,before_snapshot,after_snapshot) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",params![event["id"].as_str().ok_or("transition id missing")?,event["partitionKey"].as_str().unwrap_or("local"),event[crate::fields::identity::AGENT_ID].as_str().unwrap_or("default"),event["key"].as_str().ok_or("transition key missing")?,event["fromMemoryId"].as_str().ok_or("transition source missing")?,event["toMemoryId"].as_str().ok_or("transition target missing")?,event["occurredAt"].as_str().ok_or("transition time missing")?,event["kind"].as_str().unwrap_or("superseded"),event["sourceMessageIds"].to_string(),event["evidenceQuote"].as_str().unwrap_or(""),event["before"].to_string(),event["after"].to_string()]).map_err(|e|e.to_string())?;
    Ok(())
}

fn upsert_secret(conn: &Connection, name: &str, sealed: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "INSERT INTO secrets(name, value) VALUES(?1, ?2)
         ON CONFLICT(name) DO UPDATE SET value=excluded.value, updated_at=datetime('now')",
        params![name, sealed],
    )
}

/// Merges a computed improvement update into the record currently stored in
/// the finalization transaction. Observation counters are applied as deltas so
/// two attempts finishing concurrently cannot lose an increment.
fn merge_improvement_update(current: &Value, update: &Value) -> Value {
    let mut merged = current.clone();
    for counter in ["uses", "successes", "failures"] {
        let delta = update["__counterDelta"][counter].as_i64().unwrap_or(0);
        let base = current[counter].as_i64().unwrap_or(0);
        merged[counter] = json!(base.saturating_add(delta).max(0));
    }
    let mut applied = current["appliedExecutionIds"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    for id in update["appliedExecutionIds"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if !applied.contains(id) {
            applied.push(id.clone());
        }
    }
    if applied.len() > 200 {
        applied = applied.split_off(applied.len() - 200);
    }
    merged["appliedExecutionIds"] = json!(applied);
    if update.get("lastCompliance").is_some() {
        merged["lastCompliance"] = update["lastCompliance"].clone();
    }
    if update.get("lastObservedAt").is_some() {
        merged["lastObservedAt"] = update["lastObservedAt"].clone();
    }
    let rank = |status: &str| match status {
        "rolled_back" => 2,
        "validated" => 1,
        _ => 0,
    };
    let update_status = update["status"].as_str().unwrap_or("");
    let current_status = current["status"].as_str().unwrap_or("");
    if rank(update_status) > rank(current_status) {
        for field in [
            "status",
            "evidenceGrade",
            "validatedAt",
            "rolledBackAt",
            "reason",
        ] {
            if update.get(field).is_some() {
                merged[field] = update[field].clone();
            }
        }
    }
    merged
}

/// Durable store. Records are schemaless JSON documents grouped by `kind`,
/// which is exactly the contract the React client already speaks.
#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
    path: PathBuf,
    cache_epoch:Arc<AtomicU64>,
}

impl Store {
    /// Count records of any kind using the shared primary index, without
    /// materializing their JSON. This generic SDK helper must not depend on
    /// a removed optional feature module.
    pub fn count_kind(&self, kind: &str) -> usize {
        let Ok(conn) = self.conn.lock() else { return 0; };
        conn.query_row("SELECT COUNT(*) FROM records WHERE kind=?1", [kind],
            |row| row.get::<_, i64>(0))
            .map(|n| n.max(0) as usize).unwrap_or(0)
    }

    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        // Single schema version + downgrade guard + pre-migration copy.
        // An older binary must not silently open a newer database, and a
        // migration must not run without a snapshot to fall back to.
        let existed = path.is_file()
            && std::fs::metadata(path).map(|meta| meta.len() > 0).unwrap_or(false);
        let mut conn = Connection::open(path)?;
        let found_version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap_or(0);
        if found_version > SCHEMA_VERSION {
            return Err(rusqlite::Error::InvalidParameterName(format!(
                "database schema version {found_version} is newer than supported {SCHEMA_VERSION}; upgrade DOMINION instead of opening it with an older build"
            )));
        }
        if existed && found_version < SCHEMA_VERSION {
            let backup = path.with_extension("pre-migration.bak");
            // The copy is only a fallback if the WAL is fully checkpointed
            // into the main file first; a busy checkpoint would silently
            // drop committed WAL pages from the snapshot.
            let busy: i64 = conn
                .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))
                .map_err(|error| {
                    rusqlite::Error::InvalidParameterName(format!(
                        "pre-migration checkpoint failed: {error}"
                    ))
                })?;
            if busy != 0 {
                return Err(rusqlite::Error::InvalidParameterName(
                    "pre-migration checkpoint is busy; refusing to migrate without a complete snapshot".into(),
                ));
            }
            std::fs::copy(path, &backup).map_err(|error| {
                rusqlite::Error::InvalidParameterName(format!(
                    "pre-migration backup failed: {error}"
                ))
            })?;
        }
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             PRAGMA busy_timeout=5000;
             PRAGMA foreign_keys=ON;
             PRAGMA secure_delete=ON;
             CREATE TABLE IF NOT EXISTS records(
                 kind TEXT NOT NULL,
                 id TEXT NOT NULL,
                 data TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (datetime('now')),
                 updated_at TEXT NOT NULL DEFAULT (datetime('now')),
                 PRIMARY KEY(kind, id)
             );
             -- Atomic, monotonic revision for memory retrieval cache keys.
             -- Trigger-based invalidation also covers updates made through
             -- transactions, imports, corrections and journal recovery.
             CREATE TABLE IF NOT EXISTS memory_corpus_revisions(
                 kind TEXT PRIMARY KEY,
                 revision INTEGER NOT NULL DEFAULT 0
             );
             CREATE TRIGGER IF NOT EXISTS memory_corpus_insert
             AFTER INSERT ON records
             WHEN NEW.kind IN ('memory','memory_document_chunk')
             BEGIN
                 INSERT INTO memory_corpus_revisions(kind,revision)
                 VALUES(NEW.kind,1)
                 ON CONFLICT(kind) DO UPDATE SET revision=revision+1;
             END;
             CREATE TRIGGER IF NOT EXISTS memory_corpus_update
             AFTER UPDATE ON records
             WHEN NEW.kind IN ('memory','memory_document_chunk')
             BEGIN
                 INSERT INTO memory_corpus_revisions(kind,revision)
                 VALUES(NEW.kind,1)
                 ON CONFLICT(kind) DO UPDATE SET revision=revision+1;
             END;
             CREATE TRIGGER IF NOT EXISTS memory_corpus_delete
             AFTER DELETE ON records
             WHEN OLD.kind IN ('memory','memory_document_chunk')
             BEGIN
                 INSERT INTO memory_corpus_revisions(kind,revision)
                 VALUES(OLD.kind,1)
                 ON CONFLICT(kind) DO UPDATE SET revision=revision+1;
             END;
             -- Experience retrieval ignores use counters; do not invalidate
             -- shared candidate rankings on every read. Content and scope
             -- transitions increment this revision atomically in SQLite.
             CREATE TRIGGER IF NOT EXISTS experience_corpus_insert
             AFTER INSERT ON records WHEN NEW.kind='experience'
             BEGIN
                 INSERT INTO memory_corpus_revisions(kind,revision)
                 VALUES('experience',1)
                 ON CONFLICT(kind) DO UPDATE SET revision=revision+1;
             END;
             CREATE TRIGGER IF NOT EXISTS experience_corpus_update
             AFTER UPDATE ON records WHEN NEW.kind='experience' AND
                 json_remove(NEW.data,'$.uses','$.lastUsedAt','$.createdAt','$.updatedAt')
                 IS NOT
                 json_remove(OLD.data,'$.uses','$.lastUsedAt','$.createdAt','$.updatedAt')
             BEGIN
                 INSERT INTO memory_corpus_revisions(kind,revision)
                 VALUES('experience',1)
                 ON CONFLICT(kind) DO UPDATE SET revision=revision+1;
             END;
             CREATE TRIGGER IF NOT EXISTS experience_corpus_delete
             AFTER DELETE ON records WHEN OLD.kind='experience'
             BEGIN
                 INSERT INTO memory_corpus_revisions(kind,revision)
                 VALUES('experience',1)
                 ON CONFLICT(kind) DO UPDATE SET revision=revision+1;
             END;
             CREATE TABLE IF NOT EXISTS messages(
                 id TEXT PRIMARY KEY,
                 session_id TEXT NOT NULL,
                 role TEXT NOT NULL,
                 content TEXT NOT NULL DEFAULT '',
                 reasoning TEXT NOT NULL DEFAULT '',
                 agent_id TEXT,
                 tool_calls TEXT,
                 tool_call_id TEXT,
                 metadata TEXT NOT NULL DEFAULT '{}',
                 created_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id, created_at);
             -- Durable source-of-truth for conversations, independent of the
             -- active transcript window and its compaction/clear operations.
             CREATE TABLE IF NOT EXISTS message_archive(
                 id TEXT PRIMARY KEY,
                 session_id TEXT NOT NULL,
                 role TEXT NOT NULL,
                 payload TEXT NOT NULL,
                 sha256 TEXT NOT NULL,
                 created_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_message_archive_session
                 ON message_archive(session_id, created_at, id);
             -- Binary source artifacts share the database backup/restore
             -- boundary with their metadata; file ids are stable citations.
             CREATE TABLE IF NOT EXISTS attachment_blobs(
                 id TEXT PRIMARY KEY,
                 bytes BLOB NOT NULL,
                 sha256 TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             -- Immutable before/after evidence for every keyed memory revision.
             -- Source records remain queryable in `records`; this ledger makes
             -- each temporal transition independently auditable and replayable.
             CREATE TABLE IF NOT EXISTS memory_transitions(
                 id TEXT PRIMARY KEY,
                 partition_key TEXT NOT NULL,
                 agent_id TEXT NOT NULL,
                 memory_key TEXT NOT NULL,
                 from_memory_id TEXT NOT NULL,
                 to_memory_id TEXT NOT NULL,
                 occurred_at TEXT NOT NULL,
                 transition_kind TEXT NOT NULL,
                 source_message_ids TEXT NOT NULL,
                 evidence_quote TEXT NOT NULL,
                 before_snapshot TEXT NOT NULL,
                 after_snapshot TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_memory_transition_key_time
                 ON memory_transitions(partition_key,agent_id,memory_key,occurred_at);
             CREATE TRIGGER IF NOT EXISTS memory_transitions_no_update
             BEFORE UPDATE ON memory_transitions BEGIN
                 SELECT RAISE(ABORT,'memory transition ledger is append-only');
             END;
             CREATE TRIGGER IF NOT EXISTS memory_transitions_no_delete
             BEFORE DELETE ON memory_transitions BEGIN
                 SELECT RAISE(ABORT,'memory transition ledger is append-only');
             END;
             -- Append-only RoomEvent facts with room-local sequence. This
             -- is distinct from the global event_log SSE cursor.
             CREATE TABLE IF NOT EXISTS room_events(
                 room_id TEXT NOT NULL,
                 seq INTEGER NOT NULL,
                 event_id TEXT NOT NULL,
                 author TEXT NOT NULL,
                 reply_to TEXT,
                 origin_run TEXT,
                 kind TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (datetime('now')),
                 PRIMARY KEY(room_id,seq),
                 UNIQUE(room_id,event_id)
             );
             CREATE INDEX IF NOT EXISTS idx_room_event_delivery
                 ON room_events(room_id,seq);
             -- Per-room participant progress is independent of the shared
             -- transcript and cannot be inferred from model output.
             CREATE TABLE IF NOT EXISTS room_agent_read_cursors(
                 room_id TEXT NOT NULL,
                 session_id TEXT NOT NULL,
                 agent_id TEXT NOT NULL,
                 source_message_id TEXT NOT NULL,
                 reply_message_id TEXT NOT NULL,
                 source_rowid INTEGER NOT NULL,
                 reply_rowid INTEGER NOT NULL,
                 selected_message_ids TEXT NOT NULL DEFAULT '[]',
                 updated_at TEXT NOT NULL DEFAULT (datetime('now')),
                 PRIMARY KEY(room_id,session_id,agent_id)
             );
             CREATE INDEX IF NOT EXISTS idx_room_agent_cursor_session
                 ON room_agent_read_cursors(room_id,session_id,source_rowid);
             -- Structured, receipt-derived room collaboration. Not a chat copy.
             CREATE TABLE IF NOT EXISTS room_work_receipts(
                 message_id TEXT PRIMARY KEY,
                 room_id TEXT NOT NULL,
                 session_id TEXT NOT NULL,
                 source_message_id TEXT NOT NULL,
                 agent_id TEXT NOT NULL,
                 execution_id TEXT NOT NULL,
                 summary TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             CREATE INDEX IF NOT EXISTS idx_room_work_source
                 ON room_work_receipts(room_id,session_id,source_message_id,created_at DESC,message_id DESC);
             CREATE TABLE IF NOT EXISTS audit(
                 id TEXT PRIMARY KEY,
                 event TEXT NOT NULL,
                 detail TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             CREATE TABLE IF NOT EXISTS secrets(
                 name TEXT PRIMARY KEY,
                 value TEXT NOT NULL,
                 updated_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             CREATE TABLE IF NOT EXISTS event_log(
                 seq INTEGER PRIMARY KEY,
                 data TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             -- Run replay must not rescan the global journal for every active
             -- execution timeline. The sequence is the shared cursor.
             CREATE INDEX IF NOT EXISTS idx_run_event_cursor
                 ON event_log(json_extract(data,'$.runRef.executionId'), seq);
             CREATE TABLE IF NOT EXISTS adaptation_schema(
                 version INTEGER PRIMARY KEY,
                 applied_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS adaptation_finalizations(
                 attempt_id TEXT NOT NULL,
                 evaluation_revision TEXT NOT NULL,
                 payload_hash TEXT NOT NULL,
                 applied_at TEXT NOT NULL,
                 PRIMARY KEY(attempt_id, evaluation_revision)
             );
             CREATE TABLE IF NOT EXISTS adaptation_updates(
                 observation_id TEXT NOT NULL,
                 projection_version TEXT NOT NULL,
                 PRIMARY KEY(observation_id, projection_version)
             );
             CREATE INDEX IF NOT EXISTS idx_job_active_status
                 ON records(kind, json_extract(data,'$.status'), json_extract(data,'$.queuedAt'))
                 WHERE kind='job';
             -- A dashboard must not decode every completed job whenever a
             -- worker records progress. Attention outranks activity:
             -- a fresh failure, then work halted for a person, then
             -- active work, then history — otherwise thirty-two newer
             -- completions push the one row that needs the user out of
             -- the bounded page the tray and spoken status read.
             DROP INDEX IF EXISTS idx_job_dashboard_priority;
             CREATE INDEX IF NOT EXISTS idx_job_dashboard_priority_v2
                 ON records(
                    CASE WHEN json_extract(data,'$.status')='failed' THEN 0
                         WHEN json_extract(data,'$.status')
                         IN ('needs_review','interrupted','in_doubt',
                             'awaiting_approval') THEN 1
                         WHEN json_extract(data,'$.status')
                         IN ('queued','running','planning','reviewing',
                             'repairing') THEN 2
                         ELSE 3 END,
                    updated_at DESC, id DESC)
                 WHERE kind='job';
             CREATE INDEX IF NOT EXISTS idx_team_parent_jobs
                 ON records(json_extract(data,'$.input.parentSessionId'), updated_at DESC)
                 WHERE kind='job';
             CREATE INDEX IF NOT EXISTS idx_job_input_session
                 ON records(json_extract(data,'$.input.sessionId'), updated_at DESC)
                 WHERE kind='job';
             CREATE INDEX IF NOT EXISTS idx_team_owner_roots
                 ON records(json_extract(data,'$.input.sessionId'),
                            json_extract(data,'$.queuedAt') DESC)
                 WHERE kind='job' AND json_extract(data,'$.kind')='team';
             CREATE INDEX IF NOT EXISTS idx_records_kind_updated
                 ON records(kind, updated_at DESC);
             CREATE INDEX IF NOT EXISTS idx_operation_run
                 ON records(json_extract(data,'$.runId'))
                 WHERE kind='execution_operation';
             CREATE INDEX IF NOT EXISTS idx_algorithm_usage_execution
                 ON records(json_extract(data,'$.executionId'))
                 WHERE kind='algorithm_usage';
             CREATE INDEX IF NOT EXISTS idx_aux_model_call_execution
                 ON records(json_extract(data,'$.executionId'))
                 WHERE kind='aux_model_call';
             CREATE INDEX IF NOT EXISTS idx_algorithm_kind
                 ON records(json_extract(data,'$.kind'))
                 WHERE kind='algorithm';
             DROP INDEX IF EXISTS idx_improvement_active_scope;
             CREATE INDEX IF NOT EXISTS idx_improvement_active_v2
                 ON records(kind, updated_at DESC,
                            json_extract(data,'$.partitionKey'),
                            json_extract(data,'$.scope'),
                            json_extract(data,'$.agentId'))
                 WHERE kind='improvement'
                   AND json_extract(data,'$.status') IN ('adopted','validated')
                   AND json_extract(data,'$.kind') IN ('strategy','tool_policy');
             CREATE INDEX IF NOT EXISTS idx_execution_task
                 ON records(json_extract(data,'$.taskId'))
                 WHERE kind='execution';
             CREATE INDEX IF NOT EXISTS idx_execution_overview
                 ON records(
                    COALESCE(json_extract(data,'$.startedAt'),
                             json_extract(data,'$.createdAt'),'') DESC,
                    updated_at DESC, id DESC)
                 WHERE kind='execution';
             CREATE INDEX IF NOT EXISTS idx_approval_pending
                 ON records(kind, json_extract(data,'$.status'))
                 WHERE kind='approval';
             CREATE INDEX IF NOT EXISTS idx_approval_resume
                 ON records(json_extract(data,'$.sessionId'),
                            json_extract(data,'$.taskId'),
                            json_extract(data,'$.taskRevision'),
                            json_extract(data,'$.operationKey'))
                 WHERE kind='approval'
                   AND json_extract(data,'$.status')='approved'
                   AND json_extract(data,'$.orphaned')=1;
             CREATE INDEX IF NOT EXISTS idx_automation_enabled_due
                 ON records(kind, json_extract(data,'$.enabled'), json_extract(data,'$.nextAt'))
                 WHERE kind='automation';
             CREATE INDEX IF NOT EXISTS idx_running_execution
                 ON records(json_extract(data,'$.status'))
                 WHERE kind='execution';
             CREATE INDEX IF NOT EXISTS idx_active_execution_session
                 ON records(json_extract(data,'$.sessionId'))
                 WHERE kind='execution'
                   AND json_extract(data,'$.status')='running';
             CREATE INDEX IF NOT EXISTS idx_running_operation
                 ON records(json_extract(data,'$.status'))
                 WHERE kind='execution_operation';
             CREATE INDEX IF NOT EXISTS idx_running_external_agent
                 ON records(json_extract(data,'$.status'))
                 WHERE kind='external_agent_run';
             DROP INDEX IF EXISTS idx_remote_job_queued;
             CREATE INDEX IF NOT EXISTS idx_remote_job_fifo_v2
                 ON records(kind,created_at ASC,id ASC)
                 WHERE kind='remote_job' AND json_extract(data,'$.status')='queued';
             CREATE INDEX IF NOT EXISTS idx_remote_job_leased
                 ON records(id)
                 WHERE kind='remote_job' AND json_extract(data,'$.status')='leased';
             CREATE INDEX IF NOT EXISTS idx_sdk_execution_session
                 ON records(json_extract(data,'$.sessionId'),json_extract(data,'$.startedAt') DESC)
                 WHERE kind='execution';
             CREATE INDEX IF NOT EXISTS idx_sdk_run_session
                 ON records(json_extract(data,'$.sessionId'))
                 WHERE kind='sdk_run';
             CREATE INDEX IF NOT EXISTS idx_sdk_run_source
                 ON records(json_extract(data,'$.source.kind'),json_extract(data,'$.source.id'),created_at DESC)
                 WHERE kind='sdk_run';
             CREATE INDEX IF NOT EXISTS idx_sdk_extension_request_app
                 ON records(json_extract(data,'$.appId'),created_at DESC)
                 WHERE kind='sdk_extension_request';
             CREATE INDEX IF NOT EXISTS idx_sdk_plugin_run
                 ON records(json_extract(data,'$.sdkPluginId'),json_extract(data,'$.status'),created_at)
                 WHERE kind='sdk_run';
             CREATE INDEX IF NOT EXISTS idx_delegated_session_parent
                 ON records(json_extract(data,'$.parentSessionId'))
                 WHERE kind='session' AND json_extract(data,'$.delegated')=1;
             CREATE INDEX IF NOT EXISTS idx_sdk_native_frame_execution
                 ON records(json_extract(data,'$.parentExecutionId'))
                 WHERE kind='native_frame';
             CREATE INDEX IF NOT EXISTS idx_operation_session
                 ON records(json_extract(data,'$.sessionId'), updated_at DESC)
                 WHERE kind='execution_operation';
             CREATE INDEX IF NOT EXISTS idx_completed_operation_session_recent
                 ON records(json_extract(data,'$.sessionId'), updated_at DESC, id DESC)
                 WHERE kind='execution_operation'
                   AND json_extract(data,'$.status')='completed';
             CREATE INDEX IF NOT EXISTS idx_operation_resource
                 ON records(json_extract(data,'$.resourceKey'))
                 WHERE kind='execution_operation';
             CREATE INDEX IF NOT EXISTS idx_sdk_unknown_operations
                 ON records(json_extract(data,'$.runId'))
                 WHERE kind='execution_operation'
                   AND json_extract(data,'$.outcomeUnknown')=1;
             CREATE INDEX IF NOT EXISTS idx_sdk_pending_approval_session
                 ON records(json_extract(data,'$.sessionId'))
                 WHERE kind='approval' AND json_extract(data,'$.status')='pending';
             CREATE INDEX IF NOT EXISTS idx_records_kind_created
                 ON records(kind, created_at DESC);
",
        )?;
        // Older databases predate reasoning/tool columns.
        for (column, decl) in [
            ("reasoning", "TEXT NOT NULL DEFAULT ''"),
            ("agent_id", "TEXT"),
            ("tool_calls", "TEXT"),
            ("tool_call_id", "TEXT"),
            ("metadata", "TEXT NOT NULL DEFAULT '{}'"),
        ] {
            let _ = conn.execute(
                &format!("ALTER TABLE messages ADD COLUMN {column} {decl}"),
                [],
            );
        }
        conn.execute(
            "INSERT OR IGNORE INTO adaptation_schema(version, applied_at) VALUES(1, datetime('now'))",
            [],
        )?;
        // One-time, idempotent backfill. Checking the migration marker avoids
        // a full-history scan on every process startup.
        let archive_migrated: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM adaptation_schema WHERE version=2)", [],
            |row| row.get::<_, i64>(0),
        )? != 0;
        if !archive_migrated {
            let tx = conn.unchecked_transaction()?;
            let mut stmt = tx.prepare(
                "SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,created_at,metadata FROM messages",
            )?;
            let rows = stmt.query_map([], message_from_row)?;
            let mut existing = Vec::new();
            for row in rows { existing.push(row?); }
            drop(stmt);
            for message in existing { archive_message(&tx, &message)?; }
            tx.execute(
                "INSERT OR IGNORE INTO adaptation_schema(version, applied_at) VALUES(2, datetime('now'))",
                [],
            )?;
            tx.commit()?;
        }
        // Typed/versioned event log: additive columns, legacy backfill,
        // immutability triggers, projection catch-up (stage B).
        events::migrate_event_log(&mut conn)?;
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            path: path.to_path_buf(),
            cache_epoch:Arc::new(AtomicU64::new(fresh_cache_epoch())),
        })
    }

    pub fn all(&self, kind: &str) -> Vec<Value> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare(
            "SELECT data, id, created_at, updated_at FROM records WHERE kind=?1 ORDER BY updated_at DESC",
        ) {
            Ok(stmt) => stmt,
            Err(_) => return Vec::new(),
        };
        let rows = match stmt.query_map([kind], record_from_row) {
            Ok(rows) => rows,
            Err(_) => return Vec::new(),
        };
        rows.filter_map(|row| row.ok()).collect()
    }

    /// Error-preserving variant for the new learning/finalization paths.
    /// `all` remains for React-facing compatibility, but new paths must not
    /// interpret a database error as an empty collection.
    #[cfg(test)]
    pub fn try_all(&self, kind: &str) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().unwrap();
        let mut statement = conn
            .prepare(
                "SELECT data, id, created_at, updated_at FROM records WHERE kind=?1 ORDER BY updated_at DESC",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([kind], record_from_row)
            .map_err(|error| error.to_string())?;
        let mut records = Vec::new();
        for row in rows {
            records.push(row.map_err(|error| error.to_string())?);
        }
        Ok(records)
    }

    /// Fetch only the specific records attached to a completed execution.
    /// This preserves SQL errors instead of converting them into an empty
    /// result, and uses the existing (kind, id) primary key for each lookup.
    /// Historical improvement/operation archives are never materialized.
    pub fn try_records_by_ids(&self, kind: &str, ids: &[String]) -> Result<Vec<Value>, String> {
        if ids.is_empty() { return Ok(Vec::new()); }
        let conn = self.conn.lock().map_err(|error| error.to_string())?;
        let mut statement = conn.prepare(
            "SELECT data, id, created_at, updated_at FROM records WHERE kind=?1 AND id=?2",
        ).map_err(|error| error.to_string())?;
        let mut found = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for id in ids {
            if !seen.insert(id.as_str()) { continue; }
            if let Some(value) = statement
                .query_row(params![kind, id], record_from_row)
                .optional()
                .map_err(|error| error.to_string())?
            {
                found.push(value);
            }
        }
        Ok(found)
    }

    /// Newest execution facts, with deterministic same-second ordering.
    /// Uses idx_records_kind_updated rather than reading the complete archive.
    pub fn try_recent_records(&self, kind: &str, limit: usize) -> Result<Vec<Value>, String> {
        if limit == 0 { return Ok(Vec::new()); }
        let conn = self.conn.lock().map_err(|error| error.to_string())?;
        let mut statement = conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind=?1 ORDER BY updated_at DESC,rowid DESC LIMIT ?2",
        ).map_err(|error| error.to_string())?;
        let rows = statement.query_map(
            params![kind, limit.min(1_000) as i64], record_from_row
        ).map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
    }

    /// Select only relevant, live strategy/tool-policy records for this agent.
    /// Historic, rejected and unrelated agent revisions never reach the
    /// per-turn selection algorithm or consume prompt/context preparation.
    pub fn active_improvements_for_scope(
        &self, partition_key: &str, agent_id: Option<&str>,
    ) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().map_err(|error| error.to_string())?;
        let mut statement = conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='improvement'
               AND json_extract(data,'$.status') IN ('adopted','validated')
               AND json_extract(data,'$.kind') IN ('strategy','tool_policy')
               AND (
                 json_extract(data,'$.scope')='global'
                 OR (json_extract(data,'$.partitionKey')=?1
                     AND (json_extract(data,'$.scope')='shared'
                          OR json_extract(data,'$.agentId') IS ?2))
               )
             ORDER BY updated_at DESC,rowid DESC",
        ).map_err(|error| error.to_string())?;
        let rows = statement.query_map(
            params![partition_key, agent_id], record_from_row
        ).map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
    }

    pub fn count(&self, kind: &str) -> usize {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT COUNT(*) FROM records WHERE kind=?1",
            [kind],
            |row| row.get::<_, i64>(0),
        )
        .unwrap_or(0) as usize
    }

    pub fn get(&self, kind: &str, id: &str) -> Option<Value> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT data, id, created_at, updated_at FROM records WHERE kind=?1 AND id=?2",
            params![kind, id],
            record_from_row,
        )
        .optional()
        .ok()
        .flatten()
    }

    pub fn put(&self, kind: &str, value: &Value) -> Option<Value> {
        let object = value.as_object()?;
        let id = object
            .get("id")
            .and_then(|value| value.as_str())
            .map(str::to_string)
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let mut data = value.clone();
        data["id"] = json!(id);
        {
            let conn = self.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO records(kind, id, data) VALUES(?1, ?2, ?3)
                 ON CONFLICT(kind, id) DO UPDATE SET data=excluded.data, updated_at=datetime('now')",
                params![kind, id, data.to_string()],
            )
            .ok()?;
        }
        self.get(kind, &id)
    }

    /// Store a record that arrived from another device of the same account.
    /// Timestamps are preserved so two devices converge instead of rewriting
    /// every imported row as "now", and an older remote copy never replaces a
    /// newer local edit.
    pub fn put_synced_record(
        &self,
        kind: &str,
        value: &Value,
        created_at: &str,
        updated_at: &str,
    ) -> bool {
        let Some(id) = value.get("id").and_then(Value::as_str).filter(|id| !id.is_empty()) else {
            return false;
        };
        let mut data = value.clone();
        data["id"] = json!(id);
        let Ok(conn) = self.conn.lock() else { return false };
        conn.execute(
            "INSERT INTO records(kind,id,data,created_at,updated_at) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(kind,id) DO UPDATE SET data=excluded.data, updated_at=excluded.updated_at
             WHERE excluded.updated_at > records.updated_at",
            params![kind, id, data.to_string(), created_at, updated_at],
        )
        .map(|changed| changed > 0)
        .unwrap_or(false)
    }

    /// Messages from every session, newest first, for the account snapshot.
    pub fn sync_messages(&self, limit: usize) -> Vec<Value> {
        if limit == 0 {
            return Vec::new();
        }
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare(
            "SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,created_at,metadata FROM messages ORDER BY created_at DESC,rowid DESC LIMIT ?1",
        ) {
            Ok(stmt) => stmt,
            Err(_) => return Vec::new(),
        };
        let rows = match stmt.query_map([limit as i64], message_from_row) {
            Ok(rows) => rows,
            Err(_) => return Vec::new(),
        };
        rows.filter_map(|row| row.ok()).collect()
    }

    /// Append a message that arrived from another device. Messages are
    /// append-only, so an existing row is always kept as it is.
    pub fn put_synced_message(&self, message: &Value) -> bool {
        let (Some(id), Some(session_id), Some(role)) = (
            message["id"].as_str().filter(|id| !id.is_empty()),
            message["session_id"].as_str().filter(|id| !id.is_empty()),
            message["role"].as_str(),
        ) else {
            return false;
        };
        let calls = message
            .get("tool_calls")
            .filter(|value| !value.is_null())
            .map(Value::to_string);
        let metadata = message
            .get("metadata")
            .filter(|value| value.is_object())
            .cloned()
            .unwrap_or_else(|| json!({}));
        let Ok(conn) = self.conn.lock() else { return false };
        conn.execute(
            "INSERT OR IGNORE INTO messages(id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,metadata,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                id,
                session_id,
                role,
                message["content"].as_str().unwrap_or(""),
                message["reasoning"].as_str().unwrap_or(""),
                message["agent_id"].as_str(),
                calls,
                message["tool_call_id"].as_str(),
                metadata.to_string(),
                message["created_at"].as_str().unwrap_or(""),
            ],
        )
        .map(|changed| changed > 0)
        .unwrap_or(false)
    }

    pub fn save_channel(&self, value: &Value, secret: Option<(&str, &str)>) -> Option<Value> {
        let mut conn = self.conn.lock().ok()?;
        let tx = conn.transaction().ok()?;
        upsert_tx(&tx, "channel", value).ok()?;
        if let Some((name, sealed)) = secret {
            upsert_secret(&tx, name, sealed).ok()?;
        }
        let saved = tx.query_row(
            "SELECT data, id, created_at, updated_at FROM records WHERE kind='channel' AND id=?1",
            params![value["id"].as_str()?],
            record_from_row,
        ).ok()?;
        tx.commit().ok()?;
        Some(saved)
    }

    /// Reconcile an uncertain external effect exactly once. Both the SDK
    /// owner's status and the operation's unknown-effect bit are checked
    /// under the same SQLite transaction before any checkpoint is rewritten.
    pub fn reconcile_sdk_effect_once(
        &self,sdk_id:&str,expected_status:&str,operation_id:&str,run_id:&str,
        records:&[(String,Value)],
    )->Result<bool,String>{
        let mut conn=self.conn.lock().map_err(|error|error.to_string())?;
        let tx=conn.transaction().map_err(|error|error.to_string())?;
        let owner=tx.query_row(
            "SELECT json_extract(data,'$.status') FROM records
             WHERE kind='sdk_run' AND id=?1",
            [sdk_id],|row|row.get::<_,String>(0),
        ).optional().map_err(|error|error.to_string())?;
        if owner.as_deref()!=Some(expected_status){return Ok(false);}
        let unknown=tx.query_row(
            "SELECT 1 FROM records
             WHERE kind='execution_operation' AND id=?1
               AND json_extract(data,'$.runId')=?2
               AND json_extract(data,'$.outcomeUnknown')=1",
            params![operation_id,run_id],|row|row.get::<_,i64>(0),
        ).optional().map_err(|error|error.to_string())?;
        if unknown!=Some(1){return Ok(false);}
        for (kind,value) in records{upsert_tx(&tx,kind,value)?;}
        tx.commit().map_err(|error|error.to_string())?;
        Ok(true)
    }

    /// Writes several records in one SQLite transaction. Any failure rolls
    /// back all of them, which is required for experiment promotion.
    pub fn transaction(&self, records: &[(String, Value)]) -> Result<Vec<Value>, String> {
        let mut conn = self.conn.lock().map_err(|error| error.to_string())?;
        let tx = conn.transaction().map_err(|error| error.to_string())?;
        let mut saved = Vec::new();
        for (kind, value) in records {
            upsert_tx(&tx, kind, value)?;
            saved.push(value.clone());
        }
        tx.commit().map_err(|error| error.to_string())?;
        Ok(saved)
    }

    /// Atomically persist a new memory revision, supersede prior revisions,
    /// and append immutable before/after transition evidence.
    pub fn transition_memory(
        &self,
        saved: &Value,
        previous: &[Value],
        transitions: &[Value],
    ) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        upsert_tx(&tx, "memory", saved)?;
        for record in previous { upsert_tx(&tx, "memory", record)?; }
        for event in transitions {
            tx.execute(
                "INSERT OR IGNORE INTO memory_transitions
                 (id,partition_key,agent_id,memory_key,from_memory_id,to_memory_id,
                  occurred_at,transition_kind,source_message_ids,evidence_quote,
                  before_snapshot,after_snapshot)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                params![event["id"].as_str().ok_or("transition id missing")?,
                    event["partitionKey"].as_str().unwrap_or("local"),
                    event[crate::fields::identity::AGENT_ID].as_str().unwrap_or("default"),
                    event["key"].as_str().ok_or("transition key missing")?,
                    event["fromMemoryId"].as_str().ok_or("transition source missing")?,
                    event["toMemoryId"].as_str().ok_or("transition target missing")?,
                    event["occurredAt"].as_str().ok_or("transition time missing")?,
                    event["kind"].as_str().unwrap_or("superseded"),
                    event["sourceMessageIds"].to_string(),
                    event["evidenceQuote"].as_str().unwrap_or(""),
                    event["before"].to_string(), event["after"].to_string()],
            ).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    pub fn memory_transitions(&self, partition: &str, agent: &str, key: &str) -> Vec<Value> {
        let Ok(conn) = self.conn.lock() else { return Vec::new(); };
        let Ok(mut stmt) = conn.prepare(
            "SELECT id,from_memory_id,to_memory_id,occurred_at,transition_kind,
                    source_message_ids,evidence_quote,before_snapshot,after_snapshot
             FROM memory_transitions WHERE partition_key=?1 AND agent_id=?2 AND memory_key=?3
             ORDER BY occurred_at,id") else { return Vec::new(); };
        stmt.query_map(params![partition,agent,key], |row| {
            let sources: String = row.get(5)?;
            let before: String = row.get(7)?;
            let after: String = row.get(8)?;
            Ok(json!({"id":row.get::<_,String>(0)?,"fromMemoryId":row.get::<_,String>(1)?,
                "toMemoryId":row.get::<_,String>(2)?,"occurredAt":row.get::<_,String>(3)?,
                "kind":row.get::<_,String>(4)?,"sourceMessageIds":serde_json::from_str::<Value>(&sources).unwrap_or(json!([])),
                "evidenceQuote":row.get::<_,String>(6)?,"before":serde_json::from_str::<Value>(&before).unwrap_or(Value::Null),
                "after":serde_json::from_str::<Value>(&after).unwrap_or(Value::Null)}))
        }).map(|rows| rows.filter_map(Result::ok).collect()).unwrap_or_default()
    }

    /// Apply each execution's growth observation once, transactionally with
    /// its durable receipt. Concurrent normal finalizers and crash sweeps may
    /// see the same run; neither can increment the agent twice.
    pub fn mutate_agent_growth_once<F>(
        &self,agent_id:&str,execution_id:&str,initial:Value,mutate:F
    )->Result<(Value,bool),String>
    where F:FnOnce(&mut Value){
        if agent_id.is_empty()||execution_id.is_empty(){
            return Err("Agent growth requires exact agent and execution identity".into());
        }
        let mut conn=self.conn.lock().map_err(|error|error.to_string())?;
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|error|error.to_string())?;
        let receipt:Option<String>=tx.query_row(
            "SELECT data FROM records WHERE kind='agent_growth_receipt' AND id=?1",
            [execution_id],|row|row.get(0)
        ).optional().map_err(|error|error.to_string())?;
        let existing:Option<String>=tx.query_row(
            "SELECT data FROM records WHERE kind='agent_growth' AND id=?1",
            [agent_id],|row|row.get(0)
        ).optional().map_err(|error|error.to_string())?;
        let mut value=match existing{
            Some(raw)=>serde_json::from_str::<Value>(&raw)
                .map_err(|error|error.to_string())?,
            None=>initial,
        };
        if value["id"].as_str()!=Some(agent_id)||
            (value[crate::fields::identity::AGENT_ID]!=Value::Null
                && value[crate::fields::identity::AGENT_ID].as_str()!=Some(agent_id)){
            return Err("Agent growth identity mismatch".into());
        }
        if let Some(raw)=receipt{
            let previous:Value=serde_json::from_str(&raw)
                .map_err(|error|error.to_string())?;
            if previous[crate::fields::identity::AGENT_ID].as_str()!=Some(agent_id){
                return Err("Execution growth already belongs to another agent".into());
            }
            return Ok((value,false));
        }
        mutate(&mut value);
        upsert_tx(&tx,"agent_growth",&value)?;
        upsert_tx(&tx,"agent_growth_receipt",&json!({
            "id":execution_id,"agentId":agent_id,
            "sourceExecutionId":execution_id
        }))?;
        tx.commit().map_err(|error|error.to_string())?;
        Ok((value,true))
    }

    /// Read/modify one durable aggregate and optional new records under the
    /// same SQLite transaction. The callback must not re-enter this Store.
    pub fn mutate_record<F>(&self,kind:&str,id:&str,initial:Value,mutate:F)->Result<Value,String>
    where F:FnOnce(&mut Value)->Result<Vec<(String,Value)>,String> {
        let mut conn=self.conn.lock().map_err(|e|e.to_string())?;
        let tx=conn.transaction().map_err(|e|e.to_string())?;
        let raw:Option<String>=tx.query_row("SELECT data FROM records WHERE kind=?1 AND id=?2",
            params![kind,id],|row|row.get(0)).optional().map_err(|e|e.to_string())?;
        let mut value=match raw {Some(raw)=>serde_json::from_str(&raw).map_err(|e|e.to_string())?,None=>initial};
        if value["id"].as_str()!=Some(id){return Err("원자적 갱신 기록의 식별자가 다릅니다.".into());}
        let extra=mutate(&mut value)?;
        upsert_tx(&tx,kind,&value)?;
        for (kind,record) in extra {
            if kind=="memory_transition" { insert_memory_transition_tx(&tx,&record)?; }
            else { upsert_tx(&tx,&kind,&record)?; }
        }
        tx.commit().map_err(|e|e.to_string())?;
        Ok(value)
    }

    /// Transaction that only commits when the current record still has the
    /// expected status value. Returns false on a CAS miss.
    pub fn transaction_if_status(
        &self,
        kind: &str,
        id: &str,
        expected: &str,
        records: &[(String, Value)],
    ) -> Result<bool, String> {
        let mut conn = self.conn.lock().map_err(|error| error.to_string())?;
        let tx = conn.transaction().map_err(|error| error.to_string())?;
        let current: Option<String> = tx
            .query_row(
                "SELECT data FROM records WHERE kind=?1 AND id=?2",
                params![kind, id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        let status = current
            .and_then(|data| serde_json::from_str::<Value>(&data).ok())
            .and_then(|value| value["status"].as_str().map(str::to_string));
        if status.as_deref() != Some(expected) {
            return Ok(false);
        }
        for (record_kind, value) in records {
            upsert_tx(&tx, record_kind, value)?;
        }
        tx.commit().map_err(|error| error.to_string())?;
        Ok(true)
    }

    /// Durable idempotency key. Unlike `put`, this never overwrites a record.
    pub fn put_if_absent(&self, kind: &str, value: &Value) -> Option<Value> {
        let id = value.get("id")?.as_str().filter(|id| !id.is_empty())?;
        let conn = self.conn.lock().unwrap();
        let changed = conn
            .execute(
                "INSERT OR IGNORE INTO records(kind, id, data) VALUES(?1, ?2, ?3)",
                params![kind, id, value.to_string()],
            )
            .ok()?;
        if changed != 1 {
            return None;
        }
        conn.query_row(
            "SELECT data, id, created_at, updated_at FROM records WHERE kind=?1 AND id=?2",
            params![kind, id],
            record_from_row,
        )
        .ok()
    }

    /// Atomically creates the root episode when absent, inserts the execution
    /// and appends the attempt link. A crash cannot leave an execution
    /// detached from its task, and retrying the same attempt is idempotent.
    pub fn create_attempt(
        &self,
        root: &Value,
        execution: &Value,
        attempt: &Value,
    ) -> Option<Value> {
        let root_id = root["id"].as_str()?.to_string();
        let execution_id = execution["id"].as_str()?.to_string();
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().ok()?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT data FROM records WHERE kind='task_episode' AND id=?1",
                [&root_id],
                |row| row.get(0),
            )
            .optional()
            .ok()?;
        let mut episode = match existing {
            Some(text) => serde_json::from_str(&text).ok()?,
            None => {
                upsert_tx(&tx, "task_episode", root).ok()?;
                root.clone()
            }
        };
        upsert_tx(&tx, "execution", execution).ok()?;
        let attempts = episode["attempts"].as_array_mut()?;
        if !attempts
            .iter()
            .any(|item| item[crate::fields::identity::EXECUTION_ID].as_str() == Some(execution_id.as_str()))
        {
            attempts.push(attempt.clone());
        }
        upsert_tx(&tx, "task_episode", &episode).ok()?;
        tx.commit().ok()?;
        drop(conn);
        self.get(crate::kinds::execution::EXECUTION, &execution_id)
    }

    /// Compare-and-patch under the connection lock, used to claim queued work.
    pub fn patch_if(
        &self,
        kind: &str,
        id: &str,
        field: &str,
        expected: &Value,
        patch: &Value,
    ) -> Option<Value> {
        let conn = self.conn.lock().unwrap();
        let mut record = conn
            .query_row(
                "SELECT data, id, created_at, updated_at FROM records WHERE kind=?1 AND id=?2",
                params![kind, id],
                record_from_row,
            )
            .ok()?;
        // Reject stale lifecycle writes after a concurrent terminal update.
        // This check and the phase CAS share the same connection lock.
        if kind == "execution" && field == "phase"
            && matches!(record["status"].as_str(), Some("completed" | "failed" | "cancelled" | "interrupted"))
        {
            return None;
        }
        if record.get(field).unwrap_or(&Value::Null) != expected {
            return None;
        }
        for (key, value) in patch.as_object()? {
            if key != "id" {
                record[key] = value.clone();
            }
        }
        conn.execute(
            "UPDATE records SET data=?3, updated_at=datetime('now') WHERE kind=?1 AND id=?2",
            params![kind, id, record.to_string()],
        )
        .ok()?;
        Some(record)
    }

    pub fn patch_records(&self, kind: &str, ids: &[String], patch: &Value) -> Option<Vec<Value>> {
        let patch = patch.as_object()?;
        let mut conn = self.conn.lock().unwrap();
        let transaction = conn.transaction().ok()?;
        let mut records = Vec::new();
        for id in ids {
            let mut record = transaction
                .query_row(
                    "SELECT data,id,created_at,updated_at FROM records WHERE kind=?1 AND id=?2",
                    params![kind, id],
                    record_from_row,
                )
                .ok()?;
            for (key, value) in patch {
                if key != "id" {
                    record[key] = value.clone();
                }
            }
            transaction
                .execute(
                    "UPDATE records SET data=?3,updated_at=datetime('now') WHERE kind=?1 AND id=?2",
                    params![kind, id, record.to_string()],
                )
                .ok()?;
            records.push(record);
        }
        transaction.commit().ok()?;
        Some(records)
    }

    /// Increment evidence counters under the same lock as their read. Parallel
    /// workers must not lose updates through separate get/put operations.
    pub fn increment_counters(&self, kind: &str, id: &str, fields: &[&str]) -> Option<Value> {
        let conn = self.conn.lock().unwrap();
        let mut record = conn
            .query_row(
                "SELECT data,id,created_at,updated_at FROM records WHERE kind=?1 AND id=?2",
                params![kind, id],
                record_from_row,
            )
            .optional()
            .ok()?
            .unwrap_or_else(|| json!({"id":id}));
        for field in fields {
            record[*field] = json!(record[*field].as_u64().unwrap_or(0).saturating_add(1));
        }
        record["updatedAt"] = json!(chrono::Utc::now().to_rfc3339());
        conn.execute("INSERT INTO records(kind,id,data) VALUES(?1,?2,?3) ON CONFLICT(kind,id) DO UPDATE SET data=excluded.data,updated_at=datetime('now')",params![kind,id,record.to_string()]).ok()?;
        conn.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind=?1 AND id=?2",
            params![kind, id],
            record_from_row,
        )
        .ok()
    }

    /// Atomically writes the terminal execution, improvement updates,
    /// observations and finalization marker. Duplicate identical payloads are
    /// AlreadyApplied; a different payload for the same attempt is a Conflict.
    pub fn finalize_once(
        &self,
        execution: &Value,
        marker: &Value,
        improvements: &[Value],
        observations: &[Value],
    ) -> Result<FinalizeOutcome, String> {
        let execution_id = execution["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or("finalization execution id is missing")?;
        let marker_id = marker["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or("finalization marker id is missing")?;
        let payload_hash = marker["payloadHash"]
            .as_str()
            .ok_or("finalization payload hash is missing")?;
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(|error| error.to_string())?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT data FROM records WHERE kind='execution_finalization' AND id=?1",
                [marker_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        if let Some(existing) = existing {
            let value: Value = serde_json::from_str(&existing)
                .map_err(|error| format!("broken finalization marker: {error}"))?;
            if value["payloadHash"].as_str() != Some(payload_hash) {
                return Ok(FinalizeOutcome::Conflict);
            }
            if value["statsApplied"].as_bool() == Some(true) {
                return Ok(FinalizeOutcome::AlreadyApplied);
            }
        }
        // Owner cancellation or crash recovery can race while finalization
        // collects tool evidence. Holding the same SQLite write transaction
        // makes the terminal-state check atomic with outcome and learning.
        let live:Option<String>=tx.query_row(
            "SELECT data FROM records WHERE kind='execution' AND id=?1",
            [execution_id],|row|row.get(0)
        ).optional().map_err(|error|error.to_string())?;
        if let Some(raw)=live {
            let current:Value=serde_json::from_str(&raw)
                .map_err(|error|format!("corrupt execution before finalization: {error}"))?;
            if matches!(current["status"].as_str(),
                Some("completed"|"failed"|"cancelled"|"interrupted"|"budget_exceeded")) {
                return Ok(FinalizeOutcome::Conflict);
            }
        }
        upsert_tx(&tx, "execution", execution)?;
        for improvement in improvements {
            let id = improvement["id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or("improvement id is missing")?;
            let existing: Option<String> = tx
                .query_row(
                    "SELECT data FROM records WHERE kind='improvement' AND id=?1",
                    [id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|error| error.to_string())?;
            let mut record = match existing {
                Some(text) => {
                    let current: Value = serde_json::from_str(&text)
                        .map_err(|error| format!("broken improvement record: {error}"))?;
                    merge_improvement_update(&current, improvement)
                }
                None => improvement.clone(),
            };
            record["id"] = json!(id);
            if let Some(object) = record.as_object_mut() {
                object.remove("__counterDelta");
            }
            upsert_tx(&tx, "improvement", &record)?;
        }
        for observation in observations {
            upsert_tx(&tx, "strategy_observation", observation)?;
        }
        let mut applied_marker = marker.clone();
        applied_marker["statsApplied"] = json!(true);
        applied_marker["appliedAt"] = json!(chrono::Utc::now().to_rfc3339());
        upsert_tx(&tx, "execution_finalization", &applied_marker)?;
        tx.execute(
            "INSERT OR IGNORE INTO adaptation_finalizations(attempt_id, evaluation_revision, payload_hash, applied_at)
             VALUES(?1, ?2, ?3, datetime('now'))",
            params![execution_id, "evaluator:finalize-semantic-v1", payload_hash],
        )
        .map_err(|error| error.to_string())?;
        tx.commit().map_err(|error| error.to_string())?;
        Ok(FinalizeOutcome::Applied)
    }

    pub fn remove(&self, kind: &str, id: &str) -> bool {
        // Memory deletion is body erasure (record + ledger snapshots),
        // never a bare row delete that leaves the text in the ledger.
        let deleted = if kind == "memory" {
            self.erase_memory(id)
        } else {
            self.remove_without_tombstone(kind, id)
        };
        if deleted { self.record_tombstone(kind, id); }
        deleted
    }

    pub fn remove_without_tombstone(&self, kind: &str, id: &str) -> bool {
        self.conn.lock().unwrap().execute("DELETE FROM records WHERE kind=?1 AND id=?2", params![kind, id])
            .map(|changed| changed > 0).unwrap_or(false) }


}

fn insert_message(conn: &Connection, message: &Value) -> Option<String> {
    let id = message
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let session_id = message.get("session_id")?.as_str()?;
    let role = message.get("role")?.as_str()?;
    let calls = message
        .get("tool_calls")
        .filter(|value| !value.is_null())
        .map(Value::to_string);
    let metadata = message
        .get("metadata")
        .filter(|value| value.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    conn.execute("INSERT INTO messages(id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,metadata) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",params![
        id,session_id,role,message["content"].as_str().unwrap_or(""),message["reasoning"].as_str().unwrap_or(""),message["agent_id"].as_str(),calls,message["tool_call_id"].as_str(),metadata.to_string()
    ]).ok()?;
    // Only actual owner messages in a room-bound transcript create a root
    // room event. This runs in the caller's message/job SQLite transaction.
    if role=="user"&&metadata["authorKind"]=="owner" {
        let room=conn.query_row(
            "SELECT json_extract(data,'$.roomId') FROM records
             WHERE kind='session' AND id=?1",
            [session_id],|row|row.get::<_,Option<String>>(0)
        ).optional().ok()?.flatten();
        if let Some(room_id)=room {
            room_events::insert_room_event(
                conn,&room_id,session_id,&id,"owner_message"
            ).ok()?;
        }
    }
    // Archive in the same transaction as the active message and any dispatch
    // record, so partial writes cannot become durable evidence.
    archive_message(conn, &query_message(conn, &id)?).ok()?;
    Some(id)
}

fn archive_message(conn: &Connection, message: &Value) -> rusqlite::Result<()> {
    let id = message["id"].as_str().ok_or(rusqlite::Error::InvalidQuery)?;
    let session_id = message["session_id"].as_str().ok_or(rusqlite::Error::InvalidQuery)?;
    let role = message["role"].as_str().ok_or(rusqlite::Error::InvalidQuery)?;
    let created_at = message["created_at"].as_str().unwrap_or("");
    let payload = message.to_string();
    let digest = format!("{:x}", Sha256::digest(payload.as_bytes()));
    conn.execute(
        "INSERT OR IGNORE INTO message_archive(id,session_id,role,payload,sha256,created_at)
         VALUES(?1,?2,?3,?4,?5,?6)",
        params![id, session_id, role, payload, digest, created_at],
    )?;
    Ok(())
}

fn query_message(conn: &Connection, id: &str) -> Option<Value> {
    conn.query_row("SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,created_at,metadata FROM messages WHERE id=?1",[id],message_from_row).ok()
}

fn message_from_row(row: &Row<'_>) -> rusqlite::Result<Value> {
    let calls: Option<String> = row.get(6)?;
    let metadata: String = row.get(9)?;
    Ok(
        json!({"id":row.get::<_,String>(0)?,"session_id":row.get::<_,String>(1)?,"role":row.get::<_,String>(2)?,"content":row.get::<_,String>(3)?,"reasoning":row.get::<_,String>(4)?,"agent_id":row.get::<_,Option<String>>(5)?,"tool_calls":calls.and_then(|value|serde_json::from_str::<Value>(&value).ok()),"tool_call_id":row.get::<_,Option<String>>(7)?,"created_at":row.get::<_,String>(8)?,"metadata":serde_json::from_str::<Value>(&metadata).unwrap_or_else(|_|json!({}))}),
    )
}

fn record_from_row(row: &Row<'_>) -> rusqlite::Result<Value> {
    let data: String = row.get(0)?;
    let id: String = row.get(1)?;
    let created_at: String = row.get(2)?;
    let updated_at: String = row.get(3)?;
    let mut value: Value = serde_json::from_str(&data).unwrap_or_else(|_| json!({}));
    if let Value::Object(ref mut map) = value {
        map.insert("id".into(), json!(id));
        map.insert("createdAt".into(), json!(created_at));
        map.insert("updatedAt".into(), json!(updated_at));
    }
    Ok(value)
}

#[cfg(test)]
#[path = "db/db_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "db/db_tests2.rs"]
mod tests2;
#[cfg(test)]
#[path = "db/db_tests3.rs"]
mod tests3;