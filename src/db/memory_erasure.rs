//! Memory body erasure: deleting a memory must destroy its body, not just
//! hide it from recall. The transition ledger is append-only for every
//! normal path; this is the single dedicated exception. Inside one
//! transaction it drops the ledger triggers, replaces every snapshot of
//! the erased memory with a hash-only stub, recreates the triggers, and
//! deletes the record. The sync tombstone (recorded by `remove`) keeps
//! other devices from resurrecting it. Source conversation messages are
//! separate records and are not touched here.
use super::Store;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const BODY_FIELDS: [&str; 4] = ["text", "evidenceQuote", "changeEvidenceQuote", "key"];

fn body_hash(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

/// Replace one ledger snapshot: the erased memory becomes a hash stub,
/// other memories keep their snapshot minus any field that verbatim
/// repeats the erased body.
fn scrub_snapshot(snapshot: &Value, target_id: &str, bodies: &[String]) -> Value {
    if snapshot["id"].as_str() == Some(target_id) {
        let hash = snapshot["text"]
            .as_str()
            .map(body_hash)
            .unwrap_or_else(|| body_hash(""));
        return json!({"id": target_id, "erased": true, "bodySha256": hash});
    }
    let mut scrubbed = snapshot.clone();
    if let Some(object) = scrubbed.as_object_mut() {
        for field in BODY_FIELDS {
            if object
                .get(field)
                .and_then(Value::as_str)
                .is_some_and(|value| bodies.iter().any(|body| body == value))
            {
                object.insert(field.to_string(), Value::Null);
            }
        }
    }
    scrubbed
}

impl Store {
    /// Erase a memory record and every ledger copy of its body.
    /// Returns whether the record itself existed; ledger scrubbing runs
    /// even when the record is already gone.
    pub fn erase_memory(&self, id: &str) -> bool {
        let Ok(mut conn) = self.conn.lock() else { return false };
        let Ok(tx) = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        else {
            return false;
        };
        let record: Option<Value> = tx
            .query_row(
                "SELECT data FROM records WHERE kind='memory' AND id=?1",
                [id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str(&raw).ok());
        let mut bodies: Vec<String> = Vec::new();
        if let Some(record) = &record {
            for field in &BODY_FIELDS[..2] {
                if let Some(value) = record[field].as_str().filter(|v| !v.is_empty()) {
                    bodies.push(value.to_string());
                }
            }
        }
        // Ledger rows touching this memory, on either side of a transition.
        let rows: Vec<(String, String, String, String, String, String)> = tx
            .prepare(
                "SELECT id,from_memory_id,to_memory_id,memory_key,evidence_quote,\
                        before_snapshot,after_snapshot FROM memory_transitions \
                 WHERE from_memory_id=?1 OR to_memory_id=?1",
            )
            .and_then(|mut stmt| {
                stmt.query_map([id], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        // before/after packed to keep the tuple small
                        format!("{}\u{1}{}", row.get::<_, String>(5)?, row.get::<_, String>(6)?),
                    ))
                })
                .map(|rows| rows.filter_map(Result::ok).collect())
            })
            .unwrap_or_default();
        // Bodies known only from snapshots (record already deleted).
        for (_, _, _, _, _, packed) in &rows {
            for raw in packed.split('\u{1}') {
                if let Ok(snapshot) = serde_json::from_str::<Value>(raw) {
                    if snapshot["id"].as_str() == Some(id) {
                        for field in &BODY_FIELDS[..2] {
                            if let Some(value) =
                                snapshot[field].as_str().filter(|v| !v.is_empty())
                            {
                                bodies.push(value.to_string());
                            }
                        }
                    }
                }
            }
        }
        if !rows.is_empty() {
            // The only place the append-only triggers come down, inside
            // this transaction on the single store connection.
            if tx
                .execute_batch(
                    "DROP TRIGGER IF EXISTS memory_transitions_no_update;\
                     DROP TRIGGER IF EXISTS memory_transitions_no_delete;",
                )
                .is_err()
            {
                return false;
            }
            for (row_id, _from, to, memory_key, evidence_quote, packed) in &rows {
                let mut parts = packed.splitn(2, '\u{1}');
                let before: Value =
                    serde_json::from_str(parts.next().unwrap_or("null")).unwrap_or(Value::Null);
                let after: Value =
                    serde_json::from_str(parts.next().unwrap_or("null")).unwrap_or(Value::Null);
                let quote = if to == id || bodies.iter().any(|body| body == evidence_quote) {
                    ""
                } else {
                    evidence_quote.as_str()
                };
                let key = if bodies.iter().any(|body| body == memory_key) {
                    format!("erased:{}", body_hash(memory_key))
                } else {
                    memory_key.clone()
                };
                if tx
                    .execute(
                        "UPDATE memory_transitions SET memory_key=?2,evidence_quote=?3,\
                         before_snapshot=?4,after_snapshot=?5 WHERE id=?1",
                        params![
                            row_id,
                            key,
                            quote,
                            scrub_snapshot(&before, id, &bodies).to_string(),
                            scrub_snapshot(&after, id, &bodies).to_string()
                        ],
                    )
                    .is_err()
                {
                    return false;
                }
            }
            if tx
                .execute_batch(
                    "CREATE TRIGGER memory_transitions_no_update \
                     BEFORE UPDATE ON memory_transitions BEGIN \
                     SELECT RAISE(ABORT,'memory transition ledger is append-only'); END;\
                     CREATE TRIGGER memory_transitions_no_delete \
                     BEFORE DELETE ON memory_transitions BEGIN \
                     SELECT RAISE(ABORT,'memory transition ledger is append-only'); END;",
                )
                .is_err()
            {
                return false;
            }
        }
        let deleted = tx
            .execute("DELETE FROM records WHERE kind='memory' AND id=?1", [id])
            .map(|changed| changed > 0)
            .unwrap_or(false);
        if tx.commit().is_err() {
            return false;
        }
        deleted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn seeded() -> Store {
        let db = Store::open(Path::new(":memory:")).unwrap();
        let old = json!({"id":"old","text":"비밀 본문 문장","type":"preference",
            "evidenceQuote":"비밀 본문 문장","key":"secret-topic","status":"superseded",
            "scope":"agent","agentId":"a","partitionKey":"local"});
        let next = json!({"id":"next","text":"새 본문","type":"preference",
            "evidenceQuote":"새 본문","changeEvidenceQuote":"비밀 본문 문장",
            "key":"secret-topic","status":"active","scope":"agent","agentId":"a",
            "partitionKey":"local"});
        db.put(crate::kinds::memory::MEMORY, &old).unwrap();
        let event = json!({"id":"t1","partitionKey":"local","agentId":"a","key":"secret-topic",
            "fromMemoryId":"old","toMemoryId":"next","occurredAt":"2026-12-01T00:00:00Z",
            "kind":"superseded","sourceMessageIds":["u1"],"evidenceQuote":"새 본문",
            "before":old,"after":next});
        db.transition_memory(&next, &[], &[event]).unwrap();
        db
    }

    #[test]
    fn deleting_memory_erases_body_from_record_and_ledger() {
        let db = seeded();
        assert!(db.remove(crate::kinds::memory::MEMORY, "old"));
        assert!(db.get(crate::kinds::memory::MEMORY, "old").is_none());
        assert!(db.tombstone_deleted_at("memory", "old").is_some());
        let ledger = db.memory_transitions("local", "a", "secret-topic");
        assert_eq!(ledger.len(), 1);
        let rendered = ledger[0].to_string();
        assert!(!rendered.contains("비밀 본문 문장"), "body must be gone: {rendered}");
        assert_eq!(ledger[0]["before"]["erased"], true);
        assert_eq!(
            ledger[0]["before"]["bodySha256"],
            json!(body_hash("비밀 본문 문장"))
        );
        // The surviving revision keeps its own body and the change quote.
        assert_eq!(ledger[0]["after"]["text"], "새 본문");
        assert_eq!(ledger[0]["evidenceQuote"], "새 본문");
        assert!(db.get(crate::kinds::memory::MEMORY, "next").is_some());
        // Append-only triggers are back in force after erasure.
        let conn = db.conn.lock().unwrap();
        assert!(conn
            .execute("UPDATE memory_transitions SET evidence_quote='x' WHERE id='t1'", [])
            .is_err());
        assert!(conn
            .execute("DELETE FROM memory_transitions WHERE id='t1'", [])
            .is_err());
    }

    #[test]
    fn erasing_the_newer_side_scrubs_its_quote_and_snapshot() {
        let db = seeded();
        assert!(db.erase_memory("next"));
        let ledger = db.memory_transitions("local", "a", "secret-topic");
        let rendered = ledger[0].to_string();
        assert!(!rendered.contains("새 본문"), "body must be gone: {rendered}");
        assert_eq!(ledger[0]["after"]["erased"], true);
        assert_eq!(ledger[0]["evidenceQuote"], "");
        // The older revision is a different memory and stays intact.
        assert_eq!(ledger[0]["before"]["text"], "비밀 본문 문장");
    }

    #[test]
    fn erasure_scrubs_ledger_even_when_record_already_gone() {
        let db = seeded();
        assert!(db.remove_without_tombstone(crate::kinds::memory::MEMORY, "old"));
        assert!(!db.erase_memory("old"), "record already gone");
        let ledger = db.memory_transitions("local", "a", "secret-topic");
        assert!(!ledger[0].to_string().contains("비밀 본문 문장"));
    }
}
