//! Hard caps so a hostile or broken hub cannot fill the disk, and
//! fail-closed hash policy for large model files, plus restart recovery.
use crate::state::AppState;
use serde_json::json;
use super::{download::{active_downloads, patch_download}, MODEL_KIND};

pub(crate) const MAX_MODEL_FILE_BYTES: u64 = 256 * 1024 * 1024 * 1024;
pub(crate) const MAX_MODEL_JOB_BYTES: u64 = 512 * 1024 * 1024 * 1024;
pub(crate) const MAX_MODEL_FILES: usize = 512;
/// Files above this size must carry a verifiable hash; metadata
/// failure is fail-closed for them, not a silent pass.
pub(crate) const HASH_REQUIRED_ABOVE_BYTES: u64 = 10 * 1024 * 1024;

pub(crate) fn declared_over_cap(declared: u64) -> bool { declared > MAX_MODEL_FILE_BYTES }
pub(crate) fn stream_over_cap(downloaded: u64, declared: u64) -> bool {
    downloaded > MAX_MODEL_FILE_BYTES || (declared > 0 && downloaded > declared) }
pub(crate) fn hash_required(downloaded: u64, has_hash: bool) -> bool {
    downloaded > HASH_REQUIRED_ABOVE_BYTES && !has_hash }

/// Park downloads whose worker died with the previous process.
pub fn recover_downloads(state: &AppState) -> usize {
    let mut recovered = 0;
    for job in state.store.all(MODEL_KIND) {
        if job["status"].as_str() != Some("downloading") {
            continue;
        }
        let Some(id) = job["id"].as_str() else { continue };
        let live = active_downloads()
            .lock()
            .map(|active| active.contains(id))
            .unwrap_or(true);
        if live {
            continue;
        }
        patch_download(state, id, json!({
            "status": "paused",
            "error": "앱이 재시작되어 다운로드가 멈췄습니다. 이어받기를 누르면 계속합니다.",
            "pausedAt": chrono::Utc::now().to_rfc3339(),
        }));
        recovered += 1;
    }
    recovered
}
