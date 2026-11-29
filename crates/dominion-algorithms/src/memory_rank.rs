//! Pure lexical memory scoring. The Host filters visibility and receipt lineage
//! before invoking this code; scores never authorize access or establish proof.
use serde_json::{json,Value};
use std::collections::{BTreeSet,HashMap,HashSet};
pub fn normalize(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect()
}

/// Stable deterministic IDs make replayed extraction jobs harmless. This is an
/// identifier, never a password digest or other security primitive.
use dominion_contracts::identity::stable_id;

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

pub fn contains_secret(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains("-----begin ") && lower.contains("private key-----")
        || lower.contains("authorization: bearer ")
        || lower.split_whitespace().any(|token| {
            (token.starts_with("sk-") && token.len() > 20)
                || (token.starts_with("ghp_") && token.len() > 20)
                || (token.starts_with("xoxb-") && token.len() > 20)
        })
}

/// Character bigrams handle Korean particles/spacing without shipping a model
/// or importing a tokenizer. Latin words keep whole-token matching.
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

pub fn rank_score(rerank_strategy:&str,phrase:bool,always:bool,relevance:f64,importance:f64,bonus:f64)->f64{
    let provenance = if rerank_strategy == "evidence-lineage-2026" { importance * 0.15 } else { 0.0 };
    if always { 2.0 + importance + bonus + provenance }
    else { relevance * 10.0 + if phrase { 4.0 } else { 0.0 } + importance + bonus + provenance }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn unicode_terms_and_standing_preference_are_preserved(){
        assert!(terms("데이터베이스").contains("데이"));
        assert_eq!(normalize("Data Base"),"database");
        assert_eq!(rank_score("evidence-lineage-2026",false,true,0.0,0.75,0.5),3.3625);
    }
}

/// Rank authorized candidates. Ownership and evidence IO stay in the host;
/// optional semantic scores and registry-selected bonuses are supplied ports.
pub fn rank_authorized(
    records:Vec<Value>,query:&str,limit:usize,rerank:&Value,
    semantic:Option<&HashMap<String,(f64,String)>>,
    mut lineage:impl FnMut(&Value)->u8,
    mut importance_bonus:impl FnMut(&Value)->f64,
)->Vec<Value>{
    const MAX_RETRIEVAL_CANDIDATES:usize=128;
    let query_terms=terms(query);
    let compact_query=normalize(query);
    // BM25 is retired; lexical overlap gates candidates while persisted source
    // lineage determines the primary rank.
    let rerank_strategy = rerank["implementation"].as_str()
        .or_else(||rerank["variant"].as_str())
        .unwrap_or("evidence-lineage-2026");
    let mut scored = records.into_iter().filter_map(|mut record| {
        let text=record["text"].as_str()?;
        let memory_terms=terms(text);
        let matched=query_terms.intersection(&memory_terms).count();
        let phrase=compact_query.chars().count()>=2 && normalize(text).contains(&compact_query);
        let importance=record["importance"].as_f64().unwrap_or(0.5).clamp(0.0,1.0);
        let always=record["retrievalSource"] != "historical_revision" && importance>=0.7 && matches!(record["type"].as_str(),Some("preference"|"procedure"));
        let semantic_score = semantic.and_then(|scores| record["id"].as_str().and_then(|id| scores.get(id)));
        let semantic_relevance = semantic_score.map(|(score, _)| *score);
        if matched==0 && !phrase && !always && semantic_relevance.unwrap_or(0.0)<0.45 { return None; }
        let lexical_relevance=matched as f64/(query_terms.len() as f64*memory_terms.len().max(1) as f64).sqrt();
        let relevance=semantic_relevance.unwrap_or(lexical_relevance).clamp(0.0,1.0);
        let bonus=importance_bonus(&record);
        let score=rank_score(
            rerank_strategy,phrase,always,relevance,importance,bonus);
        let provenance_tier=if rerank_strategy=="evidence-lineage-2026" {
            lineage(&record)
        } else {0};
        record["retrievalEvidence"]=json!({"basis":"persisted_native_message_lineage",
            "tier":provenance_tier,"unverified":provenance_tier==0,
            "counterexamples":record["counterexampleIds"].as_array().map(Vec::len).unwrap_or(0),
            "relevance":relevance,
            "relevanceMethod":semantic_score.map(|(_, method)| method.as_str()).unwrap_or("lexical_fallback")});
        Some((always,score,provenance_tier,phrase,matched,record))
    }).collect::<Vec<_>>();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
        .then_with(||b.2.cmp(&a.2))
        .then_with(||b.1.total_cmp(&a.1))
        .then_with(||b.3.cmp(&a.3))
        .then_with(||b.4.cmp(&a.4))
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
mod ranking_tests {
    use super::*;
    #[test]
    fn semantic_scores_and_lineage_execute_in_shared_kernel() {
        let records=vec![json!({"id":"semantic","text":"경량 추론 엔진","importance":0.5}),
            json!({"id":"lexical","text":"small model","importance":0.9})];
        let semantic=HashMap::from([("semantic".into(),(0.9,"test-dense".into()))]);
        let result=rank_authorized(records,"small model",2,
            &json!({"implementation":"evidence-lineage-2026"}),Some(&semantic),
            |record|if record["id"]=="semantic"{3}else{0}, |_|0.0);
        assert_eq!(result.len(),2);
        assert_eq!(result[0]["id"],"semantic");
        assert_eq!(result[0]["retrievalEvidence"]["relevanceMethod"],"test-dense");
        assert_eq!(result[0]["retrievalEvidence"]["tier"],3);
    }
}
