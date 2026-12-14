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

pub async fn health(State(state): State<AppState>, headers: HeaderMap) -> Json<Value> {
    // A verifier that can read the identity token file sends a fresh nonce;
    // only the real engine can answer with the matching HMAC proof. The
    // token itself never travels over HTTP.
    let identity_proof = headers
        .get(crate::identity::CHALLENGE_HEADER)
        .and_then(|value| value.to_str().ok())
        .filter(|nonce| !nonce.is_empty() && nonce.len() <= 128)
        .map(|nonce| crate::identity::proof(&state.identity_token, nonce));
    Json(json!({
        "ok": true,
        "service": "dominion",
        "version": env!("CARGO_PKG_VERSION"),
        "runtime": "rust",
        "engine": "rust",
        "executionKernel": "dominion-core",
        "executionKernelOrigin": "branch1",
        "instanceId":std::env::var("DOMINION_ENGINE_INSTANCE").ok(),
        "identityProof": identity_proof,
        "commit": crate::build_identity::running().commit,
        "branch": crate::build_identity::running().branch,
        "dirty": crate::build_identity::running().dirty,
        "identitySource": crate::build_identity::running().source,
    }))
}

/// A2A Agent Card (standard stack: MCP + A2A + SKILL.md + AGENTS.md).
/// Other agents discover DOMINION's skills, endpoint and autonomy
/// contract here instead of a proprietary format.
pub async fn agent_card(State(state): State<AppState>) -> Json<Value> {
    let agents = state.store.all(crate::kinds::agent::AGENT);
    let skills: Vec<Value> = agents.iter().take(64).map(|agent| json!({
        "id": agent["id"],
        "name": agent["name"],
        "description": agent["description"].as_str().unwrap_or(""),
        "tags": ["dominion", "local-first"],
    })).collect();
    Json(json!({
        "protocolVersion": "0.3.0",
        "name": "DOMINION",
        "description": "Local-first AI orchestrator: a local model directs many agents under one permission gate.",
        "version": env!("CARGO_PKG_VERSION"),
        "url": format!("http://127.0.0.1:{}/api/chat", state.config.port),
        "capabilities": {"streaming": true, "pushNotifications": false, "stateTransitionHistory": true},
        "defaultInputModes": ["text/plain"],
        "defaultOutputModes": ["text/plain"],
        "skills": if skills.is_empty() { json!([{
            "id": "orchestrate", "name": "Orchestrate",
            "description": "Plan, delegate to agents, verify results under a token budget.",
            "tags": ["orchestration", "local-first"],
        }]) } else { json!(skills) },
        "x-dominion": {
            "autonomyLevels": ["manual", "assist", "autonomous", "full"],
            "fullAutonomy": "backup-before-delete + audit report, stop anytime",
            "standards": ["MCP", "A2A", "SKILL.md", "AGENTS.md"],
        },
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
    let queued=state.store.queued_job_count().unwrap_or(0);
    let (needs_you,needs_you_oldest)=state.store.needs_you_job_summary().unwrap_or((0,None));
    let recent_done=state.store.recent_completed_job_count().unwrap_or(0);
    let recent_failed=state.store.recent_failed_job_count().unwrap_or(0);
    Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "runtime": "rust",
        "engine": "rust",
        "executionKernel": "dominion-core",
        "executionKernelOrigin": "branch1",
        "providers": state.store.count(crate::kinds::provider::PROVIDER),
        "agents": state.store.count(crate::kinds::agent::AGENT),
        "sessions": state.store.count(crate::kinds::session::SESSION),
        "rooms": state.store.count(crate::kinds::room::ROOM),
        "mcp": state.store.count(crate::kinds::plugin::MCP),
        "skills": state.store.count(crate::kinds::agent::SKILL),
        "memories": state.store.count(crate::kinds::memory::MEMORY),
        "jobs": running,
        "queued": queued,
        "needsYou": needs_you,
        "needsYouOldestMinutes": needs_you_oldest,
        "recentDone": recent_done,
        "recentFailed": recent_failed,
        "executions": state.store.count(crate::kinds::execution::EXECUTION),
        "workspace": state.config.workspace.to_string_lossy(),
        "data": state.config.data_dir.to_string_lossy(),
    }))
}

/// A reconnect cursor can become invalid when its original database was
/// restored, replaced or its event retention window advanced.
fn stream_replay_mode(after: u64, earliest: Option<u64>, latest: u64) -> (u64, Option<&'static str>) {
    if after > latest {
        return (0, Some("reset"));
    }
    if after > 0 && earliest.is_some_and(|first| after.saturating_add(1) < first) {
        return (after, Some("gap"));
    }
    (after, None)
}

