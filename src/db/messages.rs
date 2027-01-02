//! Transcript persistence: message rows, their append-only archive, and
//! attachment blobs with digest verification.
use super::{
    Store, insert_message, message_from_row, query_message, record_from_row,
};
use rusqlite::params;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashSet;

/// The slot belongs to a topic within a single assistant's private scope.
/// message_id is the generation token, independent of wall clock precision.
pub(crate) struct MemoryCheckpoint<'a> {
    pub slot: &'a str,
    pub message_id: &'a str,
}

impl MemoryCheckpoint<'_> {
    pub(super) fn consume(&self, conn: &rusqlite::Connection) -> Result<bool,String> {
        conn.execute(
            "DELETE FROM records WHERE kind='pending_owner_memory' AND id=?1
             AND coalesce(json_extract(data,'$.messageId'),id)=?2",
            params![self.slot,self.message_id],
        ).map(|n|n==1).map_err(|e|e.to_string())
    }
}

impl Store {
    pub(crate) fn write_owner_checkpoint(&self, message:&Value, slot:&str)->Option<Value>{
        let mut conn=self.conn.lock().ok()?;
        let tx=conn.transaction().ok()?;
        let id=insert_message(&tx,message)?;
        let saved=query_message(&tx,&id)?;
        super::upsert_tx(&tx,"pending_owner_memory",&serde_json::json!({
            "id":slot,"messageId":id,"sessionId":saved["session_id"]
        })).ok()?;
        tx.commit().ok()?;
        Some(saved)
    }

