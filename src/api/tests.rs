use super::{sessions::*,settings::*};
use axum::{extract::{Path,State},http::StatusCode,Json};
use crate::state::AppState;
use serde_json::json;
#[cfg(test)]
mod settings_tests {
    use super::*;
    fn state() -> AppState {
        let root =
            std::env::temp_dir().join(format!("dominion-core-settings-{}", uuid::Uuid::new_v4()));
        let config = crate::config::Config {
            port: 0,
            data_dir: root.clone(),
            web_dir: root.join("web"),
            workspace: root,
        };
        AppState::new(
            config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()),
        )
    }
    #[tokio::test]
    async fn harness_prompt_edit_is_saved_used_by_runtime_and_resettable() {
        let state=state();
        let changed=save_harness_prompt(State(state.clone()),Json(json!({
            "id":"chat.direct_no_tools","expectedRevision":"builtin",
            "text":"일반 대화에서는 도구를 실행하지 않고 수행하지 않은 행동을 보고하지 않습니다."
        }))).await;
        assert_eq!(changed.status(),StatusCode::OK);
        let preview=crate::engine::chat::private_system_prompt_preview(&state,None,None,"이 긴 질문에 답변해 주세요.",false,false).unwrap();
        assert!(preview["systemPrompt"].as_str().unwrap().contains("일반 대화에서는 도구를 실행하지 않고 수행하지 않은 행동을 보고하지 않습니다."));
        let revision=crate::engine::chat::harness_prompts::revision(&state,"chat.direct_no_tools");
        let stale=save_harness_prompt(State(state.clone()),Json(json!({
            "id":"chat.direct_no_tools","expectedRevision":"builtin","text":"stale"
        }))).await;
        assert_eq!(stale.status(),StatusCode::CONFLICT);
        let reset=save_harness_prompt(State(state.clone()),Json(json!({
            "id":"chat.direct_no_tools","expectedRevision":revision,"reset":true
        }))).await;
        assert_eq!(reset.status(),StatusCode::OK);
        assert_eq!(crate::engine::chat::harness_prompts::effective(&state,"chat.direct_no_tools"),
            crate::engine::chat::harness_prompts::spec("chat.direct_no_tools").unwrap().default);
    }
    #[tokio::test]
    async fn archive_preserves_transcript_and_creation_cannot_rebind_room() {
        let state = state();
        state
            .store
            .put(crate::kinds::session::SESSION, &json!({"id":"private","title":"보관할 대화"}));
        state.store.write_message(
            &json!({"session_id":"private","role":"user","content":"지워지면 안 되는 원문"}),
        );
        let response = archive_session(
            State(state.clone()),
            Path("private".into()),
            Json(json!({"archived":true})),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            state.store.get(crate::kinds::session::SESSION, "private").unwrap()["archived"],
            true
        );
        assert_eq!(state.store.messages("private").len(), 1);
        archive_session(
            State(state.clone()),
            Path("private".into()),
            Json(json!({"archived":false})),
        )
        .await;
        assert_eq!(
            state.store.get(crate::kinds::session::SESSION, "private").unwrap()["archived"],
            false
        );
        state
            .store
            .put(crate::kinds::session::SESSION, &json!({"id":"bound","roomId":"real-room"}));
        let created = create_session(
            State(state.clone()),
            Json(json!({"id":"bound","roomId":"forged-room","title":"new chat"})),
        )
        .await;
        assert_eq!(created.status(), StatusCode::OK);
        let body = axum::body::to_bytes(created.into_body(), 8192).await.unwrap();
        let created: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_ne!(created["id"], "bound");
        assert!(created[crate::fields::identity::ROOM_ID].is_null());
        assert_eq!(
            state.store.get(crate::kinds::session::SESSION, "bound").unwrap()[crate::fields::identity::ROOM_ID],
            "real-room"
        );
        let response = save_assistant_settings(
            State(state.clone()),
            Json(json!({"instructions":"주인 공통 지침","enabled":true})),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            assistant_settings(State(state.clone())).await.0["instructions"],
            "주인 공통 지침"
        );
        let bad=save_owner_profile(
            State(state.clone()),Json(json!({"name":"주인","avatar":"javascript:alert(1)"}))
        ).await;
        assert_eq!(bad.status(),StatusCode::BAD_REQUEST);
        let empty=save_owner_profile(
            State(state.clone()),Json(json!({"name":"주인","avatar":""}))
        ).await;
        assert_eq!(empty.status(),StatusCode::OK);
        let stored=owner_profile(State(state.clone())).await.0;
        assert_eq!(stored["name"],"주인");
        assert_eq!(stored["avatar"],"");
        // A profile persists through the same Store used by other views.
        assert_eq!(state.store.get(crate::kinds::infrastructure::OWNER_PROFILE,"global").unwrap()["name"],"주인");
        assert!(!super::super::settings::valid_profile_avatar(
            "data:image/png;base64,SGVsbG8="
        ));
        let _ = std::fs::remove_dir_all(&state.config.data_dir);
    }
}
