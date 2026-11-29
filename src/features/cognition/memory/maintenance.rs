//! maintenance — memory boundary with independently replaceable behavior.
use super::*;

#[allow(dead_code)] // compatibility wrapper; snapshots use the manifest form
/// Archives low-importance memories that have not been used for a long time.
/// Keyed facts and standing preferences/procedures are protected.
pub fn forget_sweep(store: &Store) -> usize {
    let algorithm = active_kernel(store, "memory.forgetting");
    forget_sweep_kernel(store, &algorithm, None, false).0
}

/// Shared/global memories have one shared maintenance policy, rather than
/// letting one participant's UCB archive records visible to other agents.
pub(crate) fn maintenance_owner(record: &Value) -> &str {
    if matches!(record["scope"].as_str(), Some("shared" | "global")) {
        "global"
    } else {
        record["agentId"].as_str().unwrap_or("global")
    }
}

/// Returns both changed-record count and the independently eligible evidence.
/// owner=None is the legacy, whole-store wrapper; maintenance always supplies
/// the agent whose memory is being evaluated.
pub(crate) fn forget_sweep_kernel(
    store: &Store, algorithm: &Value, owner: Option<&str>, _dry_run: bool,
) -> (usize, Vec<String>) {
    // This host only supports explicit owner-controlled retention. Reject any
    // stale/unknown policy, even if a legacy record reaches this helper before
    // the startup migration retires it.
    let strategy = algorithm["implementation"].as_str()
        .or_else(|| algorithm["variant"].as_str()).unwrap_or("never");
    if strategy != "never" { return (0, Vec::new()); }
    let min_importance = algorithm["parameters"]["minImportance"]
        .as_f64().unwrap_or(0.3);
    let max_age_days = algorithm["parameters"]["maxAgeDays"]
        .as_f64().unwrap_or(30.0);
    let now = chrono::Utc::now();
    let mut eligible = Vec::new();
    for record in store.all("memory") {
        if record["status"].as_str() != Some("active") { continue; }
        if owner.is_some_and(|agent| maintenance_owner(&record) != agent) { continue; }
        if record["key"].is_string()
            || matches!(record["type"].as_str(), Some("preference" | "decision" | "procedure"))
        { continue; }
        let importance = record["importance"].as_f64().unwrap_or(0.5);
        if importance >= min_importance { continue; }
        let raw = record["lastUsedAt"].as_str()
            .or_else(|| record["learnedAt"].as_str())
            .or_else(|| record["createdAt"].as_str());
        let Some(raw) = raw else { continue };
        let Ok(at) = chrono::DateTime::parse_from_rfc3339(raw) else { continue };
        let age_days = (now - at.with_timezone(&chrono::Utc)).num_seconds() as f64 / 86_400.0;
        if age_days < max_age_days { continue; }
        if let Some(id) = record["id"].as_str() { eligible.push(id.to_string()); }
    }
    eligible.sort();
    (0, eligible)
}

/** Non-destructive memory compaction. Only exact, unkeyed facts/lessons from
 * the same scoped source are coalesced. Original evidence remains readable in
 * archived records and can be restored without a model call. */
pub fn compact_sweep(store: &Store) -> usize {
    let algorithm = active_kernel(store, "memory.compaction");
    compact_sweep_kernel(store, &algorithm, None, false).0
}

pub(crate) fn compact_sweep_kernel(
    store: &Store, algorithm: &Value, owner: Option<&str>, dry_run: bool,
) -> (usize, Vec<String>) {
    let kernel = algorithm["implementation"].as_str()
        .or_else(|| algorithm["variant"].as_str()).unwrap_or("exact");
    let mut records = store.all("memory").into_iter()
        .filter(|record| record["status"].as_str() == Some("active")
            && record["key"].is_null()
            && matches!(record["type"].as_str(), Some("fact" | "lesson")))
        .filter(|record| owner.is_none_or(|agent| {
            maintenance_owner(record) == agent
        }))
        .collect::<Vec<_>>();
    // Stronger, better-evidenced memories remain canonical.
    records.sort_by(|left, right| {
        let importance = |record: &Value| {
            record["importance"].as_f64().unwrap_or(0.5).clamp(0.0, 1.0)
        };
        importance(right).total_cmp(&importance(left))
            .then_with(|| {
                right["sourceMessageIds"].as_array().map(Vec::len).unwrap_or(0)
                    .cmp(&left["sourceMessageIds"].as_array().map(Vec::len).unwrap_or(0))
            })
            .then_with(|| right["createdAt"].as_str().unwrap_or("")
                .cmp(left["createdAt"].as_str().unwrap_or("")))
            .then_with(|| left["id"].as_str().cmp(&right["id"].as_str()))
    });
    let mut retained = std::collections::HashMap::<String, String>::new();
    let mut archived = 0;
    let mut eligible = Vec::new();
    for record in records {
        let Some(id) = record["id"].as_str() else { continue };
        let Some(text) = record["text"].as_str() else { continue };
        let canonical = text.split_whitespace().collect::<Vec<_>>()
            .join(" ").to_lowercase();
        if canonical.is_empty() { continue; }
        let key = json!([
            record["partitionKey"], record["scope"], record["agentId"],
            record["sessionId"], record["sourceAuthorKey"], record["type"], canonical
        ]).to_string();
        if let Some(keeper) = retained.get(&key) {
            eligible.push(id.to_string());
            if dry_run || kernel == "never" { continue; }
            if store.patch_if("memory", id, "status", &json!("active"), &json!({
                "status": "archived",
                "compactedInto": keeper,
                "compactedAt": chrono::Utc::now().to_rfc3339(),
                "archiveReason": "exact duplicate within a memory scope"
            })).is_some() { archived += 1; }
        } else {
            retained.insert(key, id.to_string());
        }
    }
    eligible.sort();
    (archived, eligible)
}

