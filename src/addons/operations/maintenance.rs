//! Scheduled maintenance: bounded database backups.
use crate::state::AppState;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Cleans up plaintext SQLite and staged ciphertext on *every* early return.
/// A failed backup must not leave an unencrypted database in the backup directory.
struct TemporarySnapshot(PathBuf);

impl Drop for TemporarySnapshot {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Publish a fully flushed ciphertext file only after all bytes are written.
/// The staging file is on the same filesystem so rename is atomic.
fn write_sealed_snapshot(destination: &Path, bytes: &[u8]) -> Result<(), String> {
    let staged = destination.with_file_name(format!(
        ".dominion-sealed-{}.tmp",
        uuid::Uuid::new_v4()
    ));
    let _cleanup = TemporarySnapshot(staged.clone());
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staged)
        .map_err(|error| error.to_string())?;
    file.write_all(bytes).map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())?;
    drop(file);
    std::fs::rename(&staged, destination).map_err(|error| error.to_string())
}

/// An offsite copy must not become visible to restore/rotation while incomplete.
fn copy_sealed_snapshot(source: &Path, destination: &Path) -> Result<(), String> {
    let staged = destination.with_file_name(format!(
        ".dominion-copy-{}.tmp",
        uuid::Uuid::new_v4()
    ));
    let _cleanup = TemporarySnapshot(staged.clone());
    std::fs::copy(source, &staged).map_err(|error| error.to_string())?;
    // A read-only handle cannot flush on Windows: FlushFileBuffers needs write
    // access. Unix accepts the read-only open, Windows fails the offsite copy.
    std::fs::OpenOptions::new()
        .write(true)
        .open(&staged)
        .and_then(|file| file.sync_all())
        .map_err(|error| error.to_string())?;
    std::fs::rename(&staged, destination).map_err(|error| error.to_string())
}

fn interval_seconds() -> u64 {
    std::env::var("DOMINION_BACKUP_INTERVAL_SECS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(3_600)
}

fn keep_count() -> usize {
    std::env::var("DOMINION_BACKUP_KEEP")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(5)
        .max(1)
}

/// A count alone does not bound the folder: every snapshot is a full copy of
/// the database (attachments included), so five hourly copies of a large
/// database reach a gigabyte and keep growing with it. `0` disables the cap.
fn max_bytes() -> u64 {
    std::env::var("DOMINION_BACKUP_MAX_BYTES")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(DEFAULT_MAX_BYTES)
}

const DEFAULT_MAX_BYTES: u64 = 512 * 1024 * 1024;

/// Removes the oldest snapshots beyond `keep`. Returns the removed paths.
pub fn prune_backups(directory: &Path, keep: usize) -> Vec<PathBuf> {
    prune_backups_within(directory, keep, max_bytes())
}

/// Retention on both axes: at most `keep` snapshots, and at most `max_bytes`
/// in total. The newest snapshot is always kept even when it alone exceeds the
/// byte budget, because deleting it would leave nothing to restore.
pub fn prune_backups_within(directory: &Path, keep: usize, max_bytes: u64) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut files = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| {
            matches!(
                path.extension().and_then(|value| value.to_str()),
                Some("sqlite" | "enc")
            ) && path
                .file_name()
                .and_then(|value| value.to_str())
                .is_some_and(|name| name.starts_with("dominion-"))
        })
        .collect::<Vec<_>>();
    // Stamp-prefixed names sort oldest first.
    files.sort();
    let mut doomed = Vec::new();
    let keep = keep.max(1);
    if files.len() > keep {
        doomed.extend(files.drain(..files.len() - keep));
    }
    if max_bytes > 0 {
        let sizes = files
            .iter()
            .map(|path| std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0))
            .collect::<Vec<_>>();
        let mut total = sizes.iter().sum::<u64>();
        let mut drop_count = 0;
        while total > max_bytes && drop_count + 1 < files.len() {
            total = total.saturating_sub(sizes[drop_count]);
            drop_count += 1;
        }
        doomed.extend(files.drain(..drop_count));
    }
    doomed
        .into_iter()
        .filter(|path| std::fs::remove_file(path).is_ok())
        .collect()
}

fn record_pruned(state: &AppState, kind: &str, pruned: &[PathBuf]) {
    // Retention must stay observable: the operator can see which snapshots
    // went away and why the folder stopped growing.
    if pruned.is_empty() {
        return;
    }
    let names = pruned
        .iter()
        .filter_map(|path| path.file_name().and_then(|name| name.to_str()))
        .collect::<Vec<_>>();
    state
        .store
        .audit(kind, serde_json::json!({"files": names}));
}

