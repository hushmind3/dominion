//! Download job controls: pause, resume, cancel.
use super::download::{active_downloads, download_worker, patch_download, DOWNLOAD_START_LOCK};
use super::{safe_relative, target_root, MODEL_KIND};
use std::path::Path;
use crate::state::AppState;
use serde_json::{json, Value};

pub fn pause_job(state: &AppState, id: &str) -> bool {
    let Some(saved) = state.store.patch_if(
        MODEL_KIND,
        id,
        "status",
        &json!("downloading"),
        &json!({"status": "paused", "pausedAt": chrono::Utc::now().to_rfc3339()}),
    ) else {
        return false;
    };
    state.bus.record(crate::kinds::job::MODEL_JOB, &saved);
    true
}

pub fn resume_job(state: &AppState, id: &str) -> Option<Value> {
    // Serialize resume with new registrations; otherwise a stopped job can
    // reacquire a destination already assigned to another download.
    let _registration = DOWNLOAD_START_LOCK.lock().ok()?;
    let job = state.store.get(MODEL_KIND, id)?;
    let status = job["status"].as_str().unwrap_or("");
    if !matches!(status, "paused" | "failed" | "cancelled") {
        return None;
    }
    if active_downloads()
        .lock()
        .map(|active| active.contains(id))
        .unwrap_or(true)
    {
        return None;
    }
    let target_dir=job["targetDir"].as_str().filter(|root|!root.is_empty())?;
    let own_paths=job["files"].as_array()?
        .iter().filter_map(|row|row["path"].as_str())
        .filter(|path|safe_relative(path))
        .map(|path|Path::new(target_dir).join(path))
        .collect::<std::collections::HashSet<_>>();
    if own_paths.is_empty() {return None;}
    let others=state.store.all(MODEL_KIND);
    for other in others.iter().filter(|other|other["id"].as_str()!=Some(id)) {
        let other_active=matches!(other["status"].as_str(),Some("downloading"|"paused"))
            || other["id"].as_str().is_some_and(|other_id|
                active_downloads().lock().map(|active|active.contains(other_id)).unwrap_or(true));
        if !other_active {continue;}
        let overlapping=other["targetDir"].as_str().filter(|root|!root.is_empty())
            .is_some_and(|root|other["files"].as_array().into_iter().flatten()
                .filter_map(|row|row["path"].as_str())
                .filter(|path|safe_relative(path))
                .any(|path|own_paths.contains(&Path::new(root).join(path))));
        if overlapping {return None;}
    }
    let saved = state.store.patch_if(
        MODEL_KIND,
        id,
        "status",
        &json!(status),
        &json!({
            "status": "downloading",
            "error": "",
            "resumedAt": chrono::Utc::now().to_rfc3339()
        }),
    )?;
    state.bus.record(crate::kinds::job::MODEL_JOB, &saved);
    let worker_state = state.clone();
    let worker_id = id.to_string();
    tokio::spawn(async move {
        download_worker(worker_state, worker_id).await;
    });
    Some(saved)
}

pub fn cancel_job(state: &AppState, id: &str) -> bool {
    for status in ["downloading", "paused"] {
        if let Some(saved) = state.store.patch_if(
            MODEL_KIND,
            id,
            "status",
            &json!(status),
            &json!({
                "status": "cancelled",
                "finishedAt": chrono::Utc::now().to_rfc3339()
            }),
        ) {
            state.bus.record(crate::kinds::job::MODEL_JOB, &saved);
            return true;
        }
    }
    false
}
