//! Job queue, execution, approval and room work-board queries.
//! All methods read the shared `records`/`messages`/`execution` indexes.
use super::{Store, record_from_row};
use rusqlite::params;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

impl Store {
    /// Remote queue discovery is indexed by immutable creation order and
    /// excludes historical reports; the per-job patch_if is the lease CAS.
    pub fn queued_remote_jobs(&self)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='remote_job' AND json_extract(data,'$.status')='queued'
             ORDER BY created_at ASC,id ASC"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([],record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Scan only outstanding remote leases for reconciliation; a completed
    /// remote history may be large even when no work is currently running.
    pub fn leased_remote_jobs(&self)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='remote_job' AND json_extract(data,'$.status')='leased'"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([],record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Only current work reaches dispatch; historical payloads stay in SQLite.
    /// UI status polling counts live jobs through the indexed status column,
    /// without repeatedly parsing years of historical job JSON.
    pub fn active_job_count(&self) -> Result<usize, String> {
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let count=conn.query_row(
            "SELECT COUNT(*) FROM records
             WHERE kind='job'
               AND json_extract(data,'$.status')
                   IN ('queued','running','planning','reviewing','repairing')",
            [],|row|row.get::<_,i64>(0)
        ).map_err(|error|error.to_string())?;
        Ok(count.max(0) as usize)
    }

    /// Accepted but not started is not running: the glance and the
    /// spoken status split queued work from work actually under way,
    /// so a stuck queue never wears the working label.
    pub fn queued_job_count(&self) -> Result<usize, String> {
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let count=conn.query_row(
            "SELECT COUNT(*) FROM records
             WHERE kind='job'
               AND json_extract(data,'$.status')='queued'",
            [],|row|row.get::<_,i64>(0)
        ).map_err(|error|error.to_string())?;
        Ok(count.max(0) as usize)
    }

    /// Halted-for-a-person jobs (evidence review, resume, uncertain
    /// outcome, approval) stay visible in the tray until resolved;
    /// they are not running, so the active count alone would hide
    /// them the moment parallel work ends.
    pub fn needs_you_job_count(&self) -> Result<usize, String> {
        Ok(self.needs_you_job_summary()?.0)
    }

    /// Count plus the age of the oldest halted job: four items
    /// waiting an hour is a stuck queue, twenty fresh ones is not,
    /// so the glance and the spoken status name the oldest wait,
    /// not just the count (same rule as the approval queue).
    pub fn needs_you_job_summary(&self) -> Result<(usize, Option<i64>), String> {
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let (count, oldest)=conn.query_row(
            "SELECT COUNT(*),
                    CAST((julianday('now')-julianday(MIN(updated_at)))*1440 AS INTEGER)
             FROM records
             WHERE kind='job'
               AND json_extract(data,'$.status')
                   IN ('needs_review','interrupted','in_doubt','awaiting_approval')",
            [],|row|Ok((row.get::<_,i64>(0)?, row.get::<_,Option<i64>>(1)?))
        ).map_err(|error|error.to_string())?;
        Ok((count.max(0) as usize, oldest.filter(|m| *m >= 0)))
    }

    /// Finished work is a handback, not a silent done: completions
    /// from the last hour stay counted in the glance even if the
    /// user was away (or reloaded) when the work ended, instead of
    /// vanishing with the tray's sixty-second done line. Older
    /// completions are history and never counted here.
    pub fn recent_completed_job_count(&self) -> Result<usize, String> {
        self.recent_job_count("completed")
    }

    /// Failure is news the user must handle, not a two-minute toast:
    /// a job that failed in the last hour stays counted in the
    /// glance even if the user was away or reloaded when it broke,
    /// under the same one-hour rule as the completion handback.
    /// Older failures are history and never counted here.
    pub fn recent_failed_job_count(&self) -> Result<usize, String> {
        self.recent_job_count("failed")
    }

    fn recent_job_count(&self, status: &str) -> Result<usize, String> {
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let count=conn.query_row(
            "SELECT COUNT(*) FROM records
             WHERE kind='job'
               AND json_extract(data,'$.status')=?1
               AND (julianday('now')-julianday(updated_at))*1440 BETWEEN 0 AND 60",
            [status],|row|row.get::<_,i64>(0)
        ).map_err(|error|error.to_string())?;
        Ok(count.max(0) as usize)
    }

