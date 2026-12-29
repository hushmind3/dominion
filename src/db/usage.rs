//! Model-usage aggregation over the audit trail, plus recent audit reads.
use super::Store;
use serde_json::{json, Value};

impl Store {
    /// Aggregates recorded model usage by provider/model/purpose. Streaming
    /// calls may only know a total; `estimatedCalls` keeps that distinction.
    pub fn usage_summary(&self) -> Value {
        let conn = self.conn.lock().unwrap();
        let Ok(mut stmt) = conn.prepare(
            "SELECT detail FROM audit WHERE event='model.usage' ORDER BY rowid DESC LIMIT 5000",
        ) else {
            return json!({"calls":0,"promptTokens":0,"completionTokens":0,"totalTokens":0,"estimatedCalls":0,"groups":[]});
        };
        let rows = stmt.query_map([], |row| row.get::<_, String>(0));
        let Ok(rows) = rows else {
            return json!({"calls":0,"promptTokens":0,"completionTokens":0,"totalTokens":0,"freshTokens":0,"cachedPromptTokens":0,"estimatedCalls":0,"groups":[]});
        };
        let mut groups: std::collections::HashMap<String, Value> =
            std::collections::HashMap::new();
        let mut calls = 0u64;
        let mut prompt = 0u64;
        let mut completion = 0u64;
        let mut total = 0u64;
        let mut fresh = 0u64;
        let mut cached = 0u64;
        let mut estimated = 0u64;
        for row in rows.flatten() {
            let Ok(detail) = serde_json::from_str::<Value>(&row) else {
                continue;
            };
            let provider = detail[crate::fields::identity::PROVIDER_ID].as_str().unwrap_or("");
            let model = detail["model"].as_str().unwrap_or("");
            let purpose = detail["purpose"].as_str().unwrap_or("");
            let key = format!("{provider}\u{1f}{model}\u{1f}{purpose}");
            let entry = groups.entry(key).or_insert_with(|| {
                json!({
                    "providerId": provider,
                    "model": model,
                    "purpose": purpose,
                    "calls": 0,
                    "promptTokens": 0,
                    "completionTokens": 0,
                    "totalTokens": 0,
                    "freshTokens": 0,
                    "cachedPromptTokens": 0,
                    "estimatedCalls": 0,
                })
            });
            calls += 1;
            let has_breakdown = detail.get("promptTokens").and_then(Value::as_u64).is_some();
            let prompt_tokens = detail["promptTokens"].as_u64().unwrap_or(0);
            let completion_tokens = detail["completionTokens"].as_u64().unwrap_or(0);
            let total_tokens = detail["totalTokens"].as_u64().unwrap_or(0);
            let cached_tokens = detail["cachedPromptTokens"]
                .as_u64().unwrap_or(0).min(prompt_tokens);
            // Same accounting as session_usage: cache reuse is reported
            // separately; a call without prompt/cache breakdown counts its
            // whole total as fresh so nothing is hidden from the headline.
            let fresh_tokens = if has_breakdown {
                prompt_tokens.saturating_sub(cached_tokens).saturating_add(completion_tokens)
            } else { total_tokens };
            prompt += prompt_tokens;
            completion += completion_tokens;
            total += total_tokens;
            fresh += fresh_tokens;
            cached += cached_tokens;
            entry["calls"] = json!(entry["calls"].as_u64().unwrap_or(0) + 1);
            entry["promptTokens"] =
                json!(entry["promptTokens"].as_u64().unwrap_or(0) + prompt_tokens);
            entry["completionTokens"] =
                json!(entry["completionTokens"].as_u64().unwrap_or(0) + completion_tokens);
            entry["totalTokens"] =
                json!(entry["totalTokens"].as_u64().unwrap_or(0) + total_tokens);
            entry["freshTokens"] =
                json!(entry["freshTokens"].as_u64().unwrap_or(0) + fresh_tokens);
            entry["cachedPromptTokens"] =
                json!(entry["cachedPromptTokens"].as_u64().unwrap_or(0) + cached_tokens);
            if detail["estimated"].as_bool() == Some(true) {
                estimated += 1;
                entry["estimatedCalls"] =
                    json!(entry["estimatedCalls"].as_u64().unwrap_or(0) + 1);
            }
        }
        let mut groups = groups.into_values().collect::<Vec<_>>();
        groups.sort_by(|a, b| {
            b["totalTokens"]
                .as_u64()
                .unwrap_or(0)
                .cmp(&a["totalTokens"].as_u64().unwrap_or(0))
                .then_with(|| a[crate::fields::identity::PROVIDER_ID].as_str().cmp(&b[crate::fields::identity::PROVIDER_ID].as_str()))
        });
        json!({
            "calls": calls,
            "promptTokens": prompt,
            "completionTokens": completion,
            "totalTokens": total,
            "freshTokens": fresh,
            "cachedPromptTokens": cached,
            "estimatedCalls": estimated,
            "groups": groups,
        })
    }

