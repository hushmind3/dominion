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


/// Rank authorized cases by borrowed lexical evidence, without cloning the
/// corpus. Used both by normal synchronous recall and bounded semantic pooling.
pub fn ranked_indices(query:&str,cases:&[Value],failure_boost:f64,limit:usize)->Vec<usize>{
 if cases.is_empty()||limit==0{return Vec::new();}
 let query_tokens=tokens(query);
 let compact=normalize(query);
 let gram_chars=compact.chars().collect::<Vec<_>>();
 let grams=gram_chars.windows(3).map(|g|g.iter().collect::<String>()).collect::<HashSet<_>>();
 let mut scored=Vec::new();
 for (index,record) in cases.iter().enumerate(){
  let body=format!("{} {} {}",record["signature"].as_str().unwrap_or(""),
   record["request"].as_str().unwrap_or(""),record["lesson"].as_str().unwrap_or(""));
  let lower_body=body.to_lowercase();
  let overlap=query_tokens.iter().filter(|token|
      lower_body.contains(token.as_str())).count() as f64;
  let compact_doc=normalize(&body);
  let doc_chars=compact_doc.chars().collect::<Vec<_>>();
  let doc_grams=doc_chars.windows(3).map(|g|g.iter().collect::<String>()).collect::<HashSet<_>>();
  let fuzzy=if grams.is_empty(){0.0}
   else{grams.intersection(&doc_grams).count() as f64/grams.len() as f64};
  let phrase=if gram_chars.len()>=3&&compact_doc.contains(&compact){2.0}else{0.0};
  let relevance=overlap+phrase+fuzzy;
  if relevance<=0.0{continue;}
  let outcome=if record["outcome"]=="failure"{failure_boost.clamp(1.0,2.0)}else{1.0};
  scored.push((relevance*outcome,index));
 }
 scored.sort_by(|left,right|right.0.total_cmp(&left.0).then(left.1.cmp(&right.1)));
 scored.into_iter().take(limit.min(cases.len())).map(|(_,index)|index).collect()
}

pub fn rank_authorized(query:&str,candidates:Vec<Value>,_kernel:&str,failure_boost:f64,limit:usize)->Vec<Value>{
 let indexes=ranked_indices(query,&candidates,failure_boost,limit.clamp(1,8));
 let mut owned=candidates.into_iter().map(Some).collect::<Vec<_>>();
 indexes.into_iter().filter_map(|index|owned[index].take()).collect()
}

#[cfg(test)]
mod tests{
    use super::*;
    use serde_json::json;
    #[test]
    fn lexical_ranking_recalls_old_specific_cases_without_cloning_all_values(){
        let mut cases=(0..350).map(|index|serde_json::json!({
            "id":format!("generic-{index}"),"request":"일반 문서 만들기",
            "lesson":"도구 실행 성공","outcome":"success"
        })).collect::<Vec<_>>();
        cases.push(serde_json::json!({"id":"rare-old-repair",
            "request":"Windows SQLite WAL 복구 절차",
            "lesson":"WAL 충돌 시 DB 변경 이전에 WAL을 동기화한다",
            "outcome":"failure"}));
        let result=ranked_indices("SQLite WAL 복구",&cases,1.12,32);
        assert_eq!(result.first(),Some(&350));
        assert_eq!(result.len(),1);
        let ranked=rank_authorized("SQLite WAL 복구",cases,"hybrid",1.12,5);
        assert_eq!(ranked[0]["id"],"rare-old-repair");
    }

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
