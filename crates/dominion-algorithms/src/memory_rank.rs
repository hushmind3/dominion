//! Pure lexical memory scoring. The Host filters visibility and receipt lineage
//! before invoking this code; scores never authorize access or establish proof.
use serde_json::Value;
use std::collections::BTreeSet;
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
