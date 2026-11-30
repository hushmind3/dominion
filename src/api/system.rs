use crate::engine;
use crate::state::AppState;
use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::sse::{Event, KeepAlive, Sse},
    Json,
};
use std::collections::HashMap;
use serde_json::{json,Value};
use std::time::Duration;
use std::convert::Infallible;
use futures_util::Stream;

pub async fn health() -> Json<Value> {
    Json(json!({
        "ok": true,
        "service": "dominion",
        "version": env!("CARGO_PKG_VERSION"),
        "runtime": "rust",
        "engine": "rust",
        "executionKernel": "dominion-core",
        "executionKernelOrigin": "branch4",
        "instanceId":std::env::var("DOMINION_ENGINE_INSTANCE").ok(),
        "commit": crate::build_identity::running().commit,
        "branch": crate::build_identity::running().branch,
        "dirty": crate::build_identity::running().dirty,
        "identitySource": crate::build_identity::running().source,
    }))
}

/// Read-only identity for the isolated benchmark runner. It never exposes
/// secrets and is only authoritative when the server was started with
/// DOMINION_BENCHMARK=1.
pub async fn benchmark_identity(State(state): State<AppState>) -> Json<Value> {
    let canonical = |path: &std::path::Path| {
        std::fs::canonicalize(path)
            .unwrap_or_else(|_| path.to_path_buf())
            .to_string_lossy()
            .to_string()
    };
    Json(json!({
        "instanceId": std::env::var("DOMINION_ENGINE_INSTANCE").ok(),
        "benchmark": std::env::var("DOMINION_BENCHMARK").as_deref() == Ok("1"),
        "dataRoot": canonical(&state.config.data_dir),
        "workspace": canonical(&state.config.workspace),
        "build": env!("CARGO_PKG_VERSION"),
        "commit": crate::build_identity::running().commit,
        "branch": crate::build_identity::running().branch,
        "dirty": crate::build_identity::running().dirty,
        "identitySource": crate::build_identity::running().source,
        "pid": std::process::id(),
    }))
}

pub async fn status(State(state): State<AppState>) -> Json<Value> {
    let running=state.store.active_job_count().unwrap_or(0);
    Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "runtime": "rust",
        "engine": "rust",
        "executionKernel": "dominion-core",
        "executionKernelOrigin": "branch4",
        "providers": state.store.count("provider"),
        "agents": state.store.count("agent"),
        "sessions": state.store.count("session"),
        "rooms": state.store.count("room"),
        "mcp": state.store.count("mcp"),
        "skills": state.store.count("skill"),
        "memories": state.store.count("memory"),
        "branch": crate::build_identity::running().branch,
        "commit": crate::build_identity::running().commit,
        "jobs": running,
        "executions": state.store.count("execution"),
        "workspace": state.config.workspace.to_string_lossy(),
        "data": state.config.data_dir.to_string_lossy(),
    }))
}

