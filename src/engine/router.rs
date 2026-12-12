//! Deterministic request routing.
//!
//! No extra model call is made: the classifier uses the request shape, length,
//! attachments and transcript depth. Auto-selected chats use the cheapest
//! capable route for light questions and a credentialed/high-capability route
//! for deep work; explicit provider selections are never overridden.

use crate::engine::gateway;
use crate::state::AppState;
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Complexity {
    Light,
    Standard,
    Deep,
}

const DEEP_MARKERS: &[&str] = &[
    "분석", "설계", "아키텍처", "조사", "비교", "증명", "디버그", "리팩터",
    "계획", "배포", "보안", "최적화", "구현", "마이그레이션", "벤치마크",
    "research", "analyze", "design", "debug", "refactor", "deploy",
    "security", "compare", "plan", "implement", "migrate", "benchmark",
];

/// Classify without calling a model. Long prompts, attachments, deep-work
/// vocabulary and long transcripts are deep; short everyday turns are light.
pub fn classify(input: &str, attachments: usize, messages: usize) -> Complexity {
    let text = input.trim().to_lowercase();
    let chars = text.chars().count();
    let marker = DEEP_MARKERS.iter().any(|marker| text.contains(marker));
    if attachments > 0 || chars > 500 || messages > 20 || marker {
        return Complexity::Deep;
    }
    if chars <= 80 && !marker && !text.contains("```") && !text.contains('\n') {
        return Complexity::Light;
    }
    Complexity::Standard
}

fn has_key(state: &AppState, provider: &Value) -> bool {
    provider["id"]
        .as_str()
        .is_some_and(|id| state.store.has_secret(&format!("provider:{id}")))
}

/// A non-CLI record without a model can never serve a turn: model resolution
/// in the provider adapter ends in an error the moment such a route is picked.
/// Auto routing must not suggest a dead end merely because the record exists.
fn has_usable_model(provider: &Value) -> bool {
    if provider["kind"].as_str() == Some("cli") {
        // CLI transports resolve their model at spawn time ("auto").
        return true;
    }
    provider["model"].as_str().is_some_and(|model| !model.trim().is_empty())
}

/// Pick a provider for an auto route. Explicit user/agent selections bypass
/// this function entirely.
#[cfg(test)]
pub fn select_provider(state: &AppState, complexity: Complexity) -> Option<Value> {
    select_provider_for_modality(state, complexity, false)
}