    pub(crate) fn discard_checkpoint(&self,checkpoint:&MemoryCheckpoint)->Result<bool,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        checkpoint.consume(&conn)
    }

    pub(crate) fn pending_checkpoints(&self,session:Option<&str>)->Result<Vec<Value>,String>{
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        let mut stmt=conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records
             WHERE kind='pending_owner_memory' AND (?1 IS NULL OR json_extract(data,'$.sessionId')=?1)
             ORDER BY updated_at,rowid"
        ).map_err(|e|e.to_string())?;
        let rows=stmt.query_map([session],record_from_row).map_err(|e|e.to_string())?;
        rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
    }

    pub(crate) fn checkpoint_message(&self,id:&str)->Result<Option<Value>,String>{
        use rusqlite::OptionalExtension;
        let conn=self.conn.lock().map_err(|e|e.to_string())?;
        conn.query_row("SELECT id,session_id,role,content,reasoning,agent_id,tool_calls,tool_call_id,created_at,metadata FROM messages WHERE id=?1",[id],message_from_row)
            .optional().map_err(|e|e.to_string())
    }

    pub(crate) fn pending_side_jobs(&self) -> Result<Vec<Value>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn.prepare(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind='job'
             AND json_extract(data,'$.status')='completed'
             AND json_extract(data,'$.sideDelivery')='pending' ORDER BY rowid"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], record_from_row).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    /// Claim the pending receipt and write both transcript and archive under
    /// one lock. No receipt is consumed if the source or destination changed.
    pub(crate) fn deliver_side_message(
        &self, job: &Value, source: &Value, message: &Value,
    ) -> Result<Option<Value>, String> {
        let input = &job["input"];
        if source["role"] != "assistant" || source["session_id"] != input["sessionId"]
            || source["agent_id"] != input["agentId"] || source["id"] != job["result"]["messageId"]
            || message["session_id"] != input["sideSessionId"] || message["agent_id"] != input["agentId"]
            || message["metadata"]["sideJobId"] != job["id"]
        {
            return Err("위임 결과 출처 불일치".into());
        }
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let changed = tx.execute(
            "UPDATE records SET data=json_set(data,'$.sideDelivery','delivered'),updated_at=datetime('now')
             WHERE kind='job' AND id=?1 AND json_extract(data,'$.sideDelivery')='pending'
             AND json_extract(data,'$.status')='completed'
             AND json_extract(data,'$.result.messageId')=?2
             AND json_extract(data,'$.input.sideSessionId')=?3
             AND json_extract(data,'$.input.sessionId')=?4
             AND json_extract(data,'$.input.parentSessionId')=?5
             AND json_extract(data,'$.input.agentId')=?6",
            params![job["id"].as_str(), source["id"].as_str(), input["sideSessionId"].as_str(),
                input["sessionId"].as_str(), input["parentSessionId"].as_str(), input["agentId"].as_str()]
        ).map_err(|e| e.to_string())?;
        if changed == 0 { return Ok(None); }
        let session = |id: &Value| tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind='session' AND id=?1",
            [id.as_str()], record_from_row,
        ).map_err(|e| e.to_string());
        let side = session(&input["sideSessionId"])?;
        let worker = session(&input["sessionId"])?;
        if side["delegated"] != false || worker["delegated"] != true || side["roomId"].is_string()
            || [&side, &worker].iter().any(|s| s["parentSessionId"] != input["parentSessionId"]
                || s["agentId"] != input["agentId"])
            || (worker["delegationWorkspace"].is_object() && !job["delegationPatchSha256"].is_string())
            || query_message(&tx, source["id"].as_str().ok_or("원문 ID 누락")?).as_ref() != Some(source)
        {
            return Err("위임 결과의 원문 또는 대화가 변경되었습니다.".into());
        }
        let id = insert_message(&tx, message).ok_or("사이드 대화 저장 실패")?;
        let saved = query_message(&tx, &id).ok_or("사이드 대화 확인 실패")?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(Some(saved))
    }

    pub fn write_message(&self, message: &Value) -> Option<Value> {
        let mut conn = self.conn.lock().unwrap();
        let tx=conn.transaction().ok()?;
        let id=insert_message(&tx,message)?;
        let saved=query_message(&tx,&id)?;
        tx.commit().ok()?;
        Some(saved)
    }

    pub fn message(&self, id: &str) -> Option<Value> {
        query_message(&self.conn.lock().unwrap(), id)
    }

    /// Return the original message only when its source digest verifies.
    pub fn source_message(&self, id: &str) -> Option<Value> {
        let conn = self.conn.lock().ok()?;
        let (payload, expected): (String, String) = conn.query_row(
            "SELECT payload,sha256 FROM message_archive WHERE id=?1", [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).ok()?;
        if format!("{:x}", Sha256::digest(payload.as_bytes())) != expected { return None; }
        serde_json::from_str(&payload).ok()
    }

    pub fn archived_message_count(&self) -> usize {
        let Ok(conn) = self.conn.lock() else { return 0; };
        conn.query_row("SELECT COUNT(*) FROM message_archive", [],
            |row| row.get::<_, i64>(0)).map(|count| count.max(0) as usize).unwrap_or(0)
    }

    pub fn put_attachment_source(&self, record: &Value, bytes: &[u8]) -> Option<Value> {
        let id = record["id"].as_str().filter(|id| !id.is_empty())?;
        let digest = format!("{:x}", Sha256::digest(bytes));
        let expected = record["sourceSha256"].as_str()?.strip_prefix("sha256:")?;
        if digest != expected || record["size"].as_u64()? != bytes.len() as u64 { return None; }
        let mut conn = self.conn.lock().ok()?;
        let tx = conn.transaction().ok()?;
        tx.execute("INSERT INTO attachment_blobs(id,bytes,sha256) VALUES(?1,?2,?3)",
            params![id, bytes, digest]).ok()?;
        tx.execute("INSERT INTO records(kind,id,data) VALUES('attachment',?1,?2)",
            params![id, record.to_string()]).ok()?;
        tx.commit().ok()?;
        drop(conn);
        self.get(crate::kinds::infrastructure::ATTACHMENT, id)
    }

    pub fn attachment_source(&self, id: &str) -> Option<Vec<u8>> {
        let conn = self.conn.lock().ok()?;
        let (bytes, expected): (Vec<u8>, String) = conn.query_row(
            "SELECT bytes,sha256 FROM attachment_blobs WHERE id=?1", [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).ok()?;
        (format!("{:x}", Sha256::digest(&bytes)) == expected).then_some(bytes)
    }

    pub fn archive_legacy_attachment(&self, id: &str, bytes: &[u8]) -> Result<(), String> {
        let digest = format!("{:x}", Sha256::digest(bytes));
        let conn = self.conn.lock().map_err(|error| error.to_string())?;
        conn.execute("INSERT INTO attachment_blobs(id,bytes,sha256) VALUES(?1,?2,?3)
             ON CONFLICT(id) DO UPDATE SET bytes=excluded.bytes,sha256=excluded.sha256
             WHERE attachment_blobs.sha256<>excluded.sha256",
            params![id, bytes, digest]).map_err(|error| error.to_string())?;
        Ok(())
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

    /// Cheap admission check for automatic compaction: never materialize a
    /// long transcript merely to learn that it is too short to summarize.
    pub fn message_count(&self, session_id: &str) -> usize {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT COUNT(*) FROM messages WHERE session_id=?1",
            [session_id],
            |row| row.get::<_, i64>(0),
        )
        .map(|count| count.max(0) as usize)
        .unwrap_or(0)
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

    /// Cheap idempotency admission: check only owner-message metadata inside
    /// this session. Never deserialize the complete transcript for a retry.
    /// CASE protects historic malformed JSON metadata from aborting chat.
    pub fn has_owner_turn_key(&self, session_id: &str, turn_id: &str) -> Result<bool, String> {
        let conn=self.conn.lock().map_err(|err|err.to_string())?;
        let found:i64=conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM messages
                WHERE session_id=?1 AND role='user'
                  AND CASE WHEN json_valid(metadata) THEN
                    json_extract(metadata,'$.authorKind')='owner'
                    AND json_extract(metadata,'$.clientTurnId')=?2
                  ELSE 0 END
            )",
            params![session_id,turn_id],
            |row|row.get(0),
        ).map_err(|err|err.to_string())?;
        Ok(found!=0)
    }

    /// Read only the final `limit` message tool-call columns for lazy room
    /// catalog selection. Never materialize a long session's full transcript
    /// merely to recover the tool names used in its last few turns.
    /// A compact text view of the most recent owner messages for contextual
    /// tool selection (for example an email follow-up like "해 봐"). Bounded
    /// and never used as model context itself.
    pub fn recent_owner_text(&self, session_id: &str, limit: usize) -> String {
        let Ok(conn) = self.conn.lock() else { return String::new() };
        let Ok(mut statement) = conn.prepare(
            "SELECT content FROM messages WHERE session_id=?1 AND role='user'
             ORDER BY rowid DESC LIMIT ?2",
        ) else { return String::new() };
        let Ok(rows) = statement.query_map(params![session_id, limit.min(6) as i64], |row| {
            row.get::<_, String>(0)
        }) else { return String::new() };
        let mut texts: Vec<String> = rows
            .filter_map(Result::ok)
            .filter(|text| !text.trim().is_empty())
            .map(|text| text.chars().take(500).collect())
            .collect();
        texts.reverse();
        texts.join(" ")
    }

    pub fn recent_message_tool_names(
        &self,
        session_id: &str,
        limit: usize,
    ) -> Result<HashSet<String>, String> {
        let conn = self.conn.lock().map_err(|error| error.to_string())?;
        let mut statement = conn
            .prepare(
                "SELECT tool_calls FROM messages WHERE session_id=?1
                 ORDER BY created_at DESC,rowid DESC LIMIT ?2",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(params![session_id, limit.min(30) as i64], |row| {
                row.get::<_, Option<String>>(0)
            })
            .map_err(|error| error.to_string())?;
        let mut names = HashSet::new();
        for row in rows {
            let Some(raw) = row.map_err(|error| error.to_string())? else {
                continue;
            };
            let Ok(calls) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };
            for call in calls.as_array().into_iter().flatten() {
                if let Some(name) = call["function"]["name"].as_str() {
                    names.insert(name.to_lowercase());
                }
            }
        }
        Ok(names)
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

    pub fn clear_messages(&self, session_id: &str) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute("DELETE FROM messages WHERE session_id=?1", [session_id]);
    }
}

