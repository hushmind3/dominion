//! SQLite indexed_views operations: one independent inherent impl on Store.
use super::*;

impl Store {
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

    pub(crate) fn execution_operation_subset(&self,field:&str,key:&str)->Result<Vec<Value>,String>{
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
}