/// Backup destination set from the screen (assistant settings), with the
/// environment as fallback for headless installs. Returns
/// (offsite directory, remote URL); empty means not connected.
pub fn backup_destination(state: &AppState) -> (Option<PathBuf>, Option<String>) {
    let settings = state
        .store
        .get(crate::kinds::infrastructure::ASSISTANT_SETTINGS, "global")
        .unwrap_or_else(|| serde_json::json!({}));
    let saved = &settings["backupDestination"];
    let dir = saved["offsiteDir"].as_str().map(str::trim).filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var("DOMINION_BACKUP_OFFSITE_DIR").ok()
            .map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).map(PathBuf::from));
    let url = saved["remoteUrl"].as_str().map(str::trim).filter(|v| !v.is_empty())
        .map(str::to_string)
        .or_else(|| std::env::var("DOMINION_BACKUP_REMOTE_URL").ok()
            .map(|v| v.trim().to_string()).filter(|v| !v.is_empty()));
    (dir, url)
}

fn offsite_directory(state: &AppState) -> Option<PathBuf> {
    backup_destination(state).0
}

/// Creates an encrypted snapshot. The plaintext SQLite file exists only as a
/// short-lived temp during VACUUM INTO and is removed before returning.
pub fn create_snapshot(state: &AppState) -> Result<PathBuf, String> {
    let _guard = crate::engine::backup_keys::BACKUP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let directory = state.config.data_dir.join("backups");
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S-%6f");
    let temp = directory.join(format!(".backup-{}.tmp", uuid::Uuid::new_v4()));
    let plaintext_cleanup = TemporarySnapshot(temp.clone());
    // The snapshot format contains SQLite only. Pull legacy file-backed
    // attachment originals into its transactional BLOB table first.
    crate::engine::attachments::archive_all(state)?;
    state.store.backup_to(&temp)?;
    let bytes = std::fs::read(&temp).map_err(|error| error.to_string())?;
    // The plaintext is no longer needed on disk, including if key loading fails.
    drop(plaintext_cleanup);
    let ring = crate::engine::backup_keys::KeyRing::load_or_create(&state.config.data_dir)?;
    // The snapshot carries the vault key that its provider secrets were sealed
    // with, so restoring an older snapshot remains decryptable after rotation.
    let mut container = b"DOMVAULT1".to_vec();
    container.extend_from_slice(&state.vault.primary_key());
    container.extend_from_slice(&bytes);
    let sealed = ring.encrypt(&container)?;
    // A UUID prevents concurrent/manual backups from replacing one another.
    let path = directory.join(format!(
        "dominion-{stamp}-{}.sqlite.enc",
        uuid::Uuid::new_v4()
    ));
    write_sealed_snapshot(&path, &sealed)?;
    if let Some(offsite) = offsite_directory(state) {
        std::fs::create_dir_all(&offsite).map_err(|error| error.to_string())?;
        copy_sealed_snapshot(&path, &offsite.join(path.file_name().unwrap_or_default()))?;
        record_pruned(state, "backup.pruned", &prune_backups(&offsite, keep_count()));
    }
    record_pruned(state, "backup.pruned", &prune_backups(&directory, keep_count()));
    state.store.audit(
        "backup.encrypted",
        serde_json::json!({
            "path": path.to_string_lossy(),
            "bytes": sealed.len(),
            "offsite": offsite_directory(state).map(|dir| dir.to_string_lossy().to_string()),
        }),
    );
    Ok(path)
}

/// Scheduled path: create locally, then best-effort remote transfer. A remote
/// failure never deletes the local snapshot.
async fn create_snapshot_off_thread(state: &AppState) -> Result<PathBuf, String> {
    // SQLite VACUUM and filesystem encryption are blocking work. Do not stall
    // the same Tokio workers serving chat, approvals, cancellation and SDK APIs.
    let snapshot_state = state.clone();
    tokio::task::spawn_blocking(move || create_snapshot(&snapshot_state))
        .await
        .map_err(|error| format!("backup worker failed: {error}"))?
}


