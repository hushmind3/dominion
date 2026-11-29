//! write — memory boundary with independently replaceable behavior.
use super::*;

pub fn store_tool(store: &Store, scope: &MemoryScope, args: &Value) -> Result<Value, String> {
    if args["scope"].as_str().is_some_and(|value| value != "agent") {
        return Err("에이전트는 자신의 기억 범위에만 저장할 수 있습니다. 공유 기억은 기억 화면에서 등록하세요.".into());
    }
    let text = args["text"].as_str().ok_or("text가 필요합니다.")?;
    let messages = store.messages(&scope.session_id);
    let source = if let Some(id) = args["sourceMessageId"].as_str() {
        messages
            .iter()
            .find(|message| message["id"].as_str() == Some(id))
    } else {
        messages
            .iter()
            .rev()
            .find(|message| message["role"] == "user")
    }
    .ok_or("기억의 원문 메시지를 찾을 수 없습니다.")?;
    let quote = args["evidenceQuote"].as_str().unwrap_or(text);
    let record = save_grounded(
        store,
        scope,
        text,
        args["type"].as_str().unwrap_or("fact"),
        args["importance"].as_f64().unwrap_or(0.7),
        args["key"].as_str(),
        "agent",
        &[source["id"].as_str().unwrap_or("").to_string()],
        quote,
    )?;
    Ok(json!({"stored":true,"memory":record}))
}
