//! Optional capability boundary for the DOMINION product host.
//!
//! The Rust execution kernel, durable transcript, model routing and approval
//! journal have no dependency on these extensions. The application host alone
//! decides which add-ons contribute tools, evidence or background transports.
//! Default-on maintains existing configurations; any explicit false at global,
//! room, agent or session level is an attenuation, never an elevation.
use crate::state::AppState;
use serde_json::{json,Value};

pub mod channels;
pub mod jobs;
pub mod knowledge;
pub mod knowledge_tools;
pub mod tools;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Extension {
    Mcp,
    Memory,
    Skills,
    Channels,
    Strategies,
    Connectors,
}
impl Extension {
    pub const ALL: [Self;6]=[Self::Mcp,Self::Memory,Self::Skills,Self::Channels,Self::Strategies,Self::Connectors];
    pub const fn key(self)->&'static str {
        match self {
            Self::Mcp=>"mcp", Self::Memory=>"memory",
            Self::Skills=>"skills",Self::Channels=>"channels",Self::Strategies=>"strategies",Self::Connectors=>"connectors",
        }
    }
    pub fn from_tool(name:&str)->Option<Self>{
        if name.starts_with("mcp__"){return Some(Self::Mcp)}
        match name {
            "notebook"|"memory_search"|"memory_store"=>Some(Self::Memory),
            "skill_view"|"skill_propose"|"skill_manage"=>Some(Self::Skills),
            "web_search"|"http_fetch"|"browser_control"|"browser_login"|"account_status"|"computer"|
            "fill_secret"|"email_connect"|"mail_search"|"mail_read"|"mail_draft"|"mail_send"|
            "assistant_status"|"calendar_list"|"calendar_add"|"calendar_remove"|
            "reminder_list"|"reminder_create"|"reminder_cancel"|
            "github_api"|"github_repositories"|"github_file_read"|
            "github_file_update"|"github_file_replace"=>Some(Self::Connectors),
            _=>None,
        }
    }
}

/// Validate an entire replaceable extension policy. Unknown keys and non-bool
/// values are rejected before persistence; omitted keys inherit enabled.
pub fn validate_policy(policy:&Value)->Result<Value,String>{
    let object=policy.as_object().ok_or("부가기능 설정은 JSON 객체여야 합니다.")?;
    let mut normalized=serde_json::Map::new();
    for (name,value) in object {
        if !Extension::ALL.iter().any(|ext|ext.key()==name) {
            return Err(format!("등록되지 않은 부가기능입니다: {name}"));
        }
        if !value.is_boolean(){
            return Err(format!("부가기능 {name} 설정은 true/false여야 합니다."));
        }
        normalized.insert(name.clone(),value.clone());
    }
    Ok(Value::Object(normalized))
}

fn admits(record:&Value,extension:Extension)->bool{
    record["extensions"][extension.key()]!=false
}