/// Auto routes must meet the current turn's input modality before ranking.
/// An attractive cheap text-only model is not a valid image fallback.
pub fn select_provider_for_modality(
    state: &AppState, complexity: Complexity, needs_vision: bool,
) -> Option<Value> {
    let mut candidates = state
        .store
        .all(crate::kinds::provider::PROVIDER)
        .into_iter()
        .filter(gateway::provider_eligible)
        .filter(gateway::cli_transport_available)
        .filter(has_usable_model)
        .filter(|provider| provider["enabled"] != false)
        .filter(|provider| {
            let model=provider["model"].as_str().unwrap_or("");
            !needs_vision || (!model.is_empty()
                && gateway::require_vision(provider,model,true).is_ok())
        })
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        return None;
    }
    let score = |provider: &Value| gateway::capability_score(provider);
    match complexity {
        Complexity::Light => {
            // Free/keyless first, then the smallest capable route.
            candidates.sort_by(|a, b| {
                has_key(state, a)
                    .cmp(&has_key(state, b))
                    .then_with(|| {
                        score(a)
                            .partial_cmp(&score(b))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .then_with(|| {
                        let local = |provider: &Value| provider["local"] == true;
                        local(b).cmp(&local(a))
                    })
                    .then_with(|| a["id"].as_str().unwrap_or("")
                        .cmp(b["id"].as_str().unwrap_or("")))
            });
        }
        Complexity::Deep => {
            // A rate-limited anonymous free route is a poor fit for long work.
            candidates.sort_by(|a, b| {
                has_key(state, b)
                    .cmp(&has_key(state, a))
                    .then_with(|| {
                        score(b)
                            .partial_cmp(&score(a))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .then_with(|| a["id"].as_str().unwrap_or("")
                        .cmp(b["id"].as_str().unwrap_or("")))
            });
        }
        Complexity::Standard => {
            candidates.sort_by(|a, b| {
                has_key(state, a)
                    .cmp(&has_key(state, b))
                    .then_with(|| {
                        score(b)
                            .partial_cmp(&score(a))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .then_with(|| a["id"].as_str().unwrap_or("")
                        .cmp(b["id"].as_str().unwrap_or("")))
            });
        }
    }
    // Multiple providers often share identical capability scores. Stable
    // tie-breaking prevents different fallback costs across restarts.
    // We avoid reordering unequal model capability/rate scores above.
    candidates.into_iter().next()
}

/// Persist a successful fallback route onto the agent, so the next turn does
/// not retry a rate-limited/dead model and the group rotates naturally.
pub fn rotate_agent_route(
    state: &AppState,
    agent_id: &str,
    provider_id: &str,
    model: &str,
) -> Option<Value> {
    let mut agent = state.store.get(crate::kinds::agent::AGENT, agent_id)?;
    if agent[crate::fields::identity::PROVIDER_ID].as_str() == Some(provider_id)
        && agent["model"].as_str() == Some(model)
    {
        return None;
    }
    agent[crate::fields::identity::PROVIDER_ID] = json!(provider_id);
    agent["model"] = json!(model);
    agent["routeRotatedAt"] = json!(chrono::Utc::now().to_rfc3339());
    let saved = state.store.put(crate::kinds::agent::AGENT, &agent)?;
    state.bus.record(crate::kinds::agent::AGENT, &saved);
    state.store.audit(
        "agent.route_rotated",
        json!({"agentId": agent_id, "providerId": provider_id, "model": model}),
    );
    Some(saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;
    use serde_json::json;

    fn state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-router-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let store = Store::open(&config.db_path()).unwrap();
        let vault = Vault::open(&config.key_path());
        (AppState::new(config, store, vault), dir)
    }

    #[test]
    fn short_small_talk_is_light_and_deep_work_is_deep() {
        assert_eq!(classify("안녕", 0, 1), Complexity::Light);
        assert_eq!(classify("지금 뭐 해", 0, 3), Complexity::Light);
        assert_eq!(
            classify("이 아키텍처를 분석하고 마이그레이션 계획을 설계해줘", 0, 2),
            Complexity::Deep
        );
        assert_eq!(classify("첨부한 로그를 봐줘", 1, 2), Complexity::Deep);
        assert_eq!(classify("오늘 있었던 일을 조금 길게 정리해 주세요. 어떤 상황이었는지, 누가 있었는지, 다음에는 어떻게 했으면 하는지까지 순서대로 적어 주시면 좋겠습니다. 너무 딱딱하지 않게 편한 말투로 부탁드립니다.", 0, 2), Complexity::Standard);
    }

    #[test]
    fn image_auto_routes_only_select_endpoint_models_with_vision() {
        let (state,dir)=state();
        for (id,model,capabilities) in [
            ("a-text","text",json!({"quality":0.95,"vision":false})),
            ("b-vision","visual",json!({"quality":0.6,"vision":true})),
            ("c-unknown","unspecified",json!({"quality":1.0})),
        ] {
            state.store.put(crate::kinds::provider::PROVIDER,&json!({"id":id,"name":id,
                "baseUrl":format!("https://{id}.example/v1"),
                "enabled":true,"model":model,"capabilities":capabilities})).unwrap();
        }
        assert_eq!(select_provider_for_modality(&state,Complexity::Deep,true)
            .unwrap()["id"],"b-vision");
        assert_eq!(select_provider_for_modality(&state,Complexity::Deep,false)
            .unwrap()["id"],"c-unknown");
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn auto_route_ties_are_stable_by_id_regardless_of_update_order() {
        let (state,dir)=state();
        for id in ["z-last","a-first"] {
            state.store.put(crate::kinds::provider::PROVIDER,&json!({"id":id,"baseUrl":"https://test",
                "model":"same","enabled":true})).unwrap();
        }
        for complexity in [Complexity::Light,Complexity::Standard,Complexity::Deep] {
            assert_eq!(select_provider(&state,complexity).unwrap()["id"],"a-first");
        }
        state.store.put(crate::kinds::provider::PROVIDER,&json!({"id":"a-first",
            "baseUrl":"https://test","model":"same","enabled":true})).unwrap();
        assert_eq!(select_provider(&state,Complexity::Deep).unwrap()["id"],"a-first");
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn auto_route_never_offers_a_provider_that_cannot_serve_a_turn() {
        let (state,dir)=state();
        // A record with no model can never resolve a turn: it must not win
        // the auto route even though it is enabled and scored.
        state.store.put(crate::kinds::provider::PROVIDER,&json!({"id":"no-model","name":"no-model",
            "baseUrl":"https://broken/v1","enabled":true,
            "capabilities":{"quality":1.0}})).unwrap();
        // A CLI record whose binary is absent must not be suggested either.
        state.store.put(crate::kinds::provider::PROVIDER,&json!({"id":"dead-cli","name":"dead-cli",
            "baseUrl":"cli://dominion-router-absent-9b2e","kind":"cli",
            "enabled":true,"model":"auto"})).unwrap();
        // The only healthy candidate is selected.
        state.store.put(crate::kinds::provider::PROVIDER,&json!({"id":"healthy","name":"healthy",
            "baseUrl":"https://healthy/v1","model":"good","enabled":true})).unwrap();
        let picked = select_provider(&state, Complexity::Standard).unwrap();
        assert_eq!(picked["id"], "healthy");
        // A CLI record pointing at a real executable stays routable.
        let exe_dir = std::env::temp_dir().join(format!("dominion-router-bin-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&exe_dir).unwrap();
        let exe = exe_dir.join("live-cli.exe");
        std::fs::write(&exe, b"").unwrap();
        state.store.put(crate::kinds::provider::PROVIDER,&json!({"id":"live-cli","name":"live-cli",
            "baseUrl":format!("cli://{}",exe.display()),"kind":"cli",
            "enabled":true,"model":"auto"})).unwrap();
        assert!(has_usable_model(&state.store.all(crate::kinds::provider::PROVIDER).into_iter()
            .find(|p|p["id"]=="live-cli").unwrap()));
        let _=std::fs::remove_dir_all(exe_dir);
        let _=std::fs::remove_dir_all(dir);
    }

    #[test]
    fn successful_fallback_rotates_the_agent_route_once() {
        let (state, dir) = state();
        state.store.put(crate::kinds::agent::AGENT,
            &json!({"id":"a","name":"A","providerId":"old","model":"old-model"}),
        );
        let saved = rotate_agent_route(&state, "a", "new", "new-model").unwrap();
        assert_eq!(saved[crate::fields::identity::PROVIDER_ID], "new");
        assert_eq!(saved["model"], "new-model");
        assert!(rotate_agent_route(&state, "a", "new", "new-model").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn light_prefers_free_and_deep_prefers_credentialed_routes() {
        let (state, dir) = state();
        state.store.put(crate::kinds::provider::PROVIDER,
            &json!({"id":"free","name":"free","baseUrl":"https://free/v1","model":"small","enabled":true}),
        );
        state.store.put(crate::kinds::provider::PROVIDER,
            &json!({"id":"paid","name":"paid","baseUrl":"https://paid/v1","model":"large","enabled":true,"contextTokens":128000}),
        );
        state.save_secret("provider:paid", "test-key");
        let light = select_provider(&state, Complexity::Light).unwrap();
        assert_eq!(light["id"], "free");
        let deep = select_provider(&state, Complexity::Deep).unwrap();
        assert_eq!(deep["id"], "paid");
        let _ = std::fs::remove_dir_all(dir);
    }
}
