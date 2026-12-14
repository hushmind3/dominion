//! Durable, ordered event log backing `/api/events`, plus the audit trail.
//! Bounded by trimming old rows in the background of normal writes so a slow
//! or disconnected client cannot lose ordering entirely or grow the database
//! forever.
use super::Store;
use rusqlite::params;
use serde_json::{json, Value};

impl Store {
    pub fn append_event(&self, seq: u64, value: &Value) -> Result<(),String> {
        let conn = self.conn.lock().unwrap();
        let seq=i64::try_from(seq).map_err(|_|"event sequence overflow".to_string())?;
        conn.execute(
            "INSERT INTO event_log(seq, data) VALUES(?1, ?2)",
            params![seq, value.to_string()],
        ).map_err(|e|e.to_string())?;
        // The event log is the single source of truth (recovery, fork,
        // audit, memory evidence derive from it), so retention is large
        // and owner-tunable instead of a small ring buffer.
        let retention: i64 = std::env::var("DOMINION_EVENT_RETENTION")
            .ok().and_then(|v| v.parse().ok()).unwrap_or(100_000);
        if retention > 0 && seq % 256 == 0 {
            let cutoff = seq.saturating_sub(retention) as i64;
            if cutoff > 0 {
                let _ = conn.execute(
                    "DELETE FROM event_log WHERE seq <= ?1",
                    params![cutoff],
                );
            }
        }
        Ok(())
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


    /// Indexed by the immutable native execution ID, not SDK/room/job IDs.
    /// SQLite JSON extraction avoids treating unrelated global events as a run.
    pub fn events_for_execution(&self, execution_id:&str, after:u64, limit:usize)->Vec<Value>{
        let conn=self.conn.lock().unwrap();
        let Ok(mut stmt)=conn.prepare(
            "SELECT seq,data FROM event_log WHERE seq > ?1 AND json_extract(data, '$.runRef.executionId') = ?2 ORDER BY seq ASC LIMIT ?3"
        )else{return Vec::new()};
        let rows=stmt.query_map(
            params![after.min(i64::MAX as u64) as i64,execution_id,limit.min(501) as i64],
            |row|{
                let seq:i64=row.get(0)?;
                let data:String=row.get(1)?;
                Ok((seq,data))
            }
        );
        let Ok(rows)=rows else{return Vec::new()};
        rows.filter_map(|row|{
            let (seq,data)=row.ok()?;
            let mut value:Value=serde_json::from_str(&data).ok()?;
            value["seq"]=json!(seq as u64);
            Some(value)
        }).collect()
    }

    /// Earliest surviving global event for explicit retention-gap reporting.
    /// Timestamp of the first surviving global event. Used to distinguish
    /// a genuinely pruned execution history from a new run that merely began
    /// after older *unrelated* executions were already retained away.
    pub fn earliest_event_created_at(&self)->Option<String>{
        let conn=self.conn.lock().ok()?;
        conn.query_row(
            "SELECT created_at FROM event_log ORDER BY seq ASC LIMIT 1",
            [],|row|row.get::<_,String>(0)
        ).ok()
    }

    pub fn earliest_event_seq(&self)->Option<u64>{
        let conn=self.conn.lock().unwrap();
        conn.query_row("SELECT MIN(seq) FROM event_log",[],|row|row.get::<_,Option<i64>>(0))
            .unwrap_or(None).map(|seq|seq.max(0) as u64)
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
}
