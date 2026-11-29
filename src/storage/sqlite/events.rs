//! SQLite events operations: one independent inherent impl on Store.
use super::*;

impl Store {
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
}
