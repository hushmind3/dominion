//! Owner-centered room API. Room sessions and worker checkpoints are server
//! state; clients can change the roster and policy, never rebind a transcript.
//!
//! The module is split by responsibility:
//! - `config`     — roster/policy validation and room CRUD routes
//! - `submit`     — message submission, event cursor and knowledge reads
//! - `operations` — team launch, stop/remove/reset and room state snapshot
mod config;
mod submit;
mod operations;

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};

pub(crate) type ApiResult = Result<Value, (StatusCode, String)>;

fn response(result: ApiResult) -> Response {
    match result {
        Ok(value) => Json(value).into_response(),
        Err((status, error)) => (status, Json(json!({"error":error}))).into_response(),
    }
}
fn bad(message: impl Into<String>) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, message.into())
}
fn failed(message: impl Into<String>) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, message.into())
}
fn conflict(message: impl Into<String>) -> (StatusCode, String) {
    (StatusCode::CONFLICT, message.into())
}
fn room(state: &crate::state::AppState, id: &str) -> Result<Value, (StatusCode, String)> {
    state
        .store
        .get(crate::kinds::room::ROOM, id)
        .ok_or((StatusCode::NOT_FOUND, "회의실을 찾을 수 없습니다.".into()))
}
fn lock(state: &crate::state::AppState, id: &str) -> Result<crate::state::SessionGuard, (StatusCode, String)> {
    let key = format!("room-submit:{id}");
    if !state.begin_session(&key) {
        return Err(conflict("회의실 상태가 변경 중입니다. 다시 시도하세요."));
    }
    Ok(state.session_guard(&key))
}

