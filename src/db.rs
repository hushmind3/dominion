use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

struct RemoveFileOnDrop(PathBuf);
impl Drop for RemoveFileOnDrop {
    fn drop(&mut self){let _=std::fs::remove_file(&self.0);}
}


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

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            if path.exists(){
                std::fs::set_permissions(path,std::fs::Permissions::from_mode(0o600))
                    .map_err(|error|rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
            }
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
                 id TEXT PRIMARY KEY, session_id TEXT NOT NULL, role TEXT NOT NULL,
                 payload TEXT NOT NULL, sha256 TEXT NOT NULL,
                 archived_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             CREATE INDEX IF NOT EXISTS idx_message_archive_session
                 ON message_archive(session_id,archived_at);
             CREATE TABLE IF NOT EXISTS attachment_blobs(
                 id TEXT PRIMARY KEY, data BLOB NOT NULL, sha256 TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             CREATE TABLE IF NOT EXISTS memory_transitions(
                 id TEXT PRIMARY KEY, partition_key TEXT NOT NULL, agent_id TEXT NOT NULL,
                 memory_key TEXT NOT NULL, from_memory_id TEXT NOT NULL, to_memory_id TEXT NOT NULL,
                 occurred_at TEXT NOT NULL, transition_kind TEXT NOT NULL,
                 source_message_ids TEXT NOT NULL, evidence_quote TEXT NOT NULL,
                 before_snapshot TEXT NOT NULL, after_snapshot TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_memory_transition_key_time
                 ON memory_transitions(partition_key,agent_id,memory_key,occurred_at);
             CREATE TRIGGER IF NOT EXISTS memory_transitions_no_update BEFORE UPDATE ON memory_transitions BEGIN
                 SELECT RAISE(ABORT,'memory transition ledger is append-only'); END;
             CREATE TRIGGER IF NOT EXISTS memory_transitions_no_delete BEFORE DELETE ON memory_transitions BEGIN
                 SELECT RAISE(ABORT,'memory transition ledger is append-only'); END;
             CREATE TABLE IF NOT EXISTS audit(
                 id TEXT PRIMARY KEY,
                 event TEXT NOT NULL,
                 detail TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             -- Session usage is read repeatedly during active jobs. A filtered
             -- expression index avoids scanning the
             -- entire lifetime audit log on every progress poll. Corrupt
             -- legacy entries stay untouched and are excluded safely.
             CREATE INDEX IF NOT EXISTS idx_audit_usage_session
                 ON audit(json_extract(detail,'$.sessionId'))
                 WHERE event='model.usage' AND json_valid(detail);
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
             CREATE INDEX IF NOT EXISTS idx_sdk_extension_request_app
                 ON records(json_extract(data,'$.appId'),created_at DESC)
                 WHERE kind='sdk_extension_request';
             CREATE INDEX IF NOT EXISTS idx_sdk_extension_job
                 ON records(CASE WHEN json_valid(data)
                     THEN json_extract(data,'$.input.sdkExtension.id') END,created_at DESC)
                 WHERE kind='job' AND json_valid(data);
             CREATE INDEX IF NOT EXISTS idx_job_status
                 ON records(json_extract(data,'$.status'))
                 WHERE kind='job' AND json_extract(data,'$.status') IN ('queued','running');
             CREATE INDEX IF NOT EXISTS idx_operation_run
                 ON records(json_extract(data,'$.runId'))
                 WHERE kind='execution_operation';
             CREATE INDEX IF NOT EXISTS idx_operation_session
                 ON records(json_extract(data,'$.sessionId'))
                 WHERE kind='execution_operation';
             -- Effect admission is called on every mutating tool. Read only
             -- same-resource version history and exact effect retries instead
             -- of deserializing every operation in a long-lived session.
             CREATE INDEX IF NOT EXISTS idx_operation_session_resource
                 ON records(json_extract(data,'$.sessionId'),
                            json_extract(data,'$.resourceKey'), updated_at DESC)
                 WHERE kind='execution_operation';
             CREATE INDEX IF NOT EXISTS idx_operation_session_effect
                 ON records(json_extract(data,'$.sessionId'),
                            json_extract(data,'$.effectId'), updated_at DESC)
                 WHERE kind='execution_operation';
             CREATE INDEX IF NOT EXISTS idx_algorithm_kind
                 ON records(json_extract(data,'$.kind'))
                 WHERE kind='algorithm';
             CREATE INDEX IF NOT EXISTS idx_execution_task
                 ON records(json_extract(data,'$.taskId'))
                 WHERE kind='execution';
             -- Bounded Activity history: fast newest-first paging without
             -- deserializing every completed execution or its evidence.
             CREATE INDEX IF NOT EXISTS idx_execution_started
                 ON records(COALESCE(json_extract(data,'$.startedAt'),
                                     json_extract(data,'$.createdAt'),created_at) DESC,id DESC)
                 WHERE kind='execution';
             -- Only work records for one immutable owner instruction may be
             -- injected into a speaker's context. Never scan all room history.
             CREATE INDEX IF NOT EXISTS idx_room_work_scope
                 ON records(json_extract(data,'$.roomId'),
                            json_extract(data,'$.sourceMessageId'))
                 WHERE kind='room_work_item';",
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

    /// Stable, bounded execution listing. The partial expression index
    /// makes this independent of the lifetime execution record count.
    pub fn execution_page(&self,limit:usize,offset:usize)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='execution'
             ORDER BY COALESCE(json_extract(data,'$.startedAt'),
                               json_extract(data,'$.createdAt'),created_at) DESC,id DESC
             LIMIT ?1 OFFSET ?2"
        ).map_err(|error|error.to_string())?;
        let limit=i64::try_from(limit.clamp(1,1000)).unwrap_or(1000);
        let offset=i64::try_from(offset).unwrap_or(i64::MAX);
        let rows=stmt.query_map(params![limit,offset],record_from_row)
            .map_err(|error|error.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|error|error.to_string())
    }

    /// Short-circuit scope-aware existence checks without allocating every
    /// saved memory/experience record on unrelated ordinary Chat turns. Each
    /// candidate is interpreted through the same JSON record contract as all().
    /// Callers must not invoke another Store method from the predicate while
    /// this SQLite connection is held.
    pub fn any_record_matching(
        &self, kind: &str, mut predicate: impl FnMut(&Value) -> bool
    ) -> Result<bool, String> {
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let mut statement=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind=?1 ORDER BY updated_at DESC"
        ).map_err(|error|error.to_string())?;
        let mut rows=statement.query([kind]).map_err(|error|error.to_string())?;
        while let Some(row)=rows.next().map_err(|error|error.to_string())? {
            let value=record_from_row(row).map_err(|error|error.to_string())?;
            if predicate(&value) { return Ok(true); }
        }
        Ok(false)
    }

    /// Hot-path domain-scoped algorithm lookup. Historical statistics and
    /// unrelated kinds are not deserialized for every agent/tool decision.
    /// The partial expression index preserves existing JSON record schema.
    pub fn algorithms_for_kind(&self, kind: &str) -> Result<Vec<Value>, String> {
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let mut statement=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='algorithm' AND json_extract(data,'$.kind')=?1
             ORDER BY id",
        ).map_err(|error|error.to_string())?;
        let rows=statement.query_map([kind],record_from_row)
            .map_err(|error|error.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|error|error.to_string())
    }

    /// Queue worker read: the indexed active subset, not every historical
    /// completed/cancelled/failed job. Old SQLite data remains untouched.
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

    /// Query running checkpoints only; historical records remain untouched.
    pub fn running_recovery_records(&self,kind:&str)->Result<Vec<Value>,String>{
        let sql=match kind{
            "execution"=>"SELECT data,id,created_at,updated_at FROM records
                WHERE kind='execution' AND json_extract(data,'$.status')='running'",
            "execution_operation"=>"SELECT data,id,created_at,updated_at FROM records
                WHERE kind='execution_operation' AND json_extract(data,'$.status')='running'",
            _=>return Err(format!("unsupported recovery kind: {kind}")),
        };
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(sql).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([],record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// A tool's sessionId can be absent: inherit it from the owning execution.
    /// Uncertain external effects must block unsafe replay after restart.
    pub fn uncertain_effect_sessions(&self)
        ->Result<std::collections::HashSet<String>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "WITH uncertain AS (
                SELECT data FROM records WHERE kind='execution_operation'
                  AND (json_extract(data,'$.outcomeUnknown')=1
                    OR json_extract(data,'$.status')='running'
                    OR json_extract(data,'$.effectState') IN
                        ('prepared','started','effect_unknown','needs_review'))
             )
             SELECT session FROM (
                SELECT json_extract(data,'$.sessionId') AS session FROM uncertain
                UNION
                SELECT json_extract(ex.data,'$.sessionId') AS session
                FROM uncertain AS op
                JOIN records AS ex ON ex.kind='execution'
                    AND ex.id=json_extract(op.data,'$.runId')
             ) WHERE session IS NOT NULL AND session!=''"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([],|row|row.get::<_,String>(0))
            .map_err(|e|e.to_string())?;
        rows.collect::<Result<std::collections::HashSet<_>,_>>()
            .map_err(|e|e.to_string())
    }

    /// Main Home UI polls per-job progress frequently. Read only executions
    /// for the one owning session instead of materializing all engine runs for
    /// every card, and propagate database failures rather than fabricating
    /// an empty progress state.
    pub fn session_executions(&self, session_id: &str) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().unwrap();
        let mut statement = conn.prepare(
            "SELECT data, id, created_at, updated_at FROM records
             WHERE kind='execution' AND json_extract(data,'$.sessionId')=?1
             ORDER BY created_at ASC, id ASC",
        ).map_err(|error| error.to_string())?;
        let rows = statement.query_map([session_id], record_from_row)
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
    }

    /// Only this session's execution effects, in newest-first order.
    pub fn session_operations(&self, session_id:&str) -> Result<Vec<Value>, String> {
        let conn=self.conn.lock().unwrap();
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='execution_operation' AND json_extract(data,'$.sessionId')=?1
             ORDER BY updated_at DESC,id DESC"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([session_id],record_from_row)
            .map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Exact resource-version and effect-retry scope, newest first.
    /// UNION ALL keeps both partial expression indexes eligible, while the
    /// second arm excludes resources already returned by the first. This
    /// preserves every earlier unresolved effect without a lossy LIMIT.
    pub fn related_effect_operations(
        &self,
        session_id: &str,
        resource_key: Option<&str>,
        effect_id: Option<&str>,
    ) -> Result<Vec<Value>, String> {
        if resource_key.is_none() && effect_id.is_none() {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().map_err(|error| error.to_string())?;
        let mut statement = conn.prepare(
            "SELECT data,id,created_at,updated_at FROM (
                SELECT data,id,created_at,updated_at FROM records
                WHERE kind='execution_operation'
                  AND json_extract(data,'$.sessionId')=?1
                  AND json_extract(data,'$.resourceKey')=?2
                UNION ALL
                SELECT data,id,created_at,updated_at FROM records
                WHERE kind='execution_operation'
                  AND json_extract(data,'$.sessionId')=?1
                  AND json_extract(data,'$.effectId')=?3
                  AND (?2 IS NULL OR json_extract(data,'$.resourceKey') IS NOT ?2)
             ) ORDER BY updated_at DESC,id DESC"
        ).map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(params![session_id, resource_key, effect_id], record_from_row)
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
    }

    /// Resume only snapshots of the requested task, not all executions.
    pub fn task_executions(&self, task_id:&str) -> Result<Vec<Value>, String> {
        let conn=self.conn.lock().unwrap();
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='execution' AND json_extract(data,'$.taskId')=?1
             ORDER BY created_at DESC,id DESC"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([task_id],record_from_row)
            .map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Bounded, indexed workboard reads. A room ID alone is not sufficient:
    /// owner turns are immutable, isolated scopes even within one room.
    pub fn room_work_items(
        &self, room_id: &str, source_id: &str, limit: usize,
    ) -> Result<Vec<Value>, String> {
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='room_work_item'
             AND json_extract(data,'$.roomId')=?1
             AND json_extract(data,'$.sourceMessageId')=?2
             ORDER BY CAST(json_extract(data,'$.step') AS INTEGER) DESC,id DESC
             LIMIT ?3"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map(
            params![room_id,source_id,limit.clamp(1,48) as i64],
            record_from_row,
        ).map_err(|e|e.to_string())?;
        let mut items=rows.collect::<Result<Vec<_>,_>>()
            .map_err(|e|e.to_string())?;
        items.reverse();
        // The first committed observation anchors long group discussions.
        // Keep it when the indexed tail window is full, replacing only
        // the oldest tail entry; memory/SQL response stays strictly bounded.
        if limit>=3 && items.len()>=limit.clamp(1,48){
            let first=conn.query_row(
                "SELECT data,id,created_at,updated_at FROM records
                 WHERE kind='room_work_item'
                   AND json_extract(data,'$.roomId')=?1
                   AND json_extract(data,'$.sourceMessageId')=?2
                 ORDER BY CAST(json_extract(data,'$.step') AS INTEGER) ASC,id ASC
                 LIMIT 1",
                params![room_id,source_id],record_from_row,
            ).optional().map_err(|e|e.to_string())?;
            if let Some(first)=first {
                if items.iter().all(|item|item["id"]!=first["id"]){
                    items.remove(0);
                    items.insert(0,first);
                }
            }
        }
        Ok(items)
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

    /// Bounded native trace read for 2026 HarnessFix-style failure provenance.
    /// Uses the existing partial index idx_operation_run rather than scanning
    /// all session operations or materializing every execution record.
    pub fn recent_execution_operations(
        &self,
        run_id: &str,
        limit: usize,
    ) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut statement = conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='execution_operation' AND json_extract(data,'$.runId')=?1
             ORDER BY CAST(json_extract(data,'$.opSeq') AS INTEGER) DESC, id DESC
             LIMIT ?2",
        ).map_err(|error| error.to_string())?;
        let rows = statement.query_map(params![run_id, limit.clamp(1, 96) as i64], record_from_row)
            .map_err(|error| error.to_string())?;
        let mut operations = rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        operations.reverse();
        Ok(operations)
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

    /// Atomically charge one extension grant, persist its retry receipt, and
    /// enqueue the isolated text job. A concurrent retry returns the original
    /// job without spending quota or generating another model request.
    pub fn claim_extension_job(&self,grant_id:&str,generation:&str,key:&str,
        fingerprint:&str,job:&Value)->Result<(Value,bool),String>{
        let mut conn=self.conn.lock().map_err(|e|e.to_string())?;
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(|e|e.to_string())?;
        let raw:Option<String>=tx.query_row("SELECT data FROM records WHERE kind='sdk_extension_grant' AND id=?1",[grant_id],|r|r.get(0)).optional().map_err(|e|e.to_string())?;
        let mut grant:Value=serde_json::from_str(&raw.ok_or("grant_revoked")?).map_err(|e|e.to_string())?;
        if grant["generation"].as_str()!=Some(generation){return Err("grant_revoked".into())}
        let prior:Option<String>=tx.query_row("SELECT data FROM records WHERE kind='sdk_extension_job_claim' AND id=?1",[key],|r|r.get(0)).optional().map_err(|e|e.to_string())?;
        if let Some(prior)=prior{
            let claim:Value=serde_json::from_str(&prior).map_err(|e|e.to_string())?;
            if claim["fingerprint"]!=fingerprint||claim["generation"]!=generation{return Err("retry_conflict".into())}
            let id=claim["jobId"].as_str().ok_or("invalid_claim")?;
            let raw:Option<String>=tx.query_row("SELECT data FROM records WHERE kind='job' AND id=?1",[id],|r|r.get(0)).optional().map_err(|e|e.to_string())?;
            let saved=raw.ok_or("job_missing")?;
            return Ok((serde_json::from_str(&saved).map_err(|e|e.to_string())?,false))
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

    pub fn transition_memory(&self, saved: &Value, previous: &[Value], transitions: &[Value]) -> Result<(), String> {
        let mut conn=self.conn.lock().map_err(|e|e.to_string())?;
        let tx=conn.transaction().map_err(|e|e.to_string())?;
        upsert_tx(&tx,"memory",saved)?;
        for record in previous { upsert_tx(&tx,"memory",record)?; }
        for event in transitions {
            tx.execute("INSERT OR IGNORE INTO memory_transitions
                (id,partition_key,agent_id,memory_key,from_memory_id,to_memory_id,occurred_at,transition_kind,source_message_ids,evidence_quote,before_snapshot,after_snapshot)
                VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",params![
                event["id"].as_str().ok_or("transition id missing")?,event["partitionKey"].as_str().unwrap_or("local"),
                event["agentId"].as_str().unwrap_or("default"),event["key"].as_str().ok_or("transition key missing")?,
                event["fromMemoryId"].as_str().ok_or("transition source missing")?,event["toMemoryId"].as_str().ok_or("transition target missing")?,
                event["occurredAt"].as_str().ok_or("transition time missing")?,event["kind"].as_str().unwrap_or("superseded"),
                event["sourceMessageIds"].to_string(),event["evidenceQuote"].as_str().unwrap_or(""),event["before"].to_string(),event["after"].to_string()
            ]).map_err(|e|e.to_string())?;
        }
        tx.commit().map_err(|e|e.to_string())
    }

    /// Owner memory correction is an atomic compare-and-supersede action.
    /// A second editor holding an older snapshot cannot resurrect an obsolete
    /// fact or orphan another active replacement. Transition evidence and
    /// both records share the same SQLite commit.
    pub fn revise_memory_if_active(
        &self, original:&Value, superseded:&Value, replacement:&Value, event:&Value
    )->Result<bool,String>{
        let id=original["id"].as_str().ok_or("memory id is required")?;
        let mut conn=self.conn.lock().map_err(|error|error.to_string())?;
        let tx=conn.transaction().map_err(|error|error.to_string())?;
        let saved:Option<String>=tx.query_row(
            "SELECT data FROM records WHERE kind='memory' AND id=?1",
            [id],|row|row.get(0)
        ).optional().map_err(|error|error.to_string())?;
        let Some(saved)=saved else{return Ok(false);};
        let current:Value=serde_json::from_str(&saved).map_err(|error|error.to_string())?;
        if current["status"].as_str().unwrap_or("active")!="active"
            ||["text","scope","agentId","sessionId","partitionKey",
                "key","transitionKey","type","expiresAt","validUntil",
                "verification","sourceMessageIds","supersededBy"]
                .iter().any(|field|current[*field]!=original[*field]){
            return Ok(false);
        }
        // Preserve retrieval usage counters or telemetry updated between the
        // editor's read and the transaction; only lifecycle fields change.
        let mut retired=current;
        for name in ["status","supersededBy","supersededAt",
            "validUntil","transitionKey"]{
            retired[name]=superseded[name].clone();
        }
        upsert_tx(&tx,"memory",&retired)?;
        upsert_tx(&tx,"memory",replacement)?;
        tx.execute("INSERT INTO memory_transitions
            (id,partition_key,agent_id,memory_key,from_memory_id,to_memory_id,
             occurred_at,transition_kind,source_message_ids,evidence_quote,before_snapshot,after_snapshot)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",params![
                event["id"].as_str().ok_or("transition id missing")?,
                event["partitionKey"].as_str().unwrap_or("local"),
                event["agentId"].as_str().unwrap_or("default"),
                event["key"].as_str().ok_or("transition key missing")?,
                event["fromMemoryId"].as_str().ok_or("transition origin missing")?,
                event["toMemoryId"].as_str().ok_or("transition target missing")?,
                event["occurredAt"].as_str().ok_or("transition time missing")?,
                event["kind"].as_str().unwrap_or("owner_edit"),
                event["sourceMessageIds"].to_string(),
                event["evidenceQuote"].as_str().unwrap_or(""),
                event["before"].to_string(),event["after"].to_string()
            ]).map_err(|error|error.to_string())?;
        tx.commit().map_err(|error|error.to_string())?;
        Ok(true)
    }

    pub fn memory_transitions(&self, partition: &str, agent: &str, key: &str) -> Vec<Value> {
        let Ok(conn)=self.conn.lock() else{return Vec::new()};
        let Ok(mut stmt)=conn.prepare("SELECT id,from_memory_id,to_memory_id,occurred_at,transition_kind,source_message_ids,evidence_quote,before_snapshot,after_snapshot FROM memory_transitions WHERE partition_key=?1 AND agent_id=?2 AND memory_key=?3 ORDER BY occurred_at,id") else{return Vec::new()};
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
            .any(|item| item["executionId"].as_str() == Some(execution_id.as_str()))
        {
            attempts.push(attempt.clone());
        }
        upsert_tx(&tx, "task_episode", &episode).ok()?;
        tx.commit().ok()?;
        drop(conn);
        self.get("execution", &execution_id)
    }

    /// Compare-and-patch under the connection lock, used to claim queued work.
    /// SQLite IMMEDIATE transaction makes the compare+write linearizable
    /// across independently opened database connections, not just threads
    /// sharing one Store mutex. The same primitive owns claims, cancellation,
    /// steering and restart reconciliation.
    pub fn patch_if(
        &self,
        kind: &str,
        id: &str,
        field: &str,
        expected: &Value,
        patch: &Value,
    ) -> Option<Value> {
        let changes=patch.as_object()?;
        let mut conn=self.conn.lock().ok()?;
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).ok()?;
        let mut record=tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind=?1 AND id=?2",
            params![kind,id],record_from_row,
        ).ok()?;
        if record.get(field).unwrap_or(&Value::Null)!=expected {return None;}
        for (key,value) in changes{
            if key!="id"{record[key]=value.clone();}
        }
        tx.execute(
            "UPDATE records SET data=?3,updated_at=datetime('now') WHERE kind=?1 AND id=?2",
            params![kind,id,record.to_string()],
        ).ok()?;
        tx.commit().ok()?;
        Some(record)
    }

    /// Advance a provider route and participant cursor as one durable event.
    /// The second guard must not leave a half-committed first row behind:
    /// SQLite rolls back both writes on any failed compare or update.
    pub fn patch_pair_if(
        &self,
        first: (&str, &str, &Value, &Value),
        second: (&str, &str, &Value, &Value),
    ) -> Option<()> {
        let mut conn = self.conn.lock().ok()?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).ok()?;
        for (kind, id, guards, patch) in [first, second] {
            let guards = guards.as_object()?;
            let changes = patch.as_object()?;
            // The method is for cursor/progress patches, not record reparenting.
            if changes.keys().any(|key| matches!(
                key.as_str(), "id" | "kind" | "sessionId" | "agentId"
            )) {
                return None;
            }
            let mut record = tx.query_row(
                "SELECT data,id,created_at,updated_at FROM records WHERE kind=?1 AND id=?2",
                params![kind, id],
                record_from_row,
            ).ok()?;
            if guards.iter().any(|(field, expected)| {
                record.get(field).unwrap_or(&Value::Null) != expected
            }) {
                return None;
            }
            for (field, value) in changes {
                record[field] = value.clone();
            }
            tx.execute(
                "UPDATE records SET data=?3,updated_at=datetime('now') WHERE kind=?1 AND id=?2",
                params![kind, id, record.to_string()],
            ).ok()?;
        }
        tx.commit().ok()
    }

    /// The running job attempt, not merely the job ID, owns all progress
    /// and terminal transitions. A stale async provider/tool worker cannot
    /// write after cancellation or after the dispatcher requeues an attempt.
    /// Keeps the existing nested videoState merge for legacy record fidelity.
    pub fn checkpoint_running_job(
        &self,id:&str,expected_attempt:u64,expected_epoch:u64,patch:&Value,
    )->Option<Value>{
        let changes=patch.as_object()?;
        if changes.contains_key("id")||changes.contains_key("cancelRequested")
            ||changes.contains_key("kind")||changes.contains_key("input")
            ||changes.contains_key("runEpoch"){
            return None;
        }
        // Only the native deferred-job path may release a running attempt
        // back to queued and refund its not-yet-executed admission count.
        // Other patches may not silently rewrite the owner attempt number.
        if let Some(proposed)=changes.get("attempts"){
            if changes.get("status").and_then(Value::as_str)!=Some("queued")
                ||proposed.as_u64()!=Some(expected_attempt.saturating_sub(1)){
                return None;
            }
        }
        let mut conn=self.conn.lock().ok()?;
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).ok()?;
        let mut record=tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind='job' AND id=?1",
            [id],record_from_row,
        ).ok()?;
        if record["status"]!="running" || record["cancelRequested"]==true
            || record["attempts"].as_u64().unwrap_or(0)!=expected_attempt
            || record["runEpoch"].as_u64().unwrap_or(0)!=expected_epoch{
            return None;
        }
        for (key,value) in changes {
            if key=="videoState"{
                if let (Some(current),Some(update))=(
                    record.get_mut(key).and_then(Value::as_object_mut),
                    value.as_object()
                ){
                    for (field,next) in update{
                        current.insert(field.clone(),next.clone());
                    }
                    continue;
                }
            }
            record[key]=value.clone();
        }
        tx.execute(
            "UPDATE records SET data=?2,updated_at=datetime('now') WHERE kind='job' AND id=?1",
            params![id,record.to_string()],
        ).ok()?;
        tx.commit().ok()?;
        Some(record)
    }

    /// Atomically merge a checkpoint against the latest persisted record.
    /// Guards are checked inside the same SQLite connection lock that writes
    /// the result. Nested object keys merge against the *fresh* record, so
    /// concurrent workers cannot drop a scene plan, receipt, or progress field.
    /// Callers own the allowed-state policy; the database only enforces it.
    pub fn patch_if_all_merge(
        &self,
        kind: &str,
        id: &str,
        guards: &[(&str, &Value)],
        patch: &Value,
        nested_objects: &[&str],
    ) -> Option<Value> {
        let changes=patch.as_object()?;
        let mut conn=self.conn.lock().ok()?;
        // A process-local mutex cannot serialize a separate application
        // process running recovery/cancellation against this connection.
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).ok()?;
        let mut record=tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind=?1 AND id=?2",
            params![kind,id],record_from_row,
        ).ok()?;
        if guards.iter().any(|(key,expected)|
            record.get(*key).unwrap_or(&Value::Null)!=*expected){
            return None;
        }
        for (key,value) in changes{
            if key=="id"{continue;}
            if nested_objects.iter().any(|nested|*nested==key.as_str()){
                if let (Some(current),Some(update))=(
                    record.get_mut(key).and_then(Value::as_object_mut),value.as_object()){
                    for (field,next) in update {
                        current.insert(field.clone(),next.clone());
                    }
                    continue;
                }
            }
            record[key]=value.clone();
        }
        tx.execute(
            "UPDATE records SET data=?3,updated_at=datetime('now') WHERE kind=?1 AND id=?2",
            params![kind,id,record.to_string()],
        ).ok()?;
        tx.commit().ok()?;
        Some(record)
    }

    /// Atomic UI team admission: a paused or cancelled parent cannot race a
    /// newly claimed native worker. Both rows share SQLite IMMEDIATE fencing.
    pub fn claim_managed_team_member(
        &self,id:&str,team_id:&str,expected_status:&str,patch:&Value,
    )->Option<Value>{
        let changes=patch.as_object()?;
        let mut conn=self.conn.lock().ok()?;
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).ok()?;
        let team=tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind='managed_team' AND id=?1",
            [team_id],record_from_row,
        ).ok()?;
        if team["status"]!="running" ||team["cancelRequested"]==true{return None;}
        let mut child=tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind='managed_team_task' AND id=?1",
            [id],record_from_row,
        ).ok()?;
        if child["teamId"]!=team_id ||child["leadSessionId"]!=team["leadSessionId"]
            ||child["status"]!=expected_status{return None;}
        for (key,value) in changes{
            if key=="id" ||key=="teamId" ||key=="leadSessionId" ||key=="nodeId"{return None;}
            child[key]=value.clone();
        }
        tx.execute(
            "UPDATE records SET data=?2,updated_at=datetime('now') WHERE kind='managed_team_task' AND id=?1",
            params![id,child.to_string()],
        ).ok()?;
        tx.commit().ok()?;
        Some(child)
    }

    /// A remote artifact claim and its owning Team's live status are checked
    /// in one SQLite IMMEDIATE transaction. A cancelled Lead cannot race a
    /// file merge that has not yet acquired effect ownership.
    pub fn claim_remote_artifact_if_team_running(
        &self,task_id:&str,team_id:&str,patch:&Value,
    )->Option<Value>{
        let changes=patch.as_object()?;
        let mut conn=self.conn.lock().ok()?;
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).ok()?;
        let parent=tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind='managed_team' AND id=?1",
            [team_id],record_from_row,
        ).ok()?;
        if parent["status"]!="running" || parent["cancelRequested"]==true{return None;}
        let mut task=tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind='remote_task' AND id=?1",
            [task_id],record_from_row,
        ).ok()?;
        if task["teamId"]!=team_id || task["status"]!="completed"
            || task["artifactApplyStatus"]!="pending"{return None;}
        for (key,value) in changes{
            if matches!(key.as_str(),"id"|"teamId"|"workerId"|"artifactPaths"|"artifacts"){
                return None;
            }
            task[key]=value.clone();
        }
        tx.execute(
            "UPDATE records SET data=?2,updated_at=datetime('now') WHERE kind='remote_task' AND id=?1",
            params![task_id,task.to_string()],
        ).ok()?;
        tx.commit().ok()?;
        Some(task)
    }

    /// Task Team child ownership is admitted only while its *parent run*
    /// remains live. The parent check and child CAS share one SQLite IMMEDIATE
    /// transaction, including when cancellation races a second engine process.
    /// This prevents a read-then-claim gap across separate database connections.
    pub fn patch_team_work_if_parent_running(
        &self, id:&str, guards:&[(&str,&Value)], patch:&Value,
    )->Option<Value>{
        let changes=patch.as_object()?;
        if changes.keys().any(|key|matches!(key.as_str(),
            "id"|"kind"|"executionId"|"sessionId"|"teamNodeId"
            |"programRevision"|"index"|"nodeId"|"nodeType"|"requestedAgentId")){
            return None;
        }
        let mut conn=self.conn.lock().ok()?;
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).ok()?;
        let mut work=tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind='task_team_work' AND id=?1",
            [id],record_from_row,
        ).ok()?;
        if guards.iter().any(|(key,expected)|
            work.get(*key).unwrap_or(&Value::Null)!=*expected){
            return None;
        }
        let run_id=work["executionId"].as_str()?;
        let parent=tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind='execution' AND id=?1",
            [run_id],record_from_row,
        ).ok()?;
        if parent["status"]!="running"
            || parent["sessionId"]!=work["sessionId"]
            || parent["cancelRequested"]==true
            || matches!(parent["phase"].as_str(),
                Some("cancelled"|"interrupted"|"failed"|"succeeded")){
            return None;
        }
        for (key,value) in changes{
            work[key]=value.clone();
        }
        tx.execute(
            "UPDATE records SET data=?2,updated_at=datetime('now') WHERE kind='task_team_work' AND id=?1",
            params![id,work.to_string()],
        ).ok()?;
        tx.commit().ok()?;
        Some(work)
    }

    /// Create a completed Task Team result only while the exact parent
    /// execution still owns the run. The parent status check and insertion
    /// share a single IMMEDIATE SQLite transaction: cancellation cannot race
    /// between a read-only parent check and publishing a successful team.
    pub fn put_team_result_if_parent_running(&self, result: &Value) -> Option<Value> {
        let id = result["id"].as_str().filter(|id| !id.is_empty())?;
        let execution_id = result["executionId"].as_str().filter(|id| !id.is_empty())?;
        let session_id = result["sessionId"].as_str().filter(|id| !id.is_empty())?;
        if result["kind"] != "program_task_team" || result["status"] != "completed"
            || result["programRevision"].as_str().is_none_or(str::is_empty)
            || result["teamNodeId"].as_str().is_none_or(str::is_empty)
        {
            return None;
        }
        let mut conn = self.conn.lock().ok()?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).ok()?;
        let parent = tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind='execution' AND id=?1",
            [execution_id], record_from_row,
        ).ok()?;
        if parent["status"] != "running" || parent["sessionId"] != session_id
            || parent["cancelRequested"] == true
            || matches!(parent["phase"].as_str(),
                Some("cancelled" | "interrupted" | "failed" | "succeeded"))
        {
            return None;
        }
        if tx.execute(
            "INSERT OR IGNORE INTO records(kind,id,data) VALUES('task_team_result',?1,?2)",
            params![id, result.to_string()],
        ).ok()? != 1 {
            return None;
        }
        let saved = tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind='task_team_result' AND id=?1",
            [id], record_from_row,
        ).ok()?;
        tx.commit().ok()?;
        Some(saved)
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

    pub fn write_message(&self, message: &Value) -> Option<Value> {
        let conn = self.conn.lock().unwrap();
        let id = insert_message(&conn, message)?;
        query_message(&conn, &id)
    }

    /// Commit the final assistant message and its execution link in ONE
    /// SQLite transaction. A crashed writer cannot leave a visible final
    /// answer with a missing finalMessageId (or the reverse).
    /// Only a live run with no prior final answer can claim this boundary.
    pub fn write_final_message_and_link(
        &self,execution_id:&str,message:&Value,
    )->Option<(Value,Value)>{
        if execution_id.is_empty() || message["role"]!="assistant" {
            return None;
        }
        let mut conn=self.conn.lock().ok()?;
        let tx=conn.transaction_with_behavior(
            rusqlite::TransactionBehavior::Immediate).ok()?;
        let mut execution=tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind='execution' AND id=?1",
            [execution_id],record_from_row,
        ).ok()?;
        if execution["status"]!="running"
            || execution["finalMessageId"].as_str().is_some_and(|id|!id.is_empty()){
            return None;
        }
        if execution["sessionId"].as_str()!=message["session_id"].as_str(){
            return None;
        }
        let message_id=insert_message(&tx,message)?;
        execution["finalMessageId"]=json!(message_id);
        upsert_tx(&tx,"execution",&execution).ok()?;
        let saved_message=query_message(&tx,&message_id)?;
        tx.commit().ok()?;
        Some((saved_message,execution))
    }

    pub fn message(&self, id: &str) -> Option<Value> {
        query_message(&self.conn.lock().unwrap(), id)
    }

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
            "SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,created_at,metadata FROM messages WHERE session_id=?1 ORDER BY created_at ASC,rowid ASC",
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

    /// Error-preserving variant for model-context assembly. A database failure
    /// must abort the turn, not look like a session with no history.
    pub fn try_messages(&self, session_id: &str) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().unwrap();
        let mut statement = conn
            .prepare(
                "SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,created_at,metadata FROM messages WHERE session_id=?1 ORDER BY created_at ASC,rowid ASC",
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

    /// Read just the rows the conversation model can use. Old full tool
    /// outputs remain in SQLite and can be opened by scoped source ID.
    /// The DESC index walk keeps long-lived sessions cheap to resume.
    pub fn try_recent_messages(&self, session_id: &str, limit: usize) -> Result<Vec<Value>, String> {
        let conn=self.conn.lock().unwrap();
        let mut stmt=conn.prepare(
            "SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,created_at,metadata
             FROM messages WHERE session_id=?1
               AND (NOT json_valid(metadata) OR
                    COALESCE(json_extract(metadata,'$.kind'),'')!='learning_report')
             ORDER BY created_at DESC,rowid DESC LIMIT ?2"
        ).map_err(|error|error.to_string())?;
        let rows=stmt.query_map(rusqlite::params![session_id,limit.min(256) as i64],
            message_from_row).map_err(|error|error.to_string())?;
        let mut selected=Vec::new();
        for row in rows{selected.push(row.map_err(|error|error.to_string())?);}
        selected.reverse();
        Ok(selected)
    }

    /// Resume from a known /compact checkpoint without decoding a lifetime
    /// of discarded tool blobs. Returns None if the checkpoint is not in the
    /// current session (e.g. transcript was cleared); never trusts stale
    /// summaries or a foreign session's message ID.
    pub fn try_recent_messages_after(
        &self, session_id:&str, checkpoint_id:&str, limit:usize
    )->Result<Option<Vec<Value>>,String>{
        let conn=self.conn.lock().unwrap();
        let checkpoint=conn.query_row(
            "SELECT rowid FROM messages WHERE session_id=?1 AND id=?2 LIMIT 1",
            rusqlite::params![session_id,checkpoint_id],
            |row|row.get::<_,i64>(0),
        ).optional().map_err(|error|error.to_string())?;
        let Some(last_row)=checkpoint else{return Ok(None)};
        let mut stmt=conn.prepare(
            "SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,created_at,metadata
             FROM messages WHERE session_id=?1 AND rowid>?2
               AND (NOT json_valid(metadata) OR
                    COALESCE(json_extract(metadata,'$.kind'),'')!='learning_report')
             ORDER BY created_at DESC,rowid DESC LIMIT ?3"
        ).map_err(|error|error.to_string())?;
        let rows=stmt.query_map(
            rusqlite::params![session_id,last_row,limit.min(256) as i64],
            message_from_row).map_err(|error|error.to_string())?;
        let mut result=Vec::new();
        for row in rows{result.push(row.map_err(|error|error.to_string())?);}
        result.reverse();
        Ok(Some(result))
    }

    /// Room chat replays only the newest *eligible* participant history.
    /// Filtering the durable store after reading every message redecodes
    /// obsolete bot-owned user prompts and multi-megabyte tool bodies on every
    /// speaker turn. SQLite applies the same owner-provenance predicate before
    /// the bounded DESC index walk and respects a valid compaction cursor.
    pub fn try_recent_room_messages(
        &self, session_id:&str, limit:usize, checkpoint_id:Option<&str>
    )->Result<(Vec<Value>,bool),String>{
        let conn=self.conn.lock().unwrap();
        let checkpoint_row=if let Some(id)=checkpoint_id {
            // A checkpoint on a bot/user automation or learning notice is
            // not an owner-authored Room boundary. The old full-log compiler
            // also refused those checkpoints after provenance filtering.
            conn.query_row(
                "SELECT rowid FROM messages WHERE session_id=?1 AND id=?2
                   AND (NOT json_valid(metadata) OR
                        COALESCE(json_extract(metadata,'$.kind'),'')!='learning_report')
                   AND (role!='user' OR (
                        agent_id IS NULL AND
                        CASE WHEN json_valid(metadata)
                          THEN json_extract(metadata,'$.authorKind')
                          ELSE NULL END='owner')) LIMIT 1",
                rusqlite::params![session_id,id],
                |row|row.get::<_,i64>(0)
            ).optional().map_err(|error|error.to_string())?
        }else{None};
        let floor=checkpoint_row.unwrap_or(0);
        let mut stmt=conn.prepare(
            "SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,
                    tool_call_id,created_at,metadata
             FROM messages WHERE session_id=?1 AND rowid>?2
               AND (NOT json_valid(metadata) OR
                    COALESCE(json_extract(metadata,'$.kind'),'')!='learning_report')
               AND (role!='user' OR (
                    agent_id IS NULL AND
                    CASE WHEN json_valid(metadata)
                      THEN json_extract(metadata,'$.authorKind')
                      ELSE NULL END='owner'))
             ORDER BY created_at DESC,rowid DESC LIMIT ?3"
        ).map_err(|error|error.to_string())?;
        let rows=stmt.query_map(
            rusqlite::params![session_id,floor,limit.clamp(1,256) as i64],
            message_from_row
        ).map_err(|error|error.to_string())?;
        let mut selected=Vec::new();
        for row in rows{selected.push(row.map_err(|error|error.to_string())?);}
        selected.reverse();
        Ok((selected,checkpoint_row.is_some()))
    }

    /// Restore owner-authored task goals without ever decoding old HTML,
    /// model reasoning or tool arguments from the full session archive.
    pub fn try_recent_user_messages(&self, session_id: &str, limit: usize) -> Result<Vec<Value>, String> {
        let conn=self.conn.lock().unwrap();
        let mut stmt=conn.prepare(
            "SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,created_at,metadata
             FROM messages WHERE session_id=?1 AND role='user'
             ORDER BY created_at DESC,rowid DESC LIMIT ?2"
        ).map_err(|error|error.to_string())?;
        let rows=stmt.query_map(rusqlite::params![session_id,limit.min(64) as i64],
            message_from_row).map_err(|error|error.to_string())?;
        let mut selected=Vec::new();
        for row in rows{selected.push(row.map_err(|error|error.to_string())?);}
        selected.reverse();
        Ok(selected)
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

    /// Original conversation evidence survives transcript compaction/clear.
    /// The archived payload is verified before any caller may treat it as evidence.
    pub fn source_message(&self, id: &str) -> Option<Value> {
        use sha2::{Digest, Sha256};
        let conn = self.conn.lock().unwrap();
        let (payload, expected): (String,String) = conn.query_row(
            "SELECT payload,sha256 FROM message_archive WHERE id=?1", [id],
            |row| Ok((row.get(0)?,row.get(1)?))).optional().ok().flatten()?;
        let actual=format!("{:x}",Sha256::digest(payload.as_bytes()));
        if actual != expected { return None; }
        serde_json::from_str(&payload).ok()
    }

    fn backfill_message_archive(&self) -> rusqlite::Result<()> {
        use sha2::{Digest,Sha256};
        let conn=self.conn.lock().unwrap();
        if conn.query_row("SELECT 1 FROM adaptation_schema WHERE version=2",[],|row|row.get::<_,i64>(0)).optional()?.is_some(){return Ok(())}
        let messages={
            let mut statement=conn.prepare("SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,created_at,metadata FROM messages ORDER BY created_at,rowid")?;
            let rows=statement.query_map([],message_from_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let tx=conn.unchecked_transaction()?;
        for message in messages {
            let id=message["id"].as_str().unwrap_or("");
            let payload=message.to_string();
            let digest=format!("{:x}",Sha256::digest(payload.as_bytes()));
            tx.execute("INSERT OR IGNORE INTO message_archive(id,session_id,role,payload,sha256) VALUES(?1,?2,?3,?4,?5)",
                params![id,message["session_id"].as_str().unwrap_or(""),message["role"].as_str().unwrap_or(""),payload,digest])?;
        }
        tx.execute("INSERT OR IGNORE INTO adaptation_schema(version,applied_at) VALUES(2,datetime('now'))",[])?;
        tx.commit()
    }

    pub fn archived_message_count(&self) -> usize {
        self.conn.lock().unwrap().query_row(
            "SELECT count(*) FROM message_archive", [], |row| row.get::<_,i64>(0))
            .unwrap_or(0).max(0) as usize
    }

    pub fn put_attachment_source(&self, metadata:&Value, bytes:&[u8])->Option<Value>{
        use sha2::{Digest,Sha256};
        let id=metadata["id"].as_str()?;
        let mut conn=self.conn.lock().ok()?;
        let tx=conn.transaction().ok()?;
        tx.execute("INSERT INTO records(kind,id,data) VALUES('attachment',?1,?2)",params![id,metadata.to_string()]).ok()?;
        tx.execute("INSERT INTO attachment_blobs(id,data,sha256) VALUES(?1,?2,?3)",params![id,bytes,format!("{:x}",Sha256::digest(bytes))]).ok()?;
        tx.commit().ok()?;
        Some(metadata.clone())
    }

    pub fn attachment_source(&self,id:&str)->Option<Vec<u8>>{
        use sha2::{Digest,Sha256};
        let conn=self.conn.lock().unwrap();
        let (bytes,expected):(Vec<u8>,String)=conn.query_row("SELECT data,sha256 FROM attachment_blobs WHERE id=?1",[id],|row|Ok((row.get(0)?,row.get(1)?))).optional().ok().flatten()?;
        (format!("{:x}",Sha256::digest(&bytes))==expected).then_some(bytes)
    }

    #[cfg(test)]
    pub(crate) fn corrupt_attachment_blob_for_test(&self,id:&str,bytes:&[u8]){
        let conn=self.conn.lock().unwrap();
        conn.execute("UPDATE attachment_blobs SET data=?1 WHERE id=?2",params![bytes,id]).unwrap();
    }

    pub fn archive_legacy_attachment(&self,id:&str,bytes:&[u8])->Result<(),String>{
        use sha2::{Digest,Sha256};
        let digest=format!("{:x}",Sha256::digest(bytes));
        let conn=self.conn.lock().unwrap();
        conn.execute("INSERT INTO attachment_blobs(id,data,sha256) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET data=excluded.data,sha256=excluded.sha256 WHERE attachment_blobs.sha256!=excluded.sha256",params![id,bytes,digest]).map_err(|e|e.to_string())?;
        Ok(())
    }

    pub fn remove_attachment_source(&self,id:&str)->bool{
        let mut conn=self.conn.lock().unwrap();
        let Ok(tx)=conn.transaction() else{return false};
        if tx.execute("DELETE FROM records WHERE kind='attachment' AND id=?1",[id]).is_err()
            || tx.execute("DELETE FROM attachment_blobs WHERE id=?1",[id]).is_err(){return false}
        tx.commit().is_ok()
    }

    /// Durable, ordered event log backing `/api/events`. Bounded by trimming
    /// old rows in the background of normal writes so a slow or disconnected
    /// client cannot lose ordering entirely or grow the database forever.
    /// Cross-restart run lease. The owner instance must keep renewing it; a
    /// crashed process leaves a lease that startup recovery releases.
    pub fn acquire_lease(&self, id: &str, owner: &str, ttl_ms: i64) -> Option<Value> {
        let now = chrono::Utc::now().timestamp_millis();
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().ok()?;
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

    pub fn renew_lease(&self, id: &str, owner: &str, ttl_ms: i64) -> Option<Value> {
        let now = chrono::Utc::now().timestamp_millis();
        self.patch_if(
            "run_lease",
            id,
            "owner",
            &json!(owner),
            &json!({
                "status": "active",
                "heartbeatAtMs": now,
                "expiresAtMs": now.saturating_add(ttl_ms),
            }),
        )
    }

    pub fn release_lease(&self, id: &str, owner: &str) -> bool {
        let patched = self
            .patch_if(
                "run_lease",
                id,
                "owner",
                &json!(owner),
                &json!({"status": "released"}),
            )
            .is_some();
        if patched {
            self.remove("run_lease", id);
        }
        patched
    }

    /// Startup recovery. This process owns the database (duplicate launches are
    /// rejected before migrations), so any other owner or expired lease is dead.
    pub fn release_stale_leases(&self, current_owner: &str) -> usize {
        let now = chrono::Utc::now().timestamp_millis();
        let mut released = 0;
        for lease in self.all("run_lease") {
            let Some(id) = lease["id"].as_str() else {
                continue;
            };
            let owner = lease["owner"].as_str().unwrap_or("");
            let expires = lease["expiresAtMs"].as_i64().unwrap_or(0);
            if owner != current_owner || expires <= now {
                if self.remove("run_lease", id) {
                    released += 1;
                }
            }
        }
        released
    }

    #[allow(dead_code)] // used by lease tests and operational inspection
    pub fn active_lease(&self, id: &str) -> Option<Value> {
        self.get("run_lease", id)
            .filter(|lease| lease["status"].as_str() == Some("active"))
    }

    /// Stage and validate the entire SQLite snapshot before closing the
    /// original connection. A failed stage or atomic rename must never leave
    /// an empty in-memory replacement as the live application's database.
    /// Cross-file vault-key rollback is handled by restore_transaction.
    pub fn replace_database(&self, bytes: &[u8]) -> Result<(), String> {
        let temp = self.path.with_extension("restore.tmp");
        let mut options=std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)] {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut staged=options.open(&temp).map_err(|error|error.to_string())?;
        let _cleanup=RemoveFileOnDrop(temp.clone());
        use std::io::Write;
        if let Err(error)=staged.write_all(bytes).and_then(|()|staged.sync_all()){
            let _=std::fs::remove_file(&temp);
            return Err(error.to_string());
        }
        drop(staged);
        let checked = (|| -> Result<(), String> {
            let candidate = Connection::open_with_flags(
                &temp, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            ).map_err(|error| format!("restore stage invalid: {error}"))?;
            let integrity: String = candidate.query_row(
                "PRAGMA quick_check", [], |row| row.get(0),
            ).map_err(|error| format!("restore stage integrity: {error}"))?;
            if integrity != "ok" {
                return Err(format!("restore stage integrity: {integrity}"));
            }
            Ok(())
        })();
        if let Err(error) = checked {
            let _ = std::fs::remove_file(&temp);
            return Err(error);
        }
        let mut guard = self.conn.lock().map_err(|error| error.to_string())?;
        let checkpoint_busy: i64 = guard.query_row(
            "PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0),
        ).map_err(|error| format!("restore WAL checkpoint: {error}"))?;
        if checkpoint_busy != 0 {
            let _ = std::fs::remove_file(&temp);
            return Err("restore WAL checkpoint busy; original database retained".into());
        }
        // Keep an open, valid guard in every error path. On macOS/Linux the
        // rename atomically replaces the old DB; there is no partial copy.
        let parked = Connection::open_in_memory().map_err(|error| error.to_string())?;
        let previous = std::mem::replace(&mut *guard, parked);
        drop(previous);
        let wal = PathBuf::from(format!("{}-wal", self.path.display()));
        let shm = PathBuf::from(format!("{}-shm", self.path.display()));
        let _ = std::fs::remove_file(&wal);
        let _ = std::fs::remove_file(&shm);
        if let Err(error) = std::fs::rename(&temp, &self.path) {
            *guard = Connection::open(&self.path).map_err(|reopen| format!(
                "restore rename: {error}; reopen original: {reopen}"))?;
            return Err(format!("restore rename failed; original retained: {error}"));
        }
        *guard = Connection::open(&self.path).map_err(|error| format!(
            "restored database could not reopen: {error}"))?;
        guard.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000; PRAGMA foreign_keys=ON;",
        ).map_err(|error| error.to_string())?;
        Ok(())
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

    pub fn append_event(&self, seq: u64, value: &Value) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "INSERT OR REPLACE INTO event_log(seq, data) VALUES(?1, ?2)",
            params![seq as i64, value.to_string()],
        );
        if seq % 256 == 0 {
            let cutoff = seq.saturating_sub(2_000) as i64;
            if cutoff > 0 {
                let _ = conn.execute(
                    "DELETE FROM event_log WHERE seq <= ?1",
                    params![cutoff],
                );
            }
        }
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
            return json!({"calls":0,"promptTokens":0,"completionTokens":0,"totalTokens":0,"estimatedCalls":0,"cachedPromptTokens":0,"cacheObservedCalls":0,"groups":[]});
        };
        let rows = stmt.query_map([], |row| row.get::<_, String>(0));
        let Ok(rows) = rows else {
            return json!({"calls":0,"promptTokens":0,"completionTokens":0,"totalTokens":0,"estimatedCalls":0,"cachedPromptTokens":0,"cacheObservedCalls":0,"groups":[]});
        };
        let mut groups: std::collections::HashMap<String, Value> =
            std::collections::HashMap::new();
        let mut calls = 0u64;
        let mut prompt = 0u64;
        let mut completion = 0u64;
        let mut total = 0u64;
        let mut estimated = 0u64;
        let mut cached = 0u64;
        let mut cache_observed = 0u64;
        let mut priced_calls = 0u64;
        let mut cost_subtotal = 0.0f64;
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
                    "cachedPromptTokens": 0,
                    "cacheObservedCalls": 0,
                    "pricedCalls":0,
                    "pricedSubtotalUsd":0.0,
                })
            });
            calls += 1;
            if let Some(amount)=detail["configuredCost"]["amountUsd"].as_f64()
                .filter(|v|v.is_finite() && *v>=0.0){
                priced_calls+=1;
                cost_subtotal+=amount;
                entry["pricedCalls"]=json!(entry["pricedCalls"].as_u64().unwrap_or(0)+1);
                entry["pricedSubtotalUsd"]=json!(
                    entry["pricedSubtotalUsd"].as_f64().unwrap_or(0.0)+amount);
            }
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
            // Absent telemetry is not a cache miss. Never infer a hit from
            // stable prompts or count the same tokens twice.
            if detail["estimated"]!=true {
                if let Some(hits)=detail["cachedPromptTokens"].as_u64() {
                    let bounded=hits.min(prompt_tokens);
                    cached=cached.saturating_add(bounded);
                    cache_observed=cache_observed.saturating_add(1);
                    entry["cachedPromptTokens"]=json!(
                        entry["cachedPromptTokens"].as_u64().unwrap_or(0).saturating_add(bounded));
                    entry["cacheObservedCalls"]=json!(
                        entry["cacheObservedCalls"].as_u64().unwrap_or(0).saturating_add(1));
                }
            }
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
            "cachedPromptTokens": cached,
            "cacheObservedCalls": cache_observed,
            "pricedCalls":priced_calls,
            "unpricedCalls":calls.saturating_sub(priced_calls),
            "pricedSubtotalUsd":cost_subtotal,
            "configuredCostUsd":if priced_calls==calls {json!(cost_subtotal)} else {Value::Null},
            "costEvidence":"owner_configured_rates_only_excludes_gpu_and_provider_invoices",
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
                    COALESCE(SUM(CASE WHEN json_type(detail,'$.cachedPromptTokens')='integer' AND json_extract(detail,'$.estimated')!=1
                        THEN CAST(json_extract(detail,'$.cachedPromptTokens') AS INTEGER) ELSE 0 END),0),
                    COALESCE(SUM(CASE WHEN json_type(detail,'$.cachedPromptTokens')='integer' AND json_extract(detail,'$.estimated')!=1
                        THEN 1 ELSE 0 END),0),
                    COALESCE(SUM(CASE WHEN json_type(detail,'$.configuredCost.amountUsd') IN ('real','integer')
                        THEN 1 ELSE 0 END),0),
                    COALESCE(SUM(CAST(json_extract(detail,'$.configuredCost.amountUsd') AS REAL)),0)
             FROM audit
             WHERE event='model.usage' AND json_valid(detail)
                 AND json_extract(detail,'$.sessionId')=?1",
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
                    row.get::<_, f64>(8)?,
                ))
            },
        );
        match summary {
            Ok((calls, prompt, completion, total, estimated, cached, cache_observed, priced, cost)) => json!({
                "calls": calls.max(0),
                "promptTokens": prompt.max(0),
                "completionTokens": completion.max(0),
                "totalTokens": total.max(0),
                "estimatedCalls": estimated.max(0),
                "cachedPromptTokens":cached.max(0),
                "cacheObservedCalls":cache_observed.max(0),
                "pricedCalls":priced.max(0),
                "unpricedCalls":(calls-priced).max(0),
                "pricedSubtotalUsd":cost.max(0.0),
                "configuredCostUsd":if priced==calls {json!(cost.max(0.0))} else {Value::Null},
            }),
            Err(_) => json!({
                "calls":0,"promptTokens":0,"completionTokens":0,"totalTokens":0,"estimatedCalls":0,
                "cachedPromptTokens":0,"cacheObservedCalls":0,
                "pricedCalls":0,"unpricedCalls":0,"pricedSubtotalUsd":0.0,"configuredCostUsd":Value::Null
            }),
        }
    }


    /// Decomposes the audit ledger without ever copying prompts, HTML or tool
    /// arguments into telemetry. The lifetime counter includes prior cleared
    /// transcripts and helper calls; the view since the last clear is separate.
    pub fn session_usage_breakdown(&self, session_id:&str)->Value{
        let conn=self.conn.lock().unwrap();
        let last_clear=conn.query_row(
            "SELECT COALESCE(MAX(rowid),0) FROM audit
             WHERE event='chat.session_cleared' AND json_valid(detail)
               AND json_extract(detail,'$.sessionId')=?1",
            [session_id],|row|row.get::<_,i64>(0)
        ).unwrap_or(0);
        let groups=conn.prepare(
            "SELECT COALESCE(json_extract(detail,'$.purpose'),'unknown'),COUNT(*),
                    COALESCE(SUM(CAST(json_extract(detail,'$.promptTokens') AS INTEGER)),0),
                    COALESCE(SUM(CAST(json_extract(detail,'$.completionTokens') AS INTEGER)),0),
                    COALESCE(SUM(CAST(json_extract(detail,'$.totalTokens') AS INTEGER)),0),
                    COALESCE(SUM(CASE WHEN json_type(detail,'$.cachedPromptTokens')='integer'
                        AND json_extract(detail,'$.estimated')!=1
                        THEN CAST(json_extract(detail,'$.cachedPromptTokens') AS INTEGER) ELSE 0 END),0),
                    COALESCE(SUM(CASE WHEN json_type(detail,'$.cachedPromptTokens')='integer'
                        AND json_extract(detail,'$.estimated')!=1 THEN 1 ELSE 0 END),0),
                    COALESCE(SUM(CASE WHEN json_extract(detail,'$.estimated')=1 THEN 1 ELSE 0 END),0),
                    COALESCE(SUM(CASE WHEN rowid>?2 THEN CAST(json_extract(detail,'$.totalTokens') AS INTEGER) ELSE 0 END),0)
             FROM audit WHERE event='model.usage' AND json_valid(detail)
               AND json_extract(detail,'$.sessionId')=?1
             GROUP BY COALESCE(json_extract(detail,'$.purpose'),'unknown') ORDER BY COUNT(*) DESC"
        ).and_then(|mut stmt|{
            stmt.query_map(rusqlite::params![session_id,last_clear],|row|{
                Ok(json!({
                    "purpose":row.get::<_,String>(0)?,"calls":row.get::<_,i64>(1)?,
                    "promptTokens":row.get::<_,i64>(2)?,"completionTokens":row.get::<_,i64>(3)?,
                    "totalTokens":row.get::<_,i64>(4)?,"observedCachedTokens":row.get::<_,i64>(5)?,
                    "cacheObservedCalls":row.get::<_,i64>(6)?,"estimatedCalls":row.get::<_,i64>(7)?,
                    "tokensSinceClear":row.get::<_,i64>(8)?
                }))
            }).and_then(|rows|rows.collect::<rusqlite::Result<Vec<_>>>())
        }).unwrap_or_default();
        let recent=conn.prepare(
            "SELECT created_at,detail FROM audit
             WHERE event='model.usage' AND json_valid(detail)
               AND json_extract(detail,'$.sessionId')=?1 ORDER BY rowid DESC LIMIT 12"
        ).and_then(|mut stmt|{
            stmt.query_map([session_id],|row|{
                let at:String=row.get(0)?;
                let raw:String=row.get(1)?;
                let v=serde_json::from_str::<Value>(&raw).unwrap_or(Value::Null);
                Ok(json!({"recordedAt":at,"purpose":v["purpose"],"model":v["model"],
                    "promptTokens":v["promptTokens"],"completionTokens":v["completionTokens"],
                    "totalTokens":v["totalTokens"],"cachedPromptTokens":v["cachedPromptTokens"],
                    "estimated":v["estimated"]}))
            }).and_then(|rows|rows.collect::<rusqlite::Result<Vec<_>>>())
        }).unwrap_or_default();
        let wire_profiles=conn.prepare(
            "SELECT detail FROM audit
             WHERE event='chat.provider_prompt_profile' AND json_valid(detail)
               AND json_extract(detail,'$.sessionId')=?1 ORDER BY rowid DESC LIMIT 8"
        ).and_then(|mut stmt|{
            stmt.query_map([session_id],|row|{
                let raw:String=row.get(0)?;
                Ok(serde_json::from_str::<Value>(&raw).unwrap_or(Value::Null))
            }).and_then(|rows|rows.collect::<rusqlite::Result<Vec<_>>>())
        }).unwrap_or_default();
        let latest_sources=conn.query_row(
            "SELECT json_extract(data,'$.inputContext.sourceCharacterCounts')
             FROM records WHERE kind='execution' AND json_valid(data)
               AND json_extract(data,'$.sessionId')=?1
               AND json_type(data,'$.inputContext.sourceCharacterCounts')='object'
             ORDER BY updated_at DESC,rowid DESC LIMIT 1",
            [session_id],|row|row.get::<_,String>(0)
        ).ok().and_then(|raw|serde_json::from_str::<Value>(&raw).ok());
        json!({"byPurpose":groups,"recentCalls":recent,
            "recentPromptProfiles":wire_profiles,"latestSourceCharacterCounts":latest_sources,
            "hasClearMarker":last_clear>0,
            "scope":"lifetime session audit including earlier cleared transcripts and helper calls",
            "cachePolicy":"cached tokens are included in promptTokens; unreported cache remains unknown"})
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
    let archived=query_message(conn,&id)?;
    let payload=archived.to_string();
    use sha2::{Digest,Sha256};
    let digest=format!("{:x}",Sha256::digest(payload.as_bytes()));
    conn.execute("INSERT OR IGNORE INTO message_archive(id,session_id,role,payload,sha256) VALUES(?1,?2,?3,?4,?5)",
        params![id,session_id,role,payload,digest]).ok()?;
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
mod tests {
    use super::*;

    fn temp_store() -> (Store, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-db-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::open(&dir.join("dominion.sqlite")).unwrap();
        (store, dir)
    }

    #[test]
    fn archived_message_survives_transcript_clear_and_verifies_hash(){
        let (store,dir)=temp_store();
        let saved=store.write_message(&json!({"id":"source-1","session_id":"s","role":"user","content":"I chose Qwen 9B"})).unwrap();
        assert_eq!(store.source_message("source-1").unwrap()["content"],"I chose Qwen 9B");
        store.clear_messages("s");
        assert!(store.messages("s").is_empty());
        assert_eq!(store.source_message("source-1").unwrap(),saved);
        store.conn.lock().unwrap().execute("UPDATE message_archive SET payload='{}' WHERE id='source-1'",[]).unwrap();
        assert!(store.source_message("source-1").is_none());
        drop(store);let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn attachment_metadata_and_original_bytes_share_backup_snapshot(){
        let (store,dir)=temp_store();
        let payload=json!({"id":"attachment-1","name":"a.pdf","size":9,"sha256":"unused"});
        store.put_attachment_source(&payload,b"%PDF-test").unwrap();
        assert_eq!(store.attachment_source("attachment-1").unwrap(),b"%PDF-test");
        let snapshot=dir.join("copy.sqlite");store.backup_to(&snapshot).unwrap();
        let restored=Store::open(&snapshot).unwrap();
        assert_eq!(restored.get("attachment","attachment-1").unwrap()["name"],"a.pdf");
        assert_eq!(restored.attachment_source("attachment-1").unwrap(),b"%PDF-test");
        drop(restored);drop(store);let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn short_circuit_memory_existence_keeps_scope_predicate_and_no_full_list() {
        let (store,dir)=temp_store();
        for index in 0..80 {
            store.put("memory",&json!({
                "id":format!("record-{index}"),
                "status":"active","scope":"global","text":format!("Memory {index}")
            })).unwrap();
        }
        let mut inspected=0usize;
        assert!(store.any_record_matching("memory",|record|{
            inspected+=1;
            record["scope"]=="global"
        }).unwrap());
        assert_eq!(inspected,1,"positive eligibility must stop after first record");
        let no_match=store.any_record_matching("memory",|record|
            record["scope"]=="another-private-partition").unwrap();
        assert!(!no_match);
        assert!(!store.any_record_matching("nonexistent-record-kind",|_|true).unwrap());
        drop(store);let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn task_team_work_claim_checks_parent_status_and_phase_atomically(){
        let (store,dir)=temp_store();
        store.put("execution",&json!({
            "id":"run","status":"running","sessionId":"s","phase":"running"
        })).unwrap();
        store.put("task_team_work",&json!({
            "id":"work","executionId":"run","sessionId":"s",
            "programRevision":"r1","teamNodeId":"team","index":0,
            "nodeId":"a","nodeType":"delegate","agentId":"worker",
            "requestedAgentId":"worker","status":"assigned"
        })).unwrap();
        let assigned=json!("assigned");
        let worker=json!("worker");
        let guards=[("status",&assigned),("agentId",&worker)];
        // An interrupted phase blocks a new claim even before the parent
        // status has been reconciled from running to cancelled.
        store.patch_if("execution","run","phase",&json!("running"),
            &json!({"phase":"cancelled"})).unwrap();
        assert!(store.patch_team_work_if_parent_running("work",&guards,
            &json!({"status":"running","attempt":1})).is_none());
        assert_eq!(store.get("task_team_work","work").unwrap()["status"],"assigned");
        store.patch_if("execution","run","phase",&json!("cancelled"),
            &json!({"phase":"running","status":"running"})).unwrap();
        let claim=store.patch_team_work_if_parent_running("work",&guards,
            &json!({"status":"running","attempt":1})).unwrap();
        assert_eq!(claim["status"],"running");
        assert!(store.patch_team_work_if_parent_running("work",&guards,
            &json!({"status":"running","attempt":2})).is_none());
        // Parent termination prevents even a stale completion receipt from
        // advancing a previously claimed child.
        store.patch_if("execution","run","status",&json!("running"),
            &json!({"status":"cancelled","phase":"cancelled"})).unwrap();
        assert!(store.patch_team_work_if_parent_running("work",
            &[("status",&json!("running"))],
            &json!({"status":"completed"})).is_none());
        assert_eq!(store.get("task_team_work","work").unwrap()["status"],"running");
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn run_leases_are_exclusive_and_recover_after_crash() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        assert!(store.acquire_lease("session:s", "owner-a", 60_000).is_some());
        assert!(
            store.acquire_lease("session:s", "owner-b", 60_000).is_none(),
            "a live lease must refuse a second owner"
        );
        assert!(store
            .acquire_lease("session:s", "owner-a", 60_000)
            .is_some());
        assert!(store.renew_lease("session:s", "owner-b", 60_000).is_none());
        assert!(store.renew_lease("session:s", "owner-a", 60_000).is_some());

        // A crashed owner stops renewing; a new process releases foreign and
        // expired leases before it resumes work.
        assert!(store.acquire_lease("session:t", "dead", -1).is_some());
        let released = store.release_stale_leases("new-instance");
        assert!(released >= 2, "released {released}");
        assert!(store.active_lease("session:s").is_none());
        assert!(store.acquire_lease("session:s", "owner-c", 60_000).is_some());
    }

    #[test]
    fn usage_summary_aggregates_calls_and_estimates() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        store.audit(
            "model.usage",
            json!({"providerId":"p1","model":"m","purpose":"chat","totalTokens":100,"estimated":true}),
        );
        store.audit(
            "model.usage",
            json!({"providerId":"p1","model":"m","purpose":"chat","totalTokens":50,"estimated":true}),
        );
        store.audit(
            "model.usage",
            json!({"providerId":"p2","model":"n","purpose":"helper","promptTokens":10,"completionTokens":5,"totalTokens":15}),
        );
        store.audit("tool.call", json!({"tool":"x"}));
        let summary = store.usage_summary();
        assert_eq!(summary["calls"], 3);
        assert_eq!(summary["totalTokens"], 165);
        assert_eq!(summary["promptTokens"], 10);
        assert_eq!(summary["completionTokens"], 5);
        assert_eq!(summary["estimatedCalls"], 2);
        let groups = summary["groups"].as_array().unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0]["providerId"], "p1");
        assert_eq!(groups[0]["calls"], 2);
        assert_eq!(groups[1]["estimatedCalls"], 0);
    }

    #[test]
    fn checkpoint_merges_concurrent_scene_updates_without_lost_progress() {
        let (store,dir)=temp_store();
        let initial=store.put("job",&json!({
            "status":"running","cancelRequested":false,
            "videoState":{"scenes":["scene-1","scene-2"],"sceneTotal":2}
        })).unwrap();
        let id=initial["id"].as_str().unwrap().to_string();
        let guard_status=json!("running");
        let guard_cancel=json!(false);
        let conditions=[("status",&guard_status),("cancelRequested",&guard_cancel)];
        std::thread::scope(|scope|{
            let s1=store.clone();
            let id1=id.clone();
            let g1=guard_status.clone();
            let c1=guard_cancel.clone();
            scope.spawn(move||{
                let guards=[("status",&g1),("cancelRequested",&c1)];
                s1.patch_if_all_merge("job",&id1,&guards,
                    &json!({"videoState":{"promptId":"prompt-1","inFlight":true}}),
                    &["videoState"]).unwrap();
            });
            let s2=store.clone();
            let id2=id.clone();
            let g2=guard_status.clone();
            let c2=guard_cancel.clone();
            scope.spawn(move||{
                let guards=[("status",&g2),("cancelRequested",&c2)];
                s2.patch_if_all_merge("job",&id2,&guards,
                    &json!({"videoState":{"renderedScenes":1,"sceneIndex":1}}),
                    &["videoState"]).unwrap();
            });
        });
        let saved=store.get("job",&id).unwrap();
        assert_eq!(saved["videoState"]["scenes"],json!(["scene-1","scene-2"]));
        assert_eq!(saved["videoState"]["promptId"],"prompt-1");
        assert_eq!(saved["videoState"]["renderedScenes"],1);
        assert_eq!(saved["videoState"]["sceneIndex"],1);
        assert_eq!(saved["videoState"]["sceneTotal"],2);
        assert!(store.patch_if_all_merge("job",&id,&conditions,
            &json!({"videoState":{"promptId":null}}),&["videoState"]).is_some());
        assert!(store.get("job",&id).unwrap()["videoState"]["promptId"].is_null());
        store.patch_if("job",&id,"status",&json!("running"),
            &json!({"status":"cancelled","cancelRequested":true})).unwrap();
        assert!(store.patch_if_all_merge("job",&id,&conditions,
            &json!({"progress":100}),&["videoState"]).is_none());
        assert!(store.get("job",&id).unwrap()["progress"].is_null());
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn attempt_creation_is_atomic_and_idempotent() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let root = json!({
            "id":"root-1","contract":{"revision":"r1"},
            "attempts":[],"rootOutcome":"running"
        });
        let execution = json!({"id":"exec-1","taskId":"root-1"});
        let attempt = json!({"executionId":"exec-1","status":"running"});
        assert_eq!(
            store.create_attempt(&root, &execution, &attempt).unwrap()["id"],
            "exec-1"
        );
        let episode = store.get("task_episode", "root-1").unwrap();
        assert_eq!(episode["attempts"].as_array().unwrap().len(), 1);
        store.create_attempt(&root, &execution, &attempt).unwrap();
        assert_eq!(
            store.get("task_episode", "root-1").unwrap()["attempts"]
                .as_array()
                .unwrap()
                .len(),
            1,
            "re-linking the same attempt must be idempotent"
        );
        store
            .create_attempt(
                &root,
                &json!({"id":"exec-2","taskId":"root-1"}),
                &json!({"executionId":"exec-2","status":"running"}),
            )
            .unwrap();
        assert_eq!(
            store.get("task_episode", "root-1").unwrap()["attempts"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn attempt_creation_rolls_back_when_the_episode_is_corrupt() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        store.put(
            "task_episode",
            &json!({"id":"root-2","attempts":"broken"}),
        );
        assert!(store
            .create_attempt(
                &json!({"id":"root-2"}),
                &json!({"id":"exec-3","taskId":"root-2"}),
                &json!({"executionId":"exec-3"}),
            )
            .is_none());
        assert!(
            store.get("execution", "exec-3").is_none(),
            "a failed attempt link must not leave a detached execution"
        );
    }

    #[test]
    fn records_round_trip_with_client_fields() {
        let (store, dir) = temp_store();
        let saved = store
            .put(
                "provider",
                &json!({ "name": "Local", "baseUrl": "http://127.0.0.1:4199/v1" }),
            )
            .expect("saved");
        let id = saved["id"].as_str().unwrap().to_string();
        assert_eq!(saved["name"], "Local");
        assert!(saved.get("createdAt").is_some());

        let fetched = store.get("provider", &id).unwrap();
        assert_eq!(fetched["baseUrl"], "http://127.0.0.1:4199/v1");

        let updated = store
            .put(
                "provider",
                &json!({ "id": id, "name": "Renamed", "baseUrl": "http://x" }),
            )
            .unwrap();
        assert_eq!(updated["name"], "Renamed");
        assert_eq!(store.all("provider").len(), 1);

        store.remove("provider", &id);
        assert!(store.get("provider", &id).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn messages_preserve_reasoning_and_order() {
        let (store, dir) = temp_store();
        store.write_message(&json!({
            "session_id": "s1", "role": "user", "content": "hello"
        }));
        store.write_message(&json!({
            "session_id": "s1", "role": "assistant", "content": "hi",
            "reasoning": "thought", "tool_calls": [{ "id": "c1" }]
        }));
        let messages = store.messages("s1");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["role"], "user");
        assert_eq!(messages[1]["reasoning"], "thought");
        assert_eq!(messages[1]["tool_calls"][0]["id"], "c1");
        store.clear_messages("s1");
        assert!(store.messages("s1").is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn try_messages_reads_the_same_rows_with_error_preservation() {
        let (store, dir) = temp_store();
        store.write_message(&json!({
            "session_id": "s1", "role": "user", "content": "hello"
        }));
        store.write_message(&json!({
            "session_id": "s1", "role": "assistant", "content": "hi"
        }));
        let strict = store.try_messages("s1").unwrap();
        assert_eq!(strict, store.messages("s1"));
        assert_eq!(strict.len(), 2);
        assert!(store.try_messages("missing").unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn recovery_merge_guards_reject_stale_running_claim_across_connections(){
        let (first,dir)=temp_store();
        let second=Store::open(&dir.join("dominion.sqlite")).unwrap();
        first.put("job",&json!({"id":"recovery-gate","status":"running",
            "attempts":1,"runEpoch":1,"cancelRequested":false})).unwrap();
        second.patch_if("job","recovery-gate","status",&json!("running"),
            &json!({"status":"queued"})).unwrap();
        second.patch_if("job","recovery-gate","status",&json!("queued"),
            &json!({"status":"running","attempts":2,"runEpoch":2})).unwrap();
        let status=json!("running");
        let attempts=json!(1);
        let epoch=json!(1);
        let cancelled=json!(false);
        let guards=[("status",&status),("attempts",&attempts),
            ("runEpoch",&epoch),("cancelRequested",&cancelled)];
        assert!(first.patch_if_all_merge("job","recovery-gate",&guards,
            &json!({"status":"needs_review","recovered":true}),&[]).is_none());
        let saved=second.get("job","recovery-gate").unwrap();
        assert_eq!(saved["status"],"running");
        assert_eq!(saved["runEpoch"],2);
        assert!(saved["recovered"].is_null());
        let _=std::fs::remove_dir_all(dir);
    }
    #[test]
    fn independent_sqlite_connections_cannot_claim_same_queued_job(){
        let (first,dir)=temp_store();
        let second=Store::open(&dir.join("dominion.sqlite")).unwrap();
        first.put("job",&json!({"id":"claimed-once","status":"queued","attempts":0})).unwrap();
        let a=first.clone();
        let b=second.clone();
        let joined=std::thread::spawn(move||{
            a.patch_if("job","claimed-once","status",&json!("queued"),
                &json!({"status":"running","attempts":1})).is_some()
        });
        let other=std::thread::spawn(move||{
            b.patch_if("job","claimed-once","status",&json!("queued"),
                &json!({"status":"running","attempts":1})).is_some()
        });
        let winners=usize::from(joined.join().unwrap())
            +usize::from(other.join().unwrap());
        assert_eq!(winners,1,"a queued job must have exactly one owner");
        assert_eq!(second.get("job","claimed-once").unwrap()["attempts"],1);
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stale_attempt_checkpoint_cannot_mutate_new_attempt_or_cancelled_job(){
        let (first,dir)=temp_store();
        let second=Store::open(&dir.join("dominion.sqlite")).unwrap();
        first.put("job",&json!({"id":"attempt-fence","status":"running",
            "attempts":1,"promptState":{"inFlight":true},"result":null})).unwrap();
        assert!(first.checkpoint_running_job("attempt-fence",1,0,
            &json!({"promptState":{"inFlight":false},"progress":"old"})).is_some());
        second.patch_if("job","attempt-fence","status",&json!("running"),
            &json!({"status":"queued"})).unwrap();
        second.patch_if("job","attempt-fence","status",&json!("queued"),
            &json!({"status":"running","attempts":2})).unwrap();
        assert!(first.checkpoint_running_job("attempt-fence",1,0,
            &json!({"status":"completed","result":"stale response"})).is_none());
        assert!(first.checkpoint_running_job("attempt-fence",2,0,
            &json!({"status":"running","cancelRequested":false})).is_none());
        assert!(first.checkpoint_running_job("attempt-fence",2,0,
            &json!({"attempts":0,"status":"completed"})).is_none());
        assert!(second.checkpoint_running_job("attempt-fence",2,0,
            &json!({"progress":"new"})).is_some());
        first.patch_if("job","attempt-fence","status",&json!("running"),
            &json!({"status":"cancelled","cancelRequested":true})).unwrap();
        assert!(second.checkpoint_running_job("attempt-fence",2,0,
            &json!({"status":"completed","result":"late success"})).is_none());
        let saved=first.get("job","attempt-fence").unwrap();
        assert_eq!(saved["status"],"cancelled");
        assert_eq!(saved["progress"],"new");
        assert!(saved["result"].is_null());
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn refunded_attempts_do_not_reauthorize_old_workers_from_prior_epochs(){
        let store=Store::open(std::path::Path::new(":memory:")).unwrap();
        store.put("job",&json!({"id":"refunded",
            "status":"running","attempts":1,"runEpoch":1})).unwrap();
        assert!(store.checkpoint_running_job("refunded",1,1,
            &json!({"status":"queued","attempts":0,"availableAt":"now"})).is_some());
        store.patch_if("job","refunded","status",&json!("queued"),
            &json!({"status":"running","attempts":1,"runEpoch":2})).unwrap();
        assert!(store.checkpoint_running_job("refunded",1,1,
            &json!({"status":"completed","result":"old attempt"})).is_none());
        assert!(store.checkpoint_running_job("refunded",1,2,
            &json!({"status":"completed","result":"new attempt"})).is_some());
        assert_eq!(store.get("job","refunded").unwrap()["result"],"new attempt");
    }

    #[test]
    fn deferred_job_checkpoint_can_requeue_without_replaying_old_owner(){
        let store=Store::open(std::path::Path::new(":memory:")).unwrap();
        store.put("job",&json!({"id":"defer","status":"running","attempts":1})).unwrap();
        let queued=store.checkpoint_running_job("defer",1,0,
            &json!({"status":"queued","attempts":0,"availableAt":"2026-11-18T00:00:00Z"}))
            .unwrap();
        assert_eq!(queued["status"],"queued");
        assert_eq!(queued["attempts"],0);
        assert!(store.checkpoint_running_job("defer",1,0,
            &json!({"status":"completed"})).is_none());
        let new=store.patch_if("job","defer","status",&json!("queued"),
            &json!({"status":"running","attempts":1})).unwrap();
        assert_eq!(new["attempts"],1);
        // The previous worker could otherwise be mistaken for this attempt.
        // A fresh admission epoch is needed when the counter is refunded.
    }

    #[test]
    fn concurrent_workers_claim_a_job_only_once() {
        let (store, dir) = temp_store();
        store
            .put_if_absent("job", &json!({"id":"one","status":"queued"}))
            .unwrap();
        assert!(store
            .put_if_absent("job", &json!({"id":"one","status":"overwritten"}))
            .is_none());
        let workers: Vec<_> = (0..12)
            .map(|_| {
                let store = store.clone();
                std::thread::spawn(move || {
                    store
                        .patch_if(
                            "job",
                            "one",
                            "status",
                            &json!("queued"),
                            &json!({"status":"running"}),
                        )
                        .is_some()
                })
            })
            .collect();
        assert_eq!(
            workers
                .into_iter()
                .filter_map(|worker| worker.join().ok())
                .filter(|claimed| *claimed)
                .count(),
            1
        );
        assert_eq!(store.get("job", "one").unwrap()["status"], "running");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn concurrent_finalizations_merge_improvement_counters() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        store.put(
            "improvement",
            &json!({
                "id":"imp-1","status":"adopted",
                "uses":5,"successes":5,"failures":0,"appliedExecutionIds":[]
            }),
        );
        for (execution_id, status) in [("exec-a", "validated"), ("exec-b", "adopted")] {
            let execution = json!({"id":execution_id});
            let marker = json!({
                "id": format!("execution:{execution_id}"),
                "payloadHash": format!("hash-{execution_id}"),
            });
            let improvement = json!({
                "id":"imp-1","uses":6,"successes":6,"failures":0,"status":status,
                "appliedExecutionIds":[execution_id],
                "__counterDelta":{"uses":1,"successes":1,"failures":0},
            });
            assert_eq!(
                store
                    .finalize_once(&execution, &marker, &[improvement], &[])
                    .unwrap(),
                FinalizeOutcome::Applied
            );
        }
        let merged = store.get("improvement", "imp-1").unwrap();
        assert_eq!(merged["uses"], 7, "one observation was lost: {merged}");
        assert_eq!(merged["successes"], 7);
        assert_eq!(merged["appliedExecutionIds"].as_array().unwrap().len(), 2);
        assert_eq!(merged["status"], "validated");
        assert!(merged.get("__counterDelta").is_none());
    }

    #[test]
    fn owner_dispatch_is_atomic_and_metadata_is_preserved() {
        let (store, dir) = temp_store();
        let message = json!({"id":"m1","session_id":"room:r","role":"user","content":"내 지시","metadata":{"authorKind":"owner","roomId":"r"}});
        let job = json!({"id":"j1","kind":"room","status":"queued"});
        let (saved, _) = store
            .write_message_with_record(&message, "job", &job)
            .unwrap();
        assert_eq!(saved["metadata"]["authorKind"], "owner");
        assert_eq!(store.message("m1").unwrap()["content"], "내 지시");
        let mut conflicting = message.clone();
        conflicting["id"] = json!("m2");
        assert!(store
            .write_message_with_record(&conflicting, "job", &job)
            .is_none());
        assert!(
            store.message("m2").is_none(),
            "queue failure must roll back owner insertion"
        );
        assert_eq!(store.messages("room:r").len(), 1);
        store.put("agent", &json!({"id":"a","model":"old"}));
        assert!(store
            .patch_records(
                "agent",
                &["a".into(), "missing".into()],
                &json!({"model":"new"})
            )
            .is_none());
        assert_eq!(store.get("agent", "a").unwrap()["model"], "old");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn finalization_is_idempotent_and_conflict_aware() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let execution = json!({"id":"exec-1","status":"completed"});
        let marker = json!({"id":"execution:exec-1","payloadHash":"hash-1"});
        let improvement = json!({"id":"imp-1","uses":0,"status":"adopted"});
        let observation = json!({"id":"obs-1"});
        assert_eq!(
            store
                .finalize_once(&execution, &marker, &[improvement.clone()], &[observation.clone()])
                .unwrap(),
            FinalizeOutcome::Applied
        );
        assert_eq!(
            store
                .finalize_once(&execution, &marker, &[improvement.clone()], &[observation.clone()])
                .unwrap(),
            FinalizeOutcome::AlreadyApplied
        );
        let conflicting = json!({"id":"execution:exec-1","payloadHash":"hash-2"});
        assert_eq!(
            store
                .finalize_once(&execution, &conflicting, &[], &[])
                .unwrap(),
            FinalizeOutcome::Conflict
        );
        assert_eq!(store.get("improvement", "imp-1").unwrap()["uses"], 0);
        assert_eq!(store.try_all("improvement").unwrap().len(), 1);
    }

    #[test]
    fn concurrent_finalizations_apply_once() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let execution = json!({"id":"exec-2","status":"completed"});
        let marker = json!({"id":"execution:exec-2","payloadHash":"hash-2"});
        let improvement = json!({"id":"imp-2","uses":0});
        let mut handles = Vec::new();
        for _ in 0..2 {
            let store = store.clone();
            let execution = execution.clone();
            let marker = marker.clone();
            let improvement = improvement.clone();
            handles.push(std::thread::spawn(move || {
                store
                    .finalize_once(&execution, &marker, &[improvement], &[])
                    .unwrap()
            }));
        }
        let outcomes = handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>();
        assert!(outcomes.contains(&FinalizeOutcome::Applied));
        assert!(outcomes.contains(&FinalizeOutcome::AlreadyApplied));
        assert_eq!(store.try_all("execution_finalization").unwrap().len(), 1);
    }

    #[test]
    fn owner_memory_correction_supersedes_atomically_and_rejects_stale_edit(){
        let (store,dir)=temp_store();
        let original=json!({"id":"m-old","text":"Rust",
            "scope":"agent","agentId":"a","partitionKey":"local",
            "status":"active","key":"programming-language"});
        store.put("memory",&original).unwrap();
        let mut old=original.clone();
        old["status"]=json!("superseded");
        old["supersededBy"]=json!("m-new");
        let mut newer=original.clone();
        newer["id"]=json!("m-new");newer["text"]=json!("Kotlin");
        let event=json!({"id":"e1","partitionKey":"local","agentId":"a",
            "key":"programming-language","fromMemoryId":"m-old",
            "toMemoryId":"m-new","kind":"owner_edit","sourceMessageIds":[],
            "occurredAt":"2026-11-30T00:00:00Z",
            "evidenceQuote":"","before":original,"after":newer});
        assert!(store.revise_memory_if_active(&original,&old,&newer,&event).unwrap());
        assert_eq!(store.get("memory","m-old").unwrap()["status"],"superseded");
        assert_eq!(store.get("memory","m-new").unwrap()["text"],"Kotlin");
        assert_eq!(store.memory_transitions("local","a","programming-language").len(),1);
        let mut obsolete=original.clone();
        obsolete["text"]=json!("Python");
        assert!(!store.revise_memory_if_active(&original,&old,&obsolete,&event).unwrap());
        assert_eq!(store.all("memory").len(),2,"conflicting edit must not create a third fact");
        drop(store);let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn indexed_execution_page_is_ordered_bounded_and_scoped(){
        let (store,dir)=temp_store();
        for (id,started) in [
            ("old","2026-11-23T09:00:00Z"),
            ("new","2026-11-29T09:00:00Z"),
            ("middle","2026-11-27T09:00:00Z")
        ]{
            store.put("execution",&json!({"id":id,"startedAt":started,
                "request":"private task"})).unwrap();
        }
        store.put("job",&json!({"id":"newer-other-kind",
            "startedAt":"2027-01-01T00:00:00Z"})).unwrap();
        let top=store.execution_page(2,0).unwrap();
        assert_eq!(top.len(),2);
        assert_eq!(top[0]["id"],"new");
        assert_eq!(top[1]["id"],"middle");
        let tail=store.execution_page(2,2).unwrap();
        assert_eq!(tail.len(),1);
        assert_eq!(tail[0]["id"],"old");
        assert!(store.execution_page(1,9).unwrap().is_empty());
        let conn=store.conn.lock().unwrap();
        let plan:String=conn.query_row(
            "EXPLAIN QUERY PLAN SELECT data FROM records
             INDEXED BY idx_execution_started WHERE kind='execution'
             ORDER BY COALESCE(json_extract(data,'$.startedAt'),
                               json_extract(data,'$.createdAt'),created_at) DESC,id DESC
             LIMIT 2 OFFSET 0",[],|row|row.get(3)).unwrap();
        assert!(plan.contains("idx_execution_started"),"{plan}");
        drop(conn);drop(store);
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn try_all_preserves_records_and_returns_them() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        store.put("memory", &json!({"id":"m1","text":"a"}));
        store.put("memory", &json!({"id":"m2","text":"b"}));
        let records = store.try_all("memory").unwrap();
        assert_eq!(records.len(), 2);
    }

    #[test]
    fn checkpointed_history_resumes_without_loading_archived_html(){
        let store=Store::open(std::path::Path::new(":memory:")).unwrap();
        for i in 0..90{
            store.write_message(&json!({"session_id":"s","role":"tool",
                "tool_call_id":format!("old-{i}"),
                "content":"OLD_BLOB_".repeat(2_000)})).unwrap();
        }
        let marker=store.write_message(&json!({"session_id":"s",
            "role":"assistant","content":"checkpoint"})).unwrap();
        store.write_message(&json!({"session_id":"s","role":"user",
            "content":"최신 작업 계속"})).unwrap();
        store.write_message(&json!({"session_id":"s","role":"assistant",
            "content":"current answer"})).unwrap();
        let id=marker["id"].as_str().unwrap();
        let after=store.try_recent_messages_after("s",id,40).unwrap().unwrap();
        assert_eq!(after.len(),2);
        assert_eq!(after[0]["content"],"최신 작업 계속");
        assert_eq!(after[1]["content"],"current answer");
        assert!(!json!(after).to_string().contains("OLD_BLOB_"));
        assert!(store.try_recent_messages_after("other",id,40).unwrap().is_none());
        assert!(store.try_recent_messages_after("s","no-longer-here",40).unwrap().is_none());
        assert_eq!(store.messages("s").len(),93,
            "checkpoint reads cannot mutate archived events");
        store.clear_messages("s");
        assert!(store.try_recent_messages_after("s",id,40).unwrap().is_none());
    }

    #[test]
    fn indexed_recent_history_skips_archived_tool_dumps_and_preserves_order(){
        let store=Store::open(std::path::Path::new(":memory:")).unwrap();
        store.write_message(&json!({"session_id":"recent","role":"user",
            "content":"Original owner task"})).unwrap();
        for index in 0..70 {
            store.write_message(&json!({"session_id":"recent","role":"tool",
                "content":format!("{index}:{}","OLD_HTML_".repeat(2000)),
                "tool_call_id":format!("call-{index}")})).unwrap();
        }
        store.write_message(&json!({"session_id":"recent","role":"user",
            "content":"이어서해"})).unwrap();
        for _ in 0..50 {
            store.write_message(&json!({"session_id":"recent","role":"assistant",
                "content":"learning noise","metadata":{"kind":"learning_report"}})).unwrap();
        }
        store.write_message(&json!({"session_id":"other","role":"user",
            "content":"ISOLATED_PRIVATE"})).unwrap();
        let latest=store.try_recent_messages("recent",4).unwrap();
        assert_eq!(latest.len(),4);
        assert_eq!(latest.last().unwrap()["content"],"이어서해");
        assert!(latest.iter().all(|row|row["metadata"]["kind"]!="learning_report"));
        assert!(!json!(latest).to_string().contains("0:OLD_HTML_"));
        let owners=store.try_recent_user_messages("recent",16).unwrap();
        assert_eq!(owners.len(),2);
        assert_eq!(owners[0]["content"],"Original owner task");
        assert_eq!(owners[1]["content"],"이어서해");
        assert!(!json!(owners).to_string().contains("OLD_HTML_"));
        assert!(!json!(owners).to_string().contains("ISOLATED_PRIVATE"));
        assert_eq!(store.messages("recent").len(),122,
            "indexed retrieval must never mutate or drop archived evidence");
        let empty=store.try_recent_messages("not-this-session",10).unwrap();
        assert!(empty.is_empty());
    }

    #[test]
    fn audit_usage_session_index_is_scoped_and_ignores_unrelated_records(){
        let store=Store::open(std::path::Path::new(":memory:")).unwrap();
        store.audit("model.usage",json!({"sessionId":"usage-s","promptTokens":350,
            "completionTokens":150,"totalTokens":500,"cachedPromptTokens":100,
            "estimated":false}));
        store.audit("model.usage",json!({"sessionId":"other","promptTokens":10_000,
            "completionTokens":1000,"totalTokens":11_000,"estimated":false}));
        store.audit("irrelevant",json!({"sessionId":"usage-s","totalTokens":90_000}));
        let usage=store.session_usage("usage-s");
        assert_eq!(usage["calls"],1);
        assert_eq!(usage["totalTokens"],500);
        assert_eq!(usage["cachedPromptTokens"],100);
        assert_eq!(usage["unpricedCalls"],1);
        assert!(usage["configuredCostUsd"].is_null());
        let conn=store.conn.lock().unwrap();
        let plan:String=conn.query_row(
            "EXPLAIN QUERY PLAN SELECT COUNT(*) FROM audit
                WHERE event='model.usage' AND json_valid(detail)
                  AND json_extract(detail,'$.sessionId')='usage-s'",
            [],|row|row.get(3)).unwrap();
        assert!(plan.contains("idx_audit_usage_session"),"{plan}");
    }

    #[test]
    fn session_usage_breakdown_keeps_lifetime_and_since_clear_separate(){
        let store=Store::open(std::path::Path::new(":memory:")).unwrap();
        store.audit("model.usage",json!({"sessionId":"s","purpose":"chat",
            "promptTokens":56000,"completionTokens":100,"totalTokens":56100,
            "cachedPromptTokens":50000,"estimated":false}));
        store.audit("model.usage",json!({"sessionId":"s","purpose":"helper",
            "promptTokens":1000,"completionTokens":20,"totalTokens":1020,
            "estimated":true}));
        store.audit("chat.session_cleared",json!({"sessionId":"s"}));
        store.audit("model.usage",json!({"sessionId":"s","purpose":"chat",
            "promptTokens":250,"completionTokens":50,"totalTokens":300,"estimated":false}));
        store.audit("model.usage",json!({"sessionId":"other","purpose":"chat",
            "promptTokens":500000,"completionTokens":0,"totalTokens":500000}));
        assert_eq!(store.session_usage("s")["totalTokens"],57420);
        let report=store.session_usage_breakdown("s");
        let groups=report["byPurpose"].as_array().unwrap();
        let chat=groups.iter().find(|g|g["purpose"]=="chat").unwrap();
        let helper=groups.iter().find(|g|g["purpose"]=="helper").unwrap();
        assert_eq!(chat["calls"],2);
        assert_eq!(chat["totalTokens"],56400);
        assert_eq!(chat["tokensSinceClear"],300);
        assert_eq!(chat["observedCachedTokens"],50000);
        assert_eq!(helper["totalTokens"],1020);
        assert_eq!(helper["tokensSinceClear"],0);
        assert_eq!(report["recentCalls"].as_array().unwrap().len(),3);
        assert_eq!(report["hasClearMarker"],true);
        store.put("execution",&json!({"id":"exam","sessionId":"s","inputContext":{
            "sourceCharacterCounts":{"fixedSystemPrompt":54000,"agentPersona":52000,
                "ownerInstructions":1000,"selectedHistory":120}}})).unwrap();
        let explained=store.session_usage_breakdown("s");
        assert_eq!(explained["latestSourceCharacterCounts"]["agentPersona"],52000);
        assert_eq!(explained["latestSourceCharacterCounts"]["selectedHistory"],120);
        assert!(explained["recentPromptProfiles"].as_array().unwrap().is_empty());
    }

    #[test]
    fn algorithm_kind_query_is_indexed_and_excludes_unrelated_live_policies(){
        let store=Store::open(std::path::Path::new(":memory:")).unwrap();
        for (id,kind,status) in [
            ("policy-a","memory.importance","active"),
            ("policy-b","strategy.selection","active"),
            ("policy-c","memory.importance","disabled"),
        ] {
            store.put("algorithm",&json!({
                "id":id,"kind":kind,"status":status,
                "implementation":"fixed",
            })).unwrap();
        }
        let queried=store.algorithms_for_kind("memory.importance").unwrap();
        assert_eq!(queried.len(),2);
        assert!(queried.iter().all(|row|row["kind"]=="memory.importance"));
        assert!(store.algorithms_for_kind("missing").unwrap().is_empty());
        let conn=store.conn.lock().unwrap();
        let plan:String=conn.query_row(
            // With only three test rows SQLite legitimately prefers the
            // primary index. Force the partial expression index here to
            // verify its existence and usability; production retains the
            // query planner's cost-based choice.
            "EXPLAIN QUERY PLAN SELECT data FROM records INDEXED BY idx_algorithm_kind
             WHERE kind='algorithm'
                AND json_extract(data,'$.kind')='memory.importance' ORDER BY id",
            [],|row|row.get(3),
        ).unwrap();
        assert!(plan.contains("idx_algorithm_kind"),"{plan}");
    }

    #[test]
    fn bounded_provenance_query_observes_only_requested_run_and_order(){
        let store=Store::open(std::path::Path::new(":memory:")).unwrap();
        for (id,run,seq) in [
            ("r1","run-a",1),("r2","run-a",2),
            ("noise","run-b",700),("r3","run-a",3)
        ] {
            store.put("execution_operation",&json!({
                "id":id,"runId":run,"opSeq":seq,
                "status":"completed","tool":"workspace_read"
            })).unwrap();
        }
        let rows=store.recent_execution_operations("run-a",2).unwrap();
        assert_eq!(rows.len(),2);
        assert_eq!(rows[0]["id"],"r2");
        assert_eq!(rows[1]["id"],"r3");
        assert_eq!(store.recent_execution_operations("run-b",2).unwrap().len(),1);
        let conn=store.conn.lock().unwrap();
        let detail:String=conn.query_row(
            "EXPLAIN QUERY PLAN SELECT data FROM records
             WHERE kind='execution_operation'
               AND json_extract(data,'$.runId')='run-a'
             ORDER BY CAST(json_extract(data,'$.opSeq') AS INTEGER) DESC,id DESC LIMIT 2",
            [],|row|row.get(3)
        ).unwrap();
        assert!(detail.contains("idx_operation_run"),"{detail}");
    }

    #[test]
    fn recovery_queries_keep_unknown_tool_effects_scoped_to_owning_session(){
        let store=Store::open(std::path::Path::new(":memory:")).unwrap();
        store.put("job",&json!({"id":"live","status":"running","queuedAt":"2026-11-17T00:00:00Z"}));
        store.put("job",&json!({"id":"done","status":"completed"}));
        assert_eq!(store.active_jobs().unwrap().len(),1);
        store.put("execution",&json!({"id":"run-a","sessionId":"s-a","status":"interrupted"}));
        store.put("execution",&json!({"id":"run-b","sessionId":"s-b","status":"running"}));
        store.put("execution_operation",&json!({"id":"tool-a","runId":"run-a",
            "status":"interrupted","outcomeUnknown":true}));
        store.put("execution_operation",&json!({"id":"tool-b","sessionId":"s-b",
            "status":"running","effectState":"started"}));
        store.put("execution_operation",&json!({"id":"safe","sessionId":"s-safe",
            "status":"completed","effectState":"committed","outcomeUnknown":false}));
        let sessions=store.uncertain_effect_sessions().unwrap();
        assert!(sessions.contains("s-a"));
        assert!(sessions.contains("s-b"));
        assert!(!sessions.contains("s-safe"));
        assert_eq!(store.running_recovery_records("execution").unwrap().len(),1);
        assert_eq!(store.running_recovery_records("execution_operation").unwrap().len(),1);
        assert!(store.running_recovery_records("job").is_err());
    }

    #[test]
    fn recovery_queue_read_does_not_treat_corrupt_json_as_idle(){
        let store=Store::open(std::path::Path::new(":memory:")).unwrap();
        {
            let conn=store.conn.lock().unwrap();
            // This partial index validates JSON during INSERT. Disable it
            // only in this corruption fixture so the read path sees damage.
            conn.execute_batch("DROP INDEX idx_job_status").unwrap();
            conn.execute("INSERT INTO records(kind,id,data) VALUES('job','damaged','{bad')",[])
                .unwrap();
        }
        assert!(store.active_jobs().is_err());
    }

    #[test]
    fn scoped_effect_history_preserves_pending_replay_and_resource_inspection() {
        let store=Store::open(std::path::Path::new(":memory:")).unwrap();
        let resource="github:example";
        let effect_id="effect-repeat";
        store.put("execution_operation", &json!({
            "id":"pending", "sessionId":"owner", "resourceKey":resource,
            "effectId":effect_id, "effectState":"effect_unknown",
            "observedVersion":"sha256:old"
        })).unwrap();
        for n in 0..320 {
            store.put("execution_operation", &json!({
                "id":format!("unrelated-{n}"), "sessionId":"owner",
                "resourceKey":format!("other-{n}"), "effectId":format!("noise-{n}"),
                "effectState":"completed"
            })).unwrap();
        }
        store.put("execution_operation", &json!({
            "id":"wrong-session", "sessionId":"different",
            "resourceKey":resource, "effectId":effect_id,
            "effectState":"effect_unknown"
        })).unwrap();
        store.put("execution_operation", &json!({
            "id":"same-resource", "sessionId":"owner", "resourceKey":resource,
            "effectId":"different-effect", "effectState":"verified",
            "observedVersion":"sha256:new"
        })).unwrap();
        store.put("execution_operation", &json!({
            "id":"same-effect", "sessionId":"owner", "resourceKey":"unrelated-resource",
            "effectId":effect_id, "effectState":"started"
        })).unwrap();

        let scoped=store.related_effect_operations(
            "owner",Some(resource),Some(effect_id)
        ).unwrap();
        assert_eq!(scoped.len(),3, "{scoped:?}");
        assert!(scoped.iter().any(|op|op["id"]=="pending"));
        assert!(scoped.iter().any(|op|op["id"]=="same-resource"));
        assert!(scoped.iter().any(|op|op["id"]=="same-effect"));
        let all=store.session_operations("owner").unwrap();
        assert_eq!(all.len(),323);
        let expected=all.iter()
            .filter(|op|op["resourceKey"]==resource || op["effectId"]==effect_id)
            .map(|op|op["id"].clone()).collect::<Vec<_>>();
        let actual=scoped.iter().map(|op|op["id"].clone()).collect::<Vec<_>>();
        assert_eq!(actual,expected,"scoped results must retain full-session order");
        let effect=json!({"effectId":effect_id,"gated":true,"tool":"github_api"});
        let scoped_ordered=scoped.iter().rev().cloned().collect::<Vec<_>>();
        let all_ordered=all.iter().rev().cloned().collect::<Vec<_>>();
        assert_eq!(
            crate::engine::effect::unresolved(&effect,&scoped_ordered),
            crate::engine::effect::unresolved(&effect,&all_ordered)
        );
        assert_eq!(
            crate::engine::effect::prepare("owner","github_api",
                &json!({"path":"example","method":"POST"}),&scoped_ordered)
                ["beforeVersion"]["version"],
            crate::engine::effect::prepare("owner","github_api",
                &json!({"path":"example","method":"POST"}),&all_ordered)
                ["beforeVersion"]["version"]
        );
        assert_eq!(
            store.related_effect_operations("owner",None,Some(effect_id))
                .unwrap().len(),2
        );
        assert_eq!(
            store.related_effect_operations("owner",None,None).unwrap().len(),0
        );
        assert_eq!(
            store.related_effect_operations("owner",Some(resource),None)
                .unwrap().len(),2
        );
    }

    #[test]
    fn scoped_effect_history_query_uses_both_partial_indexes() {
        let store=Store::open(std::path::Path::new(":memory:")).unwrap();
        let conn=store.conn.lock().unwrap();
        let mut statement=conn.prepare(
            "EXPLAIN QUERY PLAN SELECT data,id,created_at,updated_at FROM (
                SELECT data,id,created_at,updated_at FROM records
                WHERE kind='execution_operation'
                  AND json_extract(data,'$.sessionId')=?1
                  AND json_extract(data,'$.resourceKey')=?2
                UNION ALL
                SELECT data,id,created_at,updated_at FROM records
                WHERE kind='execution_operation'
                  AND json_extract(data,'$.sessionId')=?1
                  AND json_extract(data,'$.effectId')=?3
                  AND (?2 IS NULL OR json_extract(data,'$.resourceKey') IS NOT ?2)
             ) ORDER BY updated_at DESC,id DESC"
        ).unwrap();
        let details=statement.query_map(params!["owner","resource","effect"],
            |row|row.get::<_,String>(3)).unwrap()
            .collect::<Result<Vec<_>,_>>().unwrap().join("\\n");
        assert!(details.contains("idx_operation_session_resource"),"{details}");
        assert!(details.contains("idx_operation_session_effect"),"{details}");
    }

    #[test]
    fn final_answer_and_execution_link_are_atomic_and_exactly_once(){
        let store=Store::open(std::path::Path::new(":memory:")).unwrap();
        store.put("execution",&json!({
            "id":"run-final","sessionId":"chat-1",
            "status":"running","phase":"finalizing",
        })).unwrap();
        let message=json!({"session_id":"chat-1","role":"assistant","content":"finished",
            "metadata":{"executionId":"run-final"}});
        assert!(store.write_final_message_and_link("run-final",&json!({
            "session_id":"other","role":"assistant","content":"forged",
        })).is_none());
        let (saved,linked)=store.write_final_message_and_link("run-final",&message).unwrap();
        assert_eq!(linked["finalMessageId"],saved["id"]);
        assert_eq!(store.get("execution","run-final").unwrap()["finalMessageId"],saved["id"]);
        assert!(store.write_final_message_and_link("run-final",&message).is_none());
        assert_eq!(store.messages("chat-1").len(),1);
        store.put("execution",&json!({"id":"run-closed","sessionId":"chat-1",
            "status":"cancelled"})).unwrap();
        assert!(store.write_final_message_and_link("run-closed",&message).is_none());
        assert_eq!(store.messages("chat-1").len(),1);
    }

    #[test]
    fn broken_finalization_marker_is_an_error() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        {
            let conn = store.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO records(kind,id,data) VALUES('execution_finalization','execution:broken','{bad')",
                [],
            )
            .unwrap();
        }
        let execution = json!({"id":"broken","status":"completed"});
        let marker = json!({"id":"execution:broken","payloadHash":"hash"});
        assert!(store.finalize_once(&execution, &marker, &[], &[]).is_err());
    }
}
