//! SQLite records operations: one independent inherent impl on Store.
use super::*;

impl Store {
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

    /// Atomically settle a disputed outbound effect. The owner explicitly
    /// identifies the observed outcome. No external send or cursor rewind
    /// happens as a consequence of reconciling this receipt.
    pub fn reconcile_channel_outbox(
        &self,binding_id:&str,delivery_id:&str,confirmed_delivered:bool
    )->Result<Value,String>{
        let mut conn=self.conn.lock().map_err(|error|error.to_string())?;
        let tx=conn.transaction().map_err(|error|error.to_string())?;
        let record:Option<Value>=tx.query_row(
            "SELECT data,id,created_at,updated_at FROM records WHERE kind='channel_outbox' AND id=?1",
            params![delivery_id],record_from_row,
        ).optional().map_err(|error|error.to_string())?;
        let mut row=record.ok_or("전송 검토 기록을 찾을 수 없습니다.")?;
        if row["bindingId"].as_str()!=Some(binding_id){
            return Err("다른 채널의 전송 기록은 처리할 수 없습니다.".into());
        }
        if row["status"]!="needs_review"{
            return Err("이미 처리되었거나 검토 대상이 아닌 전송 기록입니다.".into());
        }
        row["status"]=json!(if confirmed_delivered{"sent"}else{"cancelled"});
        row["ownerResolution"]=json!(if confirmed_delivered{"confirmed_delivered"}else{"confirmed_not_delivered"});
        row["resolvedAt"]=json!(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Nanos,true));
        let changed=tx.execute(
            "UPDATE records SET data=?1,updated_at=datetime('now') WHERE kind='channel_outbox' AND id=?2 AND json_extract(data,'$.bindingId')=?3 AND json_extract(data,'$.status')='needs_review'",
            params![row.to_string(),delivery_id,binding_id],
        ).map_err(|error|error.to_string())?;
        if changed!=1{return Err("전송 상태가 변경되었습니다. 새로고침 후 다시 확인하세요.".into());}
        tx.commit().map_err(|error|error.to_string())?;
        Ok(row)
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

    pub fn transition_memory(&self,saved:&Value,previous:&[Value],transitions:&[Value])->Result<(),String>{
        let mut conn=self.conn.lock().map_err(|e|e.to_string())?;let tx=conn.transaction().map_err(|e|e.to_string())?;
        upsert_tx(&tx,"memory",saved)?;for record in previous{upsert_tx(&tx,"memory",record)?;}
        for event in transitions{tx.execute("INSERT OR IGNORE INTO memory_transitions(id,partition_key,agent_id,memory_key,from_memory_id,to_memory_id,occurred_at,transition_kind,source_message_ids,evidence_quote,before_snapshot,after_snapshot) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",params![event["id"].as_str().ok_or("transition id missing")?,event["partitionKey"].as_str().unwrap_or("local"),event["agentId"].as_str().unwrap_or("default"),event["key"].as_str().ok_or("transition key missing")?,event["fromMemoryId"].as_str().ok_or("transition source missing")?,event["toMemoryId"].as_str().ok_or("transition target missing")?,event["occurredAt"].as_str().ok_or("transition time missing")?,event["kind"].as_str().unwrap_or("superseded"),event["sourceMessageIds"].to_string(),event["evidenceQuote"].as_str().unwrap_or(""),event["before"].to_string(),event["after"].to_string()]).map_err(|e|e.to_string())?;}
        tx.commit().map_err(|e|e.to_string())
    }