pub async fn events(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    // New UI subscribers may request the live tail instead of replaying
    // thousands of stale journal entries. They refresh authoritative current
    // state after connecting; subsequent reconnects resume by numeric cursor.
    let tail_only = params.get("after").is_some_and(|value| value == "latest");
    // Reconnect contract: `?after=<seq>` or the SSE `Last-Event-ID` header.
    let after = params
        .get("after")
        .and_then(|value| value.parse::<u64>().ok())
        .or_else(|| {
            headers
                .get("last-event-id")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok())
        })
        .unwrap_or(0);
    let bus = state.bus.clone();
    // Subscribe before the replay snapshot; otherwise events between replay
    // and subscribe would never reach this connection.
    let mut receiver = bus.subscribe();
    let (after, cursor_reset) = if tail_only {
        (bus.latest_seq(), false)
    } else {
        bus.replay_cursor(after)
    };
    let stream = async_stream::stream! {
        if tail_only {
            // The unnumbered checkpoint establishes the first live event's
            // cursor. It does not masquerade as a durable business event.
            yield Ok(Event::default().data(json!({
                "type":"event_stream_cursor","seq":after
            }).to_string()));
        }
        // A database restore or replacement may restart event numbering. The
        // unnumbered control event must precede the replayed records so a
        // client can safely reset its old deduplication cursor.
        if cursor_reset {
            yield Ok(Event::default().data(json!({
                "type":"event_stream_reset",
                "reason":"cursor_ahead_of_journal"
            }).to_string()));
        }
        let mut last = after;
        // Replay every available page, not only the first 500 global events.
        // The persistent journal is bounded, but can still exceed one page.
        loop {
            let page=bus.replay(last,500);
            if page.is_empty(){break;}
            let len=page.len();
            for value in page {
                let seq=value["seq"].as_u64().unwrap_or(0);
                if seq<=last{continue;}
                last=seq;
                yield Ok(Event::default().id(seq.to_string()).data(value.to_string()));
            }
            if len<500{break;}
        }
        loop {
            match receiver.recv().await {
                Ok(value) => {
                    let seq=value["seq"].as_u64().unwrap_or(0);
                    if seq<=last{continue;}
                    last=seq;
                    yield Ok(Event::default().id(seq.to_string()).data(value.to_string()));
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    // A lagging receiver cannot jump directly to the latest
                    // broadcast; drain every surviving durable page first.
                    loop {
                        let page=bus.replay(last,500);
                        if page.is_empty(){break;}
                        let len=page.len();
                        for value in page {
                            let seq=value["seq"].as_u64().unwrap_or(0);
                            if seq<=last{continue;}
                            last=seq;
                            yield Ok(Event::default().id(seq.to_string()).data(value.to_string()));
                        }
                        if len<500{break;}
                    }
                }
                Err(_) => break,
            }
        }
    };
    Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
}

#[cfg(test)]
mod event_reconnect_http_tests {
    use super::*;
    use axum::response::IntoResponse;
    use futures_util::StreamExt;

