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
/// Whole-job cap: many individually-legal shards must not add up past
/// the job ceiling (MLX snapshots are the realistic vector).
pub(crate) fn job_over_cap(job_bytes: u64) -> bool { job_bytes > MAX_MODEL_JOB_BYTES }
/// Disk gate: only a measured free-space figure can block; unknown (0)
/// stays bounded by the caps above instead of bricking downloads on
/// platforms whose free space we cannot read.
pub(crate) fn exceeds_disk(needed: u64, free: u64) -> bool {
    free > 0 && needed > free }
pub(crate) fn hash_required(downloaded: u64, has_hash: bool) -> bool {
    downloaded > HASH_REQUIRED_ABOVE_BYTES && !has_hash }

/// Park downloads whose worker died with the previous process, and
/// disable managed local providers (llama.cpp/MLX on the runtime port)
/// whose child process died with it. A provider record pointing at a
/// dead port must not be picked for the first chat after restart;
/// loading a model re-registers it enabled.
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
    for provider in state.store.all(crate::kinds::provider::PROVIDER) {
        let managed = matches!(provider["id"].as_str(),
            Some("dominion-native" | "local-verified"))
            && provider["baseUrl"].as_str()
                .is_some_and(|url| url.contains("127.0.0.1:11435"));
        if !managed || provider["enabled"].as_bool() == Some(false) {
            continue;
        }
        if let Some(id) = provider["id"].as_str() {
            if let Some(saved) = state.store.patch_records(
                crate::kinds::provider::PROVIDER,
                &[id.to_string()],
                &json!({"enabled": false, "runtimeState": "stopped_after_restart"}),
            ).and_then(|mut rows| rows.pop()) {
                state.bus.record(crate::kinds::provider::PROVIDER, &saved);
            }
        }
    }
    recovered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_bound_file_job_and_disk() {
        assert!(!declared_over_cap(MAX_MODEL_FILE_BYTES));
        assert!(declared_over_cap(MAX_MODEL_FILE_BYTES + 1));
        assert!(stream_over_cap(11, 10));
        assert!(stream_over_cap(MAX_MODEL_FILE_BYTES + 1, 0));
        assert!(!stream_over_cap(10, 10));
        // Shards under the per-file cap still hit the job cap together.
        assert!(!job_over_cap(MAX_MODEL_JOB_BYTES));
        assert!(job_over_cap(MAX_MODEL_JOB_BYTES + 1));
        assert!(exceeds_disk(101, 100));
        assert!(!exceeds_disk(100, 100));
        assert!(!exceeds_disk(u64::MAX, 0), "unknown free space must not brick downloads");
    }

    #[test]
    fn large_files_fail_closed_without_hash() {
        assert!(hash_required(HASH_REQUIRED_ABOVE_BYTES + 1, false));
        assert!(!hash_required(HASH_REQUIRED_ABOVE_BYTES + 1, true));
        assert!(!hash_required(HASH_REQUIRED_ABOVE_BYTES, false));
    }
}
