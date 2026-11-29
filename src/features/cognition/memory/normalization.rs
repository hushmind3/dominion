//! normalization — memory boundary with independently replaceable behavior.
use super::*;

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

pub(crate) fn contains_hangul(text: &str) -> bool {
    text.chars().any(|ch| ('가'..='힣').contains(&ch))
}

pub(crate) fn contains_secret(text: &str) -> bool {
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
pub(crate) fn terms(text: &str) -> BTreeSet<String> {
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

pub(crate) fn active_kernel(store: &Store, kind: &str) -> Value {
    store
        .all("algorithm")
        .into_iter()
        .find(|algorithm| {
            algorithm["kind"].as_str() == Some(kind)
                && algorithm["status"].as_str() == Some("active")
        })
        .unwrap_or(Value::Null)
}

pub(crate) fn recency_bonus(record: &Value, days: f64) -> f64 {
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
    let age_days = (chrono::Utc::now() - at.with_timezone(&chrono::Utc))
        .num_seconds()
        .max(0) as f64
        / 86_400.0;
    if age_days <= days {
        0.5 * (1.0 - age_days / days.max(1.0))
    } else {
        0.0
    }
}

pub(crate) fn importance_bonus(record: &Value, strategy: &str, algorithm: &Value) -> f64 {
    let uses = record["uses"].as_u64().unwrap_or(0) as f64;
    match strategy {
        "recency-uses" => {
            let weight = algorithm["parameters"]["usesWeight"].as_f64().unwrap_or(0.15);
            let days = algorithm["parameters"]["recencyDays"].as_f64().unwrap_or(7.0);
            uses.min(8.0) * weight + recency_bonus(record, days)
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