    #[tokio::test]
    async fn fresh_subscription_skips_stale_history_but_receives_new_events() {
        let root = std::env::temp_dir().join(format!(
            "dominion-sse-tail-{}", uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: root.clone(),
            web_dir: root.join("web"),
            workspace: root.clone(),
        };
        let state = AppState::new(
            config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()),
        );
        for number in 1..=2 {
            state.bus.emit(json!({"type":"record","kind":"job","record":{"id":number}}));
        }
        let response = events(
            State(state.clone()),
            Query(HashMap::from([("after".into(), "latest".into())])),
            HeaderMap::new(),
        )
        .await
        .into_response();
        let mut chunks = response.into_body().into_data_stream();
        let first = tokio::time::timeout(Duration::from_secs(3), chunks.next())
            .await
            .expect("tail checkpoint must be immediate")
            .expect("SSE response must yield a checkpoint")
            .expect("SSE body must be readable");
        let checkpoint = std::str::from_utf8(&first).unwrap();
        assert!(checkpoint.contains("event_stream_cursor"));
        assert!(checkpoint.contains("\"seq\":2"));
        assert!(!checkpoint.contains("id: 1"));
        assert!(!checkpoint.contains("id: 2"));

        state.bus.emit(json!({"type":"record","kind":"job","record":{"id":"live"}}));
        let mut live = String::new();
        while !live.contains("id: 3") {
            let item = tokio::time::timeout(Duration::from_secs(3), chunks.next())
                .await
                .expect("fresh writes must reach a tail subscriber")
                .expect("SSE stream should still be open")
                .expect("SSE frame must be readable");
            live.push_str(std::str::from_utf8(&item).unwrap());
        }
        assert!(live.contains("\"id\":\"live\""));
        assert!(!live.contains("id: 1"));
        assert!(!live.contains("id: 2"));
        drop(chunks);
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn restored_journal_sends_reset_before_new_sequence_replay() {
        let root = std::env::temp_dir().join(format!(
            "dominion-sse-replay-{}", uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let config = crate::config::Config {
            port: 0,
            data_dir: root.clone(),
            web_dir: root.join("web"),
            workspace: root.clone(),
        };
        let state = AppState::new(
            config.clone(),
            crate::db::Store::open(&config.db_path()).unwrap(),
            crate::vault::Vault::open(&config.key_path()),
        );
        state.bus.emit(json!({"type":"record","kind":"job","record":{"id":"one"}}));
        state.bus.emit(json!({"type":"record","kind":"job","record":{"id":"two"}}));

        let response = events(
            State(state.clone()),
            Query(HashMap::from([("after".into(), "600".into())])),
            HeaderMap::new(),
        )
        .await
        .into_response();
        let mut chunks = response.into_body().into_data_stream();
        let mut content = String::new();
        while !content.contains("id: 2") {
            let item = tokio::time::timeout(Duration::from_secs(3), chunks.next())
                .await
                .expect("server must replay without waiting for new events")
                .expect("SSE response must contain the replay")
                .expect("SSE chunk must be readable");
            content.push_str(std::str::from_utf8(&item).unwrap());
        }
        let reset = content.find("event_stream_reset").expect("reset control");
        let first = content.find("id: 1").expect("first new event");
        let second = content.find("id: 2").expect("second new event");
        assert!(reset < first && first < second, "reset must precede replay");
        assert!(content.contains("cursor_ahead_of_journal"));

        drop(chunks);
        drop(state);
        let _ = std::fs::remove_dir_all(root);
    }
}

pub async fn audit_log(State(state): State<AppState>) -> Json<Value> {
    Json(json!(state.store.recent_audit(200)))
}

pub async fn model_usage(State(state): State<AppState>) -> Json<Value> {
    Json(state.store.usage_summary())
}

pub async fn run_wakes(State(state): State<AppState>) -> Json<Value> {
    Json(json!(state.store.all("run_wake")))
}

pub async fn experiment_requests(State(state): State<AppState>) -> Json<Value> {
    Json(json!(state.store.all("experiment_request")))
}

pub async fn policies(State(state): State<AppState>) -> Json<Value> {
    Json(json!(crate::engine::policy::list(&state)))
}

pub async fn policy_searches(State(state): State<AppState>) -> Json<Value> {
    Json(json!(state.store.all("policy_search")))
}

pub async fn policy_patches(State(state): State<AppState>) -> Json<Value> {
    Json(json!(crate::engine::policy_patch::list(&state)))
}

pub async fn scheduler_runs(State(state): State<AppState>) -> Json<Value> {
    let mut runs = state.store.all("scheduler_run");
    runs.sort_by(|a, b| {
        b["startedAt"]
            .as_str()
            .unwrap_or("")
            .cmp(a["startedAt"].as_str().unwrap_or(""))
    });
    Json(json!(runs))
}

/// Creates a consistent snapshot inside the data directory for a restore drill.
pub async fn create_backup(State(state): State<AppState>) -> axum::response::Response {
    use axum::response::IntoResponse;
    match crate::engine::maintenance::backup_now_with_remote(&state).await {
        Ok((path, remote)) => {
            let bytes = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
            Json(json!({
                "ok": true,
                "path": path.to_string_lossy(),
                "bytes": bytes,
                "encrypted": true,
                "remote": remote.map(|report| json!({
                    "attempted": true,
                    "uploaded": report.uploaded,
                    "verified": report.verified,
                    "url": report.url,
                    "sha256": report.sha256,
                    "attempts": report.attempts,
                    "error": report.error,
                })),
            }))
            .into_response()
        }
        Err(error) => (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"ok": false, "error": error})),
        )
            .into_response(),
    }
}

// ----------------------------------------------------------------- translate

pub async fn model_route(State(state): State<AppState>) -> Json<Value> {
    let providers = state.store.all("provider");
    let provider = providers.iter().find(|provider| {
        provider
            .get("enabled")
            .and_then(|value| value.as_bool())
            .unwrap_or(true)
    });
    match provider {
        Some(provider) => Json(json!({
            "providerId": provider.get("id"),
            "model": provider.get("model").cloned().unwrap_or(json!("")),
            "kind": provider.get("kind"),
        })),
        None => Json(json!({ "providerId": "", "model": "" })),
    }
}

pub async fn capabilities(State(state): State<AppState>) -> Json<Value> {
    let tools = engine::tools::definitions()
        .into_iter()
        .filter_map(|definition| {
            let function = definition.get("function")?;
            Some(json!({
                "id": function.get("name")?,
                "namespace": "builtin",
                "name": function.get("name")?,
                "description": function.get("description"),
                "available": true,
            }))
        })
        .chain(
            state
                .store
                .all("capability")
                .into_iter()
                .map(|record| record),
        )
        .collect::<Vec<_>>();
    Json(json!({ "items": tools, "updatedAt": chrono::Utc::now().to_rfc3339() }))
}