/// Restore drill: decrypt the sealed snapshot and run SQLite quick_check
/// without touching the live database. A backup that cannot be opened is
/// reported at creation time, not at restore time.
pub fn verify_backup_drill(state: &AppState, path: &Path) -> Result<(), String> {
    let sealed = std::fs::read(path).map_err(|error| error.to_string())?;
    let plain = crate::engine::backup_keys::decrypt_backup(state, &sealed)
        .ok_or_else(|| "backup drill: decrypt failed".to_string())?;
    let temp = path.with_file_name(format!(".dominion-drill-{}.tmp", uuid::Uuid::new_v4()));
    let _cleanup = TemporarySnapshot(temp.clone());
    let database: &[u8] = if plain.len() > 41 && plain.starts_with(b"DOMVAULT1") {
        &plain[41..]
    } else {
        &plain
    };
    std::fs::write(&temp, database).map_err(|error| error.to_string())?;
    let candidate = rusqlite::Connection::open_with_flags(
        &temp,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .map_err(|error| error.to_string())?;
    let integrity: String = candidate
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if integrity != "ok" {
        return Err(format!("backup drill integrity: {integrity}"));
    }
    Ok(())
}

pub async fn backup_now(state: &AppState) -> Result<PathBuf, String> {
    let path = create_snapshot_off_thread(state).await?;
    let _ = crate::engine::remote_backup::upload_if_configured(state, &path).await;
    Ok(path)
}

/// API path: report the remote transfer outcome to the caller.
pub async fn backup_now_with_remote(
    state: &AppState,
) -> Result<(PathBuf, Option<crate::engine::remote_backup::RemoteReport>), String> {
    let path = create_snapshot_off_thread(state).await?;
    let report = crate::engine::remote_backup::upload_if_configured(state, &path).await;
    Ok((path, report))
}

/// Starts the background backup loop. `DOMINION_BACKUP_INTERVAL_SECS=0`
/// disables it; the default is hourly with five retained snapshots.
pub fn start(state: AppState) {
    let seconds = interval_seconds();
    if seconds == 0 {
        return;
    }
    tokio::spawn(async move {
        // An older version may have left a folder larger than the current
        // budget. Sweep once at startup rather than waiting for the next tick.
        if !state.maintenance_mode() {
            let sweep = state.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let directory = sweep.config.data_dir.join("backups");
                record_pruned(&sweep, "backup.pruned", &prune_backups(&directory, keep_count()));
                if let Some(offsite) = offsite_directory(&sweep) {
                    record_pruned(&sweep, "backup.pruned", &prune_backups(&offsite, keep_count()));
                }
            })
            .await;
        }
        let mut ticker = tokio::time::interval(Duration::from_secs(seconds));
        // First snapshot immediately: a fresh install or restore must not
        // wait a full interval (default 1h) with zero backups.
        loop {
            if state.maintenance_mode() {
                continue;
            }
            match backup_now(&state).await {
                Ok(path) => {
                    state.store.audit(
                        "backup.created",
                        serde_json::json!({"path": path.to_string_lossy()}),
                    );
                    let drill_state = state.clone();
                    let drill_path = path.clone();
                    let drill = tokio::task::spawn_blocking(move || {
                        verify_backup_drill(&drill_state, &drill_path)
                    })
                    .await;
                    match drill {
                        Ok(Ok(())) => state.store.audit(
                            "backup.verified",
                            serde_json::json!({"path": path.to_string_lossy()}),
                        ),
                        Ok(Err(error)) => state.store.audit(
                            "backup.verify_failed",
                            serde_json::json!({"path": path.to_string_lossy(), "error": error}),
                        ),
                        Err(error) => state.store.audit(
                            "backup.verify_failed",
                            serde_json::json!({"path": path.to_string_lossy(), "error": error.to_string()}),
                        ),
                    }
                }
                Err(error) => state.store.audit(
                    "backup.failed",
                    serde_json::json!({"error": error}),
                ),
            }
            ticker.tick().await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::db::Store;
    use crate::vault::Vault;
    use sha2::Digest;

    fn state() -> (AppState, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("dominion-backup-state-{}", uuid::Uuid::new_v4()));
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
    fn encrypted_backup_round_trips_and_reopens_as_sqlite() {
        let (state, dir) = state();
        state.store.put(crate::kinds::provider::PROVIDER,
            &serde_json::json!({"id":"p1","name":"encrypted backup","baseUrl":"http://x/v1"}),
        );
        let attachment_bytes = b"original attachment bytes";
        let digest = format!("{:x}", sha2::Sha256::digest(attachment_bytes));
        state.store.put_attachment_source(&serde_json::json!({
            "id":"backup-file", "name":"contract.pdf", "size":attachment_bytes.len(),
            "sourceSha256":format!("sha256:{digest}")
        }), attachment_bytes).unwrap();
        let path = create_snapshot(&state).unwrap();
        assert_eq!(path.extension().and_then(|value| value.to_str()), Some("enc"));
        let sealed = std::fs::read(&path).unwrap();
        assert!(!sealed.starts_with(b"SQLite format 3"));
        let plain =
            crate::engine::backup_keys::decrypt_backup(&state, &sealed).expect("decrypt");
        assert!(plain.starts_with(b"DOMVAULT1"));
        let database = &plain[41..];
        assert!(database.starts_with(b"SQLite format 3"));
        let restored_path = dir.join("restored.sqlite");
        std::fs::write(&restored_path, database).unwrap();
        let restored = Store::open(&restored_path).unwrap();
        assert_eq!(
            restored.get(crate::kinds::provider::PROVIDER, "p1").unwrap()["name"],
            "encrypted backup"
        );
        assert_eq!(restored.attachment_source("backup-file").unwrap(), attachment_bytes);
        // The plaintext temp used for VACUUM INTO is removed.
        let leftovers = std::fs::read_dir(dir.join("backups"))
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .and_then(|value| value.to_str())
                    == Some("tmp")
            })
            .count();
        assert_eq!(leftovers, 0);
        let _ = std::fs::remove_dir_all(dir);
    }


    #[test]
    fn restore_drill_verifies_sealed_snapshot_and_rejects_garbage() {
        let (state, dir) = state();
        let path = create_snapshot(&state).unwrap();
        verify_backup_drill(&state, &path).unwrap();
        let garbage = dir.join("backups").join("garbage.enc");
        std::fs::write(&garbage, b"not a backup").unwrap();
        assert!(verify_backup_drill(&state, &garbage).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn consecutive_snapshots_never_overwrite_one_another() {
        let (state, dir) = state();
        let first = create_snapshot(&state).unwrap();
        let second = create_snapshot(&state).unwrap();
        assert_ne!(first, second);
        assert!(first.is_file() && second.is_file());
        for path in [&first, &second] {
            let sealed = std::fs::read(path).unwrap();
            assert!(crate::engine::backup_keys::decrypt_backup(&state, &sealed).is_some());
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn plaintext_is_removed_when_key_initialization_fails() {
        let (state, dir) = state();
        // A regular file where the key directory belongs forces a failure
        // after SQLite has written its plaintext VACUUM snapshot.
        std::fs::write(dir.join("backup-keys"), b"block key creation").unwrap();
        assert!(create_snapshot(&state).is_err());
        let leftovers = std::fs::read_dir(dir.join("backups"))
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().and_then(|ext| ext.to_str()) == Some("tmp"))
            .count();
        assert_eq!(leftovers, 0, "plaintext backup leaked after an error");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn retention_caps_the_folder_by_size() {
        let dir = std::env::temp_dir().join(format!("dominion-backup-bytes-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        for index in 1..=4 {
            let path = dir.join(format!("dominion-2026110{index}-000000.sqlite.enc"));
            std::fs::write(&path, vec![0u8; 40]).unwrap();
        }
        // 4 snapshots of 40 bytes stay under a 10-snapshot count, so only the
        // byte budget may remove anything: 80 bytes keeps the newest two.
        let removed = prune_backups_within(&dir, 10, 80);
        assert_eq!(removed.len(), 2);
        let remaining = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect::<Vec<_>>();
        assert_eq!(remaining.len(), 2);
        assert!(remaining.iter().any(|name| name.contains("20261103")));
        assert!(remaining.iter().any(|name| name.contains("20261104")));
        // The newest snapshot survives even when it alone exceeds the budget.
        let removed = prune_backups_within(&dir, 10, 1);
        assert_eq!(removed.len(), 1);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        // Zero disables the byte budget.
        let removed = prune_backups_within(&dir, 10, 0);
        assert!(removed.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn retention_keeps_the_newest_snapshots_only() {
        let dir = std::env::temp_dir().join(format!("dominion-backup-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        for index in 1..=5 {
            std::fs::write(dir.join(format!("dominion-2026110{index}-000000.sqlite")), b"x")
                .unwrap();
        }
        std::fs::write(dir.join("other.sqlite"), b"x").unwrap();
        let removed = prune_backups(&dir, 2);
        assert_eq!(removed.len(), 3);
        let remaining = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .path()
                    .file_name()
                    .and_then(|value| value.to_str())
                    .is_some_and(|name| name.starts_with("dominion-"))
            })
            .count();
        assert_eq!(remaining, 2);
        assert!(dir.join("other.sqlite").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