    pub fn session_usage(&self, session_id: &str) -> Value {
        let conn = self.conn.lock().unwrap();
        let summary = conn.query_row(
            "SELECT COUNT(*),
                    COALESCE(SUM(CAST(json_extract(detail,'$.promptTokens') AS INTEGER)),0),
                    COALESCE(SUM(CAST(json_extract(detail,'$.completionTokens') AS INTEGER)),0),
                    COALESCE(SUM(CAST(json_extract(detail,'$.totalTokens') AS INTEGER)),0),
                    COALESCE(SUM(CASE WHEN json_extract(detail,'$.estimated')=1 THEN 1 ELSE 0 END),0),
                    COALESCE(SUM(CAST(json_extract(detail,'$.cachedPromptTokens') AS INTEGER)),0),
                    COALESCE(SUM(CAST(json_extract(detail,'$.cacheCreationTokens') AS INTEGER)),0),
                    COALESCE(SUM(CASE WHEN json_type(detail,'$.cachedPromptTokens')='integer' THEN 1 ELSE 0 END),0),
                    COALESCE(SUM(CASE WHEN json_extract(detail,'$.promptTokens') IS NOT NULL
                        AND COALESCE(json_type(detail,'$.cachedPromptTokens'),'null')!='integer' THEN 1 ELSE 0 END),0),
                    COALESCE(SUM(CASE WHEN json_type(detail,'$.cacheCreationTokens')='integer' THEN 1 ELSE 0 END),0)
             FROM audit
             WHERE event='model.usage' AND json_extract(detail,'$.sessionId')=?1",
            [session_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, i64>(9)?,
                ))
            },
        );
        match summary {
            Ok((calls, prompt, completion, total, estimated, cached, cache_writes, reported, unknown, write_reported)) => {
                let known=reported>0 && unknown==0;
                json!({
                    "calls":calls.max(0),
                    "promptTokens":prompt.max(0),
                    "completionTokens":completion.max(0),
                    "totalTokens":total.max(0),
                    "estimatedCalls":estimated.max(0),
                    "cacheReportedCalls":reported.max(0),
                    "cacheUnknownCalls":unknown.max(0),
                    "reportedCachedPromptTokens":cached.max(0),
                    "reportedCacheCreationTokens":cache_writes.max(0),
                    "cachedPromptTokens":known.then_some(cached.max(0)),
                    "uncachedPromptTokens":known.then_some(prompt.max(0).saturating_sub(cached.max(0))),
                    // Upper bound of newly sent tokens: calls that did not
                    // report cache usage count their whole prompt as new, so
                    // one unreported helper call never hides the real total.
                    "freshTokens":prompt.max(0).saturating_sub(cached.max(0)).saturating_add(completion.max(0)),
                    "freshTokensExact":known,
                    "cacheCreationTokens":(write_reported>0).then_some(cache_writes.max(0)),
                })
            },
            Err(_) => json!({
                "calls":0,"promptTokens":0,"completionTokens":0,"totalTokens":0,
                "estimatedCalls":0,"cacheReportedCalls":0,"cacheUnknownCalls":0,
                "reportedCachedPromptTokens":0,"reportedCacheCreationTokens":0,
                "cachedPromptTokens":null,"uncachedPromptTokens":null,
                "freshTokens":0,"freshTokensExact":false,
                "cacheCreationTokens":null,
            }),
        }
    }

    pub fn recent_audit(&self, limit: usize) -> Vec<Value> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn
            .prepare("SELECT id, event, detail, created_at FROM audit ORDER BY rowid DESC LIMIT ?1")
        {
            Ok(stmt) => stmt,
            Err(_) => return Vec::new(),
        };
        let rows = match stmt.query_map([limit.min(500) as i64], |row| {
            let detail: String = row.get(2)?;
            Ok(json!({
                "id": row.get::<_, String>(0)?,
                "event": row.get::<_, String>(1)?,
                "detail": serde_json::from_str::<Value>(&detail).unwrap_or(Value::Null),
                "createdAt": row.get::<_, String>(3)?,
            }))
        }) {
            Ok(rows) => rows,
            Err(_) => return Vec::new(),
        };
        rows.filter_map(|row| row.ok()).collect()
    }
}