pub async fn commands(State(state): State<AppState>) -> Json<Value> {
    let candidates = [
        state.config.web_dir.join("shared/commands.json"),
        state.config.web_dir.join("../shared/commands.json"),
        state.config.workspace.join("shared/commands.json"),
    ];
    for path in candidates {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                return Json(value);
            }
        }
    }
    Json(json!([]))
}

pub async fn list_backups(State(state): State<AppState>) -> Json<Value> {
    let directory = state.config.data_dir.join("backups");
    let mut items = std::fs::read_dir(&directory)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.path())
                .filter(|path| {
                    matches!(
                        path.extension().and_then(|value| value.to_str()),
                        Some("enc" | "sqlite")
                    )
                })
                .filter_map(|path| {
                    let name = path.file_name()?.to_str()?.to_string();
                    let metadata = std::fs::metadata(&path).ok()?;
                    let bytes = metadata.len();
                    let modified = metadata
                        .modified()
                        .ok()
                        .map(|time| chrono::DateTime::<chrono::Utc>::from(time).to_rfc3339());
                    Some(json!({
                        "name": name,
                        "path": path.to_string_lossy(),
                        "bytes": bytes,
                        "encrypted": path.extension().and_then(|value| value.to_str()) == Some("enc"),
                        "modifiedAt": modified,
                    }))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    items.sort_by(|a, b| {
        b["modifiedAt"]
            .as_str()
            .unwrap_or("")
            .cmp(a["modifiedAt"].as_str().unwrap_or(""))
    });
    Json(json!(items))
}

pub async fn backup_keys(State(state): State<AppState>) -> Json<Value> {
    Json(crate::engine::backup_keys::status(&state))
}

pub async fn rotate_backup_keys(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    if !state.maintenance_mode() {
        return (
            axum::http::StatusCode::CONFLICT,
            Json(json!({"error":"키 회전은 유지보수 모드에서만 가능합니다."})),
        )
            .into_response();
    }
    let keep_old = body["keepOld"].as_bool().unwrap_or(false);
    match crate::engine::backup_keys::rotate(&state, keep_old) {
        Ok(report) => Json(json!({
            "ok": true,
            "activeVersion": report.active_version,
            "previousVersion": report.previous_version,
            "reencrypted": report.reencrypted,
            "retainedVersions": report.retained_versions,
        }))
        .into_response(),
        Err(error) => (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": error})),
        )
            .into_response(),
    }
}

pub async fn secret_key(State(state): State<AppState>) -> Json<Value> {
    Json(crate::engine::vault_rotation::status(&state))
}

pub async fn rotate_secret_key(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    if !state.maintenance_mode() {
        return (
            axum::http::StatusCode::CONFLICT,
            Json(json!({"error":"secret key 회전은 유지보수 모드에서만 가능합니다."})),
        )
            .into_response();
    }
    let keep_old = body["keepOld"].as_bool().unwrap_or(false);
    match crate::engine::vault_rotation::rotate(&state, keep_old) {
        Ok(report) => Json(json!({
            "ok": true,
            "secretsReencrypted": report.secrets_reencrypted,
            "legacyBackupsMigrated": report.legacy_backups_migrated,
            "previousKeys": report.previous_keys,
            "oldKeyRetained": report.old_key_file.is_some(),
        }))
        .into_response(),
        Err(error) => (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": error, "oldKeyRetained": true})),
        )
            .into_response(),
    }
}

pub async fn maintenance_status(State(state): State<AppState>) -> Json<Value> {
    Json(json!({"maintenance": state.maintenance_mode()}))
}

pub async fn maintenance(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let _restore_guard=state.restore_guard.lock().await;
    if crate::engine::restore_transaction::pending(&state.config.data_dir) {
        return (axum::http::StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"error":"restore recovery pending; restart required"}))
        ).into_response();
    }
    let enabled = body["enabled"].as_bool().unwrap_or(false);
    state.set_maintenance(enabled);
    if enabled { super::extension_process::stop_all(&state).await; }
    Json(json!({"maintenance": enabled})).into_response()
}

