//! Deterministic ranking over host-authorized memory candidates.
//! Visibility, scope and evidence lineage are enforced by the host BEFORE
//! ranking, and the lineage callback reads trusted persisted evidence only.
use serde_json::{json,Value};
use std::collections::{BTreeSet,HashMap,HashSet};
const MAX_RETRIEVAL_CANDIDATES:usize=128;

pub fn normalize(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect()
}

/// Stable deterministic IDs make replayed extraction jobs harmless. This is an
/// identifier, never a password digest or other security primitive.
pub fn stable_id(parts: &[&str]) -> String {
    let mut first = 0xcbf29ce484222325u64;
    let mut second = 0x84222325cbf29ce4u64;
    for part in parts {
        for byte in (part.len() as u64)
            .to_le_bytes()
            .into_iter()
            .chain(part.bytes())
        {
            first = (first ^ u64::from(byte)).wrapping_mul(0x100000001b3);
            second = (second ^ u64::from(byte)).wrapping_mul(0x100000001e7);
        }
    }
    format!("{first:016x}{second:016x}")
}

/// Stable content revision. Identity fields that do not change the remembered
/// value (timestamps, counters) are excluded, so a re-save of identical content
/// keeps the same revision.
pub fn content_revision(record: &Value) -> String {
    stable_id(&[
        record["id"].as_str().unwrap_or(""),
        record["text"].as_str().unwrap_or(""),
        record["type"].as_str().unwrap_or(""),
        record["scope"].as_str().unwrap_or(""),
        record["status"].as_str().unwrap_or("active"),
    ])
}

fn contains_hangul(text: &str) -> bool {
    text.chars().any(|ch| ('가'..='힣').contains(&ch))
}

pub fn terms(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for token in text.to_lowercase().split(|ch: char| !ch.is_alphanumeric()) {
        let chars: Vec<char> = token.chars().collect();
        if chars.len() < 2 {
            continue;
        }
        out.insert(token.to_string());
        if contains_hangul(token) {
            for pair in chars.windows(2) {
                out.insert(pair.iter().collect());
            }
        }
    }
    out
}

fn recency_bonus(record: &Value, days: f64, now: &chrono::DateTime<chrono::Utc>) -> f64 {
    let raw = record["lastUsedAt"]
        .as_str()
        .or_else(|| record["learnedAt"].as_str())
        .or_else(|| record["createdAt"].as_str());
    let Some(raw) = raw else {
        return 0.0;
    };
    let Ok(at) = chrono::DateTime::parse_from_rfc3339(raw) else {
        return 0.0;
    };
    let age_days = (now.signed_duration_since(at.with_timezone(&chrono::Utc)))
        .num_seconds()
        .max(0) as f64
        / 86_400.0;
    if age_days <= days {
        0.5 * (1.0 - age_days / days.max(1.0))
    } else {
        0.0
    }
}

fn importance_bonus(record: &Value, strategy: &str, algorithm: &Value, now: &chrono::DateTime<chrono::Utc>) -> f64 {
    let uses = record["uses"].as_u64().unwrap_or(0) as f64;
    match strategy {
        "recency-uses" => {
            let weight = algorithm["parameters"]["usesWeight"].as_f64().unwrap_or(0.15);
            let days = algorithm["parameters"]["recencyDays"].as_f64().unwrap_or(7.0);
            uses.min(8.0) * weight + recency_bonus(record, days, now)
        }
        "evidence-weighted" => {
            let uses_weight = algorithm["parameters"]["usesWeight"].as_f64().unwrap_or(0.1);
            let evidence_weight = algorithm["parameters"]["evidenceWeight"].as_f64().unwrap_or(0.2);
            let evidence = record["evidenceMessageIds"]
                .as_array()
                .map(Vec::len)
                .unwrap_or(0) as f64;
            uses.min(8.0) * uses_weight + evidence.min(8.0) * evidence_weight
        }
        _ => 0.0,
    }
}

/// Rank only records already filtered for ownership, lifecycle and evidence.
/// The caller supplies a single reference time and a trusted lineage resolver.
pub fn rank_authorized(
    records:Vec<Value>, query:&str, limit:usize, algorithm:&Value, rerank:&Value,
    now:chrono::DateTime<chrono::Utc>, lineage:impl FnMut(&Value)->u8,
)->Vec<Value>{
    rank_authorized_with_semantic_scores(records,query,limit,algorithm,rerank,now,None,lineage)
}

