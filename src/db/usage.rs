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
            return json!({"calls":0,"promptTokens":0,"completionTokens":0,"totalTokens":0,"estimatedCalls":0,"groups":[]});
        };
        let mut groups: std::collections::HashMap<String, Value> =
            std::collections::HashMap::new();
        let mut calls = 0u64;
        let mut prompt = 0u64;
        let mut completion = 0u64;
        let mut total = 0u64;
        let mut estimated = 0u64;
        let mut cached = 0u64;
        let mut cache_reported = 0u64;
        let mut cache_unknown = 0u64;
        let mut reported_prompt = 0u64;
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
                    "estimatedCalls": 0,
                    "cachedPromptTokens": 0,
                    "cacheReportedCalls": 0,
                    "cacheUnknownCalls": 0,
                    "reportedPromptTokens": 0,
                })
            });
            calls += 1;
            let prompt_tokens = detail["promptTokens"].as_u64().unwrap_or(0);
            let completion_tokens = detail["completionTokens"].as_u64().unwrap_or(0);
            let total_tokens = detail["totalTokens"].as_u64().unwrap_or(0);
            prompt += prompt_tokens;
            completion += completion_tokens;
            total += total_tokens;
            entry["calls"] = json!(entry["calls"].as_u64().unwrap_or(0) + 1);
            entry["promptTokens"] =
                json!(entry["promptTokens"].as_u64().unwrap_or(0) + prompt_tokens);
            entry["completionTokens"] =
                json!(entry["completionTokens"].as_u64().unwrap_or(0) + completion_tokens);
            entry["totalTokens"] =
                json!(entry["totalTokens"].as_u64().unwrap_or(0) + total_tokens);
            // Cache hit rate is an SLO, split by route (provider/model/
            // purpose): the same model through a different path can hit
            // at a third of the rate. Unknown reporting stays unknown —
            // never folded into a fake 0% or a partial denominator.
            match detail["cachedPromptTokens"].as_u64() {
                Some(hit) => {
                    cached += hit;
                    cache_reported += 1;
                    reported_prompt += prompt_tokens;
                    entry["cachedPromptTokens"] =
                        json!(entry["cachedPromptTokens"].as_u64().unwrap_or(0) + hit);
                    entry["cacheReportedCalls"] =
                        json!(entry["cacheReportedCalls"].as_u64().unwrap_or(0) + 1);
                    entry["reportedPromptTokens"] =
                        json!(entry["reportedPromptTokens"].as_u64().unwrap_or(0) + prompt_tokens);
                }
                None if prompt_tokens > 0 => {
                    cache_unknown += 1;
                    entry["cacheUnknownCalls"] =
                        json!(entry["cacheUnknownCalls"].as_u64().unwrap_or(0) + 1);
                }
                None => {}
            }
            if detail["estimated"].as_bool() == Some(true) {
                estimated += 1;
                entry["estimatedCalls"] =
                    json!(entry["estimatedCalls"].as_u64().unwrap_or(0) + 1);
            }
        }
        let mut groups = groups.into_values().collect::<Vec<_>>();
        for group in &mut groups {
            let known = group["cacheReportedCalls"].as_u64().unwrap_or(0) > 0
                && group["cacheUnknownCalls"].as_u64().unwrap_or(0) == 0;
            group["cacheHitRate"] = json!(dominion_foundation::harness::cache_hit_rate(
                known.then(|| group["cachedPromptTokens"].as_u64().unwrap_or(0)),
                group["promptTokens"].as_u64().unwrap_or(0),
            ));
            group["reportedCacheHitRate"] = json!(
                dominion_foundation::harness::cache_hit_rate(
                    (group["cacheReportedCalls"].as_u64().unwrap_or(0) > 0)
                        .then(|| group["cachedPromptTokens"].as_u64().unwrap_or(0)),
                    group["reportedPromptTokens"].as_u64().unwrap_or(0),
                )
            );
        }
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
            "estimatedCalls": estimated,
            "cachedPromptTokens": cached,
            "cacheReportedCalls": cache_reported,
            "cacheUnknownCalls": cache_unknown,
            "reportedPromptTokens": reported_prompt,
            "cacheHitRate": dominion_foundation::harness::cache_hit_rate(
                (cache_reported > 0 && cache_unknown == 0).then_some(cached), prompt),
            "reportedCacheHitRate": dominion_foundation::harness::cache_hit_rate(
                (cache_reported > 0).then_some(cached), reported_prompt),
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
                    "cacheCreationTokens":(write_reported>0).then_some(cache_writes.max(0)),
                    "cacheHitRate":dominion_foundation::harness::cache_hit_rate(
                        known.then_some(cached.max(0) as u64), prompt.max(0) as u64),
                })
            },
            Err(_) => json!({
                "calls":0,"promptTokens":0,"completionTokens":0,"totalTokens":0,
                "estimatedCalls":0,"cacheReportedCalls":0,"cacheUnknownCalls":0,
                "reportedCachedPromptTokens":0,"reportedCacheCreationTokens":0,
                "cachedPromptTokens":null,"uncachedPromptTokens":null,"cacheHitRate":null,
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn usage_summary_reports_hit_rate_overall_and_per_route() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        // Route A hits 75%, route B does not report cache at all.
        store.audit("model.usage", json!({"providerId":"a","model":"m1","purpose":"chat",
            "promptTokens":1000,"completionTokens":100,"totalTokens":1100,
            "cachedPromptTokens":750}));
        store.audit("model.usage", json!({"providerId":"a","model":"m1","purpose":"chat",
            "promptTokens":1000,"completionTokens":100,"totalTokens":1100,
            "cachedPromptTokens":750}));
        store.audit("model.usage", json!({"providerId":"b","model":"m2","purpose":"chat",
            "promptTokens":500,"completionTokens":50,"totalTokens":550}));
        let summary = store.usage_summary();
        assert_eq!(summary["cachedPromptTokens"], 1500);
        assert_eq!(summary["cacheReportedCalls"], 2);
        assert_eq!(summary["cacheUnknownCalls"], 1);
        // Partial reporting: headline rate stays unknown, the reported
        // subset rate is shown separately instead of diluting to 60%.
        assert_eq!(summary["cacheHitRate"], Value::Null);
        assert_eq!(summary["reportedCacheHitRate"], 75.0);
        let groups = summary["groups"].as_array().unwrap();
        let route_a = groups.iter().find(|g| g["providerId"] == "a").unwrap();
        assert_eq!(route_a["cacheHitRate"], 75.0);
        let route_b = groups.iter().find(|g| g["providerId"] == "b").unwrap();
        assert_eq!(route_b["cacheHitRate"], Value::Null);
        assert_eq!(route_b["cacheUnknownCalls"], 1);
    }
}