/// Deterministic average-link clustering over local dense+lexical semantic
/// scores. Each cluster must remain coherent as it grows, preventing
/// vocabulary mismatch and single-link topic chaining. Chunking bounds work.
pub(crate) fn cluster_by_similarity(records: Vec<Value>, matrix: &[Vec<f64>], threshold: f64) -> Vec<Vec<Value>> {
    let mut clusters:Vec<Vec<usize>>=Vec::new();
    for index in 0..records.len() {
        let best=clusters.iter().enumerate().filter_map(|(cluster_index, members)|{
            let score=members.iter().filter_map(|member|
                matrix.get(index).and_then(|row|row.get(*member)).copied())
                .sum::<f64>()/members.len() as f64;
            (score>=threshold).then_some((cluster_index,score))
        }).max_by(|left,right|left.1.total_cmp(&right.1)
            .then_with(||right.0.cmp(&left.0)));
        if let Some((cluster_index,_))=best {clusters[cluster_index].push(index)}
        else {clusters.push(vec![index])}
    }
    clusters.into_iter().map(|members|members.into_iter()
        .filter_map(|index|records.get(index).cloned()).collect()).collect()
}

pub(crate) async fn topic_clusters(records: Vec<Value>) -> (Vec<Vec<Value>>, &'static str) {
    const CHUNK:usize=64;
    let mut records=records;
    records.sort_by(|a,b|a["id"].as_str().cmp(&b["id"].as_str()));
    let mut clusters=Vec::new();
    let mut method="local-embedding+dense-lexical";
    for chunk in records.chunks(CHUNK) {
        let chunk=chunk.to_vec();
        let documents=chunk.iter().map(|record|record["text"].as_str().unwrap_or("").to_string())
            .collect::<Vec<_>>();
        let (matrix,used)=crate::conversation::chat::hybrid_retrieval::pairwise_scores(&documents).await;
        method=used;
        clusters.extend(cluster_by_similarity(chunk,&matrix,0.80));
    }
    (clusters,method)
}

/// Keeps the beginning of a record up to `limit` characters and prefers a
/// sentence boundary near the end. This replaces the old blind 40-char cut.
pub(crate) fn summarize_fragment(text: &str, limit: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= limit {
        return trimmed.to_string();
    }
    let mut out = String::new();
    let mut count = 0usize;
    for ch in trimmed.chars() {
        if count >= limit { break; }
        out.push(ch);
        count += 1;
        if matches!(ch, '.' | '!' | '?' | '\n') && count * 2 >= limit {
            break;
        }
    }
    out
}