    /// Session cancellation must not materialize the global execution
    /// archive. The existing session index bounds the active-run probe.
    pub fn has_running_execution_for_session(&self, session_id: &str) -> Result<bool, String> {
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let running=conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM records
             WHERE kind='execution'
               AND json_extract(data,'$.sessionId')=?1
               AND json_extract(data,'$.status')='running'
             LIMIT 1)",
            [session_id],|row|row.get::<_,i64>(0),
        ).map_err(|error|error.to_string())?;
        Ok(running!=0)
    }

    pub fn active_jobs(&self) -> Result<Vec<Value>, String> {
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare("SELECT data,id,created_at,updated_at FROM records
            WHERE kind='job' AND json_extract(data,'$.status') IN ('queued','running')
            ORDER BY json_extract(data,'$.queuedAt'),id").map_err(|e|e.to_string())?;
        let rows=stmt.query_map([],record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Delegate cancellation must not parse all historical sessions.
    /// Filter child relationships in SQLite with the partial parent index.
    pub fn delegated_child_sessions(&self, parent_session_id: &str) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().map_err(|error| error.to_string())?;
        let mut statement = conn
            .prepare(
                "SELECT data,id,created_at,updated_at FROM records
                 WHERE kind='session' AND json_extract(data,'$.delegated')=1
                   AND json_extract(data,'$.parentSessionId')=?1",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([parent_session_id], record_from_row)
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
    }

    /// Recovery only deserializes work that was still running at restart.
    pub fn running_recovery_records(&self, kind: &str) -> Result<Vec<Value>, String> {
        let sql = match kind {
            "execution" => "SELECT data,id,created_at,updated_at FROM records
                WHERE kind='execution' AND json_extract(data,'$.status')='running'",
            "execution_operation" => "SELECT data,id,created_at,updated_at FROM records
                WHERE kind='execution_operation' AND json_extract(data,'$.status')='running'",
            "external_agent_run" => "SELECT data,id,created_at,updated_at FROM records
                WHERE kind='external_agent_run' AND json_extract(data,'$.status')='running'",
            _ => return Err(format!("unsupported recovery kind: {kind}")),
        };
        let conn = self.conn.lock().map_err(|error| error.to_string())?;
        let mut stmt = conn.prepare(sql).map_err(|error| error.to_string())?;
        let rows = stmt.query_map([], record_from_row).map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
    }

    /// A single SQL join replaces N per-job scans of the complete tool log.
    /// A tool left in flight is uncertain even before outcomeUnknown is saved.
    pub fn uncertain_effect_sessions(&self) -> Result<std::collections::HashSet<String>, String> {
        let conn = self.conn.lock().map_err(|error| error.to_string())?;
        let mut stmt = conn.prepare(
            "SELECT DISTINCT json_extract(ex.data,'$.sessionId')
             FROM records AS op JOIN records AS ex
               ON ex.kind='execution' AND ex.id=json_extract(op.data,'$.runId')
             WHERE op.kind='execution_operation'
               AND (json_extract(op.data,'$.outcomeUnknown')=1
                    OR json_extract(op.data,'$.status')='running')
               AND json_extract(ex.data,'$.sessionId') IS NOT NULL",
        ).map_err(|error| error.to_string())?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<std::collections::HashSet<_>, _>>()
            .map_err(|error| error.to_string())
    }

    /// Frequent single-SDK-run polls must not load other sessions' history.
    pub fn sdk_evidence_for_session(&self, session: &str)
        -> Result<(Vec<Value>,Vec<Value>,Vec<Value>),String> {
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let mut execution=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='execution' AND json_extract(data,'$.sessionId')=?1
             ORDER BY json_extract(data,'$.startedAt') DESC,id DESC LIMIT 1",
        ).map_err(|error|error.to_string())?;
        let runs=execution.query_map([session],record_from_row)
            .map_err(|error|error.to_string())?
            .collect::<Result<Vec<_>,_>>().map_err(|error|error.to_string())?;
        let mut approvals=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='approval' AND json_extract(data,'$.sessionId')=?1
               AND json_extract(data,'$.status')='pending'
             ORDER BY updated_at DESC,id DESC",
        ).map_err(|error|error.to_string())?;
        let pending=approvals.query_map([session],record_from_row)
            .map_err(|error|error.to_string())?
            .collect::<Result<Vec<_>,_>>().map_err(|error|error.to_string())?;
        let Some(run_id)=runs.first().and_then(|run|run["id"].as_str()) else{
            return Ok((runs,pending,Vec::new()));
        };
        let mut effects=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='execution_operation'
               AND json_extract(data,'$.runId')=?1
               AND json_extract(data,'$.outcomeUnknown')=1",
        ).map_err(|error|error.to_string())?;
        let unknown=effects.query_map([run_id],record_from_row)
            .map_err(|error|error.to_string())?
            .collect::<Result<Vec<_>,_>>().map_err(|error|error.to_string())?;
        Ok((runs,pending,unknown))
    }

    /// SDK status polling is scoped to sessions actually owned by SDK runs.
    /// The latest execution is selected in SQLite, so a 1.5-second UI refresh
    /// does not deserialize the whole execution history and tool log.
    pub fn sdk_evidence_rows(&self) -> Result<(Vec<Value>, Vec<Value>), String> {
        let conn = self.conn.lock().map_err(|error| error.to_string())?;
        let mut latest = conn.prepare(
            "SELECT e.data,e.id,e.created_at,e.updated_at FROM records AS sdk
             JOIN records AS e ON e.kind='execution' AND e.id=(
               SELECT current.id FROM records AS current
               WHERE current.kind='execution'
                 AND json_extract(current.data,'$.sessionId')=json_extract(sdk.data,'$.sessionId')
               ORDER BY json_extract(current.data,'$.startedAt') DESC,current.id DESC LIMIT 1
             )
             WHERE sdk.kind='sdk_run'
               AND json_type(sdk.data,'$.sessionId')='text'",
        ).map_err(|error| error.to_string())?;
        let executions = latest.query_map([], record_from_row)
            .map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())?;
        let mut unknown = conn.prepare(
            "SELECT op.data,op.id,op.created_at,op.updated_at
             FROM records AS op
             JOIN records AS execution
               ON execution.kind='execution'
               AND execution.id=json_extract(op.data,'$.runId')
             JOIN records AS sdk
               ON sdk.kind='sdk_run'
               AND json_extract(sdk.data,'$.sessionId')=json_extract(execution.data,'$.sessionId')
             WHERE op.kind='execution_operation'
               AND json_extract(op.data,'$.outcomeUnknown')=1",
        ).map_err(|error| error.to_string())?;
        let operations = unknown.query_map([], record_from_row)
            .map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())?;
        Ok((executions, operations))
    }

    /// Algorithm dispatch is a hot path (every tool, plan, memory call).
    /// Fetch only the requested domain's records rather than decoding every
    /// registered or historical algorithm on every decision.
    pub fn algorithms_for_kind(&self, kind: &str) -> Result<Vec<Value>, String> {
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='algorithm' AND json_extract(data,'$.kind')=?1
             ORDER BY id"
        ).map_err(|error|error.to_string())?;
        let rows=stmt.query_map([kind],record_from_row)
            .map_err(|error|error.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|error|error.to_string())
    }

    /// Legacy improvement migration processes only rows that still need
    /// compatibility fields. Repeated launches must not decode/rewrite the
    /// entire historical improvement archive.
    pub fn legacy_improvements_to_migrate(&self) -> Result<Vec<Value>, String> {
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='improvement'
               AND (
                   COALESCE(json_extract(data,'$.scoreVersion'),0)<1
                   OR (json_extract(data,'$.scoreVersion')=1
                       AND (COALESCE(json_type(data,'$.legacyCounters'),'')!='object'
                            OR json_type(data,'$.evidenceGrade') IS NULL))
               )
             ORDER BY id"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([],record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Fetch only this run's algorithm usage receipts. Finalization must not
    /// deserialize every historical turn to rate a single execution.
    pub fn algorithm_usages_for_execution(&self, execution_id: &str)
        -> Result<Vec<Value>, String> {
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='algorithm_usage'
               AND json_extract(data,'$.executionId')=?1
             ORDER BY id"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([execution_id],record_from_row)
            .map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// An approval retry can inspect only *the same owner/task/operation*
    /// candidate decisions, never all historical approvals or executions.
    /// The caller still checks the original execution's interrupted state and
    /// consumes a matching decision exactly once through patch_if.
    pub fn reusable_approvals_for_lineage(
        &self, session_id: &str, task_id: &str, revision: &str,
        operation_key: &str, tool: &str, args_digest: &str,
    ) -> Result<Vec<Value>, String> {
        if task_id.is_empty() || revision.is_empty() || operation_key.is_empty() {
            return Ok(Vec::new());
        }
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='approval'
               AND json_extract(data,'$.sessionId')=?1
               AND json_extract(data,'$.taskId')=?2
               AND json_extract(data,'$.taskRevision')=?3
               AND json_extract(data,'$.operationKey')=?4
               AND json_extract(data,'$.tool')=?5
               AND json_extract(data,'$.argsDigest')=?6
               AND json_extract(data,'$.status')='approved'
               AND json_extract(data,'$.orphaned')=1
               AND COALESCE(json_extract(data,'$.consumed'),0)=0
             ORDER BY updated_at DESC LIMIT 32"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map(
            params![session_id,task_id,revision,operation_key,tool,args_digest],
            record_from_row,
        ).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Read only unresolved approvals; old decisions must not be decoded on every idle tick.
    /// Owner-facing pending and interrupted decisions. Use the status index
    /// rather than decoding every historical approval after months of work.
    pub fn outstanding_approvals(&self)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records INDEXED BY idx_approval_pending
             WHERE kind='approval'
               AND json_extract(data,'$.status') IN ('pending','interrupted')
             ORDER BY updated_at DESC,id DESC"
        ).map_err(|error|error.to_string())?;
        let rows=stmt.query_map([],record_from_row)
            .map_err(|error|error.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|error|error.to_string())
    }

    pub fn pending_approvals(&self) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().map_err(|error| error.to_string())?;
        let mut stmt = conn.prepare(
            "SELECT data, id, created_at, updated_at FROM records
             WHERE kind='approval' AND json_extract(data,'$.status')='pending'",
        ).map_err(|error| error.to_string())?;
        let rows = stmt.query_map([], record_from_row).map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
    }

    /// SQLite filters the due queue by actual timestamps; legacy time-zone offsets stay valid.
    /// Disabled and future automations are not deserialized by the periodic dispatcher.

    /// Indexed existence probe without loading or parsing historical receipts.
    /// Errors are returned to the caller so budget release can fail closed.
    pub fn has_unknown_execution_effect(&self, run_id: &str) -> Result<bool, String> {
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let found=conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM records
                 WHERE kind='execution_operation'
                   AND json_extract(data,'$.runId')=?1
                   AND json_extract(data,'$.outcomeUnknown')=1
             )",
            [run_id],|row|row.get::<_,i64>(0)
        ).map_err(|error|error.to_string())?;
        Ok(found!=0)
    }

    /// Task-scoped recovery reads use idx_execution_task rather than
    /// deserializing every historical execution from unrelated tasks.
    pub fn executions_for_task(&self, task_id: &str) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().map_err(|error| error.to_string())?;
        let mut stmt = conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='execution' AND json_extract(data,'$.taskId')=?1
             ORDER BY json_extract(data,'$.startedAt') DESC,id DESC",
        ).map_err(|error| error.to_string())?;
        let rows = stmt.query_map([task_id], record_from_row)
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
    }

    /// Append one immutable evidence summary for a completed room agent turn.
    /// The message ID is the idempotency key across worker restarts. No model
    /// output or raw tool payload is stored in this structured board.
    pub fn publish_room_work_receipt(&self, value:&Value) -> Result<bool,String> {
        let field=|name:&str| -> Result<&str,String> {
            let v=value[name].as_str().ok_or_else(||format!("room board missing {name}"))?;
            if v.trim().is_empty()||v.len()>256{return Err(format!("invalid room board {name}"));}
            Ok(v)
        };
        let room=field("roomId")?;
        let session=field("sessionId")?;
        let source=field("sourceMessageId")?;
        let message=field("messageId")?;
        let agent=field("agentId")?;
        let execution=field("executionId")?;
        let summary=value["summary"].as_object()
            .ok_or("room board summary must be an object")?;
        let receipts=summary.get("receipts").and_then(Value::as_array)
            .ok_or("room board receipts must be an array")?;
        if receipts.is_empty()||receipts.len()>12 {return Err("room board receipt count out of bounds".into());}
        let serialized=Value::Object(summary.clone()).to_string();
        if serialized.len()>8_192{return Err("room board summary exceeds 8192 bytes".into());}
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let changed=conn.execute(
            "INSERT INTO room_work_receipts(
                room_id,session_id,source_message_id,message_id,agent_id,execution_id,summary
             ) VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(message_id) DO NOTHING",
            params![room,session,source,message,agent,execution,serialized]
        ).map_err(|e|e.to_string())?;
        Ok(changed==1)
    }

    /// Read the current owner's work board with an indexed, bounded query.
    /// It cannot retrieve another room, session, owner message or in-flight
    /// operation, even if a peer injects an unrelated identifier into text.
    pub fn room_work_receipts(
        &self, room:&str,session:&str,source:&str,limit:usize
    )->Result<Vec<Value>,String>{
        if limit==0{return Ok(Vec::new());}
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT message_id,agent_id,execution_id,summary
               FROM room_work_receipts
              WHERE room_id=?1 AND session_id=?2 AND source_message_id=?3
              ORDER BY created_at DESC,message_id DESC LIMIT ?4"
        ).map_err(|e|e.to_string())?;
        let values=stmt.query_map(params![room,session,source,limit.min(16) as i64],|row|{
            let summary:String=row.get(3)?;
            Ok(json!({"messageId":row.get::<_,String>(0)?,
                "agentId":row.get::<_,String>(1)?,
                "executionId":row.get::<_,String>(2)?,
                "summary":serde_json::from_str::<Value>(&summary).unwrap_or(Value::Null)}))
        }).map_err(|e|e.to_string())?;
        values.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Repeated effect checks must not parse the entire historical tool journal.
    /// Sorted newest-first to retain the previous all(kind) + reverse semantics.
    pub fn session_execution_operations(&self, session_id: &str) -> Result<Vec<Value>, String> {
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='execution_operation'
               AND json_extract(data,'$.sessionId')=?1
             ORDER BY updated_at DESC"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([session_id],record_from_row)
            .map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// Child task_results use the most recent successful tool receipts only.
    /// Applying LIMIT in SQLite prevents each task poll from deserializing
    /// every tool ever executed by this agent or even this child session.
    pub fn recent_completed_session_operations(
        &self, session_id: &str, limit: usize,
    ) -> Result<Vec<Value>, String> {
        if limit == 0 { return Ok(Vec::new()); }
        let conn = self.conn.lock().map_err(|error| error.to_string())?;
        let mut statement = conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='execution_operation'
               AND json_extract(data,'$.status')='completed'
               AND json_extract(data,'$.sessionId')=?1
             ORDER BY updated_at DESC,id DESC LIMIT ?2",
        ).map_err(|error| error.to_string())?;
        let rows = statement.query_map(
            params![session_id, limit.min(20) as i64], record_from_row
        ).map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|error| error.to_string())
    }

    pub fn resource_execution_operations(&self, resource: &str) -> Result<Vec<Value>, String> {
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='execution_operation'
               AND json_extract(data,'$.resourceKey')=?1"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([resource],record_from_row)
            .map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    /// SDK cumulative model-call budgets count only this session's prior runs.
    pub fn sdk_used_model_calls(&self, session: &str, excluded_run: &str) -> Result<u64, String> {
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let used=conn.query_row(
            "SELECT COALESCE(SUM(
                CASE WHEN json_type(data,'$.modelCalls')='integer'
                THEN MAX(CAST(json_extract(data,'$.modelCalls') AS INTEGER),0)
                ELSE 0 END),0)
             FROM records WHERE kind='execution'
               AND json_extract(data,'$.sessionId')=?1 AND id<>?2",
            rusqlite::params![session,excluded_run],
            |row|row.get::<_,i64>(0)
        ).map_err(|e|e.to_string())?;
        Ok(used.max(0) as u64)
    }

    /// Only this execution's auxiliary model receipts, including retries.
    /// An unknown/in-flight receipt is returned, never treated as zero usage.
    pub fn auxiliary_model_calls(&self, execution_id: &str) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().map_err(|error| error.to_string())?;
        let mut statement = conn.prepare(
            "SELECT data, id, created_at, updated_at FROM records
             WHERE kind='aux_model_call'
               AND json_extract(data,'$.executionId')=?1
             ORDER BY created_at ASC, id",
        ).map_err(|error| error.to_string())?;
        let rows = statement.query_map([execution_id], record_from_row)
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|error|error.to_string())
    }

    /// Bounded page for the tray and spoken status. Attention
    /// outranks activity — fresh failure, halted-for-a-person,
    /// active, then history — so newer completions can never push
    /// the row that needs the user out of the page (the tray rank
    /// and spoken head both assume those rows are present). Three
    /// bounded indexed reads merge in priority order: recent
    /// failures only (an hour-old failure is history and must not
    /// clog the page forever), halted work, then active/history.
    /// Recency cannot live in the index expression (SQLite rejects
    /// nondeterministic index terms at insert), so it is a range
    /// condition on the index's second key instead.
    pub fn job_dashboard_overview(&self,limit:usize)->Result<Vec<Value>,String>{
        let limit=limit.clamp(1,256) as i64;
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let tier="CASE WHEN json_extract(data,'$.status')='failed' THEN 0
                         WHEN json_extract(data,'$.status')
                         IN ('needs_review','interrupted','in_doubt',
                             'awaiting_approval') THEN 1
                         WHEN json_extract(data,'$.status')
                         IN ('queued','running','planning','reviewing',
                             'repairing') THEN 2
                         ELSE 3 END";
        let mut page:Vec<Value>=Vec::new();
        // Priority groups; the last group is plain history (old
        // failures interleaved with completions by recency), read
        // as two bounded index ranges and merged here.
        let groups:[&[&str];4]=[
            &["=0 AND updated_at>=datetime('now','-60 minutes')"],
            &["=1"],
            &["=2"],
            &["=3","=0 AND updated_at<datetime('now','-60 minutes')"],
        ];
        for group in groups{
            if page.len()>=limit as usize{break}
            let mut merged:Vec<Value>=Vec::new();
            for where_clause in group{
                let sql=format!(
                    "SELECT data,id,created_at,updated_at,{tier} AS tier
                     FROM records INDEXED BY idx_job_dashboard_priority_v2
                     WHERE kind='job' AND ({tier}){where_clause}
                     ORDER BY updated_at DESC,id DESC LIMIT ?1");
                let mut stmt=conn.prepare(&sql).map_err(|e|e.to_string())?;
                let rows=stmt.query_map(params![limit],record_from_row)
                    .map_err(|e|e.to_string())?;
                for row in rows{
                    merged.push(row.map_err(|e|e.to_string())?);
                }
            }
            if group.len()>1{
                merged.sort_by(|a,b|b["updatedAt"].as_str()
                    .cmp(&a["updatedAt"].as_str())
                    .then_with(||b["id"].as_str().cmp(&a["id"].as_str())));
            }
            for row in merged{
                if !page.iter().any(|seen|seen["id"]==row["id"]){
                    page.push(row);
                }
            }
        }
        page.truncate(limit as usize);
        Ok(page)
    }

    /// One atomic version for the experience cases, including a new epoch
    /// after database restore. Usage counters do not change the revision.
    pub fn experience_corpus_revision(&self)->Result<(u64,u64),String>{
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let revision=conn.query_row(
            "SELECT COALESCE(
                (SELECT revision FROM memory_corpus_revisions WHERE kind='experience'),0)",
            [],|row|row.get::<_,i64>(0)
        ).map_err(|error|error.to_string())?;
        Ok((self.cache_epoch.load(Ordering::Acquire),revision.max(0) as u64))
    }

    /// O(1) corpus version for memory/attachment-derived document retrieval.
    /// It is updated in the same SQLite transaction as each source mutation.
    pub fn memory_corpus_revision(&self)->Result<(u64,u64,u64),String>{
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let (facts,documents)=conn.query_row(
            "SELECT
                COALESCE((SELECT revision FROM memory_corpus_revisions WHERE kind='memory'),0),
                COALESCE((SELECT revision FROM memory_corpus_revisions WHERE kind='memory_document_chunk'),0)",
            [],|row|Ok((row.get::<_,i64>(0)?.max(0) as u64,
                        row.get::<_,i64>(1)?.max(0) as u64))
        ).map_err(|error|error.to_string())?;
        // Read while holding the same SQLite lock: no restore can change the
        // database incarnation between fetching counts and this epoch.
        Ok((facts,documents,self.cache_epoch.load(Ordering::Acquire)))
    }

    /// Bounded SQL-backed overview, not a full decode/sort of every historical
    /// execution for each dashboard update. The secondary key is deterministic.
    pub fn execution_overview(&self, limit: usize, offset: usize) -> Result<Vec<Value>, String> {
        let conn=self.conn.lock().map_err(|error|error.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records INDEXED BY idx_execution_overview
             WHERE kind='execution'
             ORDER BY COALESCE(json_extract(data,'$.startedAt'),
                               json_extract(data,'$.createdAt'),'') DESC,
                      updated_at DESC, id DESC LIMIT ?1 OFFSET ?2"
        ).map_err(|error|error.to_string())?;
        let rows=stmt.query_map(
            params![limit.clamp(1,1000) as i64,
                    offset.min(i64::MAX as usize) as i64],
            record_from_row,
        ).map_err(|error|error.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|error|error.to_string())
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
}
#[cfg(test)]
mod recent_failed_tests {
    use super::*;

