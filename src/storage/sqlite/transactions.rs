//! SQLite transactions operations: one independent inherent impl on Store.
use super::*;

impl Store {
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
            let pending_in_finalizer=execution["piModelInFlight"]==true
                ||execution["kernelState"]["modelInFlight"]==true
                ||execution["kernelState"]["inFlight"].as_array()
                    .is_some_and(|actions|!actions.is_empty());
            let persisted_pending:i64=tx.query_row(
                "SELECT CASE WHEN
                   COALESCE(json_extract(data,'$.piModelInFlight'),0)=1
                   OR COALESCE(json_extract(data,'$.kernelState.modelInFlight'),0)=1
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
}
