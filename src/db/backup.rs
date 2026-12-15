//! Database replacement, restore durability and online snapshots.
use super::{Store, fresh_cache_epoch, SCHEMA_VERSION};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

impl Store {
    /// Stage and validate a complete SQLite snapshot before closing the live
    /// handle. The final rename replaces the file on the same filesystem.
    /// Rollback uses a *different* staging name, even if restore.tmp is blocked.
    pub fn replace_database(&self, bytes: &[u8]) -> Result<(), String> {
        self.replace_database_staged(bytes, "restore.tmp")
    }
    pub fn replace_database_rollback(&self, bytes: &[u8]) -> Result<(), String> {
        self.replace_database_staged(bytes, "rollback.tmp")
    }
    fn replace_database_staged(&self, bytes: &[u8], suffix: &str) -> Result<(), String> {
        let temp=self.path.with_extension(suffix);
        std::fs::write(&temp,bytes).map_err(|error|error.to_string())?;
        std::fs::OpenOptions::new().read(true).write(true).open(&temp).and_then(|file|file.sync_all())
            .map_err(|error|error.to_string())?;
        // Invalid snapshots cannot destroy a healthy, connected live store.
        {
            let candidate=Connection::open_with_flags(
                &temp,rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
            ).map_err(|error|error.to_string())?;
            let integrity:String=candidate.query_row("PRAGMA quick_check",[],|row|row.get(0))
                .map_err(|error|error.to_string())?;
            if integrity!="ok" {return Err(format!("restore SQLite integrity: {integrity}"));}
            // Replacement must not bypass the downgrade guard that open()
            // enforces: a newer snapshot restored into an older build would
            // be silently misread.
            let version:i64=candidate.query_row("PRAGMA user_version",[],|row|row.get(0))
                .map_err(|error|error.to_string())?;
            if version>SCHEMA_VERSION {
                return Err(format!(
                    "restore schema version {version} is newer than supported {SCHEMA_VERSION}; upgrade DOMINION instead of restoring it with an older build"
                ));
            }
        }
        let mut guard=self.conn.lock().map_err(|error|error.to_string())?;
        let busy:i64=guard.query_row("PRAGMA wal_checkpoint(TRUNCATE)",[],|row|row.get(0))
            .map_err(|error|format!("restore WAL checkpoint: {error}"))?;
        if busy!=0{return Err("restore WAL checkpoint is busy".into());}
        let placeholder=Connection::open_in_memory().map_err(|error|error.to_string())?;
        drop(std::mem::replace(&mut *guard,placeholder));
        // No old database handle remains, so orphaned WAL pages must not be
        // replayed into the replacement database.
        for suffix in ["-wal","-shm"]{
            let aux=PathBuf::from(format!("{}{}",self.path.display(),suffix));
            let _=std::fs::remove_file(aux);
        }
        if let Err(error)=std::fs::rename(&temp,&self.path){
            if let Ok(original)=Connection::open(&self.path){
                *guard=original;
                let _=guard.execute_batch("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000; PRAGMA foreign_keys=ON;");
            }
            return Err(format!("restore SQLite atomic rename: {error}"));
        }
        let reopened=Connection::open(&self.path).map_err(|error|error.to_string())?;
        reopened.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000; PRAGMA foreign_keys=ON;"
        ).map_err(|error|error.to_string())?;
        *guard=reopened;
        // The old recall cache can be valid for the same revision numbers
        // but an entirely different restored corpus. Rotate after replace,
        // including rollback restores.
        self.cache_epoch.store(fresh_cache_epoch(),Ordering::Release);
        Ok(())
    }

    /// A restore journal cannot be cleared until all new SQLite WAL commits
    /// are checkpointed and the replacement database has reached the disk.
    pub fn sync_database_for_restore(&self) -> Result<(),String> {
        let guard=self.conn.lock().map_err(|error|error.to_string())?;
        let busy:i64=guard.query_row("PRAGMA wal_checkpoint(TRUNCATE)",[],|row|row.get(0))
            .map_err(|error|format!("restore durability checkpoint: {error}"))?;
        if busy!=0{return Err("restore durability checkpoint is busy".into());}
        // FlushFileBuffers also requires write access for the live DB on Windows.
        std::fs::OpenOptions::new().read(true).write(true).open(&self.path)
            .and_then(|file|file.sync_all()).map_err(|error|error.to_string())
    }

    /// Consistent online snapshot for a restore drill. `VACUUM INTO` includes
    /// committed WAL content and never exposes a half-written database.
    pub fn backup_to(&self, path: &Path) -> Result<u64, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        // Never delete the previous backup before the new one exists:
        // stage beside the target and rename only after VACUUM succeeds,
        // so a failed backup leaves the last good snapshot intact.
        let staging = path.with_extension("backup-staging.tmp");
        let _ = std::fs::remove_file(&staging);
        let target = staging.to_string_lossy().to_string();
        let conn = self.conn.lock().unwrap();
        let vacuum = conn.execute("VACUUM INTO ?1", params![target]);
        drop(conn);
        if let Err(error) = vacuum {
            let _ = std::fs::remove_file(&staging);
            return Err(format!("backup failed: {error}"));
        }
        std::fs::OpenOptions::new().read(true).write(true).open(&staging)
            .and_then(|file| file.sync_all())
            .map_err(|error| error.to_string())?;
        std::fs::rename(&staging, path).map_err(|error| error.to_string())?;
        std::fs::metadata(path)
            .map(|meta| meta.len())
            .map_err(|error| error.to_string())
    }
}