#[cfg(test)]
mod checkpoint_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn side_delivery_is_atomic_scoped_and_only_uses_the_recorded_answer() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let source = store.write_message(&json!({
            "role":"assistant","session_id":"worker","agent_id":"a","content":"first"
        })).unwrap();
        store.write_message(&json!({
            "role":"assistant","session_id":"worker","agent_id":"a","content":"unrelated"
        })).unwrap();
        let job = json!({"id":"job","status":"completed","sideDelivery":"pending",
            "input":{"sessionId":"worker","sideSessionId":"side","parentSessionId":"parent","agentId":"a"},
            "result":{"messageId":source["id"]}});
        let output = json!({"role":"assistant","session_id":"side","agent_id":"a",
            "content":source["content"],"metadata":{"sideJobId":"job"}});
        store.put("job", &job).unwrap();
        store.put("session",&json!({"id":"worker","agentId":"a","parentSessionId":"parent","delegated":true})).unwrap();
        let side = json!({"id":"side","agentId":"a","parentSessionId":"parent","delegated":false});
        let mut wrong = side.clone();
        wrong["parentSessionId"] = json!("other");
        store.put("session", &wrong).unwrap();
        assert!(store.deliver_side_message(&job, &source, &output).is_err());
        assert_eq!(store.pending_side_jobs().unwrap().len(), 1);
        assert_eq!(store.message_count("side"), 0);
        store.put("session", &side).unwrap();
        let saved = store.deliver_side_message(&job, &source, &output).unwrap().unwrap();
        assert_eq!(saved["content"], "first");
        assert!(store.deliver_side_message(&job, &source, &output).unwrap().is_none());
        assert!(store.pending_side_jobs().unwrap().is_empty());
        assert_eq!(store.message_count("side"), 1);
        assert_eq!(store.archived_message_count(), 3);
    }

    #[test]
    fn correction_fences_stale_writer_and_failed_revision_remains_pending(){
        let store=Store::open(std::path::Path::new(":memory:")).unwrap();
        let save=|session:&str,content:&str|store.write_owner_checkpoint(
            &json!({"role":"user","session_id":session,"content":content,"metadata":{"authorKind":"owner"}}),"topic").unwrap();
        let old=save("s1","A 목표: 이전");
        let new=save("s2","A 목표: 최신");
        let stale=MemoryCheckpoint{slot:"topic",message_id:old["id"].as_str().unwrap()};
        let latest=MemoryCheckpoint{slot:"topic",message_id:new["id"].as_str().unwrap()};
        assert!(!store.discard_checkpoint(&stale).unwrap());
        assert!(store.pending_checkpoints(Some("s1")).unwrap().is_empty());
        let write=|claim:&MemoryCheckpoint,fail:bool|store.mutate_record_if_pending(
            "test_note","doc",json!({"id":"doc"}),Some(claim),|doc|{
                doc["text"]=json!(claim.message_id);
                Ok(vec![("test_revision".into(),if fail{json!({})}else{json!({"id":"rev"})})])
            });
        assert_eq!(write(&stale,false).unwrap_err(),"checkpoint_superseded");
        assert!(write(&latest,true).is_err());
        assert!(store.get("test_note","doc").is_none());
        assert_eq!(store.pending_checkpoints(None).unwrap().len(),1);
        assert_eq!(write(&latest,false).unwrap()["text"],new["id"]);
        assert!(store.pending_checkpoints(None).unwrap().is_empty());
        assert_eq!(write(&latest,false).unwrap_err(),"checkpoint_superseded");
        assert!(store.message(stale.message_id).is_some());
    }
}