    #[test]
    fn recent_failure_stays_counted_for_one_hour_only() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        store.put("job", &json!({"id":"fresh-failed","status":"failed"})).unwrap();
        store.put("job", &json!({"id":"old-failed","status":"failed"})).unwrap();
        store.put("job", &json!({"id":"fresh-done","status":"completed"})).unwrap();
        store.conn.lock().unwrap().execute(
            "UPDATE records SET updated_at=datetime('now','-61 minutes')
             WHERE kind='job' AND id='old-failed'", [],
        ).unwrap();
        // Away-or-reloaded must not erase a fresh failure, and an
        // hour-old failure is history, not news (loop67 done rule).
        assert_eq!(store.recent_failed_job_count().unwrap(), 1);
        // Queued is accepted, not started: counted apart from the
        // active total so the glance never calls a queue working.
        store.put("job", &json!({"id":"waiting","status":"queued"})).unwrap();
        store.put("job", &json!({"id":"going","status":"running"})).unwrap();
        assert_eq!(store.queued_job_count().unwrap(), 1);
        assert_eq!(store.active_job_count().unwrap(), 2);
        assert_eq!(store.recent_completed_job_count().unwrap(), 1);
    }

    #[test]
    fn dashboard_page_keeps_attention_rows_ahead_of_newer_history() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        for id in ["done-1", "done-2", "done-3"] {
            store.put("job", &json!({"id":id,"status":"completed"})).unwrap();
        }
        store.put("job", &json!({"id":"halted","status":"needs_review"})).unwrap();
        store.put("job", &json!({"id":"broke","status":"failed"})).unwrap();
        store.put("job", &json!({"id":"working","status":"running"})).unwrap();
        // An hour-old failure is history, not news: it must not
        // outrank active work in the bounded page.
        store.put("job", &json!({"id":"old-broke","status":"failed"})).unwrap();
        store.conn.lock().unwrap().execute(
            "UPDATE records SET updated_at=datetime('now','-61 minutes')
             WHERE kind='job' AND id='old-broke'", [],
        ).unwrap();
        let page = store.job_dashboard_overview(3).unwrap();
        let ids: Vec<&str> = page.iter()
            .map(|row| row["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["broke", "halted", "working"]);
    }
}
