//! Trend hub payload normalizers (dominionai, GitHub, Hugging Face).
use super::super::source::strings;
use super::{GITHUB_MIN_STARS, HF_MIN_LIKES};
use serde_json::{json, Value};

pub(crate) fn normalize_dominionai(feed: &Value) -> Vec<Value> {
    feed.get("items")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|item| {
                    item.get("title").and_then(Value::as_str).is_some_and(|t| !t.trim().is_empty())
                        && item.get("url").and_then(Value::as_str).is_some_and(|u| u.starts_with("https://"))
                })
                .take(200)
                .map(|item| {
                    let mut item = item.clone();
                    if let Some(publisher) = item.get("source").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                        item["publisher"] = json!(publisher);
                    }
                    item["source"] = json!("dominionai");
                    item
                })
                .collect()
        })
        .unwrap_or_default()
}

/// GitHub search payload → trend entries. Forks and archived repositories
/// are noise even when starred; the star floor is enforced here as well as
/// in the query so a changed query can never lower the bar.
pub(crate) fn normalize_github(payload: &Value) -> Vec<Value> {
    payload
        .get("items")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|repo| {
                    let stars = repo.get("stargazers_count").and_then(Value::as_u64).unwrap_or(0);
                    if stars < GITHUB_MIN_STARS
                        || repo.get("fork").and_then(Value::as_bool).unwrap_or(false)
                        || repo.get("archived").and_then(Value::as_bool).unwrap_or(false)
                    {
                        return None;
                    }
                    let full_name = repo.get("full_name").and_then(Value::as_str)?.trim().to_string();
                    let url = repo.get("html_url").and_then(Value::as_str)?.trim().to_string();
                    if full_name.is_empty() || !url.starts_with("https://github.com/") {
                        return None;
                    }
                    let topics = strings(repo.get("topics"));
                    let language = repo.get("language").and_then(Value::as_str).unwrap_or("").trim();
                    // Empty stays empty so a curated summary from another
                    // hub can backfill it during the merge.
                    let summary = repo
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .chars()
                        .take(400)
                        .collect::<String>();
                    let pushed = repo.get("pushed_at").and_then(Value::as_str).unwrap_or("");
                    Some(json!({
                        "id": format!("github:{full_name}"),
                        "cat": if topics.iter().any(|t| t == "ai-agent") { "agent" } else { "llm" },
                        "catLabel": if topics.iter().any(|t| t == "ai-agent") { "AI 에이전트" } else { "LLM" },
                        "date": pushed.get(..10).unwrap_or(""),
                        "title": full_name,
                        "summary": summary,
                        "meta": if language.is_empty() { topics.join(" · ") } else { language.to_string() },
                        "stars": stars,
                        "url": url,
                        "source": "github",
                    }))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Hugging Face model list → trend entries, gated on likes so a trending
/// but unproven upload never displaces an established model.
pub(crate) fn normalize_huggingface(payload: &Value) -> Vec<Value> {
    payload
        .as_array()
        .map(|models| {
            models
                .iter()
                .filter_map(|model| {
                    let likes = model.get("likes").and_then(Value::as_u64).unwrap_or(0);
                    if likes < HF_MIN_LIKES
                        || model.get("private").and_then(Value::as_bool).unwrap_or(false)
                        || model.get("disabled").and_then(Value::as_bool).unwrap_or(false)
                    {
                        return None;
                    }
                    let id = model
                        .get("id")
                        .or_else(|| model.get("modelId"))
                        .and_then(Value::as_str)?
                        .trim()
                        .to_string();
                    if id.is_empty() || !id.contains('/') {
                        return None;
                    }
                    let pipeline = model.get("pipeline_tag").and_then(Value::as_str).unwrap_or("").trim();
                    let downloads = model.get("downloads").and_then(Value::as_u64).unwrap_or(0);
                    let modified = model.get("lastModified").and_then(Value::as_str).unwrap_or("");
                    // Distilled students are the local trend (same-harness
                    // agent distillation lifts a 4B student while cutting
                    // tool calls), but a distilled upload with no public
                    // benchmark is unproven: tag it so recommendation can
                    // require our own golden pass before suggesting it.
                    let distilled = id.to_ascii_lowercase().contains("distill");
                    let summary = if distilled {
                        format!("증류 모델 · 자체 검증 통과 전에는 추천하지 않음 · 다운로드 {downloads}회")
                    } else if pipeline.is_empty() {
                        format!("다운로드 {downloads}회")
                    } else {
                        format!("{pipeline} · 다운로드 {downloads}회")
                    };
                    Some(json!({
                        "id": format!("huggingface:{id}"),
                        "cat": if pipeline.is_empty() { "model" } else { pipeline },
                        "catLabel": "모델",
                        "date": modified.get(..10).unwrap_or(""),
                        "title": id,
                        "summary": summary,
                        "likes": likes,
                        "downloads": downloads,
                        "distilled": distilled,
                        "url": format!("https://huggingface.co/{id}"),
                        "source": "huggingface",
                    }))
                })
                .collect()
        })
        .unwrap_or_default()
}