/// The absence of configuration is backwards-compatible, but an explicit
/// denial at any layer cannot be overridden by a more local "true".
pub fn globally_enabled(state:&AppState,extension:Extension)->bool{
    state.store.get(crate::kinds::policy::EXTENSION_POLICY,"default")
        .is_none_or(|record|admits(&record,extension))
}
pub fn enabled(
    state:&AppState,session_id:&str,agent_id:Option<&str>,extension:Extension,
)->bool{
    if !globally_enabled(state,extension){return false;}
    let session=state.store.get(crate::kinds::session::SESSION,session_id).unwrap_or(Value::Null);
    if !admits(&session,extension){return false;}
    if let Some(room_id)=session[crate::fields::identity::ROOM_ID].as_str(){
        if state.store.get(crate::kinds::room::ROOM,room_id)
            .is_some_and(|record|!admits(&record,extension)) {return false}
    }
    let agent_id=agent_id.or_else(||session[crate::fields::identity::AGENT_ID].as_str());
    if let Some(agent_id)=agent_id {
        if state.store.get(crate::kinds::agent::AGENT,agent_id)
            .is_some_and(|record|!admits(&record,extension)){return false}
    }
    true
}
pub fn tool_allowed(
    state:&AppState,session_id:&str,agent_id:Option<&str>,name:&str,
)->bool{
    Extension::from_tool(name)
        .is_none_or(|extension|enabled(state,session_id,agent_id,extension))
}
pub fn status(state:&AppState,session_id:Option<&str>,agent_id:Option<&str>)->Value{
    let mut policy=serde_json::Map::new();
    for extension in Extension::ALL {
        policy.insert(extension.key().into(),
            json!(session_id.map_or_else(
                ||globally_enabled(state,extension),
                |id|enabled(state,id,agent_id,extension)
            )));
    }
    Value::Object(policy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Config,db::Store,vault::Vault};
    #[test]
    fn optional_extensions_cannot_escalate_disabled_global_or_room_authority(){
        let root=std::env::temp_dir().join(format!("dominion-addon-boundary-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config=Config{port:0,data_dir:root.clone(),web_dir:root.join("web"),workspace:root.clone()};
        let state=AppState::new(config.clone(),Store::open(&config.db_path()).unwrap(),Vault::open(&config.key_path()));
        state.store.put(crate::kinds::agent::AGENT,&json!({"id":"a","extensions":{"skills":false}})).unwrap();
        state.store.put(crate::kinds::room::ROOM,&json!({"id":"r","extensions":{"memory":false}})).unwrap();
        state.store.put(crate::kinds::session::SESSION,&json!({"id":"s","agentId":"a","roomId":"r",
            "extensions":{"mcp":false,"memory":true,"skills":true}})).unwrap();
        assert!(!enabled(&state,"s",Some("a"),Extension::Mcp));
        assert!(!enabled(&state,"s",Some("a"),Extension::Memory));
        assert!(!enabled(&state,"s",Some("a"),Extension::Skills));
        assert!(enabled(&state,"s",Some("a"),Extension::Channels));
        assert!(!tool_allowed(&state,"s",Some("a"),"mcp__external__call"));
        assert!(!tool_allowed(&state,"s",Some("a"),"skill_view"));
        assert!(!tool_allowed(&state,"s",Some("a"),"memory_search"));
        assert!(tool_allowed(&state,"s",Some("a"),"workspace_read"));
        state.store.put(crate::kinds::policy::EXTENSION_POLICY,&json!({"id":"default",
            "extensions":{"channels":false}})).unwrap();
        assert!(!globally_enabled(&state,Extension::Channels));
        assert!(!enabled(&state,"s",Some("a"),Extension::Channels));
        drop(state);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn disabled_provider_never_discovers_or_dispatches_remote_mcp_tools(){
        let root=std::env::temp_dir().join(format!("dominion-extension-catalog-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config=Config{port:0,data_dir:root.clone(),web_dir:root.join("web"),workspace:root.clone()};
        let state=AppState::new(config.clone(),Store::open(&config.db_path()).unwrap(),Vault::open(&config.key_path()));
        state.store.put(crate::kinds::session::SESSION,&json!({"id":"s","extensions":{
            "mcp":false,"memory":false,"skills":false}})).unwrap();
        state.store.put(crate::kinds::plugin::MCP,&json!({"id":"remote-unavailable",
            "name":"Remote unavailable","enabled":true,"transport":"http",
            "url":"http://127.0.0.1:1/mcp"})).unwrap();
        state.store.put(crate::kinds::agent::SKILL,&json!({"id":"allowed-skill","name":"Skill",
            "instructions":"This content is optional","scope":"global","enabled":true,
            "status":"active"})).unwrap();
        assert!(knowledge::visible_skills(&state,"s",None).is_empty());
        assert!(tools::external(&state,"s",None).await.is_empty());
        assert!(tools::invoke_mcp(&state,"s",None,"mcp__remote_unavailable__call",
            &json!({})).await.is_err());
        let catalog=tools::catalog(&state,"s",None).await;
        let names=catalog.iter().filter_map(|tool|
            tool.pointer("/function/name").and_then(Value::as_str)
        ).collect::<Vec<_>>();
        assert!(names.contains(&"workspace_read"));
        assert!(names.contains(&"web_search"));
        assert!(!names.contains(&"memory_search"));
        assert!(!names.contains(&"memory_store"));
        assert!(!names.contains(&"skill_view"));
        assert!(!names.contains(&"skill_propose"));
        assert!(!names.iter().any(|name|name.starts_with("mcp__")));
        drop(state);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn room_session_can_mute_messenger_without_affecting_core_room_data(){
        let root=std::env::temp_dir().join(format!("dominion-room-channel-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config=Config{port:0,data_dir:root.clone(),web_dir:root.join("web"),workspace:root.clone()};
        let state=AppState::new(config.clone(),Store::open(&config.db_path()).unwrap(),Vault::open(&config.key_path()));
        state.store.put(crate::kinds::room::ROOM,&json!({"id":"room","sessionId":"room:room"})).unwrap();
        state.store.put(crate::kinds::session::SESSION,&json!({"id":"room:room",
            "roomId":"room","extensions":{"channels":false}})).unwrap();
        let binding=json!({"id":"bound","kind":"discord","roomId":"room","enabled":true});
        assert!(!channels::enabled_binding(&state,&binding));
        assert!(state.store.get(crate::kinds::room::ROOM,"room").is_some());
        assert!(state.store.get(crate::kinds::session::SESSION,"room:room").is_some());
        state.store.put(crate::kinds::session::SESSION,&json!({"id":"room:room","roomId":"room"})).unwrap();
        assert!(channels::enabled_binding(&state,&binding));
        state.store.put(crate::kinds::room::ROOM,&json!({"id":"room","sessionId":"room:room",
            "extensions":{"channels":false}})).unwrap();
        assert!(!channels::enabled_binding(&state,&binding));
        drop(state);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn a_disabled_memory_tool_cannot_mutate_state_even_with_a_cached_tool_schema(){
        let root=std::env::temp_dir().join(format!("dominion-addon-dispatch-{}",uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let config=Config{port:0,data_dir:root.clone(),web_dir:root.join("web"),workspace:root.clone()};
        let state=AppState::new(config.clone(),Store::open(&config.db_path()).unwrap(),Vault::open(&config.key_path()));
        state.store.put(crate::kinds::session::SESSION,&json!({"id":"s","extensions":{"memory":false,"skills":false}})).unwrap();
        let ctx=crate::engine::tools::ToolContext{
            workspace:&root,store:&state.store,state:&state,session_id:"s",
            agent_id:None,tools_enabled:true,tools_execution_enabled:true,
        };
        let memory_result=crate::engine::tools::execute(&ctx,"memory_store",
            &json!({"text":"untrusted-memory","evidenceQuote":"untrusted-memory"}),
            "run").await;
        assert!(memory_result.is_err(),"disabled memory cannot execute through the builtin gateway");
        let skills_result=crate::engine::extensions::knowledge_tools::execute(
            &ctx,"skill_propose",&json!({"name":"untrusted","instructions":"untrusted"})).await;
        assert!(skills_result.is_err(),"disabled skills cannot execute even directly in the adapter");
        assert!(state.store.all(crate::kinds::memory::MEMORY).is_empty());
        assert!(state.store.all(crate::kinds::agent::SKILL).is_empty());
        drop(ctx);
        drop(state);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn policy_rejects_unknown_or_untyped_capability_keys(){
        assert_eq!(validate_policy(&json!({"mcp":false,"memory":false})).unwrap(),
            json!({"mcp":false,"memory":false}));
        assert!(validate_policy(&json!({"mcp":"disabled"})).is_err());
        assert!(validate_policy(&json!({"unsupported":false})).is_err());
        assert!(validate_policy(&json!([])).is_err());
    }
}
