//! Experience matching and failure classification, independent of any host.
//! The caller must supply scoped, eligible cases; these scores cannot grant
//! permission or independently prove that a proposed intervention succeeded.
use serde_json::Value;
use std::collections::HashSet;
use crate::memory::normalize;
pub fn tokens(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|token| token.chars().count() > 1)
        .map(str::to_string)
        .collect()
}

pub fn signature(request: &str) -> String {
    let mut seen = HashSet::new();
    tokens(request)
        .into_iter()
        .filter(|token| seen.insert(token.clone()))
        .take(10)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn failure_class(error: &str) -> Option<&'static str> {
    let lower = error.to_lowercase();
    if lower.contains("permission denied") || lower.contains("access denied") {
        Some("permission_denied")
    } else if lower.contains("not found") || lower.contains("no such file")
        || lower.contains("does not exist") {
        Some("not_found")
    } else if lower.contains("timed out") || lower.contains("timeout") {
        Some("timeout")
    } else if lower.contains("rate limit") || lower.contains("too many requests") {
        Some("rate_limited")
    } else if lower.contains("conflict") || lower.contains("stale")
        || lower.contains("version mismatch") || lower.contains("sha mismatch")
        || lower.contains("precondition") || lower.contains(" 409")
    {
        Some("stale_state")
    } else if lower.contains("invalid argument") || lower.contains("invalid params")
        || lower.contains("schema validation") {
        Some("invalid_inputs")
    } else {
        None
    }
}

/// Names, not values, allow the same intervention to be considered for a
/// different path/document without replaying the old tool arguments.
pub fn input_shape(value: &Value) -> Option<String> {
    let object = value.as_object()?;
    let mut names = object.keys().map(String::as_str).collect::<Vec<_>>();
    names.sort_unstable();
    Some(names.join(","))
}

pub fn observed_success(value: &Value) -> bool {
    value.is_object()
        && !value.as_object().is_some_and(|v| v.is_empty())
        && value["outcomeUnknown"].as_bool() != Some(true)
        && value["isError"].as_bool() != Some(true)
        && value["success"].as_bool() != Some(false)
        && value["error"].is_null()
        && value.get("exitCode").is_none_or(|v| v.as_i64() == Some(0))
        && value.get("status").and_then(Value::as_u64).is_none_or(|v| v < 400)
}

pub fn observed_failure(value: &Value) -> bool {
    value["isError"].as_bool() == Some(true)
        || value["success"].as_bool() == Some(false)
        || !value["error"].is_null()
        || value.get("exitCode").is_some_and(|v| v.as_i64().is_some_and(|n| n != 0))
        || value.get("status").and_then(Value::as_u64).is_some_and(|v| v >= 400)
}


pub fn rank_authorized(query:&str,candidates:Vec<Value>,_kernel:&str,failure_boost:f64,limit:usize)->Vec<Value>{
 let query_tokens=tokens(query);let compact=normalize(query);let chars=compact.chars().collect::<Vec<_>>();
 let grams=chars.windows(3).map(|g|g.iter().collect::<String>()).collect::<HashSet<_>>();
 let mut scored=Vec::new();
 for record in candidates {
  let body=format!("{} {} {}",record["signature"].as_str().unwrap_or(""),record["request"].as_str().unwrap_or(""),record["lesson"].as_str().unwrap_or(""));
  let overlap=query_tokens.iter().filter(|token|body.to_lowercase().contains(token.as_str())).count() as f64;
  let compact_doc=normalize(&body);let doc_chars=compact_doc.chars().collect::<Vec<_>>();
  let doc_grams=doc_chars.windows(3).map(|g|g.iter().collect::<String>()).collect::<HashSet<_>>();
  let fuzzy=if grams.is_empty(){0.0}else{grams.intersection(&doc_grams).count() as f64/grams.len() as f64};
  let phrase=if compact.chars().count()>=3&&compact_doc.contains(&compact){2.0}else{0.0};
  let relevance=overlap+phrase+fuzzy;
  if relevance<=0.0{continue;}
  let outcome=if record["outcome"]=="failure"{failure_boost.clamp(1.0,2.0)}else{1.0};
  scored.push((relevance*outcome,record));
 }
 scored.sort_by(|a,b|b.0.total_cmp(&a.0));scored.into_iter().take(limit.clamp(1,8)).map(|(_,r)|r).collect()
}

#[cfg(test)]
mod tests{
    use super::*;
    use serde_json::json;
    #[test]
    fn korean_spacing_and_failure_experience_transfer_without_model(){
        let cases=vec![json!({"id":"match","request":"데이터 베이스 연결","lesson":"연결 재시도","outcome":"failure"}),
            json!({"id":"other","request":"unrelated garden","outcome":"success"})];
        let found=rank_authorized("데이터베이스 연결",cases,"balanced",2.0,8);
        assert_eq!(found[0]["id"],"match");
        assert_eq!(found.len(),1);
        assert_eq!(failure_class("HTTP 409 conflict"),Some("stale_state"));
        assert_eq!(input_shape(&json!({"z":1,"a":2})).as_deref(),Some("a,z"));
    }
}