/// Deterministic extractive compression for old, low-importance facts and
/// lessons. Originals are archived with their evidence intact; a new summary
/// memory links back to them.
pub(crate) async fn compression_sweep_kernel(
    store: &Store, algorithm: &Value, owner: Option<&str>, dry_run: bool,
) -> (usize, Vec<String>) {
    let kernel = algorithm["implementation"].as_str()
        .or_else(|| algorithm["variant"].as_str()).unwrap_or("extractive");
    if kernel == "none" { return (0, Vec::new()); }
    let max_age_days = algorithm["parameters"]["maxAgeDays"].as_f64().unwrap_or(30.0);
    let max_importance = algorithm["parameters"]["maxImportance"].as_f64().unwrap_or(0.35);
    let min_group = algorithm["parameters"]["minGroup"].as_u64().unwrap_or(2).max(2) as usize;
    let now = chrono::Utc::now();

    // NEVER merge memories from different visibility, sessions, authors or
    // partitions. A shared/global summary must retain the original scope.
    let mut groups = std::collections::BTreeMap::<String, Vec<Value>>::new();
    for record in store.all("memory") {
        if record["status"].as_str() != Some("active")
            || record["key"].is_string()
            || !matches!(record["type"].as_str(), Some("fact" | "lesson"))
            || record["source"].as_str() == Some("compression")
            || owner.is_some_and(|agent| maintenance_owner(&record) != agent)
            || record["importance"].as_f64().unwrap_or(0.5) > max_importance
        { continue; }
        let raw = record["lastUsedAt"].as_str()
            .or_else(|| record["learnedAt"].as_str())
            .or_else(|| record["createdAt"].as_str());
        let old_enough = raw
            .and_then(|raw| chrono::DateTime::parse_from_rfc3339(raw).ok())
            .is_some_and(|at| {
                (now - at.with_timezone(&chrono::Utc)).num_seconds() as f64 / 86_400.0
                    >= max_age_days
            });
        if !old_enough || record["text"].as_str().is_none_or(str::is_empty) { continue; }
        let group_key = json!([
            record["scope"], record["partitionKey"], record["agentId"],
            record["sessionId"], record["sourceAuthorKey"], record["type"],
        ]).to_string();
        groups.entry(group_key).or_default().push(record);
    }

    let mut archived = 0;
    let mut eligible = Vec::new();
    for (base_group_key, group) in groups {
        let (clusters,clustering_method)=topic_clusters(group).await;
        for (topic_index, mut group) in clusters.into_iter().enumerate() {
        if group.len() < min_group { continue; }
        group.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
        let ids = group.iter()
            .filter_map(|record| record["id"].as_str().map(str::to_string))
            .collect::<Vec<_>>();
        if ids.len() != group.len() { continue; }
        eligible.extend(ids.iter().cloned());
        if dry_run { continue; }
        let group_key = format!("{base_group_key}|topic-{topic_index}");
        let summary_id = format!("memory-compressed-{}",
            stable_id(&[&group_key, &ids.join(",")]));
        let first = &group[0];
        if let Some(existing) = store.get("memory", &summary_id) {
            // A previous sweep may have persisted the summary just before a
            // crash. Resume only if it is the same scoped summary.
            if existing["source"] != "compression"
                || existing["compressedFrom"] != json!(ids)
                || existing["status"] != "active"
            { continue; }
        } else {
            let original_chars = group.iter()
                .filter_map(|record| record["text"].as_str())
                .map(|text| text.chars().count())
                .sum::<usize>();
            let budget = ((original_chars as f64 * 0.7).round() as usize).max(120);
            let per_record = (budget / group.len().max(1)).max(60);
            let texts = group.iter()
                .filter_map(|record| record["text"].as_str())
                .map(|text| summarize_fragment(text, per_record))
                .collect::<Vec<_>>();
            let mut evidence = Vec::new();
            let mut sources = Vec::new();
            let mut importance = 0.0f64;
            for record in &group {
                importance = importance.max(
                    record["importance"].as_f64().unwrap_or(0.0));
                for id in record["evidenceMessageIds"].as_array().into_iter().flatten() {
                    if !evidence.contains(id) { evidence.push(id.clone()); }
                }
                for id in record["sourceMessageIds"].as_array().into_iter().flatten() {
                    if !sources.contains(id) { sources.push(id.clone()); }
                }
            }
            let summary = json!({
                "id": summary_id,
                "text": format!("압축된 기억: {}", texts.join(" | ")),
                "type": first["type"],
                "importance": importance,
                "scope": first["scope"],
                "agentId": first["agentId"],
                "partitionKey": first["partitionKey"],
                "sessionId": first["sessionId"],
                "sourceAuthorKey": first["sourceAuthorKey"],
                "status": "active",
                "source": "compression",
                "clusteringMethod": clustering_method,
                "lossySummary": true,
                "revision": stable_id(&[&group_key, &ids.join(",")]),
                "createdAt": now.to_rfc3339(),
                "learnedAt": now.to_rfc3339_opts(chrono::SecondsFormat::Micros, true),
                "evidenceMessageIds": evidence,
                "sourceMessageIds": sources,
                "compressedFrom": ids,
            });
            if store.put("memory", &summary).is_none() { continue; }
        }
        // Original records are retained in the DB as archived evidence.
        for id in &ids {
            if store.patch_if("memory", id, "status", &json!("active"), &json!({
                "status": "archived",
                "compressedInto": summary_id,
                "compressedAt": now.to_rfc3339(),
                "archiveReason": "extractive compression; original evidence preserved",
            })).is_some() {
                archived += 1;
            }
        }
        }
    }
    eligible.sort();
    (archived, eligible)
}