pub async fn events(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    // A first subscriber can request only future events. It will reload its
    // HTTP snapshots after an explicit stream_synced handshake. Returning all
    // retained global events on every page load used to flood unrelated views.
    let tail = params.get("after").is_some_and(|value| value == "latest");
    let requested = params.get("after")
        .and_then(|value| value.parse::<u64>().ok())
        .or_else(|| {
            headers.get("last-event-id").and_then(|value|value.to_str().ok())
                .and_then(|value|value.parse::<u64>().ok())
        }).unwrap_or(0);
    let bus = state.bus.clone();
    // Subscribe first, then snapshot latest. Anything that commits between
    // these operations is covered either by that snapshot or the receiver.
    let mut receiver = bus.subscribe();
    let latest = state.store.last_event_seq();
    let earliest = bus.earliest_event_seq();
    let (replay_after, resync_reason) = if tail {
        (latest,None)
    } else {
        stream_replay_mode(requested,earliest,latest)
    };
    let stream = async_stream::stream! {
        let mut last = replay_after;
        if tail {
            // Control frames have no SSE id so they cannot be mistaken for a
            // persisted event; the browser commits its cursor after receipt.
            yield Ok(Event::default().data(json!({
                "type":"stream_synced","cursor":latest
            }).to_string()));
        }
        if let Some(reason) = resync_reason {
            // No SSE id: this control event must not advance the durable cursor.
            yield Ok(Event::default().data(json!({
                "type":"stream_resync","reason":reason,
                "earliestSeq":earliest,"latestSeq":latest
            }).to_string()));
        }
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

pub async fn audit_log(State(state): State<AppState>) -> Json<Value> {
    Json(json!(state.store.recent_audit(200)))
}

pub async fn model_usage(State(state): State<AppState>) -> Json<Value> {
    Json(state.store.usage_summary())
}

/// Event-log health: projection checkpoint, live vs log-fold hash and
/// hash-chain verification (stage B). Read-only; rebuild is an operator
/// action, never a side effect of looking.
pub async fn event_projection(State(state): State<AppState>) -> Json<Value> {
    Json(state.store.projection_status())
}

pub async fn run_wakes(State(state): State<AppState>) -> Json<Value> {
    Json(json!(state.store.all(crate::kinds::task::RUN_WAKE)))
}

pub async fn experiment_requests(State(state): State<AppState>) -> Json<Value> {
    Json(json!(state.store.all(crate::kinds::policy::EXPERIMENT_REQUEST)))
}

pub async fn policies(State(state): State<AppState>) -> Json<Value> {
    Json(json!(crate::engine::policy::list(&state)))
}

pub async fn policy_searches(State(state): State<AppState>) -> Json<Value> {
    Json(json!(state.store.all(crate::kinds::policy::POLICY_SEARCH)))
}

pub async fn policy_patches(State(state): State<AppState>) -> Json<Value> {
    Json(json!(crate::engine::policy_patch::list(&state)))
}

pub async fn scheduler_runs(State(state): State<AppState>) -> Json<Value> {
    let mut runs = state.store.all(crate::kinds::job::SCHEDULER_RUN);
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
    let providers = state.store.all(crate::kinds::provider::PROVIDER);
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
                .all(crate::kinds::infrastructure::CAPABILITY)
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
        "executions": state.store.count(crate::kinds::execution::EXECUTION),
    }))
    .into_response()
}

#[cfg(test)]
mod stream_replay_tests {
    use super::stream_replay_mode;
    #[test]
    fn reconnects_resume_or_resync_without_skipping_new_server_events() {
        assert_eq!(stream_replay_mode(15,Some(1),20),(15,None));
        assert_eq!(stream_replay_mode(25,Some(1),20),(0,Some("reset")));
        assert_eq!(stream_replay_mode(5,Some(11),20),(5,Some("gap")));
        assert_eq!(stream_replay_mode(10,Some(11),20),(10,None));
        assert_eq!(stream_replay_mode(0,Some(100),200),(0,None));
        assert_eq!(stream_replay_mode(1,None,0),(0,Some("reset")));
    }

    #[tokio::test]
    async fn fresh_sse_subscription_starts_at_current_tail_without_historical_replay() {
        use axum::{extract::{Query,State},http::HeaderMap,response::IntoResponse};
        use crate::{config::Config,db::Store,state::AppState,vault::Vault};
        let dir=std::env::temp_dir().join(format!("dominion-sse-tail-{}",uuid::Uuid::new_v4()));
        let config=Config{port:0,data_dir:dir.clone(),web_dir:dir.join("web"),workspace:dir.clone()};
        let state=AppState::new(config.clone(),Store::open(&config.db_path()).unwrap(),Vault::open(&config.key_path()));
        state.bus.record(crate::kinds::job::JOB,&serde_json::json!({"id":"old-job","status":"completed"}));
        let response=super::events(
            State(state.clone()),
            Query(std::collections::HashMap::from([("after".to_string(),"latest".to_string())])),
            HeaderMap::new()
        ).await.into_response();
        assert_eq!(response.status(),axum::http::StatusCode::OK);
        use futures_util::StreamExt;
        let mut body=response.into_body().into_data_stream();
        let first=tokio::time::timeout(std::time::Duration::from_secs(2),body.next())
            .await.expect("SSE should send the initial checkpoint")
            .expect("SSE body must remain active").expect("valid frame");
        let text=std::str::from_utf8(&first).unwrap();
        assert!(text.contains("stream_synced"),"{text}");
        assert!(!text.contains("old-job"),"tail subscriptions must not replay historical messages: {text}");
        drop(body);
        drop(state);
        let _=std::fs::remove_dir_all(&dir);
    }
}
