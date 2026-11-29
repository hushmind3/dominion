use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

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
}

/// Room dashboard data selected on the SQLite side rather than scanning every
/// historical job, execution, operation and approval on each refresh.
pub struct RoomStatusRecords {
    pub room_jobs: Vec<Value>,
    pub room_queue_depth: usize,
    pub room_running_job: Option<Value>,
    pub executions: Vec<Value>,
    pub learning_jobs: Vec<Value>,
    pub operations: Vec<Value>,
    pub approvals: Vec<Value>,
}

fn select_records(
    conn: &Connection,
    sql: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<Vec<Value>, String> {
    let mut statement = conn.prepare(sql).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(args, record_from_row)
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
}

// Remote compute leases and receipts share the same Store and SQLite transaction boundary.
mod remote_tasks;
mod provider_connections;
mod room_admission;
mod conditional_patch;
pub use conditional_patch::ConditionalPatch;
pub use room_admission::{RoomReceipt, RoomAdmissionError};
pub use provider_connections::{ProviderSecretChange, ProviderWriteError};

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            if path.exists(){std::fs::set_permissions(path,std::fs::Permissions::from_mode(0o600))
                .map_err(|error|rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;}
        }
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA busy_timeout=5000;
             PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS records(
                 kind TEXT NOT NULL,
                 id TEXT NOT NULL,
                 data TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (datetime('now')),
                 updated_at TEXT NOT NULL DEFAULT (datetime('now')),
                 PRIMARY KEY(kind, id)
             );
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
             CREATE TABLE IF NOT EXISTS message_archive(
                 id TEXT PRIMARY KEY,session_id TEXT NOT NULL,role TEXT NOT NULL,
                 payload TEXT NOT NULL,sha256 TEXT NOT NULL,
                 archived_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             CREATE INDEX IF NOT EXISTS idx_message_archive_session
                 ON message_archive(session_id,archived_at);
             CREATE TABLE IF NOT EXISTS attachment_blobs(
                 id TEXT PRIMARY KEY,data BLOB NOT NULL,sha256 TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             CREATE TABLE IF NOT EXISTS memory_transitions(
                 id TEXT PRIMARY KEY,partition_key TEXT NOT NULL,agent_id TEXT NOT NULL,
                 memory_key TEXT NOT NULL,from_memory_id TEXT NOT NULL,to_memory_id TEXT NOT NULL,
                 occurred_at TEXT NOT NULL,transition_kind TEXT NOT NULL,source_message_ids TEXT NOT NULL,
                 evidence_quote TEXT NOT NULL,before_snapshot TEXT NOT NULL,after_snapshot TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_memory_transition_key_time
                 ON memory_transitions(partition_key,agent_id,memory_key,occurred_at);
             CREATE TRIGGER IF NOT EXISTS memory_transitions_no_update BEFORE UPDATE ON memory_transitions BEGIN
                 SELECT RAISE(ABORT,'memory transition ledger is append-only'); END;
             CREATE TRIGGER IF NOT EXISTS memory_transitions_no_delete BEFORE DELETE ON memory_transitions BEGIN
                 SELECT RAISE(ABORT,'memory transition ledger is append-only'); END;
             -- An ordered RoomEvent is committed by the same SQLite INSERT
             -- that creates its source message, including owner and agents.
             CREATE TABLE IF NOT EXISTS room_events(
                 session_id TEXT NOT NULL,
                 seq INTEGER NOT NULL,
                 event_id TEXT NOT NULL UNIQUE,
                 author TEXT NOT NULL,
                 reply_to TEXT,
                 origin_run TEXT,
                 kind TEXT NOT NULL,
                 PRIMARY KEY(session_id,seq)
             );
             CREATE TRIGGER IF NOT EXISTS room_events_message_commit
             AFTER INSERT ON messages WHEN NEW.session_id LIKE 'room:%'
             BEGIN
                 INSERT INTO room_events(session_id,seq,event_id,author,reply_to,origin_run,kind)
                 VALUES(
                     NEW.session_id,
                     (SELECT COALESCE(MAX(seq),0)+1 FROM room_events
                      WHERE session_id=NEW.session_id),
                     NEW.id,COALESCE(NULLIF(NEW.agent_id,''),'owner'),
                     json_extract(NEW.metadata,'$.replyToMessageId'),
                     COALESCE(json_extract(NEW.metadata,'$.executionId'),
                              json_extract(NEW.metadata,'$.jobId')),
                     CASE WHEN NEW.role='user' THEN 'owner_message'
                          WHEN NEW.role='assistant' THEN 'agent_message'
                          ELSE 'message' END
                 );
             END;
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
             -- The durable sequence cannot be inferred from a process-local
             -- counter, especially after retention or process restart.
             CREATE TABLE IF NOT EXISTS event_clock(
                 id INTEGER PRIMARY KEY CHECK(id=1),
                 last_seq INTEGER NOT NULL CHECK(last_seq>=0)
             );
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
             CREATE INDEX IF NOT EXISTS idx_records_kind_updated
                 ON records(kind, updated_at DESC);
             -- Only current work is scanned by workers; historical job JSON
             -- cannot grow the polling cost.
             CREATE INDEX IF NOT EXISTS idx_job_active_status
                 ON records(kind, json_extract(data,'$.status'), json_extract(data,'$.queuedAt'))
                 WHERE kind='job';
             CREATE INDEX IF NOT EXISTS idx_learning_job_history
                 ON records(updated_at DESC,id DESC)
                 WHERE kind='job' AND json_extract(data,'$.kind')='learn';
             CREATE INDEX IF NOT EXISTS idx_learning_job_failed
                 ON records(updated_at DESC,id DESC)
                 WHERE kind='job' AND json_extract(data,'$.kind')='learn'
                   AND json_extract(data,'$.status')='failed';
             CREATE INDEX IF NOT EXISTS idx_learning_draft_skill_history
                 ON records(updated_at DESC,id DESC)
                 WHERE kind='skill' AND json_extract(data,'$.source')='learn'
                   AND json_extract(data,'$.enabled')=0
                   AND json_extract(data,'$.status')='draft';
             CREATE INDEX IF NOT EXISTS idx_operation_run
                 ON records(json_extract(data,'$.runId'))
                 WHERE kind='execution_operation';
             CREATE INDEX IF NOT EXISTS idx_operation_session
                 ON records(json_extract(data,'$.sessionId'))
                 WHERE kind='execution_operation';
             -- Startup recovery touches only unresolved effects and running
             -- receipts, not an ever-growing historical operation ledger.
             CREATE INDEX IF NOT EXISTS idx_operation_recovery_unknown
                 ON records(kind,json_extract(data,'$.sessionId'),json_extract(data,'$.runId'))
                 WHERE kind='execution_operation'
                   AND json_extract(data,'$.outcomeUnknown')=1;
             CREATE INDEX IF NOT EXISTS idx_operation_recovery_running
                 ON records(kind,json_extract(data,'$.status'))
                 WHERE kind='execution_operation'
                   AND json_extract(data,'$.status')='running';
             -- Owner dashboards must not deserialize all historical jobs
             -- every time they show the latest few runs.
             CREATE INDEX IF NOT EXISTS idx_native_panel_job_history
               ON records(json_extract(data,'$.queuedAt') DESC,id DESC)
               WHERE kind='job' AND json_extract(data,'$.kind')='prompt'
                 AND json_extract(data,'$.input.clientSurface')='native_agent_panel'
                 AND COALESCE(json_extract(data,'$.input.harnessCompat'),0)<>1;
             CREATE INDEX IF NOT EXISTS idx_sdk_compat_job_history
               ON records(updated_at DESC,id DESC)
               WHERE kind='job' AND json_extract(data,'$.kind')='prompt'
                 AND json_extract(data,'$.input.clientSurface')='native_agent_panel'
                 AND json_extract(data,'$.input.harnessCompat')=1;
             CREATE INDEX IF NOT EXISTS idx_sdk_archive_history
               ON records(updated_at DESC,id DESC) WHERE kind='sdk_run';
             CREATE INDEX IF NOT EXISTS idx_team_job_history
               ON records(json_extract(data,'$.queuedAt') DESC,id DESC)
               WHERE kind='job' AND json_extract(data,'$.kind')='team';
             CREATE INDEX IF NOT EXISTS idx_remote_task_history
               ON records(json_extract(data,'$.queuedAt') DESC,id DESC)
               WHERE kind='remote_task';
             CREATE INDEX IF NOT EXISTS idx_unresolved_approvals
               ON records(json_extract(data,'$.status'),updated_at DESC)
               WHERE kind='approval'
                 AND json_extract(data,'$.status') IN ('pending','interrupted');
             CREATE INDEX IF NOT EXISTS idx_approval_reuse_lineage
               ON records(json_extract(data,'$.sessionId'),json_extract(data,'$.taskId'),
                   json_extract(data,'$.taskRevision'),json_extract(data,'$.operationKey'),
                   json_extract(data,'$.tool'),json_extract(data,'$.argsDigest'),updated_at DESC,id DESC)
               WHERE kind='approval' AND json_extract(data,'$.status')='approved'
                 AND json_type(data,'$.orphaned')='true'
                 AND json_type(data,'$.consumed') IS NOT 'true';
             CREATE INDEX IF NOT EXISTS idx_native_approval_pending_run
                 ON records(json_extract(data,'$.runId'),json_extract(data,'$.sessionId'))
                 WHERE kind='approval' AND json_extract(data,'$.status')='pending';
             CREATE INDEX IF NOT EXISTS idx_execution_task
                 ON records(json_extract(data,'$.taskId'))
                 WHERE kind='execution';
             -- Indexed execution timeline and live-only operator views.
             CREATE INDEX IF NOT EXISTS idx_execution_page
                 ON records(COALESCE(json_extract(data,'$.startedAt'),created_at) DESC,
                     updated_at DESC,id DESC)
                 WHERE kind='execution';
             CREATE INDEX IF NOT EXISTS idx_execution_active_status
                 ON records(json_extract(data,'$.status'),updated_at DESC,id DESC)
                 WHERE kind='execution';
             CREATE INDEX IF NOT EXISTS idx_execution_session_running
                 ON records(json_extract(data,'$.sessionId'))
                 WHERE kind='execution' AND json_extract(data,'$.status')='running';
             CREATE INDEX IF NOT EXISTS idx_task_episode_page
                 ON records(json_extract(data,'$.createdAt') DESC,id DESC)
                 WHERE kind='task_episode';
             CREATE INDEX IF NOT EXISTS idx_native_job_route_completed
                 ON records(json_extract(data,'$.nativeRoute.binding'))
                 WHERE kind='job' AND json_extract(data,'$.status')='completed';
             -- Indexed executable policy lookup, not full history/stat scans.
             CREATE INDEX IF NOT EXISTS idx_algorithm_kind_lookup
                 ON records(json_extract(data,'$.kind'),id)
                 WHERE kind='algorithm';
             -- Memory recall starts from the active conversation's scope.
             -- Keep partition and agent candidates indexed so each prompt
             -- does not deserialize the owner's entire memory history.
             CREATE INDEX IF NOT EXISTS idx_memory_partition_scope
                 ON records(json_extract(data,'$.partitionKey'),json_extract(data,'$.scope'))
                 WHERE kind='memory';
             CREATE INDEX IF NOT EXISTS idx_memory_agent_scope
                 ON records(json_extract(data,'$.agentId'),json_extract(data,'$.scope'))
                 WHERE kind='memory';
             CREATE INDEX IF NOT EXISTS idx_remote_active_lease
                 ON records(json_extract(data,'$.leaseExpiresAtMs'))
                 WHERE kind='remote_task'
                   AND json_extract(data,'$.status')='running';
             -- Room status polls must use the owner room/session, not load all
             -- task, execution, approval and operation history into memory.
             CREATE INDEX IF NOT EXISTS idx_room_status_jobs
                 ON records(json_extract(data,'$.input.roomId'),updated_at DESC)
                 WHERE kind='job' AND json_extract(data,'$.kind')='room';
             CREATE INDEX IF NOT EXISTS idx_room_status_jobs_queued
                 ON records(json_extract(data,'$.input.roomId'),json_extract(data,'$.queuedAt') DESC,id DESC)
                 WHERE kind='job' AND json_extract(data,'$.kind')='room';
             CREATE INDEX IF NOT EXISTS idx_room_queued_jobs
                 ON records(json_extract(data,'$.input.roomId'))
                 WHERE kind='job' AND json_extract(data,'$.kind')='room'
                   AND json_extract(data,'$.status')='queued';
             CREATE INDEX IF NOT EXISTS idx_room_running_jobs
                 ON records(json_extract(data,'$.input.roomId'),json_extract(data,'$.queuedAt') DESC,id DESC)
                 WHERE kind='job' AND json_extract(data,'$.kind')='room'
                   AND json_extract(data,'$.status')='running';
             CREATE INDEX IF NOT EXISTS idx_room_status_learning
                 ON records(json_extract(data,'$.input.sessionId'),updated_at DESC)
                 WHERE kind='job' AND json_extract(data,'$.kind')='learn';
             CREATE INDEX IF NOT EXISTS idx_room_status_executions
                 ON records(json_extract(data,'$.sessionId'),updated_at DESC)
                 WHERE kind='execution';
             CREATE INDEX IF NOT EXISTS idx_room_status_approvals
                 ON records(json_extract(data,'$.sessionId'),updated_at DESC)
                 WHERE kind='approval';",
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
        // Backfill pre-trigger transcripts once. The new trigger covers every
        // later writer without a process-local room counter.
        conn.execute_batch(
            "INSERT OR IGNORE INTO room_events(
                 session_id,seq,event_id,author,reply_to,origin_run,kind)
             SELECT session_id,
                    ROW_NUMBER() OVER (PARTITION BY session_id ORDER BY rowid),
                    id,COALESCE(NULLIF(agent_id,''),'owner'),
                    json_extract(metadata,'$.replyToMessageId'),
                    COALESCE(json_extract(metadata,'$.executionId'),
                             json_extract(metadata,'$.jobId')),
                    CASE WHEN role='user' THEN 'owner_message'
                         WHEN role='assistant' THEN 'agent_message'
                         ELSE 'message' END
             FROM messages WHERE session_id LIKE 'room:%';"
        )?;
        conn.execute(
            "INSERT OR IGNORE INTO adaptation_schema(version, applied_at) VALUES(1, datetime('now'))",
            [],
        )?;
        let store=Self {
            conn: Arc::new(Mutex::new(conn)),
            path: path.to_path_buf(),
        };
        store.backfill_message_archive()?;
        Ok(store)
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

    /// Return only memory rows that could be visible in this retrieval scope.
    /// The caller still applies the authoritative provenance and lifecycle
    /// checks; this SQL predicate only avoids loading unrelated partitions.
    pub fn memory_retrieval_candidates(
        &self, partition_key: &str, session_id: &str, agent_id: Option<&str>,
    ) -> Vec<Value> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='memory' AND (
                 json_extract(data,'$.scope')='global'
                 OR json_extract(data,'$.partitionKey')=?1
                 OR json_extract(data,'$.partitionKey') IS NULL
                 OR (?2 IS NOT NULL AND json_extract(data,'$.agentId')=?2
                     AND json_extract(data,'$.scope')='agent')
                 OR (?2 IS NOT NULL AND json_extract(data,'$.scope')=?2)
             )
             ORDER BY updated_at DESC",
        ) {
            Ok(stmt) => stmt,
            Err(_) => return Vec::new(),
        };
        let rows = match stmt.query_map(
            params![partition_key, agent_id], record_from_row,
        ) {
            Ok(rows) => rows,
            Err(_) => return Vec::new(),
        };
        // Legacy learned memories are session-local and do not carry a
        // partition. Keep them only for their source session on local recall.
        rows.filter_map(|row| row.ok())
            .filter(|record| {
                record["partitionKey"].is_string()
                    || record["source"].as_str().is_none_or(|source| {
                        !matches!(source, "learn" | "agent")
                    })
                    || (partition_key == "local"
                        && record["sessionId"].as_str() == Some(session_id))
            })
            .collect()
    }

    /// Build the Room status snapshot with bounded, indexed ownership lookups.
    /// Legacy effects lacking sessionId are included via the latest 30 run IDs.
    /// Every query preserves the previous updated_at ordering and display limit.
    pub fn room_status_records(
        &self,
        room_id: &str,
        session_id: &str,
    ) -> Result<RoomStatusRecords, String> {
        let conn = self.conn.lock().map_err(|error| error.to_string())?;
        let room_jobs = select_records(&conn,
            "SELECT data,id,created_at,updated_at FROM records
             INDEXED BY idx_room_status_jobs_queued
             WHERE kind='job' AND json_extract(data,'$.kind')='room'
               AND json_extract(data,'$.input.roomId')=?1
             ORDER BY json_extract(data,'$.queuedAt') DESC,id DESC LIMIT 30",
            &[&room_id])?;
        let room_queue_depth=conn.query_row(
            "SELECT COUNT(*) FROM records INDEXED BY idx_room_queued_jobs
             WHERE kind='job' AND json_extract(data,'$.kind')='room'
               AND json_extract(data,'$.input.roomId')=?1
               AND json_extract(data,'$.status')='queued'",
            [&room_id],|row|row.get::<_,i64>(0)).map_err(|e|e.to_string())?.max(0) as usize;
        let room_running_job=select_records(&conn,
            "SELECT data,id,created_at,updated_at FROM records
             INDEXED BY idx_room_running_jobs
             WHERE kind='job' AND json_extract(data,'$.kind')='room'
               AND json_extract(data,'$.input.roomId')=?1
               AND json_extract(data,'$.status')='running'
             ORDER BY json_extract(data,'$.queuedAt') DESC,id DESC LIMIT 1",
            &[&room_id])?.into_iter().next();
        let executions = select_records(&conn,
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='execution' AND json_extract(data,'$.sessionId')=?1
             ORDER BY updated_at DESC LIMIT 30",
            &[&session_id])?;
        let learning_jobs = select_records(&conn,
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='job' AND json_extract(data,'$.kind')='learn'
               AND json_extract(data,'$.input.sessionId')=?1
             ORDER BY updated_at DESC LIMIT 20",
            &[&session_id])?;
        let operations = select_records(&conn,
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='execution_operation'
               AND (json_extract(data,'$.sessionId')=?1
                    OR json_extract(data,'$.runId') IN (
                        SELECT id FROM records
                        WHERE kind='execution' AND json_extract(data,'$.sessionId')=?1
                        ORDER BY updated_at DESC LIMIT 30))
             ORDER BY updated_at DESC LIMIT 60",
            &[&session_id])?;
        let approvals = select_records(&conn,
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='approval' AND json_extract(data,'$.sessionId')=?1
             ORDER BY updated_at DESC LIMIT 20",
            &[&session_id])?;
        Ok(RoomStatusRecords {
            room_jobs, room_queue_depth, room_running_job,
            executions, learning_jobs, operations, approvals
        })
    }

    /// SQL-side limit and stable ordering: a panel does not load old
    /// unrelated prompt, learning, Room or compatibility jobs into RAM.
    pub fn recent_native_panel_jobs(&self,limit:usize)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             INDEXED BY idx_native_panel_job_history
             WHERE kind='job' AND json_extract(data,'$.kind')='prompt'
               AND json_extract(data,'$.input.clientSurface')='native_agent_panel'
               AND COALESCE(json_extract(data,'$.input.harnessCompat'),0)<>1
             ORDER BY json_extract(data,'$.queuedAt') DESC,id DESC LIMIT ?1"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([i64::try_from(limit).unwrap_or(i64::MAX)],
            record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Atomically consume one extension grant and persist its native prompt job
    /// together with the idempotency receipt. A retry never charges twice.
    pub fn claim_extension_job(&self,grant_id:&str,generation:&str,key:&str,
        fingerprint:&str,job:&Value)->Result<(Value,bool),String>{
        let mut conn=self.conn.lock().map_err(|e|e.to_string())?;
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(|e|e.to_string())?;
        let raw:Option<String>=tx.query_row("SELECT data FROM records WHERE kind='sdk_extension_grant' AND id=?1",[grant_id],|r|r.get(0)).optional().map_err(|e|e.to_string())?;
        let mut grant:Value=serde_json::from_str(&raw.ok_or("grant_revoked")?).map_err(|e|e.to_string())?;
        if grant["generation"].as_str()!=Some(generation){return Err("grant_revoked".into())}
        let prior:Option<String>=tx.query_row("SELECT data FROM records WHERE kind='sdk_extension_job_claim' AND id=?1",[key],|r|r.get(0)).optional().map_err(|e|e.to_string())?;
        if let Some(raw)=prior{
            let claim:Value=serde_json::from_str(&raw).map_err(|e|e.to_string())?;
            if claim["fingerprint"]!=fingerprint||claim["generation"]!=generation{return Err("retry_conflict".into())}
            let id=claim["jobId"].as_str().ok_or("invalid_claim")?;
            let raw:Option<String>=tx.query_row("SELECT data FROM records WHERE kind='job' AND id=?1",[id],|r|r.get(0)).optional().map_err(|e|e.to_string())?;
            let saved:Value=serde_json::from_str(&raw.ok_or("job_missing")?).map_err(|e|e.to_string())?;
            return Ok((saved,false))
        }
        let remaining=grant["remainingRuns"].as_u64().unwrap_or(0);
        if remaining==0{return Err("quota_exhausted".into())}
        let app=job.pointer("/input/sdkExtension/id").and_then(Value::as_str).ok_or("missing_extension_id")?;
        let job_id=job["id"].as_str().ok_or("missing_job_id")?;
        grant["remainingRuns"]=json!(remaining-1);
        upsert_tx(&tx,"sdk_extension_grant",&grant)?;
        upsert_tx(&tx,"sdk_extension_job_claim",&json!({"id":key,"extensionId":app,"generation":generation,"fingerprint":fingerprint,"jobId":job_id}))?;
        upsert_tx(&tx,"job",job)?;
        tx.commit().map_err(|e|e.to_string())?;
        Ok((job.clone(),true))
    }

    pub fn sdk_extension_job_history(&self,app_id:&str,limit:usize)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare("SELECT data,id,created_at,updated_at FROM records WHERE kind='job' AND json_extract(data,'$.input.sdkExtension.id')=?1 ORDER BY created_at DESC LIMIT ?2").map_err(|e|e.to_string())?;
        let rows=stmt.query_map(params![app_id,limit.clamp(1,100) as i64],record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    pub fn extension_requests(&self,app_id:&str,limit:usize)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare("SELECT data,id,created_at,updated_at FROM records WHERE kind='sdk_extension_request' AND json_extract(data,'$.appId')=?1 ORDER BY created_at DESC LIMIT ?2").map_err(|e|e.to_string())?;
        let rows=stmt.query_map(params![app_id,limit.clamp(1,200) as i64],record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// The compatibility SDK view only displays the latest 30 rows. Keep the
    /// history bound in SQLite so old jobs are never materialized per request.
    pub fn recent_compat_sdk_jobs(&self,limit:usize)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             INDEXED BY idx_sdk_compat_job_history
             WHERE kind='job' AND json_extract(data,'$.kind')='prompt'
               AND json_extract(data,'$.input.clientSurface')='native_agent_panel'
               AND json_extract(data,'$.input.harnessCompat')=1
             ORDER BY updated_at DESC,id DESC LIMIT ?1"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([i64::try_from(limit).unwrap_or(i64::MAX)],record_from_row)
            .map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Bounded newest-first read for archive collections that have no JSON
    /// predicate. The kind remains a bound SQL parameter, never query text.
    pub fn recent_records(&self,kind:&str,limit:usize)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind=?1 ORDER BY updated_at DESC,id DESC LIMIT ?2"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map(rusqlite::params![kind,i64::try_from(limit).unwrap_or(i64::MAX)],
            record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// SQL-side aggregation for the memory overview avoids deserializing the
    /// entire memory table just to render four category counters.
    pub fn memory_overview_groups(&self)->Result<Vec<(String,String,usize)>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT 'type',CASE WHEN json_type(data,'$.type')='text'
                    THEN json_extract(data,'$.type') ELSE 'fact' END,COUNT(*)
             FROM records WHERE kind='memory' GROUP BY 2
             UNION ALL
             SELECT 'source',CASE WHEN json_type(data,'$.source')='text'
                    THEN json_extract(data,'$.source') ELSE 'owner' END,COUNT(*)
             FROM records WHERE kind='memory' GROUP BY 2
             UNION ALL
             SELECT 'status',CASE WHEN json_type(data,'$.status')='text'
                    THEN json_extract(data,'$.status') ELSE 'active' END,COUNT(*)
             FROM records WHERE kind='memory' GROUP BY 2
             UNION ALL
             SELECT 'scope',CASE WHEN json_type(data,'$.scope')='text'
                    THEN json_extract(data,'$.scope') ELSE 'shared' END,COUNT(*)
             FROM records WHERE kind='memory' GROUP BY 2"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([],|row|Ok((
            row.get::<_,String>(0)?,row.get::<_,String>(1)?,
            row.get::<_,i64>(2)?.max(0) as usize,
        ))).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    pub fn recent_learning_jobs(&self,limit:usize)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             INDEXED BY idx_learning_job_history
             WHERE kind='job' AND json_extract(data,'$.kind')='learn'
             ORDER BY updated_at DESC,id DESC LIMIT ?1"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([i64::try_from(limit).unwrap_or(i64::MAX)],record_from_row)
            .map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// The five-second worker reconciliation sweep only needs failed learning
    /// jobs; completed prompts and unrelated job histories stay in SQLite.
    pub fn failed_learning_jobs(&self)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             INDEXED BY idx_learning_job_failed
             WHERE kind='job' AND json_extract(data,'$.kind')='learn'
               AND json_extract(data,'$.status')='failed'
             ORDER BY updated_at DESC,id DESC"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([],record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    pub fn recent_learning_draft_skills(&self,limit:usize)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             INDEXED BY idx_learning_draft_skill_history
             WHERE kind='skill' AND json_extract(data,'$.source')='learn'
               AND json_extract(data,'$.enabled')=0 AND json_extract(data,'$.status')='draft'
             ORDER BY updated_at DESC,id DESC LIMIT ?1"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([i64::try_from(limit).unwrap_or(i64::MAX)],record_from_row)
            .map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    pub fn recent_team_jobs(&self,limit:usize)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             INDEXED BY idx_team_job_history
             WHERE kind='job' AND json_extract(data,'$.kind')='team'
             ORDER BY json_extract(data,'$.queuedAt') DESC,id DESC LIMIT ?1"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([i64::try_from(limit).unwrap_or(i64::MAX)],
            record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    pub fn recent_remote_tasks(&self,limit:usize)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             INDEXED BY idx_remote_task_history WHERE kind='remote_task'
             ORDER BY json_extract(data,'$.queuedAt') DESC,id DESC LIMIT ?1"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([i64::try_from(limit).unwrap_or(i64::MAX)],
            record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    pub fn unresolved_approvals(&self)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             INDEXED BY idx_unresolved_approvals
             WHERE kind='approval'
               AND json_extract(data,'$.status') IN ('pending','interrupted')
             ORDER BY updated_at DESC,id DESC"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([],record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    pub fn has_unresolved_approval_for_run(&self,run_id:&str)->Result<bool,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM records INDEXED BY idx_unresolved_approvals
             WHERE kind='approval'
               AND json_extract(data,'$.status') IN ('pending','interrupted')
               AND json_extract(data,'$.runId')=?1)",
            [run_id],|row|row.get::<_,bool>(0),
        ).map_err(|e|e.to_string())
    }

    /// Find only approval decisions whose lineage exactly matches the retry,
    /// joined to the interrupted original execution. The caller still runs
    /// its pure reuse-window check over these candidates.
    pub fn reusable_approval_context(
        &self,session_id:&str,task_id:&str,task_revision:&str,
        operation_key:&str,tool:&str,args_digest:&str,
    )->Result<Vec<(Value,Value)>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT a.data,a.id,a.created_at,a.updated_at,
                    e.data,e.id,e.created_at,e.updated_at
             FROM records AS a INDEXED BY idx_approval_reuse_lineage
             JOIN records AS e ON e.kind='execution'
               AND e.id=json_extract(a.data,'$.runId')
             WHERE a.kind='approval'
               AND json_extract(a.data,'$.sessionId')=?1
               AND json_extract(a.data,'$.taskId')=?2
               AND json_extract(a.data,'$.taskRevision')=?3
               AND json_extract(a.data,'$.operationKey')=?4
               AND json_extract(a.data,'$.tool')=?5
               AND json_extract(a.data,'$.argsDigest')=?6
               AND json_extract(a.data,'$.status')='approved'
               AND json_type(a.data,'$.orphaned')='true'
               AND json_type(a.data,'$.consumed') IS NOT 'true'
               AND json_extract(e.data,'$.taskId')=?2
               AND json_extract(e.data,'$.status')='interrupted'
             ORDER BY a.updated_at DESC,a.id DESC"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map(rusqlite::params![session_id,task_id,task_revision,
            operation_key,tool,args_digest],|row|{
            let approval=record_from_row(row)?;
            let data:String=row.get(4)?;
            let id:String=row.get(5)?;
            let created_at:String=row.get(6)?;
            let updated_at:String=row.get(7)?;
            let mut execution:Value=serde_json::from_str(&data).unwrap_or_else(|_|json!({}));
            if let Value::Object(ref mut fields)=execution {
                fields.insert("id".into(),json!(id));
                fields.insert("createdAt".into(),json!(created_at));
                fields.insert("updatedAt".into(),json!(updated_at));
            }
            Ok((approval,execution))
        }).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Indexed look-up of one executable kernel domain.
    /// The full historical counters are retained for diagnostics, not for
    /// automatic UCB-like exploration.
    pub fn algorithms_for_kind(&self, kind: &str) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().map_err(|error| error.to_string())?;
        let mut stmt = conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records INDEXED BY idx_algorithm_kind_lookup
             WHERE kind='algorithm' AND json_extract(data,'$.kind')=?1 ORDER BY id"
        ).map_err(|error| error.to_string())?;
        let rows = stmt.query_map([kind], record_from_row)
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|error| error.to_string())
    }

    /// Indexed SQLite aggregation of settled, provider-reported cache usage.
    /// Reads only matching route records; does not materialize every job as
    /// JSON in the Rust router. Old databases gain the partial expression
    /// index through the existing idempotent Store::open migration.
    pub fn native_route_cache_aggregate(&self,binding:&str)
        -> Result<(u64,u64,u64,u64,u64),String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let sql="SELECT COUNT(*),
              COALESCE(SUM(CAST(json_extract(data,'$.nativeModelUsage.cacheReportedCalls') AS INTEGER)),0),
              COALESCE(SUM(CAST(json_extract(data,'$.nativeModelUsage.inputTokens') AS INTEGER)),0),
              COALESCE(SUM(MAX(0,COALESCE(CAST(json_extract(data,'$.nativeModelUsage.cacheReadTokens') AS INTEGER),0))),0),
              COALESCE(SUM(MAX(0,COALESCE(CAST(json_extract(data,'$.nativeModelUsage.cacheWriteTokens') AS INTEGER),0))),0)
             FROM records
             WHERE kind='job' AND json_extract(data,'$.status')='completed'
             AND json_extract(data,'$.nativeRoute.binding')=?1
             AND json_type(data,'$.nativeModelUsage.cacheReportedCalls')='integer'
             AND CAST(json_extract(data,'$.nativeModelUsage.cacheReportedCalls') AS INTEGER)>0
             AND COALESCE(CAST(json_extract(data,'$.nativeModelUsage.unreportedCalls') AS INTEGER),0)=0
             AND json_type(data,'$.nativeModelUsage.inputTokens')='integer'
             AND CAST(json_extract(data,'$.nativeModelUsage.inputTokens') AS INTEGER)>0";
        let raw=conn.query_row(sql,[binding],|row|Ok((
            row.get::<_,i64>(0)?,row.get::<_,i64>(1)?,
            row.get::<_,i64>(2)?,row.get::<_,i64>(3)?,row.get::<_,i64>(4)?
        ))).map_err(|e|e.to_string())?;
        Ok((raw.0.max(0) as u64,raw.1.max(0) as u64,
            raw.2.max(0) as u64,raw.3.max(0) as u64,raw.4.max(0) as u64))
    }

    /// Worker-only indexed view of queued/running jobs. Preserves old job
    /// JSON and room/learning concurrency policies without materializing
    /// every completed execution on every idle wakeup.
    pub fn active_jobs(&self)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='job' AND json_extract(data,'$.status') IN ('queued','running')
             ORDER BY json_extract(data,'$.queuedAt'),id"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([],record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Lightweight status polling should count indexed active rows without
    /// decoding all queued/running job documents into memory.
    pub fn active_job_count(&self)->usize{
        let conn=self.conn.lock().unwrap();
        conn.query_row(
            "SELECT COUNT(*) FROM records INDEXED BY idx_job_active_status
             WHERE kind='job' AND json_extract(data,'$.status') IN ('queued','running')",
            [],|row|row.get::<_,i64>(0),
        ).unwrap_or(0).max(0) as usize
    }

    /// Session cancellation polls this predicate while waiting for a running
    /// turn to settle; avoid decoding the complete execution history each tick.
    pub fn has_running_execution(&self,session_id:&str)->bool{
        let conn=self.conn.lock().unwrap();
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM records INDEXED BY idx_execution_session_running
             WHERE kind='execution' AND json_extract(data,'$.sessionId')=?1
               AND json_extract(data,'$.status')='running')",
            [session_id],|row|row.get::<_,bool>(0),
        ).unwrap_or(false)
    }

    /// One indexed startup lookup for unresolved tool effects, with a legacy
    /// run->session fallback. The prior recovery loop scanned the entire
    /// operation ledger once per running job and fetched each execution.
    pub fn unknown_effect_sessions(&self)->Result<std::collections::HashSet<String>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT DISTINCT COALESCE(NULLIF(json_extract(op.data,'$.sessionId'),''),
                    json_extract(run.data,'$.sessionId'))
             FROM records op LEFT JOIN records run
               ON run.kind='execution' AND run.id=json_extract(op.data,'$.runId')
             WHERE op.kind='execution_operation'
               AND json_extract(op.data,'$.outcomeUnknown')=1"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([],|row|row.get::<_,Option<String>>(0))
            .map_err(|e|e.to_string())?;
        let mut sessions=std::collections::HashSet::new();
        for row in rows{
            if let Some(id)=row.map_err(|e|e.to_string())?{
                if !id.is_empty(){sessions.insert(id);}
            }
        }
        Ok(sessions)
    }
    /// Public SDK status checks only the current job's uncertain tool effects,
    /// not the complete historical operation ledger for each visible run.
    pub fn run_has_uncertain_operation(&self,run_id:&str)->Result<bool,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM records
             WHERE kind='execution_operation'
               AND json_extract(data,'$.runId')=?1
               AND json_extract(data,'$.outcomeUnknown')=1)",
            [run_id],|row|row.get::<_,bool>(0)
        ).map_err(|e|e.to_string())
    }
    /// A single pending native approval for this run/session is at most
    /// a bounded subset. Historical or other-user approvals stay untouched.
    pub fn pending_run_approvals(
        &self,run_id:&str,session_id:&str,
    )->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='approval' AND json_extract(data,'$.status')='pending'
               AND json_extract(data,'$.runId')=?1
               AND json_extract(data,'$.sessionId')=?2
             ORDER BY updated_at DESC LIMIT 128"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map(params![run_id,session_id],record_from_row)
            .map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Read running receipts only; completed receipts are permanent history,
    /// never part of reboot reconciliation or its CPU/DB cost.
    pub fn running_execution_operations(&self)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='execution_operation'
               AND json_extract(data,'$.status')='running'"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([],record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    pub fn execution_operations(&self, run_id: &str) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().unwrap();
        let mut statement = conn.prepare(
            "SELECT data, id, created_at, updated_at FROM records
             WHERE kind='execution_operation' AND json_extract(data,'$.runId')=?1
             ORDER BY CAST(json_extract(data,'$.opSeq') AS INTEGER), id",
        ).map_err(|error| error.to_string())?;
        let rows = statement.query_map([run_id], record_from_row).map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
    }

    /// Materialize only the current run's journal rows instead of parsing
    /// every historical tool receipt. Recent-first preserves the former
    /// `all("execution_operation")` caller ordering.
    pub fn execution_operations_recent(&self, run_id:&str) -> Result<Vec<Value>,String> {
        self.execution_operation_subset("$.runId",run_id)
    }

    /// Effect inspection is scoped to the owning chat session, not all past
    /// executions in the product. Retain recent-first ordering for callers
    /// which explicitly reverse the list into chronological order.
    pub fn session_execution_operations(&self, session_id:&str) -> Result<Vec<Value>,String> {
        self.execution_operation_subset("$.sessionId",session_id)
    }

    fn execution_operation_subset(&self,field:&str,key:&str)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let sql=match field {
            "$.runId" => "SELECT data,id,created_at,updated_at FROM records
                  WHERE kind='execution_operation' AND json_extract(data,'$.runId')=?1
                  ORDER BY updated_at DESC",
            "$.sessionId" => "SELECT data,id,created_at,updated_at FROM records
                  WHERE kind='execution_operation' AND json_extract(data,'$.sessionId')=?1
                  ORDER BY updated_at DESC",
            _ => return Err("Unsupported execution operation filter".into()),
        };
        let mut stmt=conn.prepare(sql).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([key],record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Indexed history for one owner task. Recovery must not load every
    /// execution JSON merely to find an interrupted checkpoint. The query
    /// returns newest-first and includes only the requested task's records.
    pub fn task_executions(&self,task_id:&str)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='execution' AND json_extract(data,'$.taskId')=?1
             ORDER BY updated_at DESC,id"
        ).map_err(|error|error.to_string())?;
        let rows=stmt.query_map([task_id],record_from_row)
            .map_err(|error|error.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|error|error.to_string())
    }

    /// Paginate run history inside SQLite. The old API materialized and
    /// parsed every historical execution before keeping 200 rows.
    pub fn execution_page(&self,limit:usize,offset:usize)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records INDEXED BY idx_execution_page
             WHERE kind='execution'
             ORDER BY COALESCE(json_extract(data,'$.startedAt'),created_at) DESC,
                      updated_at DESC,id DESC
             LIMIT ?1 OFFSET ?2"
        ).map_err(|error|error.to_string())?;
        let limit=i64::try_from(limit).unwrap_or(i64::MAX);
        let offset=i64::try_from(offset).unwrap_or(i64::MAX);
        let rows=stmt.query_map(rusqlite::params![limit,offset],record_from_row)
            .map_err(|error|error.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|error|error.to_string())
    }

    /// Page task episodes in SQLite instead of sorting and materializing the
    /// entire task ledger for every history request.
    pub fn task_episode_page(&self,limit:usize,offset:usize)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records INDEXED BY idx_task_episode_page
             WHERE kind='task_episode'
             ORDER BY json_extract(data,'$.createdAt') DESC,id DESC
             LIMIT ?1 OFFSET ?2"
        ).map_err(|error|error.to_string())?;
        let limit=i64::try_from(limit).unwrap_or(i64::MAX);
        let offset=i64::try_from(offset).unwrap_or(i64::MAX);
        let rows=stmt.query_map(rusqlite::params![limit,offset],record_from_row)
            .map_err(|error|error.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|error|error.to_string())
    }

    /// A live dashboard should never deserialize terminated runs just to
    /// locate its handful of active execution records.
    pub fn active_executions_indexed(&self)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='execution' AND json_extract(data,'$.status')='running'
             ORDER BY updated_at DESC,id DESC"
        ).map_err(|error|error.to_string())?;
        let rows=stmt.query_map([],record_from_row).map_err(|error|error.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|error|error.to_string())
    }

    /// Error-preserving variant for the new learning/finalization paths.
    /// `all` remains for React-facing compatibility, but new paths must not
    /// interpret a database error as an empty collection.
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

    /// Atomically settle a disputed outbound effect. The owner explicitly
    /// identifies the observed outcome. No external send or cursor rewind
    /// happens as a consequence of reconciling this receipt.
    pub fn reconcile_channel_outbox(
        &self,binding_id:&str,delivery_id:&str,confirmed_delivered:bool
    )->Result<Value,String>{
        let mut conn=self.conn.lock().map_err(|error|error.to_string())?;
        let tx=conn.transaction().map_err(|error|error.to_string())?;
        let record:Option<Value>=tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind='channel_outbox' AND id=?1",
            params![delivery_id],record_from_row,
        ).optional().map_err(|error|error.to_string())?;
        let mut row=record.ok_or("전송 검토 기록을 찾을 수 없습니다.")?;
        if row["bindingId"].as_str()!=Some(binding_id){
            return Err("다른 채널의 전송 기록은 처리할 수 없습니다.".into());
        }
        if row["status"]!="needs_review"{
            return Err("이미 처리되었거나 검토 대상이 아닌 전송 기록입니다.".into());
        }
        row["status"]=json!(if confirmed_delivered{"sent"}else{"cancelled"});
        row["ownerResolution"]=json!(if confirmed_delivered{"confirmed_delivered"}else{"confirmed_not_delivered"});
        row["resolvedAt"]=json!(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Nanos,true));
        let changed=tx.execute(
            "UPDATE records SET data=?1,updated_at=datetime('now') WHERE kind='channel_outbox' AND id=?2 AND json_extract(data,'$.bindingId')=?3 AND json_extract(data,'$.status')='needs_review'",
            params![row.to_string(),delivery_id,binding_id],
        ).map_err(|error|error.to_string())?;
        if changed!=1{return Err("전송 상태가 변경되었습니다. 새로고침 후 다시 확인하세요.".into());}
        tx.commit().map_err(|error|error.to_string())?;
        Ok(row)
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

    pub fn transition_memory(&self,saved:&Value,previous:&[Value],transitions:&[Value])->Result<(),String>{
        let mut conn=self.conn.lock().map_err(|e|e.to_string())?;let tx=conn.transaction().map_err(|e|e.to_string())?;
        upsert_tx(&tx,"memory",saved)?;for record in previous{upsert_tx(&tx,"memory",record)?;}
        for event in transitions{tx.execute("INSERT OR IGNORE INTO memory_transitions(id,partition_key,agent_id,memory_key,from_memory_id,to_memory_id,occurred_at,transition_kind,source_message_ids,evidence_quote,before_snapshot,after_snapshot) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",params![event["id"].as_str().ok_or("transition id missing")?,event["partitionKey"].as_str().unwrap_or("local"),event["agentId"].as_str().unwrap_or("default"),event["key"].as_str().ok_or("transition key missing")?,event["fromMemoryId"].as_str().ok_or("transition source missing")?,event["toMemoryId"].as_str().ok_or("transition target missing")?,event["occurredAt"].as_str().ok_or("transition time missing")?,event["kind"].as_str().unwrap_or("superseded"),event["sourceMessageIds"].to_string(),event["evidenceQuote"].as_str().unwrap_or(""),event["before"].to_string(),event["after"].to_string()]).map_err(|e|e.to_string())?;}
        tx.commit().map_err(|e|e.to_string())
    }

    pub fn memory_transitions(&self,partition:&str,agent:&str,key:&str)->Vec<Value>{
        let Ok(conn)=self.conn.lock()else{return Vec::new()};let Ok(mut stmt)=conn.prepare("SELECT id,from_memory_id,to_memory_id,occurred_at,transition_kind,source_message_ids,evidence_quote,before_snapshot,after_snapshot FROM memory_transitions WHERE partition_key=?1 AND agent_id=?2 AND memory_key=?3 ORDER BY occurred_at,id")else{return Vec::new()};
        stmt.query_map(params![partition,agent,key],|r|{let sources:String=r.get(5)?;let before:String=r.get(7)?;let after:String=r.get(8)?;Ok(json!({"id":r.get::<_,String>(0)?,"fromMemoryId":r.get::<_,String>(1)?,"toMemoryId":r.get::<_,String>(2)?,"occurredAt":r.get::<_,String>(3)?,"kind":r.get::<_,String>(4)?,"sourceMessageIds":serde_json::from_str::<Value>(&sources).unwrap_or(json!([])),"evidenceQuote":r.get::<_,String>(6)?,"before":serde_json::from_str::<Value>(&before).unwrap_or(Value::Null),"after":serde_json::from_str::<Value>(&after).unwrap_or(Value::Null)}))}).map(|rows|rows.filter_map(Result::ok).collect()).unwrap_or_default()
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

    /// Atomically compare multiple live JSON fields before committing a
    /// multi-record transition. Used for program resume, whose source
    /// approval and destination execution must both still be current.
    /// No dynamic SQL identifiers are interpolated: fields are looked up
    /// only after reading stored JSON, and an unreadable row fails closed.
    pub fn transaction_if_fields(
        &self,
        conditions: &[(&str, &str, &str, Value)],
        records: &[(String, Value)],
    ) -> Result<bool, String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        for (kind, id, field, expected) in conditions {
            let existing: Option<String> = tx.query_row(
                "SELECT data FROM records WHERE kind=?1 AND id=?2",
                params![kind, id], |row| row.get(0),
            ).optional().map_err(|e| e.to_string())?;
            let Some(actual) = existing
                .and_then(|content| serde_json::from_str::<Value>(&content).ok())
            else {
                return Ok(false);
            };
            if actual.get(*field) != Some(expected) {
                return Ok(false);
            }
        }
        for (kind, value) in records {
            upsert_tx(&tx, kind, value)?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(true)
    }

    /// Patch several existing records in one immediate SQLite transaction,
    /// comparing the relevant owner/attempt and operation fields first.
    /// Unlike transaction_if_fields, patches merge with the CURRENT record
    /// after locking, so unrelated concurrent checkpoint fields are retained.
    /// A conflict or failed update rolls back ALL patches.
    pub fn patch_records_if_fields(
        &self,
        conditions: &[(&str, &str, &str, Value)],
        patches: &[(&str, &str, Value)],
    ) -> Result<Option<Vec<Value>>, String> {
        if conditions.is_empty() || patches.is_empty() {
            return Err("Multi-record patch needs conditions and patches".into());
        }
        if patches.iter().any(|(_, _, patch)| patch.as_object()
            .is_none_or(|fields| fields.is_empty() || fields.contains_key("id"))) {
            return Err("Multi-record patches must be nonempty objects without id".into());
        }
        let mut conn=self.conn.lock().map_err(|error|error.to_string())?;
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|error|error.to_string())?;
        for (kind,id,field,expected) in conditions {
            let actual=tx.query_row(
                "SELECT data,id,created_at,updated_at FROM records WHERE kind=?1 AND id=?2",
                params![kind,id],record_from_row,
            ).optional().map_err(|error|error.to_string())?;
            let Some(current)=actual else{return Ok(None);};
            if current.get(*field).unwrap_or(&Value::Null)!=expected {
                return Ok(None);
            }
        }
        let mut saved=Vec::with_capacity(patches.len());
        for (kind,id,patch) in patches {
            let current=tx.query_row(
                "SELECT data,id,created_at,updated_at FROM records WHERE kind=?1 AND id=?2",
                params![kind,id],record_from_row,
            ).optional().map_err(|error|error.to_string())?;
            let Some(mut row)=current else{return Ok(None);};
            for (key,value) in patch.as_object().expect("validated object") {
                row[key]=value.clone();
            }
            let changed=tx.execute(
                "UPDATE records SET data=?3,updated_at=datetime('now') WHERE kind=?1 AND id=?2",
                params![kind,id,row.to_string()]
            ).map_err(|error|error.to_string())?;
            if changed!=1{return Ok(None);}
            saved.push(row);
        }
        tx.commit().map_err(|error|error.to_string())?;
        Ok(Some(saved))
    }

    /// Durable idempotency key. Unlike `put`, this never overwrites a record.

    /// Atomic read-modify-write for a single record. The closure may return
    /// extra records that must commit in the same transaction.
    pub fn mutate_record<F>(&self, kind: &str, id: &str, initial: Value, mutate: F) -> Result<Value, String>
    where
        F: FnOnce(&mut Value) -> Result<Vec<(String, Value)>, String>,
    {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let raw: Option<String> = tx
            .query_row(
                "SELECT data FROM records WHERE kind=?1 AND id=?2",
                params![kind, id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let mut value = match raw {
            Some(raw) => serde_json::from_str(&raw).map_err(|e| e.to_string())?,
            None => initial,
        };
        if value["id"].as_str() != Some(id) {
            return Err("원자적 갱신 기록의 식별자가 다릅니다.".into());
        }
        let extra = mutate(&mut value)?;
        upsert_tx(&tx, kind, &value)?;
        for (extra_kind, record) in extra {
            upsert_tx(&tx, &extra_kind, &record)?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(value)
    }

    /// Only queued remote jobs reach dispatch; history stays on disk.
    pub fn queued_remote_jobs(&self) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT data,id,created_at,updated_at FROM records
                 WHERE kind='remote_job' AND json_extract(data,'$.status')='queued'
                 ORDER BY created_at ASC,id ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], record_from_row).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    /// Outstanding leases for reconciliation only.
    pub fn leased_remote_jobs(&self) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT data,id,created_at,updated_at FROM records
                 WHERE kind='remote_job' AND json_extract(data,'$.status')='leased'",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], record_from_row).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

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
            .any(|item| item["executionId"].as_str() == Some(execution_id.as_str()))
        {
            attempts.push(attempt.clone());
        }
        upsert_tx(&tx, "task_episode", &episode).ok()?;
        tx.commit().ok()?;
        drop(conn);
        self.get("execution", &execution_id)
    }

    /// Compare-and-patch inside an IMMEDIATE SQLite transaction. Competing
    /// processes cannot simultaneously read an old status and both claim it.
    /// The same operation is used for cancellation, job claims and recovery.
    pub fn patch_if(
        &self,
        kind: &str,
        id: &str,
        field: &str,
        expected: &Value,
        patch: &Value,
    ) -> Option<Value> {
        self.patch_if_all(kind,id,&[(field,expected)],patch)
    }

    /// Multi-field compare-and-patch under one IMMEDIATE transaction.
    /// Lifecycle reducers must compare both durable status and phase;
    /// a concurrent cancellation or different worker's phase transition
    /// must not be reverted by a stale full-record write.
    pub fn patch_if_all(
        &self,kind:&str,id:&str,expected:&[(&str,&Value)],patch:&Value
    )->Option<Value>{
        let changes=patch.as_object()?;
        if changes.contains_key("id") || expected.is_empty() ||
            expected.iter().any(|(field,_)|field.is_empty()) {
            return None;
        }
        let mut conn=self.conn.lock().ok()?;
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).ok()?;
        let mut record=tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind=?1 AND id=?2",
            params![kind,id],record_from_row,
        ).ok()?;
        if expected.iter().any(|(field,value)|
            record.get(*field).unwrap_or(&Value::Null)!=*value){
            return None;
        }
        for (key,value) in changes {record[key]=value.clone();}
        tx.execute(
            "UPDATE records SET data=?3,updated_at=datetime('now') WHERE kind=?1 AND id=?2",
            params![kind,id,record.to_string()]
        ).ok()?;
        tx.commit().ok()?;
        Some(record)
    }

    /// An owner correction replaces a derived memory without overwriting
    /// its source evidence. The old lifecycle update and the owner-authored
    /// replacement commit in ONE SQLite transaction; a stale client or two
    /// concurrent corrections cannot publish competing current facts.
    pub fn correct_memory_with_owner(
        &self,id:&str,expected_text:&str,new_text:&str
    )->Result<(Value,Value),String>{
        let mut conn=self.conn.lock().map_err(|error|error.to_string())?;
        let tx=conn.transaction_with_behavior(
            rusqlite::TransactionBehavior::Immediate
        ).map_err(|error|error.to_string())?;
        let mut original:Value=tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind='memory' AND id=?1",
            [id],record_from_row
        ).optional().map_err(|error|error.to_string())?
            .ok_or("수정할 기억을 찾을 수 없습니다.")?;
        if original["status"]!="active"
            || !matches!(original["source"].as_str(),Some("learn"|"agent"|"reflect")){
            return Err("정정할 수 있는 활성 학습 기억이 아닙니다.".into());
        }
        if original["text"].as_str()!=Some(expected_text){
            return Err("기억이 이미 변경되었습니다. 새로고침 후 다시 확인하세요.".into());
        }
        let timestamp=chrono::Utc::now().to_rfc3339();
        let replacement_id=uuid::Uuid::new_v4().to_string();
        let scope=original["scope"].as_str().unwrap_or(
            if original["sessionId"].is_string() {"session"} else {"shared"}
        );
        let replacement=json!({
            "id":replacement_id,"text":new_text,"source":"user","status":"active",
            "scope":scope,"agentId":original["agentId"],
            "sessionId":original["sessionId"],
            "partitionKey":original["partitionKey"],"type":original["type"],
            "key":original["key"],"importance":original["importance"],
            "sourceAuthorKey":"owner",
            "supersedes":id,"correctedAt":timestamp,
            "originalSource":original["source"],
        });
        original["status"]=json!("superseded");
        original["supersededBy"]=json!(replacement_id);
        original["supersededAt"]=json!(timestamp);
        tx.execute(
            "INSERT INTO records(kind,id,data) VALUES('memory',?1,?2)",
            params![replacement_id,replacement.to_string()]
        ).map_err(|error|error.to_string())?;
        tx.execute(
            "UPDATE records SET data=?1,updated_at=datetime('now') WHERE kind='memory' AND id=?2",
            params![original.to_string(),id]
        ).map_err(|error|error.to_string())?;
        tx.commit().map_err(|error|error.to_string())?;
        Ok((original,replacement))
    }

    /// Crash recovery must compare more than status. A new worker may have
    /// re-claimed the same job between the initial snapshot and this write,
    /// moving queued->running again. Attempts and owner cancellation are
    /// checked under the same IMMEDIATE transaction as the status transition.
    pub fn recover_running_job(
        &self,id:&str,expected_attempt:u64,expected_cancelled:bool,patch:&Value,
    )->Option<Value>{
        let changes=patch.as_object()?;
        if changes.contains_key("id") || changes.contains_key("attempts")
            || changes.contains_key("cancelRequested"){return None;}
        let mut conn=self.conn.lock().ok()?;
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).ok()?;
        let mut record=tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='job' AND id=?1",[id],record_from_row).ok()?;
        if record["status"]!="running"
            || record["attempts"].as_u64().unwrap_or(0)!=expected_attempt
            ||(record["cancelRequested"]==true)!=expected_cancelled {
            return None;
        }
        for (key,value) in changes{record[key]=value.clone();}
        tx.execute(
            "UPDATE records SET data=?2,updated_at=datetime('now')
             WHERE kind='job' AND id=?1",params![id,record.to_string()]
        ).ok()?;
        tx.commit().ok()?;
        Some(record)
    }

    /// Single-owner job checkpoint. Validate running status, cancellation and
    /// worker attempt under the SAME SQLite mutex as the record update.
    /// A late tool/model reply from an earlier attempt cannot overwrite a
    /// requeued, completed or owner-cancelled job. This is the shared host
    /// contract used by every domain plugin and the native Rust SDK.
    pub fn checkpoint_running_job(
        &self, id: &str, expected_attempt: u64, patch: &Value,
    ) -> Option<Value> {
        let changes=patch.as_object()?;
        if changes.contains_key("id") || changes.contains_key("cancelRequested") {
            return None;
        }
        let mut conn=self.conn.lock().ok()?;
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).ok()?;
        let mut record=tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind='job' AND id=?1",
            [id],record_from_row,
        ).ok()?;
        if record["status"]!="running"
            || record["cancelRequested"]==true
            || record["attempts"].as_u64().unwrap_or(0)!=expected_attempt {
            return None;
        }
        for (key,value) in changes {
            record[key]=value.clone();
        }
        tx.execute(
            "UPDATE records SET data=?2,updated_at=datetime('now') WHERE kind='job' AND id=?1",
            params![id,record.to_string()],
        ).ok()?;
        tx.commit().ok()?;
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
        // The owner may cancel while a worker is computing a final report.
        // Check the durable status UNDER this same transaction/SQLite mutex,
        // before inserting observations, counters or terminal markers. A
        // stale finalizer must never resurrect a cancelled/interrupted run.
        let stored_status: Option<String> = tx.query_row(
            "SELECT json_extract(data,'$.status') FROM records
             WHERE kind='execution' AND id=?1",
            [execution_id], |row|row.get(0)
        ).optional().map_err(|error|error.to_string())?;
        if stored_status.as_deref().is_some_and(|current|
            matches!(current,"cancelled"|"interrupted")
                && execution["status"].as_str()!=Some(current)
        ) {
            // Narrow exception: the SAME durable run was owner-cancelled
            // during an already dispatched, uncertain paid model/effect.
            // Only transition to manual review when BOTH the committed
            // checkpoint and the finalizer carry a live write-ahead fence.
            // Never allow completed/succeeded to override owner cancellation.
            let pending_in_finalizer=execution["kernelState"]["modelInFlight"]==true
                ||execution["kernelState"]["inFlight"].as_array()
                    .is_some_and(|actions|!actions.is_empty());
            let persisted_pending:i64=tx.query_row(
                "SELECT CASE WHEN
                   COALESCE(json_extract(data,'$.kernelState.modelInFlight'),0)=1
                   OR COALESCE(json_array_length(json_extract(data,'$.kernelState.inFlight')),0)>0
                 THEN 1 ELSE 0 END
                 FROM records WHERE kind='execution' AND id=?1",
                [execution_id],|row|row.get(0)
            ).map_err(|error|error.to_string())?;
            if execution["status"]!="needs_review" ||
                !pending_in_finalizer || persisted_pending!=1 ||
                execution["ownerCancellationRequested"]!=true {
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
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM records WHERE kind=?1 AND id=?2",
            params![kind, id],
        )
        .map(|changed| changed > 0)
        .unwrap_or(false)
    }

    /// Persist a native SDK answer only while the SAME job attempt still
    /// owns execution. The status read and INSERT happen under one SQLite
    /// mutex, so a concurrent owner cancellation cannot race the answer
    /// into conversation history after marking the job cancelled.
    pub fn write_native_answer_if_running(
        &self,job_id:&str,expected_attempt:u64,message:&Value,
    )->Result<Value,String>{
        let id=message["id"].as_str()
            .filter(|s|!s.is_empty()).ok_or("native answer id missing")?;
        if message["metadata"]["jobId"].as_str()!=Some(job_id)
            || message["role"]!="assistant"{
            return Err("native answer does not belong to this job".into());
        }
        let mut conn=self.conn.lock().map_err(|e|e.to_string())?;
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e|e.to_string())?;
        let raw:Option<String>=tx.query_row(
            "SELECT data FROM records WHERE kind='job' AND id=?1",
            [job_id],|r|r.get(0),
        ).optional().map_err(|e|e.to_string())?;
        let Some(raw)=raw else{return Err("native answer job missing".into());};
        let current:Value=serde_json::from_str(&raw).map_err(|e|e.to_string())?;
        if current["status"]!="running" || current["cancelRequested"]==true
            || current["attempts"].as_u64().unwrap_or(0)!=expected_attempt{
            return Err("native answer rejected: cancelled, finished or stale attempt".into());
        }
        if let Some(existing)=query_message(&tx,id){
            return Ok(existing);
        }
        insert_message(&tx,message).ok_or("could not write native answer")?;
        let stored=query_message(&tx,id).ok_or("saved native answer not found")?;
        tx.commit().map_err(|e|e.to_string())?;
        Ok(stored)
    }

    /// Atomically acknowledge the transcript records delivered to ONE room
    /// agent while committing that agent's final answer. A crashed turn may
    /// leave an unresolved execution, never an advanced delivery cursor.
    pub fn write_room_answer_with_cursor(
        &self,message:&Value,cursor:&Value
    )->Result<Value,String>{
        let session=cursor["sessionId"].as_str().filter(|v|!v.is_empty())
            .ok_or("Room cursor session missing")?;
        let agent=cursor["agentId"].as_str().filter(|v|!v.is_empty())
            .ok_or("Room cursor agent missing")?;
        let source=cursor["sourceMessageId"].as_str().filter(|v|!v.is_empty())
            .ok_or("Room cursor source missing")?;
        let through=cursor["throughMessageId"].as_str().filter(|v|!v.is_empty())
            .ok_or("Room cursor delivery anchor missing")?;
        if message["session_id"].as_str()!=Some(session)
            || message["agent_id"].as_str()!=Some(agent)
            || message["role"]!="assistant"
            || message["metadata"]["authorKind"]!="agent"
            || message["metadata"]["replyToMessageId"].as_str()!=Some(source) {
            return Err("Room reply and cursor binding mismatch".into());
        }
        let mut conn=self.conn.lock().map_err(|e|e.to_string())?;
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e|e.to_string())?;
        let source_valid:Option<i64>=tx.query_row(
            "SELECT rowid FROM messages WHERE session_id=?1 AND id=?2
             AND role='user' AND json_extract(metadata,'$.authorKind')='owner'",
            params![session,source],|row|row.get(0),
        ).optional().map_err(|e|e.to_string())?;
        if source_valid.is_none() {return Err("Room cursor owner source absent".into());}
        let current_index:Option<i64>=tx.query_row(
            "SELECT rowid FROM messages WHERE session_id=?1 AND id=?2",
            params![session,through],|row|row.get(0),
        ).optional().map_err(|e|e.to_string())?;
        let index=current_index.ok_or("Room cursor points to missing committed message")?;
        let record_id=cursor["id"].as_str().filter(|v|!v.is_empty())
            .ok_or("Room cursor record ID missing")?;
        let previous:Option<String>=tx.query_row(
            "SELECT data FROM records WHERE kind='room_read_cursor' AND id=?1",
            [record_id],|row|row.get(0),
        ).optional().map_err(|e|e.to_string())?;
        if let Some(previous)=previous {
            let old:Value=serde_json::from_str(&previous).map_err(|e|e.to_string())?;
            if old["sessionId"].as_str()!=Some(session)||old["agentId"].as_str()!=Some(agent){
                return Err("Room cursor record belongs to another binding".into());
            }
            let prior=old["throughMessageId"].as_str().ok_or("Previous cursor lacks anchor")?;
            let prior_index:Option<i64>=tx.query_row(
                "SELECT rowid FROM messages WHERE session_id=?1 AND id=?2",
                params![session,prior],|row|row.get(0),
            ).optional().map_err(|e|e.to_string())?;
            if prior_index.ok_or("Previous room cursor anchor was deleted")?>index {
                return Err("Room cursor cannot rewind after another committed turn".into());
            }
        }
        let inserted=insert_message(&tx,message)
            .ok_or("Room answer could not be persisted")?;
        let delivered_seq:i64=tx.query_row(
            "SELECT seq FROM room_events WHERE session_id=?1 AND event_id=?2",
            params![session,through],|r|r.get(0)
        ).map_err(|e|format!("Room read anchor has no event sequence: {e}"))?;
        let mut persisted_cursor=cursor.clone();
        persisted_cursor["throughSeq"]=json!(delivered_seq);
        upsert_tx(&tx,"room_read_cursor",&persisted_cursor)?;
        let saved=query_message(&tx,&inserted).ok_or("Persisted room answer unavailable")?;
        tx.commit().map_err(|e|e.to_string())?;
        Ok(saved)
    }

    pub fn write_message(&self, message: &Value) -> Option<Value> {
        let conn = self.conn.lock().unwrap();
        let id = insert_message(&conn, message)?;
        query_message(&conn, &id)
    }

    pub fn message(&self, id: &str) -> Option<Value> {
        query_message(&self.conn.lock().unwrap(), id)
    }

    fn backfill_message_archive(&self)->rusqlite::Result<()>{
        use sha2::{Digest,Sha256};
        let conn=self.conn.lock().unwrap();
        if conn.query_row("SELECT 1 FROM adaptation_schema WHERE version=2",[],|row|row.get::<_,i64>(0)).optional()?.is_some(){return Ok(())}
        let messages={let mut statement=conn.prepare("SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,created_at,metadata FROM messages ORDER BY created_at,rowid")?;let rows=statement.query_map([],message_from_row)?;rows.collect::<rusqlite::Result<Vec<_>>>()?};
        let tx=conn.unchecked_transaction()?;
        for message in messages{let id=message["id"].as_str().unwrap_or("");let payload=message.to_string();let digest=format!("{:x}",Sha256::digest(payload.as_bytes()));tx.execute("INSERT OR IGNORE INTO message_archive(id,session_id,role,payload,sha256) VALUES(?1,?2,?3,?4,?5)",params![id,message["session_id"].as_str().unwrap_or(""),message["role"].as_str().unwrap_or(""),payload,digest])?;}
        tx.execute("INSERT OR IGNORE INTO adaptation_schema(version,applied_at) VALUES(2,datetime('now'))",[])?;tx.commit()
    }

    pub fn source_message(&self,id:&str)->Option<Value>{
        use sha2::{Digest,Sha256};
        let conn=self.conn.lock().unwrap();
        let (payload,expected):(String,String)=conn.query_row("SELECT payload,sha256 FROM message_archive WHERE id=?1",[id],|row|Ok((row.get(0)?,row.get(1)?))).optional().ok().flatten()?;
        (format!("{:x}",Sha256::digest(payload.as_bytes()))==expected).then(||serde_json::from_str(&payload).ok()).flatten()
    }

    pub fn archived_message_count(&self)->usize{self.conn.lock().unwrap().query_row("SELECT count(*) FROM message_archive",[],|row|row.get::<_,i64>(0)).unwrap_or(0).max(0) as usize}

    pub fn put_attachment_source(&self,metadata:&Value,bytes:&[u8])->Option<Value>{
        use sha2::{Digest,Sha256};
        let id=metadata["id"].as_str()?;let mut conn=self.conn.lock().ok()?;let tx=conn.transaction().ok()?;
        tx.execute("INSERT INTO records(kind,id,data) VALUES('attachment',?1,?2)",params![id,metadata.to_string()]).ok()?;
        tx.execute("INSERT INTO attachment_blobs(id,data,sha256) VALUES(?1,?2,?3)",params![id,bytes,format!("{:x}",Sha256::digest(bytes))]).ok()?;
        tx.commit().ok()?;Some(metadata.clone())
    }

    pub fn attachment_source(&self,id:&str)->Option<Vec<u8>>{
        use sha2::{Digest,Sha256};let conn=self.conn.lock().unwrap();let (bytes,digest):(Vec<u8>,String)=conn.query_row("SELECT data,sha256 FROM attachment_blobs WHERE id=?1",[id],|row|Ok((row.get(0)?,row.get(1)?))).optional().ok().flatten()?;(format!("{:x}",Sha256::digest(&bytes))==digest).then_some(bytes)
    }

    pub fn archive_legacy_attachment(&self,id:&str,bytes:&[u8])->Result<(),String>{
        use sha2::{Digest,Sha256};let digest=format!("{:x}",Sha256::digest(bytes));let conn=self.conn.lock().unwrap();conn.execute("INSERT INTO attachment_blobs(id,data,sha256) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET data=excluded.data,sha256=excluded.sha256 WHERE attachment_blobs.sha256!=excluded.sha256",params![id,bytes,digest]).map_err(|e|e.to_string())?;Ok(())
    }

    pub fn remove_attachment_source(&self,id:&str)->bool{let mut conn=self.conn.lock().unwrap();let Ok(tx)=conn.transaction()else{return false};if tx.execute("DELETE FROM records WHERE kind='attachment' AND id=?1",[id]).is_err()||tx.execute("DELETE FROM attachment_blobs WHERE id=?1",[id]).is_err(){return false}tx.commit().is_ok()}

    /// A human room message and its dispatch job are one durable operation.
    /// Insert-only IDs make retries observable and never overwrite prior work.
    pub fn write_message_with_record(
        &self,
        message: &Value,
        kind: &str,
        record: &Value,
    ) -> Option<(Value, Value)> {
        let record_id = record.get("id")?.as_str().filter(|id| !id.is_empty())?;
        record.as_object()?;
        let mut conn = self.conn.lock().unwrap();
        let transaction = conn.transaction().ok()?;
        let message_id = insert_message(&transaction, message)?;
        transaction
            .execute(
                "INSERT INTO records(kind,id,data) VALUES(?1,?2,?3)",
                params![kind, record_id, record.to_string()],
            )
            .ok()?;
        let saved_message = query_message(&transaction, &message_id)?;
        let saved_record = transaction
            .query_row(
                "SELECT data,id,created_at,updated_at FROM records WHERE kind=?1 AND id=?2",
                params![kind, record_id],
                record_from_row,
            )
            .ok()?;
        transaction.commit().ok()?;
        Some((saved_message, saved_record))
    }

    pub fn messages(&self, session_id: &str) -> Vec<Value> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare(
            if session_id.starts_with("room:"){
                "SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,created_at,metadata FROM messages WHERE session_id=?1 ORDER BY rowid ASC"
            }else{
                "SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,created_at,metadata FROM messages WHERE session_id=?1 ORDER BY created_at ASC,rowid ASC"
            },
        ) {
            Ok(stmt) => stmt,
            Err(_) => return Vec::new(),
        };
        let rows = match stmt.query_map([session_id], message_from_row) {
            Ok(rows) => rows,
            Err(_) => return Vec::new(),
        };
        rows.filter_map(|row| row.ok()).collect()
    }

    /// Bounded per-room sequence lookup: reconstructable after restart and
    /// independent of timestamp ties, provider tokens and SSE delivery.
    pub fn room_events(&self,session_id:&str,after:u64,limit:usize)
        ->Result<Vec<Value>,String>{
        let Some(room_id)=session_id.strip_prefix("room:").filter(|s|!s.is_empty())
            else{return Err("Not a Room session".into());};
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT seq,event_id,author,reply_to,origin_run,kind
             FROM room_events WHERE session_id=?1 AND seq>?2
             ORDER BY seq ASC LIMIT ?3"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map(params![
            session_id,after.min(i64::MAX as u64) as i64,limit.clamp(1,501) as i64
        ],|r|{
            let seq:i64=r.get(0)?;
            Ok(json!({"version":1,"roomId":room_id,"sessionId":session_id,
                "seq":seq as u64,"eventId":r.get::<_,String>(1)?,
                "author":r.get::<_,String>(2)?,
                "replyTo":r.get::<_,Option<String>>(3)?,
                "originRun":r.get::<_,Option<String>>(4)?,
                "kind":r.get::<_,String>(5)?}))
        }).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Startup wake recovery needs only interrupted executions without a
    /// durable decision; completed execution history stays in SQLite.
    pub fn interrupted_executions_without_wake(&self)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT e.data,e.id,e.created_at,e.updated_at FROM records AS e
             INDEXED BY idx_execution_active_status
             WHERE e.kind='execution'
               AND json_extract(e.data,'$.status')='interrupted'
               AND NOT EXISTS (
                 SELECT 1 FROM records AS w
                 WHERE w.kind='run_wake' AND w.id=('wake:' || e.id)
               )
             ORDER BY e.updated_at DESC,e.id DESC"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([],record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Resolve a pre-sequence legacy Room cursor from the historical message
    /// identity. Read-only: no old cursor or source transcript is rewritten.
    pub fn room_event_seq(&self,session_id:&str,event_id:&str)->Option<u64>{
        let conn=self.conn.lock().ok()?;
        let value:Option<i64>=conn.query_row(
            "SELECT seq FROM room_events WHERE session_id=?1 AND event_id=?2",
            params![session_id,event_id],|row|row.get(0)
        ).optional().ok()?;
        value.and_then(|seq|u64::try_from(seq).ok())
    }

    /// Error-preserving variant for model-context assembly. A database failure
    /// must abort the turn, not look like a session with no history.
    pub fn try_messages(&self, session_id: &str) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().unwrap();
        let mut statement = conn
            .prepare(
                if session_id.starts_with("room:"){
                "SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,created_at,metadata FROM messages WHERE session_id=?1 ORDER BY rowid ASC"
            }else{
                "SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,created_at,metadata FROM messages WHERE session_id=?1 ORDER BY created_at ASC,rowid ASC"
            },
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([session_id], message_from_row)
            .map_err(|error| error.to_string())?;
        let mut messages = Vec::new();
        for row in rows {
            messages.push(row.map_err(|error| error.to_string())?);
        }
        Ok(messages)
    }

    /// Increment a durable cancellation epoch under the same SQLite lock.
    pub fn cancel_session_epoch(&self, session_id: &str) -> Option<u64> {
        let conn = self.conn.lock().unwrap();
        let prior = conn
            .query_row(
                "SELECT data FROM records WHERE kind='session_cancel' AND id=?1",
                [session_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .ok()?;
        let prior = prior
            .and_then(|value| serde_json::from_str::<Value>(&value).ok())
            .unwrap_or(Value::Null);
        let generation = prior["generation"].as_u64().unwrap_or(0).checked_add(1)?;
        let data = json!({"id":session_id,"generation":generation,"cancelled":true,"cancelledAt":chrono::Utc::now().to_rfc3339()});
        conn.execute("INSERT INTO records(kind,id,data) VALUES('session_cancel',?1,?2) ON CONFLICT(kind,id) DO UPDATE SET data=excluded.data,updated_at=datetime('now')",params![session_id,data.to_string()]).ok()?;
        Some(generation)
    }

    pub fn resume_session_epoch(&self, session_id: &str, expected: u64) -> bool {
        let conn = self.conn.lock().unwrap();
        let prior = match conn
            .query_row(
                "SELECT data FROM records WHERE kind='session_cancel' AND id=?1",
                [session_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
        {
            Ok(prior) => prior,
            Err(_) => return false,
        };
        let mut data = prior
            .and_then(|value| serde_json::from_str::<Value>(&value).ok())
            .unwrap_or_else(|| json!({"id":session_id,"generation":0}));
        if data["generation"].as_u64().unwrap_or(0) != expected {
            return false;
        }
        data["cancelled"] = json!(false);
        conn.execute("INSERT INTO records(kind,id,data) VALUES('session_cancel',?1,?2) ON CONFLICT(kind,id) DO UPDATE SET data=excluded.data,updated_at=datetime('now')",params![session_id,data.to_string()]).is_ok()
    }

    pub fn clear_messages(&self, session_id: &str) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute("DELETE FROM messages WHERE session_id=?1", [session_id]);
    }

    /// Durable, ordered event log backing `/api/events`. Bounded by trimming
    /// old rows in the background of normal writes so a slow or disconnected
    /// client cannot lose ordering entirely or grow the database forever.
    /// Cross-restart run lease. The owner instance must keep renewing it; a
    /// crashed process leaves a lease that startup recovery releases.
    pub fn acquire_lease(&self, id: &str, owner: &str, ttl_ms: i64) -> Option<Value> {
        let now = chrono::Utc::now().timestamp_millis();
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).ok()?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT data FROM records WHERE kind='run_lease' AND id=?1",
                [id],
                |row| row.get(0),
            )
            .optional()
            .ok()?;
        if let Some(text) = existing {
            let value: Value = serde_json::from_str(&text).ok()?;
            let active = value["status"].as_str() == Some("active");
            let same_owner = value["owner"].as_str() == Some(owner);
            let expires = value["expiresAtMs"].as_i64().unwrap_or(0);
            if active && !same_owner && expires > now {
                return None;
            }
        }
        let lease = json!({
            "id": id,
            "owner": owner,
            "status": "active",
            "acquiredAtMs": now,
            "heartbeatAtMs": now,
            "expiresAtMs": now.saturating_add(ttl_ms),
        });
        upsert_tx(&tx, "run_lease", &lease).ok()?;
        tx.commit().ok()?;
        Some(lease)
    }

    /// A heartbeat cannot resurrect an expired lease, or a lease that was
    /// replaced by another owner. Compare owner + active status + expiry in one
    /// SQL update. A stale runner's heartbeat must not refresh the new owner.
    /// Cross-process workspace read/write admission for Task Team workers.
    /// All readers can coexist; a writer excludes every reader and writer of
    /// the same canonical workspace. BEGIN IMMEDIATE serializes competing
    /// admissions on independent SQLite connections.
    pub fn acquire_workspace_access(
        &self,id:&str,owner:&str,ttl_ms:i64,scope:&str,mode:&str,
    )->Option<Value>{
        if id.is_empty()||owner.is_empty()||ttl_ms<=0
            ||scope.is_empty()||scope.len()>4096
            ||!matches!(mode,"read"|"write"){return None;}
        let now=chrono::Utc::now().timestamp_millis();
        let mut conn=self.conn.lock().ok()?;
        let tx=conn.transaction_with_behavior(
            rusqlite::TransactionBehavior::Immediate).ok()?;
        let exists:Option<i64>=tx.query_row(
            "SELECT 1 FROM records WHERE kind='run_lease' AND id=?1",
            [id],|row|row.get(0)).optional().ok()?;
        if exists.is_some(){return None;}
        let blockers:i64=tx.query_row(
            "SELECT COUNT(*) FROM records
             WHERE kind='run_lease'
               AND json_extract(data,'$.workspaceScope')=?1
               AND json_extract(data,'$.status')='active'
               AND json_extract(data,'$.expiresAtMs')>?3
               AND (json_extract(data,'$.accessMode')='write' OR ?2='write')",
            params![scope,mode,now],|row|row.get(0)).ok()?;
        if blockers!=0{return None;}
        let lease=json!({
            "id":id,"owner":owner,"status":"active",
            "workspaceScope":scope,"accessMode":mode,
            "acquiredAtMs":now,"heartbeatAtMs":now,
            "expiresAtMs":now.saturating_add(ttl_ms),
        });
        upsert_tx(&tx,"run_lease",&lease).ok()?;
        tx.commit().ok()?;
        Some(lease)
    }

    pub fn renew_lease(&self, id: &str, owner: &str, ttl_ms: i64) -> Option<Value> {
        if ttl_ms <= 0 { return None; }
        let now = chrono::Utc::now().timestamp_millis();
        let conn = self.conn.lock().ok()?;
        let changed = conn.execute(
            "UPDATE records
             SET data=json_set(data,'$.heartbeatAtMs',?3,'$.expiresAtMs',?4),
                 updated_at=datetime('now')
             WHERE kind='run_lease' AND id=?1
               AND json_extract(data,'$.owner')=?2
               AND json_extract(data,'$.status')='active'
               AND json_extract(data,'$.expiresAtMs') > ?3",
            params![id, owner, now, now.saturating_add(ttl_ms)],
        ).ok()?;
        if changed != 1 { return None; }
        let data: String = conn.query_row(
            "SELECT data FROM records WHERE kind='run_lease' AND id=?1",
            [id], |row| row.get(0),
        ).ok()?;
        serde_json::from_str(&data).ok()
    }

    /// Delete only a lease still owned by THIS precise turn. The previous
    /// two-step patch-then-remove could delete another owner's lease if a
    /// contender acquired it between those operations.
    pub fn release_lease(&self, id: &str, owner: &str) -> bool {
        let Ok(conn) = self.conn.lock() else { return false; };
        conn.execute(
            "DELETE FROM records
             WHERE kind='run_lease' AND id=?1
               AND json_extract(data,'$.owner')=?2
               AND json_extract(data,'$.status')='active'",
            params![id, owner],
        ).is_ok_and(|removed| removed == 1)
    }

    /// Startup recovery must NEVER delete another process's live lease.
    /// Use the expiry predicate within the deletion itself, otherwise a
    /// heartbeat between a read and the delete can revoke a live owner.
    /// The owner argument is retained for existing callers.
    pub fn release_stale_leases(&self, _current_owner: &str) -> usize {
        let now = chrono::Utc::now().timestamp_millis();
        let Ok(conn) = self.conn.lock() else { return 0; };
        conn.execute(
            "DELETE FROM records WHERE kind='run_lease'
               AND (json_extract(data,'$.status')!='active'
                    OR json_extract(data,'$.expiresAtMs') IS NULL
                    OR json_extract(data,'$.expiresAtMs') <= ?1)",
            params![now],
        ).unwrap_or(0)
    }

    #[allow(dead_code)] // used by lease tests and operational inspection
    pub fn active_lease(&self, id: &str) -> Option<Value> {
        self.get("run_lease", id)
            .filter(|lease| lease["status"].as_str() == Some("active"))
    }

    /// Replaces the live database with a consistent snapshot. Callers must put
    /// the engine into maintenance mode first; the connection is swapped under
    /// the same mutex so no query observes a half-written file.
    pub fn replace_database(&self, bytes: &[u8]) -> Result<(), String> {
        let temp = self.path.with_extension("restore.tmp");
        std::fs::write(&temp, bytes).map_err(|error| error.to_string())?;
        self.replace_database_from_staged(&temp, true)
    }

    pub fn replace_database_from_file(&self, source: &Path) -> Result<(), String> {
        self.replace_database_from_staged(source, false)
    }

    /// Validate a complete SQLite snapshot before modifying the active vault
    /// key or closing the live connection. A matching header alone is not
    /// enough: malformed pages can still pass that inexpensive check.
    pub fn validate_restore_snapshot_file(path: &Path) -> Result<(), String> {
        let conn = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .map_err(|error| format!("cannot open restore snapshot: {error}"))?;
        let integrity: String = conn
            .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
            .map_err(|error| format!("cannot read restore snapshot: {error}"))?;
        if integrity != "ok" {
            return Err(format!("restore snapshot failed SQLite integrity check: {integrity}"));
        }
        Ok(())
    }

    fn replace_database_from_staged(&self, temp: &Path, remove_staged: bool) -> Result<(), String> {
        // Prepare and verify a sibling file BEFORE closing the live SQLite
        // handle. Copy errors must never leave the store using :memory:.
        // The final rename swaps a complete file rather than truncating the
        // active database during a partial copy or a full-disk failure.
        let prepared = self
            .path
            .with_extension(format!("restore-{}.tmp", uuid::Uuid::new_v4()));
        let result = (|| {
            std::fs::copy(temp, &prepared).map_err(|error| error.to_string())?;
            std::fs::File::open(&prepared)
                .and_then(|file| file.sync_all())
                .map_err(|error| error.to_string())?;
            Self::validate_restore_snapshot_file(&prepared)?;

            let mut guard = self.conn.lock().map_err(|error| error.to_string())?;
            guard
                .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
                .map_err(|error| error.to_string())?;
            *guard = Connection::open_in_memory().map_err(|error| error.to_string())?;
            let wal = PathBuf::from(format!("{}-wal", self.path.display()));
            let shm = PathBuf::from(format!("{}-shm", self.path.display()));
            let _ = std::fs::remove_file(wal);
            let _ = std::fs::remove_file(shm);
            if let Err(error) = std::fs::rename(&prepared, &self.path) {
                // No replacement happened: restore the original connection.
                *guard = Connection::open(&self.path).map_err(|reopen| {
                    format!("snapshot rename failed ({error}); original database could not reopen: {reopen}")
                })?;
                return Err(format!("snapshot rename failed: {error}"));
            }
            *guard = Connection::open(&self.path).map_err(|error| {
                format!("snapshot was replaced but the new database could not reopen: {error}")
            })?;
            guard
                .execute_batch(
                    "PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000; PRAGMA foreign_keys=ON;",
                )
                .map_err(|error| error.to_string())?;
            Ok(())
        })();
        let _ = std::fs::remove_file(&prepared);
        if remove_staged {
            let _ = std::fs::remove_file(temp);
        }
        result
    }

    /// Consistent online snapshot for a restore drill. `VACUUM INTO` includes
    /// committed WAL content and never exposes a half-written database.
    pub fn backup_to(&self, path: &Path) -> Result<u64, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let _ = std::fs::remove_file(path);
        let target = path.to_string_lossy().to_string();
        let conn = self.conn.lock().unwrap();
        conn.execute("VACUUM INTO ?1", params![target])
            .map_err(|error| format!("backup failed: {error}"))?;
        drop(conn);
        std::fs::metadata(path)
            .map(|meta| meta.len())
            .map_err(|error| error.to_string())
    }

    /// Allocate one durable global sequence and append its event in the SAME
    /// SQLite IMMEDIATE transaction. The clock is seeded from existing logs
    /// once for upgrades; it continues monotonically even after pruning.
    /// No process may replace an earlier event with a reused sequence number.
    pub fn append_event_next(&self, mut value: Value) -> Result<Value, String> {
        let mut conn = self.conn.lock().map_err(|error|error.to_string())?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|error|error.to_string())?;
        tx.execute(
            "INSERT OR IGNORE INTO event_clock(id,last_seq)
             SELECT 1,COALESCE(MAX(seq),0) FROM event_log",
            [],
        ).map_err(|error|error.to_string())?;
        let last:i64=tx.query_row(
            "SELECT last_seq FROM event_clock WHERE id=1",[],|row|row.get(0),
        ).map_err(|error|error.to_string())?;
        let seq=last.checked_add(1).ok_or("Durable event sequence exhausted")?;
        value["seq"]=json!(seq as u64);
        if value["type"]=="record"&&value["runRef"].is_object(){
            let run_ref:dominion_agent_sdk::RunRef=
                serde_json::from_value(value["runRef"].clone()).map_err(|e|e.to_string())?;
            let phase:dominion_agent_sdk::RunPhase=
                serde_json::from_value(value["runState"]["phase"].clone())
                    .map_err(|e|e.to_string())?;
            let kind=value["kind"].as_str().ok_or("Missing run journal kind")?;
            let run_event=dominion_agent_sdk::RunEvent::new(
                seq as u64,run_ref,phase,"record",kind)?;
            value["runEvent"]=serde_json::to_value(run_event)
                .map_err(|e|e.to_string())?;
        }
        tx.execute("UPDATE event_clock SET last_seq=?1 WHERE id=1",params![seq])
            .map_err(|error|error.to_string())?;
        tx.execute(
            "INSERT INTO event_log(seq,data) VALUES(?1,?2)",
            params![seq,value.to_string()],
        ).map_err(|error|error.to_string())?;
        if seq % 256 == 0 {
            tx.execute("DELETE FROM event_log WHERE seq <= ?1",
                params![seq.saturating_sub(2_000)])
                .map_err(|error|error.to_string())?;
        }
        tx.commit().map_err(|error|error.to_string())?;
        Ok(value)
    }

    pub fn events_after(&self, after: u64, limit: usize) -> Vec<Value> {
        let conn = self.conn.lock().unwrap();
        let Ok(mut stmt) = conn.prepare(
            "SELECT seq, data FROM event_log WHERE seq > ?1 ORDER BY seq ASC LIMIT ?2",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map(
            params![after as i64, limit.min(1_000) as i64],
            |row| {
                let seq: i64 = row.get(0)?;
                let data: String = row.get(1)?;
                Ok((seq, data))
            },
        );
        let Ok(rows) = rows else {
            return Vec::new();
        };
        rows.filter_map(|row| {
            let (seq, data) = row.ok()?;
            let mut value: Value = serde_json::from_str(&data).ok()?;
            value["seq"] = json!(seq as u64);
            Some(value)
        })
        .collect()
    }

    /// Read only canonical events for the exact execution. The retention
    /// bounds and page are captured in one SQLite read snapshot.
    pub fn execution_event_page(&self,id:&str,after:u64,limit:usize)->Result<Value,String>{
        let mut conn=self.conn.lock().map_err(|e|e.to_string())?;
        let tx=conn.transaction().map_err(|e|e.to_string())?;
        let (earliest,latest):(Option<i64>,Option<i64>)=tx.query_row(
            "SELECT MIN(seq),MAX(seq) FROM event_log",[],|row|Ok((row.get(0)?,row.get(1)?))
        ).map_err(|e|e.to_string())?;
        let limit=limit.clamp(1,200);
        let after_i64=i64::try_from(after).map_err(|_|"Invalid event cursor")?;
        let mut stmt=tx.prepare(
            "SELECT seq,json_extract(data,'$.runEvent') FROM event_log
             WHERE seq > ?1
               AND json_extract(data,'$.runEvent.runRef.runId') = ?2
               AND json_extract(data,'$.runEvent.sourceJournal') = 'execution'
             ORDER BY seq ASC LIMIT ?3"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map(params![after_i64,id,(limit+1) as i64],|row|{
            Ok((row.get::<_,i64>(0)?,row.get::<_,String>(1)?))
        }).map_err(|e|e.to_string())?;
        let mut events=Vec::new();
        for row in rows {
            let (seq,raw)=row.map_err(|e|e.to_string())?;
            let event:dominion_agent_sdk::RunEvent=serde_json::from_str(&raw)
                .map_err(|e|e.to_string())?;
            if event.event_seq!=seq as u64||event.run_ref.run_id!=id
                ||event.source_journal!="execution"{
                return Err("Invalid durable execution event binding".into());
            }
            events.push(event);
        }
        let more=events.len()>limit;
        events.truncate(limit);
        let next=if more {events.last().map_or(after,|e|e.event_seq)}
            else{after.max(latest.unwrap_or(0).max(0) as u64)};
        let truncated=earliest.is_some_and(|seq|after.saturating_add(1)<seq as u64);
        Ok(json!({"executionId":id,"events":events,"nextAfter":next,
            "hasMore":more,"historyTruncated":truncated,"earliestAvailableSeq":earliest}))
    }

    pub fn last_event_seq(&self) -> u64 {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT COALESCE(MAX(seq), 0) FROM event_log", [], |row| {
            row.get::<_, i64>(0)
        })
        .map(|value| value.max(0) as u64)
        .unwrap_or(0)
    }

    pub fn audit(&self, event: &str, detail: Value) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "INSERT INTO audit(id, event, detail) VALUES(?1, ?2, ?3)",
            params![uuid::Uuid::new_v4().to_string(), event, detail.to_string()],
        );
    }

    /// Aggregates recorded model usage by provider/model/purpose. Streaming
    /// calls may only know a total; `estimatedCalls` keeps that distinction.
    pub fn usage_summary(&self) -> Value {
        let conn = self.conn.lock().unwrap();
        let Ok(mut stmt) = conn.prepare(
            "SELECT detail FROM audit WHERE event='model.usage' ORDER BY rowid DESC LIMIT 5000",
        ) else {
            return json!({"calls":0,"promptTokens":0,"completionTokens":0,"totalTokens":0,"estimatedCalls":0,"groups":[]});
        };
        let rows = stmt.query_map([], |row| row.get::<_, String>(0));
        let Ok(rows) = rows else {
            return json!({"calls":0,"promptTokens":0,"completionTokens":0,"totalTokens":0,"estimatedCalls":0,"groups":[]});
        };
        let mut groups: std::collections::HashMap<String, Value> =
            std::collections::HashMap::new();
        let mut calls = 0u64;
        let mut prompt = 0u64;
        let mut completion = 0u64;
        let mut total = 0u64;
        let mut estimated = 0u64;
        for row in rows.flatten() {
            let Ok(detail) = serde_json::from_str::<Value>(&row) else {
                continue;
            };
            let provider = detail["providerId"].as_str().unwrap_or("");
            let model = detail["model"].as_str().unwrap_or("");
            let purpose = detail["purpose"].as_str().unwrap_or("");
            let key = format!("{provider}\u{1f}{model}\u{1f}{purpose}");
            let entry = groups.entry(key).or_insert_with(|| {
                json!({
                    "providerId": provider,
                    "model": model,
                    "purpose": purpose,
                    "calls": 0,
                    "promptTokens": 0,
                    "completionTokens": 0,
                    "totalTokens": 0,
                    "estimatedCalls": 0,
                })
            });
            calls += 1;
            let prompt_tokens = detail["promptTokens"].as_u64().unwrap_or(0);
            let completion_tokens = detail["completionTokens"].as_u64().unwrap_or(0);
            let total_tokens = detail["totalTokens"].as_u64().unwrap_or(0);
            prompt += prompt_tokens;
            completion += completion_tokens;
            total += total_tokens;
            entry["calls"] = json!(entry["calls"].as_u64().unwrap_or(0) + 1);
            entry["promptTokens"] =
                json!(entry["promptTokens"].as_u64().unwrap_or(0) + prompt_tokens);
            entry["completionTokens"] =
                json!(entry["completionTokens"].as_u64().unwrap_or(0) + completion_tokens);
            entry["totalTokens"] =
                json!(entry["totalTokens"].as_u64().unwrap_or(0) + total_tokens);
            if detail["estimated"].as_bool() == Some(true) {
                estimated += 1;
                entry["estimatedCalls"] =
                    json!(entry["estimatedCalls"].as_u64().unwrap_or(0) + 1);
            }
        }
        let mut groups = groups.into_values().collect::<Vec<_>>();
        groups.sort_by(|a, b| {
            b["totalTokens"]
                .as_u64()
                .unwrap_or(0)
                .cmp(&a["totalTokens"].as_u64().unwrap_or(0))
                .then_with(|| a["providerId"].as_str().cmp(&b["providerId"].as_str()))
        });
        json!({
            "calls": calls,
            "promptTokens": prompt,
            "completionTokens": completion,
            "totalTokens": total,
            "estimatedCalls": estimated,
            "groups": groups,
        })
    }

    /// Token totals for one session, including calls made before usage was
    /// attached to messages. Audit is the durable source of truth.
    pub fn session_model_routes(&self, session_id: &str) -> Result<Vec<Value>, String> {
        let conn=self.conn.lock().unwrap();
        let mut stmt=conn.prepare("SELECT DISTINCT json_extract(detail,'$.providerId'), json_extract(detail,'$.model') FROM audit WHERE event='model.usage' AND json_extract(detail,'$.sessionId')=?1").map_err(|e|e.to_string())?;
        let rows=stmt.query_map([session_id],|row|Ok(json!({"providerId":row.get::<_,String>(0)?,"model":row.get::<_,String>(1)?}))).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    pub fn session_usage(&self, session_id: &str) -> Value {
        let conn = self.conn.lock().unwrap();
        let summary = conn.query_row(
            "SELECT COUNT(*),
                    COALESCE(SUM(CAST(json_extract(detail,'$.promptTokens') AS INTEGER)),0),
                    COALESCE(SUM(CAST(json_extract(detail,'$.completionTokens') AS INTEGER)),0),
                    COALESCE(SUM(CAST(json_extract(detail,'$.totalTokens') AS INTEGER)),0),
                    COALESCE(SUM(CASE WHEN json_extract(detail,'$.estimated')=1 THEN 1 ELSE 0 END),0),
                    COALESCE(SUM(CASE WHEN json_type(detail,'$.cachedPromptTokens')='integer'
                        THEN CAST(json_extract(detail,'$.cachedPromptTokens') AS INTEGER) ELSE 0 END),0),
                    COALESCE(SUM(CASE WHEN json_type(detail,'$.cachedPromptTokens')='integer'
                        THEN 1 ELSE 0 END),0),
                    COALESCE(SUM(CASE WHEN json_type(detail,'$.cachedPromptTokens')='integer'
                        THEN CAST(json_extract(detail,'$.promptTokens') AS INTEGER)
                             - CAST(json_extract(detail,'$.cachedPromptTokens') AS INTEGER)
                        ELSE 0 END),0)
             FROM audit
             WHERE event='model.usage' AND json_extract(detail,'$.sessionId')=?1",
            [session_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i64>(7)?,
                ))
            },
        );
        match summary {
            Ok((calls, prompt, completion, total, estimated, cached, reported, new_known)) => json!({
                "calls": calls.max(0),
                "promptTokens": prompt.max(0),
                "completionTokens": completion.max(0),
                "totalTokens": total.max(0),
                "estimatedCalls": estimated.max(0),
                "cachedPromptTokensKnown": cached.max(0),
                "newPromptTokensKnown": new_known.max(0),
                "cacheReportedCalls": reported.max(0),
                "cacheUnknownCalls": (calls-reported).max(0),
            }),
            Err(_) => json!({
                "calls":0,"promptTokens":0,"completionTokens":0,"totalTokens":0,
                "estimatedCalls":0,"cachedPromptTokensKnown":0,"newPromptTokensKnown":0,
                "cacheReportedCalls":0,"cacheUnknownCalls":0,
            }),
        }
    }

    pub fn recent_audit(&self, limit: usize) -> Vec<Value> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn
            .prepare("SELECT id, event, detail, created_at FROM audit ORDER BY rowid DESC LIMIT ?1")
        {
            Ok(stmt) => stmt,
            Err(_) => return Vec::new(),
        };
        let rows = match stmt.query_map([limit.min(500) as i64], |row| {
            let detail: String = row.get(2)?;
            Ok(json!({
                "id": row.get::<_, String>(0)?,
                "event": row.get::<_, String>(1)?,
                "detail": serde_json::from_str::<Value>(&detail).unwrap_or(Value::Null),
                "createdAt": row.get::<_, String>(3)?,
            }))
        }) {
            Ok(rows) => rows,
            Err(_) => return Vec::new(),
        };
        rows.filter_map(|row| row.ok()).collect()
    }

    pub fn set_secret(&self, name: &str, sealed: &str) {
        let conn = self.conn.lock().unwrap();
        let _ = upsert_secret(&conn, name, sealed);
    }

    pub fn get_secret(&self, name: &str) -> Option<String> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT value FROM secrets WHERE name=?1", [name], |row| {
            row.get::<_, String>(0)
        })
        .optional()
        .ok()
        .flatten()
    }

    pub fn all_secrets(&self) -> Vec<(String, String)> {
        let conn = self.conn.lock().unwrap();
        let Ok(mut stmt) = conn.prepare("SELECT name, value FROM secrets ORDER BY name") else {
            return Vec::new();
        };
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        });
        rows.map(|rows| rows.filter_map(|row| row.ok()).collect())
            .unwrap_or_default()
    }

    pub fn has_secret(&self, name: &str) -> bool {
        self.get_secret(name).is_some()
    }

    pub fn remove_secret(&self, name: &str) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute("DELETE FROM secrets WHERE name=?1", [name]);
    }
}

fn insert_message(conn: &Connection, message: &Value) -> Option<String> {
    use sha2::Digest;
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
    let payload=query_message(conn,&id)?.to_string();
    let digest=format!("{:x}",sha2::Sha256::digest(payload.as_bytes()));
    conn.execute("INSERT OR IGNORE INTO message_archive(id,session_id,role,payload,sha256) VALUES(?1,?2,?3,?4,?5)",params![id,session_id,role,payload,digest]).ok()?;
    Some(id)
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
#[path = "sqlite/tests.rs"]
mod tests;