pub use config::{list, save, update, one};
#[cfg(test)]
pub(crate) use config::save_room;
pub use submit::{events, messages, system_prompt, knowledge, learn, send_message};
#[cfg(test)]
pub(crate) use submit::RoomEventCursor;
pub(crate) use submit::{submit, submit_internal};
pub use operations::{team_launch, team_launch_status, run, stop, remove, reset, state};
#[cfg(test)]
pub(crate) use operations::stop_room;

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{extract::{Path, Query, State}, Json};
    fn test_state() -> (crate::state::AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-room-api-{}", uuid::Uuid::new_v4()));
        let config = crate::config::Config {
            port: 0,
            data_dir: dir.clone(),
            web_dir: dir.join("web"),
            workspace: dir.clone(),
        };
        let state = crate::state::AppState::new(
            config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()),
        );
        for index in 0..9 {
            state.store.put(crate::kinds::agent::AGENT,
                &json!({"id":format!("a{index}"),"name":format!("참가자{index}")}),
            );
        }
        (state, dir)
    }
    fn config() -> Value {
        json!({"id":"room-one","name":"우리 방","agentIds":(0..9).map(|i|format!("a{i}")).collect::<Vec<_>>(),"routingMode":"discussion"})
    }
    #[test]
    fn nine_agent_roster_has_stable_private_session_and_safe_defaults() {
        let (state, dir) = test_state();
        let initial=save_room(&state,None,&json!({"id":"room-one","name":"우리 방","agentIds":["a0"]})).unwrap();
        let saved=save_room(&state,None,&json!({"id":"room-one","inviteAgentIds":config()["agentIds"]})).unwrap();
        assert_eq!(initial["sessionId"],saved["sessionId"]);
        assert_eq!(saved["agentIds"],config()["agentIds"]);
        assert!(save_room(&state,None,&json!({"id":"room-one","inviteAgentIds":["unknown"]})).is_err());
        let saved = save_room(&state, None, &config()).unwrap();
        assert_eq!(saved["agentIds"].as_array().unwrap().len(), 9);
        assert_eq!(saved["toolsEnabled"], false);
        assert_eq!(saved["autoLearning"], false);
        let session_id = saved[crate::fields::identity::SESSION_ID].as_str().unwrap();
        let session = state.store.get(crate::kinds::session::SESSION, session_id).unwrap();
        assert_eq!(session[crate::fields::identity::ROOM_ID], "room-one");
        let update = save_room(
            &state,
            Some("room-one"),
            &json!({"name":"오래 가는 방","rounds":2}),
        )
        .unwrap();
        assert_eq!(update[crate::fields::identity::SESSION_ID], session_id);
        assert!(save_room(
            &state,
            None,
            &json!({"id":"rogue","name":"탈취","agentIds":["a0"],"sessionId":session_id})
        )
        .is_err());
        assert!(save_room(
            &state,
            Some("room-one"),
            &json!({"sessionId":"private-session"})
        )
        .is_err());
        assert!(save_room(&state, Some("room-one"), &json!({"agentIds":["missing"]})).is_err());
        assert!(save_room(&state, Some("room-one"), &json!({"activeAgentId":"a8"})).is_err());
        assert!(save_room(&state, Some("room-one"), &json!({"maxTurns":100001})).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn local_runtime_models_can_be_selected_for_a_room() {
        let (state, dir) = test_state();
        state.store.put(crate::kinds::provider::PROVIDER,
            &json!({
                "id":"local-mlx","name":"local MLX","kind":"mlx","local":true,
                "baseUrl":"http://127.0.0.1:1234/v1","model":"mlx-7b","enabled":true
            }),
        );
        let saved = save_room(
            &state,
            None,
            &json!({
                "id":"local-room","name":"로컬 방","agentIds":["a0","a1"],
                "models":[{"providerId":"local-mlx","model":"mlx-7b"}]
            }),
        )
        .unwrap();
        assert_eq!(saved["models"][0][crate::fields::identity::PROVIDER_ID], "local-mlx", "{saved}");
        assert_eq!(saved["models"][0]["model"], "mlx-7b", "{saved}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn room_attachments_and_response_overrides_are_bound_and_immutable() {
        use base64::Engine;
        let (state, dir) = test_state();
        save_room(&state, None, &config()).unwrap();
        state
            .store
            .put(crate::kinds::provider::PROVIDER, &json!({"id":"chosen","enabled":true}));
        let file=crate::engine::attachments::upload(&state,&json!({"roomId":"room-one","name":"notes.txt","data":base64::engine::general_purpose::STANDARD.encode("실제 사용자 원문") })).unwrap();
        let body = json!({"input":"첨부 확인","attachmentIds":[file["id"]],"thinking":false,"reasoningEffort":"minimal","providerId":"chosen","model":"chosen-model","clientMessageId":"file-turn"});
        let submitted = submit(&state, "room-one", &body).unwrap();
        assert_eq!(
            submitted["message"]["metadata"]["attachments"][0]["id"],
            file["id"]
        );
        assert_eq!(submitted["job"]["input"]["reasoningEffort"], "minimal");
        assert_eq!(submitted["job"]["input"][crate::fields::identity::PROVIDER_ID], "chosen");
        let mut changed = body.clone();
        changed["thinking"] = json!(true);
        assert!(submit(&state, "room-one", &changed).is_err());
        let internal = submit_internal(
            &state,
            "room-one",
            &json!({"input":"외부 명령","clientMessageId":"external"}),
            Some(json!({"transport":"telegram","messageId":"inbound-one"})),
            false,
        )
        .unwrap();
        assert_eq!(
            internal["job"]["input"]["roomSnapshot"]["toolsEnabled"],
            false
        );
        assert_eq!(
            internal["message"]["metadata"]["origin"]["transport"],
            "telegram"
        );
        assert!(submit_internal(
            &state,
            "room-one",
            &json!({"input":"봇을 주인으로 속임"}),
            Some(json!({"authorIsBot":true})),
            false
        )
        .is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
    #[tokio::test]
    async fn room_event_api_paginates_each_room_without_aliasing_global_run_seq(){
        let (state,dir)=test_state();
        save_room(&state,None,&config()).unwrap();
        let first=submit(&state,"room-one",&json!({
            "input":"첫 번째 명시적인 메시지","clientMessageId":"cursor-1"
        })).unwrap();
        let second=submit(&state,"room-one",&json!({
            "input":"두 번째 명시적인 메시지","clientMessageId":"cursor-2"
        })).unwrap();
        let response=events(State(state.clone()),Path("room-one".into()),
            Query(RoomEventCursor{after:Some(0),limit:Some(1)})).await;
        assert_eq!(response.status(),StatusCode::OK);
        let bytes=axum::body::to_bytes(response.into_body(),1024*1024).await.unwrap();
        let page:Value=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(page["schemaVersion"],1);
        assert_eq!(page["hasMore"],true);
        assert_eq!(page["nextAfter"],1);
        assert_eq!(page["events"][0]["eventId"],first["message"]["id"]);
        assert_eq!(page["events"][0]["author"],"owner");
        let next=events(State(state.clone()),Path("room-one".into()),
            Query(RoomEventCursor{after:Some(1),limit:Some(10)})).await;
        let bytes=axum::body::to_bytes(next.into_body(),1024*1024).await.unwrap();
        let after:Value=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(after["events"].as_array().unwrap().len(),1);
        assert_eq!(after["events"][0]["eventId"],second["message"]["id"]);
        assert_eq!(after["hasMore"],false);
        let unknown=events(State(state.clone()),Path("other".into()),
            Query(RoomEventCursor::default())).await;
        assert_eq!(unknown.status(),StatusCode::NOT_FOUND);
        drop(state);
        let _=std::fs::remove_dir_all(dir);
    }
    #[test]
    fn owner_message_and_job_are_atomic_idempotent_and_stop_preserves_transcript() {
        let (state, dir) = test_state();
        save_room(&state, None, &config()).unwrap();
        let body =
            json!({"input":"아홉 명 다 같이 계획을 논의해","clientMessageId":"owner-message-one"});
        let sent = submit(&state, "room-one", &body).unwrap();
        let session_id = sent[crate::fields::identity::SESSION_ID].as_str().unwrap();
        let messages = state.store.messages(session_id);
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["role"], "user");
        assert!(messages[0]["agent_id"].is_null());
        assert_eq!(messages[0]["metadata"]["authorKind"], "owner");
        assert_eq!(
            sent["job"]["input"]["agentIds"].as_array().unwrap().len(),
            9
        );
        assert_eq!(sent["job"]["input"]["sourceMessageId"], messages[0]["id"]);
        assert_eq!(sent["job"]["input"]["roomSnapshot"]["toolsEnabled"], false);
        let again = submit(&state, "room-one", &body).unwrap();
        assert_eq!(sent[crate::fields::identity::JOB_ID], again[crate::fields::identity::JOB_ID]);
        assert_eq!(state.store.messages(session_id).len(), 1);
        assert_eq!(state.store.count(crate::kinds::job::JOB), 1);
        assert!(submit(
            &state,
            "room-one",
            &json!({"input":"다른 문장","clientMessageId":"owner-message-one"})
        )
        .is_err());
        assert!(submit(
            &state,
            "room-one",
            &json!({"input":"화자 탈취","role":"assistant"})
        )
        .is_err());
        assert!(submit(
            &state,
            "room-one",
            &json!({"input":"다른 방 참가자","agentIds":["outsider"]})
        )
        .is_err());
        let original_generation = sent["job"]["input"]["generation"].as_u64().unwrap();
        let stopped = stop_room(&state, "room-one").unwrap();
        assert_eq!(stopped["cancelledJobs"], 1);
        let cancelled = state
            .store
            .get(crate::kinds::job::JOB, sent[crate::fields::identity::JOB_ID].as_str().unwrap())
            .unwrap();
        assert_eq!(cancelled["status"], "cancelled");
        assert_eq!(cancelled["cancelRequested"], true);
        assert!(state.is_cancelled(session_id));
        assert_eq!(state.store.messages(session_id).len(), 1);
        let next = submit(
            &state,
            "room-one",
            &json!({"input":"이제 새 주제로 다시 시작해","clientMessageId":"second"}),
        )
        .unwrap();
        assert!(next["job"]["input"]["generation"].as_u64().unwrap() > original_generation);
        // Submitting fresh work never clears the stop of an older running turn.
        assert!(state.is_cancelled(session_id));
        assert_eq!(state.store.messages(session_id).len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn team_launch_from_nine_agent_room_creates_real_native_dag(){
        use axum::{routing::post,Json,Router};
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr=listener.local_addr().unwrap();
        let plan=json!({"steps":[{"id":"inspect","agentId":"a0","profile":"general",
            "prompt":"Summarize the issue and show evidence.","dependsOn":[]}]}).to_string();
        let fake=Router::new().route("/v1/chat/completions",post(move||{
            let plan=plan.clone();
            async move{Json(json!({"choices":[{"message":{"content":plan},
                "finish_reason":"stop"}],
                "usage":{"prompt_tokens":40,"completion_tokens":30,"total_tokens":70}}))}
        }));
        let server=tokio::spawn(async move{axum::serve(listener,fake).await.unwrap()});
        let (state,dir)=test_state();
        state.store.put(crate::kinds::provider::PROVIDER,&json!({"id":"local-test","name":"Local Test",
            "baseUrl":format!("http://{addr}/v1"),"model":"fake-model","enabled":true})).unwrap();
        state.store.put(crate::kinds::agent::AGENT,&json!({"id":"a0","name":"Lead Worker",
            "providerId":"local-test","model":"fake-model","enabled":true})).unwrap();
        save_room(&state,None,&json!({"id":"room-one","name":"Nine agents",
            "agentIds":(0..9).map(|i|format!("a{i}")).collect::<Vec<_>>(),
            "toolsEnabled":true})).unwrap();
        let req=json!({"goal":"Inspect and report an issue","maxParallel":1,
            "clientRequestId":uuid::Uuid::new_v4().to_string()});
        let started=team_launch(State(state.clone()),Path("room-one".into()),Json(req)).await;
        assert_eq!(started.status(),StatusCode::OK);
        let bytes=axum::body::to_bytes(started.into_body(),1024*1024).await.unwrap();
        let receipt:Value=serde_json::from_slice(&bytes).unwrap();
        let id=receipt["id"].as_str().unwrap();
        let settled=tokio::time::timeout(std::time::Duration::from_secs(8),async{
            loop{
                let row=state.store.get(crate::kinds::room::ROOM_TEAM_LAUNCH,id).unwrap();
                if row["status"]!="planning"{break row;}
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.expect("Team launch should settle");
        assert_eq!(settled["status"],"queued","{}",settled);
        let team_id=settled[crate::fields::identity::JOB_ID].as_str().expect("a native Team job");
        let team=state.store.get(crate::kinds::job::JOB,team_id).unwrap();
        assert_eq!(team["kind"],"team");
        assert_eq!(team["input"][crate::fields::identity::SESSION_ID],"room:room-one");
        assert_eq!(team["input"]["plan"].as_array().unwrap().len(),1);
        assert_eq!(team["input"]["plan"][0][crate::fields::identity::AGENT_ID],"a0");
        assert!(state.store.get(crate::kinds::budget::BUDGET_BINDING,"room:room-one").is_some());
        let calls=state.store.auxiliary_model_calls(id).unwrap();
        assert_eq!(calls.len(),1);
        assert_eq!(calls[0]["phase"],"team_planning");
        assert_eq!(calls[0]["totalTokens"],70);
        server.abort();
        drop(state);
        let _=std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn team_launch_button_requires_room_tool_consent_and_is_idempotent(){
        let (state,dir)=test_state();
        save_room(&state,None,&config()).unwrap();
        let client_id=uuid::Uuid::new_v4().to_string();
        let req=json!({"goal":"Inspect the repository and report","maxParallel":2,
            "clientRequestId":client_id});
        let forbidden=team_launch(State(state.clone()),Path("room-one".into()),Json(req.clone())).await;
        assert_eq!(forbidden.status(),StatusCode::FORBIDDEN);
        assert_eq!(state.store.count(crate::kinds::room::ROOM_TEAM_LAUNCH),0);
        let invalid=team_launch(State(state.clone()),Path("room-one".into()),
            Json(json!({"goal":"something","clientRequestId":"not-a-uuid"}))).await;
        assert_eq!(invalid.status(),StatusCode::BAD_REQUEST);
        save_room(&state,Some("room-one"),&json!({"toolsEnabled":true})).unwrap();
        let first=team_launch(State(state.clone()),Path("room-one".into()),Json(req.clone())).await;
        assert_eq!(first.status(),StatusCode::OK);
        let bytes=axum::body::to_bytes(first.into_body(),1024*1024).await.unwrap();
        let receipt:Value=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(receipt["status"],"planning");
        let launch_id=receipt["id"].as_str().unwrap().to_string();
        let again=team_launch(State(state.clone()),Path("room-one".into()),Json(req.clone())).await;
        let bytes=axum::body::to_bytes(again.into_body(),1024*1024).await.unwrap();
        let repeat:Value=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(repeat["id"],launch_id);
        assert_eq!(state.store.count(crate::kinds::room::ROOM_TEAM_LAUNCH),1);
        let mismatched=team_launch(State(state.clone()),Path("room-one".into()),
            Json(json!({"goal":"Different goal","maxParallel":2,"clientRequestId":client_id}))).await;
        assert_eq!(mismatched.status(),StatusCode::CONFLICT);
        save_room(&state,None,&json!({"id":"room-two","name":"Other room","agentIds":["a0"]})).unwrap();
        let foreign=team_launch_status(State(state.clone()),
            Path(("room-two".to_string(),launch_id.clone()))).await;
        assert_eq!(foreign.status(),StatusCode::NOT_FOUND);
        let owned=team_launch_status(State(state.clone()),
            Path(("room-one".to_string(),launch_id.clone()))).await;
        assert_eq!(owned.status(),StatusCode::OK);
        // The mock fixture has no active provider: the async planner may fail,
        // but it must never fabricate an active Worker or a successful Team.
        assert!(state.store.get(crate::kinds::room::ROOM_TEAM_LAUNCH,&launch_id).is_some());
        let _=std::fs::remove_dir_all(dir);
    }
}
