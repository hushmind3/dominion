//! SQLite messages operations: one independent inherent impl on Store.
use super::*;

impl Store {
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

    pub(crate) fn backfill_message_archive(&self)->rusqlite::Result<()>{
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
}