/// Restores an encrypted backup while maintenance mode is explicit. The
/// restored data replaces the live database under the store mutex.
pub async fn restore_backup(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    if !state.maintenance_mode() {
        return (
            axum::http::StatusCode::CONFLICT,
            Json(json!({"error":"유지보수 모드에서만 복구할 수 있습니다."})),
        )
            .into_response();
    }
    if body["confirm"].as_bool() != Some(true) {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({"error":"confirm=true 가 필요합니다."})),
        )
            .into_response();
    }
    let Some(requested) = body["path"].as_str().filter(|value| !value.is_empty()) else {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({"error":"path 가 필요합니다."})),
        )
            .into_response();
    };
    // Overlapping restore requests may not reuse the same rollback marker or
    // overwrite one another's saved DB/key pair.
    let _restore_guard=state.restore_guard.lock().await;
    // Maintenance mode prevents new owner writes. Do not replace SQLite
    // while pre-existing model runs, jobs or tool approvals still hold state.
    let busy_sessions=state.active.lock().map(|owners|!owners.is_empty()).unwrap_or(true);
    let busy_approvals=state.approvals.lock().map(|pending|!pending.is_empty()).unwrap_or(true);
    let busy_jobs=state.store.active_jobs()
        .map(|jobs|jobs.iter().any(|job|job["status"]=="running"))
        .unwrap_or(true);
    if busy_sessions || busy_approvals || busy_jobs {
        return (axum::http::StatusCode::CONFLICT,
            Json(json!({"error":"실행·승인 작업이 남아 있습니다. 작업이 끝난 뒤 복원하십시오."}))
        ).into_response();
    }
    let directory = state.config.data_dir.join("backups");
    let candidate = {
        let path = std::path::Path::new(requested);
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            directory.join(path)
        }
    };
    let canonical_directory = directory
        .canonicalize()
        .unwrap_or_else(|_| directory.clone());
    let Ok(canonical) = candidate.canonicalize() else {
        return (
            axum::http::StatusCode::NOT_FOUND,
            Json(json!({"error":"백업 파일을 찾을 수 없습니다."})),
        )
            .into_response();
    };
    if !canonical.starts_with(&canonical_directory)
        || canonical.extension().and_then(|value| value.to_str()) != Some("enc")
    {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({"error":"data/backups 안의 .enc 백업만 복구할 수 있습니다."})),
        )
            .into_response();
    }
    let sealed = match std::fs::read(&canonical) {
        Ok(bytes) => bytes,
        Err(error) => {
            return (
                axum::http::StatusCode::BAD_REQUEST,
                Json(json!({"error": error.to_string()})),
            )
                .into_response()
        }
    };
    let Some(decoded) = crate::engine::backup_keys::decrypt_backup(&state, &sealed) else {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({"error":"이 키로 백업을 복호화할 수 없습니다."})),
        )
            .into_response();
    };
    let (bytes, embedded_key) = if decoded.len() > 41 && decoded.starts_with(b"DOMVAULT1") {
        let mut key = [0u8; 32];
        key.copy_from_slice(&decoded[9..41]);
        (decoded[41..].to_vec(), Some(key))
    } else {
        (decoded, None)
    };
    let target_key = embedded_key.unwrap_or_else(|| state.vault.primary_key());
    // Verify every sealed secret in the snapshot is decryptable with the key
    // we would install. Abort before touching the live database/key otherwise.
    if let Err(error) = crate::engine::vault_rotation::verify_snapshot_secrets(
        &target_key,
        &bytes,
        &state.config.data_dir,
    ) {
        return (
            axum::http::StatusCode::CONFLICT,
            Json(json!({
                "error": format!("복구 대상의 secret key를 확인할 수 없습니다: {error}. 현재 상태를 유지합니다.")
            })),
        )
            .into_response();
    }
    if let Err(error) = crate::engine::restore_transaction::apply(
        &state,&bytes,target_key,crate::migrations::run
    ) {
        // A failed rollback leaves the durable marker for startup recovery;
        // refuse ordinary writes until the process has restarted.
        return (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error":error})),
        ).into_response();
    }
    state.store.audit(
        "system.restored",
        json!({"path": canonical.to_string_lossy()}),
    );
    Json(json!({
        "ok": true,
        "executions": state.store.count("execution"),
    }))
    .into_response()
}