    pub fn memory_transitions(&self,partition:&str,agent:&str,key:&str)->Vec<Value>{
        let Ok(conn)=self.conn.lock()else{return Vec::new()};let Ok(mut stmt)=conn.prepare("SELECT id,from_memory_id,to_memory_id,occurred_at,transition_kind,source_message_ids,evidence_quote,before_snapshot,after_snapshot FROM memory_transitions WHERE partition_key=?1 AND agent_id=?2 AND memory_key=?3 ORDER BY occurred_at,id")else{return Vec::new()};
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

    /// Atomically compare multiple live JSON fields before committing a
    /// multi-record transition. Used for program resume, whose source
    /// approval and destination execution must both still be current.
    /// No dynamic SQL identifiers are interpolated: fields are looked up
    /// only after reading stored JSON, and an unreadable row fails closed.
    pub fn transaction_if_fields(
        &self,
        conditions: &[(&str, &str, &str, Value)],
        records: &[(String, Value)],
    ) -> Result<bool, String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        for (kind, id, field, expected) in conditions {
            let existing: Option<String> = tx.query_row(
                "SELECT data FROM records WHERE kind=?1 AND id=?2",
                params![kind, id], |row| row.get(0),
            ).optional().map_err(|e| e.to_string())?;
            let Some(actual) = existing
                .and_then(|content| serde_json::from_str::<Value>(&content).ok())
            else {
                return Ok(false);
            };
            if actual.get(*field) != Some(expected) {
                return Ok(false);
            }
        }
        for (kind, value) in records {
            upsert_tx(&tx, kind, value)?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(true)
    }

    /// Patch several existing records in one immediate SQLite transaction,
    /// comparing the relevant owner/attempt and operation fields first.
    /// Unlike transaction_if_fields, patches merge with the CURRENT record
    /// after locking, so unrelated concurrent checkpoint fields are retained.
    /// A conflict or failed update rolls back ALL patches.
    pub fn patch_records_if_fields(
        &self,
        conditions: &[(&str, &str, &str, Value)],
        patches: &[(&str, &str, Value)],
    ) -> Result<Option<Vec<Value>>, String> {
        if conditions.is_empty() || patches.is_empty() {
            return Err("Multi-record patch needs conditions and patches".into());
        }
        if patches.iter().any(|(_, _, patch)| patch.as_object()
            .is_none_or(|fields| fields.is_empty() || fields.contains_key("id"))) {
            return Err("Multi-record patches must be nonempty objects without id".into());
        }
        let mut conn=self.conn.lock().map_err(|error|error.to_string())?;
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|error|error.to_string())?;
        for (kind,id,field,expected) in conditions {
            let actual=tx.query_row(
                "SELECT data,id,created_at,updated_at FROM records WHERE kind=?1 AND id=?2",
                params![kind,id],record_from_row,
            ).optional().map_err(|error|error.to_string())?;
            let Some(current)=actual else{return Ok(None);};
            if current.get(*field).unwrap_or(&Value::Null)!=expected {
                return Ok(None);
            }
        }
        let mut saved=Vec::with_capacity(patches.len());
        for (kind,id,patch) in patches {
            let current=tx.query_row(
                "SELECT data,id,created_at,updated_at FROM records WHERE kind=?1 AND id=?2",
                params![kind,id],record_from_row,
            ).optional().map_err(|error|error.to_string())?;
            let Some(mut row)=current else{return Ok(None);};
            for (key,value) in patch.as_object().expect("validated object") {
                row[key]=value.clone();
            }
            let changed=tx.execute(
                "UPDATE records SET data=?3,updated_at=datetime('now') WHERE kind=?1 AND id=?2",
                params![kind,id,row.to_string()]
            ).map_err(|error|error.to_string())?;
            if changed!=1{return Ok(None);}
            saved.push(row);
        }
        tx.commit().map_err(|error|error.to_string())?;
        Ok(Some(saved))
    }

    /// Durable idempotency key. Unlike `put`, this never overwrites a record.

    /// Atomic read-modify-write for a single record. The closure may return
    /// extra records that must commit in the same transaction.
    pub fn mutate_record<F>(&self, kind: &str, id: &str, initial: Value, mutate: F) -> Result<Value, String>
    where
        F: FnOnce(&mut Value) -> Result<Vec<(String, Value)>, String>,
    {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let raw: Option<String> = tx
            .query_row(
                "SELECT data FROM records WHERE kind=?1 AND id=?2",
                params![kind, id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let mut value = match raw {
            Some(raw) => serde_json::from_str(&raw).map_err(|e| e.to_string())?,
            None => initial,
        };
        if value["id"].as_str() != Some(id) {
            return Err("원자적 갱신 기록의 식별자가 다릅니다.".into());
        }
        let extra = mutate(&mut value)?;
        upsert_tx(&tx, kind, &value)?;
        for (extra_kind, record) in extra {
            upsert_tx(&tx, &extra_kind, &record)?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(value)
    }
    /// Apply one evidence-derived projection and its idempotency receipt in
    /// one transaction. A concurrent or restarted projector cannot count the
    /// same execution twice. The caller must supply a durable source ID.
    pub(crate) fn mutate_agent_growth_once<F>(
        &self, agent_id:&str, execution_id:&str, initial:Value, mutate:F
    )->Result<Value,String>
    where F:FnOnce(&mut Value),
    {
        if agent_id.is_empty() || execution_id.is_empty() {
            return Err("Agent growth requires exact agent and execution identity".into());
        }
        let mut conn=self.conn.lock().map_err(|e|e.to_string())?;
        let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e|e.to_string())?;
        let prior:Option<String>=tx.query_row(
            "SELECT data FROM records WHERE kind='agent_growth_receipt' AND id=?1",
            [execution_id],|r|r.get(0)).optional().map_err(|e|e.to_string())?;
        let raw:Option<String>=tx.query_row(
            "SELECT data FROM records WHERE kind='agent_growth' AND id=?1",
            [agent_id],|r|r.get(0)).optional().map_err(|e|e.to_string())?;
        let mut value=match raw {
            Some(raw)=>serde_json::from_str::<Value>(&raw).map_err(|e|e.to_string())?,
            None=>initial,
        };
        if value["id"].as_str()!=Some(agent_id){return Err("Growth identity mismatch".into());}
        if let Some(prior)=prior{
            let receipt:Value=serde_json::from_str(&prior).map_err(|e|e.to_string())?;
            if receipt["agentId"].as_str()!=Some(agent_id){return Err("Execution already belongs to another agent".into());}
            return Ok(value);
        }
        mutate(&mut value);
        upsert_tx(&tx,"agent_growth",&value)?;
        upsert_tx(&tx,"agent_growth_receipt",&json!({
            "id":execution_id,"agentId":agent_id,"sourceExecutionId":execution_id,
        }))?;
        tx.commit().map_err(|e|e.to_string())?;
        Ok(value)
    }

}