pub fn rank_authorized_with_semantic_scores(
    records:Vec<Value>, query:&str, limit:usize, algorithm:&Value, rerank:&Value,
    now:chrono::DateTime<chrono::Utc>, semantic:Option<&HashMap<String,(f64,String)>>,
    mut lineage:impl FnMut(&Value)->u8,
)->Vec<Value>{
    let query_terms=terms(query);
    let compact_query=normalize(query);
    // Only the registered lineage kernel may use source trust as a ranking
    // signal. This keeps the lexical baseline executable in the evaluator.
    let lineage_selected = rerank["implementation"].as_str()
        .or_else(|| rerank["variant"].as_str())
        .is_none_or(|name| name == "evidence-lineage-2026");
    let mut scored = records
        .into_iter()
        .filter_map(|mut record| {
            let text = record["text"].as_str()?;
            let memory_terms = terms(text);
            let matched = query_terms.intersection(&memory_terms).count();
            let phrase =
                compact_query.chars().count() >= 2 && normalize(text).contains(&compact_query);
            let importance = record["importance"].as_f64().unwrap_or(0.5).clamp(0.0, 1.0);
            // Standing owner preferences and procedures apply to every turn,
            // even when the query shares no words with them.
            let always = record["retrievalSource"] != "historical_revision"
                && importance >= 0.7
                && matches!(
                    record["type"].as_str(),
                    Some("preference" | "procedure")
                );
            let semantic_score=record["id"].as_str().and_then(|id|semantic.and_then(|scores|scores.get(id).map(|value|value.0)));
            if matched == 0 && !phrase && !always && semantic_score.unwrap_or(0.0)<0.45 {
                return None;
            }
            let lexical_relevance = matched as f64
                / (query_terms.len() as f64 * memory_terms.len().max(1) as f64).sqrt();
            let relevance=semantic_score.unwrap_or(lexical_relevance);
            let importance_strategy = algorithm["implementation"]
                .as_str()
                .or_else(|| algorithm["variant"].as_str())
                .unwrap_or("recency-uses");
            let bonus = importance_bonus(&record, importance_strategy, algorithm, &now);
            let score = if always {
                1.0 + importance + bonus
            } else {
                relevance * 10.0 + if phrase { 4.0 } else { 0.0 } + importance + bonus
            };
            let provenance_tier = if lineage_selected { lineage(&record) } else { 0 };
            record["retrievalEvidence"]=json!({
                "basis":"persisted_native_message_lineage",
                "tier":provenance_tier,
                "relevanceMethod":record["id"].as_str().and_then(|id|semantic.and_then(|scores|scores.get(id).map(|value|value.1.as_str()))).unwrap_or("lexical-fallback"),
                "relevance":relevance,
                "unverified":provenance_tier==0,
                "counterexamples":record["counterexampleIds"].as_array()
                    .map(Vec::len).unwrap_or(0),
            });
            Some((always, score, provenance_tier, phrase, matched, record))
        })
        .collect::<Vec<_>>();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
        .then_with(||b.2.cmp(&a.2))
        .then_with(||b.3.cmp(&a.3))
        .then_with(||b.4.cmp(&a.4))
        .then_with(||b.1.total_cmp(&a.1))
        .then_with(||b.5["createdAt"].as_str().unwrap_or("")
            .cmp(a.5["createdAt"].as_str().unwrap_or("")))
        .then_with(||a.5["id"].as_str().cmp(&b.5["id"].as_str()))
    });
    let mut seen = HashSet::new();
    scored
        .into_iter()
        .filter_map(|(_, _, _, _, _, record)| {
            let key = format!(
                "{}:{}",
                record["sourceAuthorKey"].as_str().unwrap_or("owner"),
                normalize(record["text"].as_str().unwrap_or(""))
            );
            seen.insert(key).then_some(record)
        })
        // Room context requests a wider candidate pool (128) and applies its
        // own token budget afterwards. The old hard cap of 20 silently dropped
        // most of that pool before the budget could judge it.
        .take(limit.min(MAX_RETRIEVAL_CANDIDATES))
        .collect()
}


#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn lineage_outranks_untrusted_lexical_match(){
        let records=vec![
            json!({"id":"weak","text":"프로젝트 저장 프로젝트 저장","importance":1.0}),
            json!({"id":"proof","text":"프로젝트 저장","importance":0.5}),
        ];
        let selected=rank_authorized(records,"프로젝트 저장",2,&Value::Null,
            &json!({"implementation":"evidence-lineage-2026"}),chrono::Utc::now(),
            |record|if record["id"]=="proof"{3}else{0});
        assert_eq!(selected[0]["id"],"proof");
        assert_eq!(selected[0]["retrievalEvidence"]["tier"],3);
    }
    #[test]
    fn standing_preferences_survive_zero_overlap(){
        let records=vec![json!({"id":"pref","text":"존댓말","type":"preference","importance":0.9})];
        let selected=rank_authorized(records,"database",1,&Value::Null,
            &json!({"implementation":"evidence-lineage-2026"}),chrono::Utc::now(),|_|0);
        assert_eq!(selected.len(),1);
    }

    #[test]
    fn semantic_score_can_retrieve_authorized_memory_without_shared_terms(){
        let records=vec![json!({"id":"language","text":"한국어로 답변하는 것을 선호","importance":0.4})];
        let mut scores=HashMap::new();scores.insert("language".into(),(0.83,"qwen3-embedding+dense-lexical-calibrated".into()));
        let selected=rank_authorized_with_semantic_scores(records,"답변 언어 설정",1,&Value::Null,
            &json!({"implementation":"evidence-lineage-2026"}),chrono::Utc::now(),Some(&scores),|_|0);
        assert_eq!(selected.len(),1);
        assert_eq!(selected[0]["retrievalEvidence"]["relevanceMethod"],"qwen3-embedding+dense-lexical-calibrated");
    }
}
