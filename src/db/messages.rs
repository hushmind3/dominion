//! Transcript persistence: message rows, their append-only archive, and
//! attachment blobs with digest verification.
use super::{
    Store, insert_message, message_from_row, query_message, record_from_row,
};
use rusqlite::params;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashSet;

impl Store {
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
    /// Session deletion (not chat clear): purge the raw archive too, or
    /// the deleted conversation survives in the DB and every backup.
    pub fn purge_messages(&self, session_id: &str) {
        self.clear_messages(session_id);
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute("DELETE FROM message_archive WHERE session_id=?1", [session_id]);
    }

    /// Session deletion must reach derivatives: attachment originals and
    /// blobs, extracted text, and indexed document chunks. Without this
    /// a deleted conversation's PDF stays recallable through memory
    /// search and survives in every backup. Returns rows removed.
    pub fn purge_session_derivatives(&self, session_id: &str) -> usize {
        let Ok(mut conn) = self.conn.lock() else { return 0 };
        let Ok(tx) = conn.transaction() else { return 0 };
        let attachment_ids: Vec<String> = tx
            .prepare(
                "SELECT id FROM records WHERE kind='attachment' \
                 AND json_extract(data,'$.sessionId')=?1",
            )
            .and_then(|mut stmt| {
                stmt.query_map([session_id], |row| row.get::<_, String>(0))
                    .map(|rows| rows.filter_map(Result::ok).collect())
            })
            .unwrap_or_default();
        let mut removed = 0usize;
        // Chunks carry the session id directly; extractions and blobs
        // key off the attachment id.
        removed += tx
            .execute(
                "DELETE FROM records WHERE kind='memory_document_chunk' \
                 AND json_extract(data,'$.sessionId')=?1",
                [session_id],
            )
            .unwrap_or(0);
        for attachment_id in &attachment_ids {
            removed += tx
                .execute(
                    "DELETE FROM records WHERE kind='memory_document_chunk' \
                     AND EXISTS (SELECT 1 FROM json_each(records.data,'$.sourceAttachmentIds') \
                                 WHERE value=?1)",
                    [attachment_id],
                )
                .unwrap_or(0);
            removed += tx
                .execute(
                    "DELETE FROM records WHERE kind='attachment_extraction' \
                     AND json_extract(data,'$.attachmentId')=?1",
                    [attachment_id],
                )
                .unwrap_or(0);
            removed += tx
                .execute("DELETE FROM attachment_blobs WHERE id=?1", [attachment_id])
                .unwrap_or(0);
            removed += tx
                .execute(
                    "DELETE FROM records WHERE kind='attachment' AND id=?1",
                    [attachment_id],
                )
                .unwrap_or(0);
        }
        if tx.commit().is_err() { return 0 }
        removed
    }
}

#[cfg(test)]
mod derivative_tests {
    use super::super::Store;
    use serde_json::json;
    use std::path::Path;

    #[test]
    fn session_purge_reaches_chunks_extractions_and_blobs() {
        let db = Store::open(Path::new(":memory:")).unwrap();
        let bytes = b"secret pdf bytes";
        let digest = format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(bytes));
        let record = json!({"id":"att-1","name":"a.pdf","size":bytes.len(),
            "sourceSha256":format!("sha256:{digest}"),"sessionId":"s1"});
        assert!(db.put_attachment_source(&record, bytes).is_some());
        db.put(crate::kinds::infrastructure::ATTACHMENT_EXTRACTION,
            &json!({"id":"attachment-extract-att-1","attachmentId":"att-1","text":"비밀 추출문"}))
            .unwrap();
        db.put(crate::kinds::memory::MEMORY_DOCUMENT_CHUNK,
            &json!({"id":"chunk-1","sessionId":"s1","sourceAttachmentIds":["att-1"],"text":"비밀 청크"}))
            .unwrap();
        // Another session's chunk must survive.
        db.put(crate::kinds::memory::MEMORY_DOCUMENT_CHUNK,
            &json!({"id":"chunk-2","sessionId":"s2","sourceAttachmentIds":["att-2"],"text":"남의 청크"}))
            .unwrap();

        assert!(db.purge_session_derivatives("s1") >= 4);
        assert!(db.get(crate::kinds::infrastructure::ATTACHMENT, "att-1").is_none());
        assert!(db.attachment_source("att-1").is_none());
        assert!(db.all(crate::kinds::infrastructure::ATTACHMENT_EXTRACTION).is_empty());
        let chunks = db.all(crate::kinds::memory::MEMORY_DOCUMENT_CHUNK);
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0]["id"], "chunk-2");
    }
}
