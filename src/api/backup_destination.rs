//! Offsite backup destination connection (screen-configured).
use crate::state::AppState;
use axum::{extract::State, Json};
use serde_json::{json, Value};

/// Offsite backup destination: connect from the screen, not only env vars.
/// The token is write-only (sealed in the vault, never returned).
pub async fn backup_destination(State(state): State<AppState>) -> Json<Value> {
    let (dir, url) = crate::engine::maintenance::backup_destination(&state);
    Json(json!({
        "offsiteDir": dir.map(|path| path.to_string_lossy().to_string()),
        "remoteUrl": url,
        "tokenConnected": state.read_secret("backup_remote_token").is_some_and(|t| !t.is_empty()),
    }))
}

pub async fn save_backup_destination(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let dir = body["offsiteDir"].as_str().map(str::trim).unwrap_or("");
    let url = body["remoteUrl"].as_str().map(str::trim).unwrap_or("");
    if !dir.is_empty() && !std::path::Path::new(dir).is_absolute() {
        return (axum::http::StatusCode::BAD_REQUEST,
            Json(json!({"ok": false, "error": "폴더는 전체 경로로 적어주세요."}))).into_response();
    }
    if !url.is_empty() && !(url.starts_with("https://") || url.starts_with("http://")) {
        return (axum::http::StatusCode::BAD_REQUEST,
            Json(json!({"ok": false, "error": "주소는 https:// 로 시작해야 해요."}))).into_response();
    }
    let mut settings = state.store
        .get(crate::kinds::infrastructure::ASSISTANT_SETTINGS, "global")
        .unwrap_or_else(|| json!({"id": "global"}));
    settings["backupDestination"] = json!({"offsiteDir": dir, "remoteUrl": url});
    if state.store.put(crate::kinds::infrastructure::ASSISTANT_SETTINGS, &settings).is_none() {
        return (axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"ok": false, "error": "저장할 수 없습니다."}))).into_response();
    }
    if body["clearToken"] == true {
        state.store.remove_secret("backup_remote_token");
    } else if let Some(token) = body["token"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
        state.save_secret("backup_remote_token", token);
    }
    backup_destination(State(state)).await.into_response()
}

