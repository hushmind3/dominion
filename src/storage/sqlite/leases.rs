//! SQLite leases operations: one independent inherent impl on Store.
use super::*;

impl Store {
    /// Durable, ordered event log backing `/api/events`. Bounded by trimming
    /// old rows in the background of normal writes so a slow or disconnected
    /// client cannot lose ordering entirely or grow the database forever.
    /// Cross-restart run lease. The owner instance must keep renewing it; a
    /// crashed process leaves a lease that startup recovery releases.
    pub fn acquire_lease(&self, id: &str, owner: &str, ttl_ms: i64) -> Option<Value> {
        let now = chrono::Utc::now().timestamp_millis();
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).ok()?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT data FROM records WHERE kind='run_lease' AND id=?1",
                [id],
                |row| row.get(0),
            )
            .optional()
            .ok()?;
        if let Some(text) = existing {
            let value: Value = serde_json::from_str(&text).ok()?;
            let active = value["status"].as_str() == Some("active");
            let same_owner = value["owner"].as_str() == Some(owner);
            let expires = value["expiresAtMs"].as_i64().unwrap_or(0);
            if active && !same_owner && expires > now {
                return None;
            }
        }
        let lease = json!({
            "id": id,
            "owner": owner,
            "status": "active",
            "acquiredAtMs": now,
            "heartbeatAtMs": now,
            "expiresAtMs": now.saturating_add(ttl_ms),
        });
        upsert_tx(&tx, "run_lease", &lease).ok()?;
        tx.commit().ok()?;
        Some(lease)
    }

    /// A heartbeat cannot resurrect an expired lease, or a lease that was
    /// replaced by another owner. Compare owner + active status + expiry in one
    /// SQL update. A stale runner's heartbeat must not refresh the new owner.
    /// Cross-process workspace read/write admission for Task Team workers.
    /// All readers can coexist; a writer excludes every reader and writer of
    /// the same canonical workspace. BEGIN IMMEDIATE serializes competing
    /// admissions on independent SQLite connections.
    pub fn acquire_workspace_access(
        &self,id:&str,owner:&str,ttl_ms:i64,scope:&str,mode:&str,
    )->Option<Value>{
        if id.is_empty()||owner.is_empty()||ttl_ms<=0
            ||scope.is_empty()||scope.len()>4096
            ||!matches!(mode,"read"|"write"){return None;}
        let now=chrono::Utc::now().timestamp_millis();
        let mut conn=self.conn.lock().ok()?;
        let tx=conn.transaction_with_behavior(
            rusqlite::TransactionBehavior::Immediate).ok()?;
        let exists:Option<i64>=tx.query_row(
            "SELECT 1 FROM records WHERE kind='run_lease' AND id=?1",
            [id],|row|row.get(0)).optional().ok()?;
        if exists.is_some(){return None;}
        let blockers:i64=tx.query_row(
            "SELECT COUNT(*) FROM records
             WHERE kind='run_lease'
               AND json_extract(data,'$.workspaceScope')=?1
               AND json_extract(data,'$.status')='active'
               AND json_extract(data,'$.expiresAtMs')>?3
               AND (json_extract(data,'$.accessMode')='write' OR ?2='write')",
            params![scope,mode,now],|row|row.get(0)).ok()?;
        if blockers!=0{return None;}
        let lease=json!({
            "id":id,"owner":owner,"status":"active",
            "workspaceScope":scope,"accessMode":mode,
            "acquiredAtMs":now,"heartbeatAtMs":now,
            "expiresAtMs":now.saturating_add(ttl_ms),
        });
        upsert_tx(&tx,"run_lease",&lease).ok()?;
        tx.commit().ok()?;
        Some(lease)
    }

    pub fn renew_lease(&self, id: &str, owner: &str, ttl_ms: i64) -> Option<Value> {
        if ttl_ms <= 0 { return None; }
        let now = chrono::Utc::now().timestamp_millis();
        let conn = self.conn.lock().ok()?;
        let changed = conn.execute(
            "UPDATE records
             SET data=json_set(data,'$.heartbeatAtMs',?3,'$.expiresAtMs',?4),
                 updated_at=datetime('now')
             WHERE kind='run_lease' AND id=?1
               AND json_extract(data,'$.owner')=?2
               AND json_extract(data,'$.status')='active'
               AND json_extract(data,'$.expiresAtMs') > ?3",
            params![id, owner, now, now.saturating_add(ttl_ms)],
        ).ok()?;
        if changed != 1 { return None; }
        let data: String = conn.query_row(
            "SELECT data FROM records WHERE kind='run_lease' AND id=?1",
            [id], |row| row.get(0),
        ).ok()?;
        serde_json::from_str(&data).ok()
    }

    /// Delete only a lease still owned by THIS precise turn. The previous
    /// two-step patch-then-remove could delete another owner's lease if a
    /// contender acquired it between those operations.
    pub fn release_lease(&self, id: &str, owner: &str) -> bool {
        let Ok(conn) = self.conn.lock() else { return false; };
        conn.execute(
            "DELETE FROM records
             WHERE kind='run_lease' AND id=?1
               AND json_extract(data,'$.owner')=?2
               AND json_extract(data,'$.status')='active'",
            params![id, owner],
        ).is_ok_and(|removed| removed == 1)
    }

    /// Startup recovery must NEVER delete another process's live lease.
    /// Use the expiry predicate within the deletion itself, otherwise a
    /// heartbeat between a read and the delete can revoke a live owner.
    /// The owner argument is retained for existing callers.
    pub fn release_stale_leases(&self, _current_owner: &str) -> usize {
        let now = chrono::Utc::now().timestamp_millis();
        let Ok(conn) = self.conn.lock() else { return 0; };
        conn.execute(
            "DELETE FROM records WHERE kind='run_lease'
               AND (json_extract(data,'$.status')!='active'
                    OR json_extract(data,'$.expiresAtMs') IS NULL
                    OR json_extract(data,'$.expiresAtMs') <= ?1)",
            params![now],
        ).unwrap_or(0)
    }

    #[allow(dead_code)] // used by lease tests and operational inspection
    pub fn active_lease(&self, id: &str) -> Option<Value> {
        self.get("run_lease", id)
            .filter(|lease| lease["status"].as_str() == Some("active"))
    }

    /// Replaces the live database with a consistent snapshot. Callers must put
    /// the engine into maintenance mode first; the connection is swapped under
    /// the same mutex so no query observes a half-written file.
    pub fn replace_database(&self, bytes: &[u8]) -> Result<(), String> {
        let temp = self.path.with_extension("restore.tmp");
        std::fs::write(&temp, bytes).map_err(|error| error.to_string())?;
        self.replace_database_from_staged(&temp, true)
    }

    pub fn replace_database_from_file(&self, source: &Path) -> Result<(), String> {
        self.replace_database_from_staged(source, false)
    }

    /// Validate a complete SQLite snapshot before modifying the active vault
    /// key or closing the live connection. A matching header alone is not
    /// enough: malformed pages can still pass that inexpensive check.
    pub fn validate_restore_snapshot_file(path: &Path) -> Result<(), String> {
        let conn = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .map_err(|error| format!("cannot open restore snapshot: {error}"))?;
        let integrity: String = conn
            .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
            .map_err(|error| format!("cannot read restore snapshot: {error}"))?;
        if integrity != "ok" {
            return Err(format!("restore snapshot failed SQLite integrity check: {integrity}"));
        }
        Ok(())
    }

    pub(crate) fn replace_database_from_staged(&self, temp: &Path, remove_staged: bool) -> Result<(), String> {
        // Prepare and verify a sibling file BEFORE closing the live SQLite
        // handle. Copy errors must never leave the store using :memory:.
        // The final rename swaps a complete file rather than truncating the
        // active database during a partial copy or a full-disk failure.
        let prepared = self
            .path
            .with_extension(format!("restore-{}.tmp", uuid::Uuid::new_v4()));
        let result = (|| {
            std::fs::copy(temp, &prepared).map_err(|error| error.to_string())?;
            std::fs::File::open(&prepared)
                .and_then(|file| file.sync_all())
                .map_err(|error| error.to_string())?;
            Self::validate_restore_snapshot_file(&prepared)?;

            let mut guard = self.conn.lock().map_err(|error| error.to_string())?;
            guard
                .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
                .map_err(|error| error.to_string())?;
            *guard = Connection::open_in_memory().map_err(|error| error.to_string())?;
            let wal = PathBuf::from(format!("{}-wal", self.path.display()));
            let shm = PathBuf::from(format!("{}-shm", self.path.display()));
            let _ = std::fs::remove_file(wal);
            let _ = std::fs::remove_file(shm);
            if let Err(error) = std::fs::rename(&prepared, &self.path) {
                // No replacement happened: restore the original connection.
                *guard = Connection::open(&self.path).map_err(|reopen| {
                    format!("snapshot rename failed ({error}); original database could not reopen: {reopen}")
                })?;
                return Err(format!("snapshot rename failed: {error}"));
            }
            *guard = Connection::open(&self.path).map_err(|error| {
                format!("snapshot was replaced but the new database could not reopen: {error}")
            })?;
            guard
                .execute_batch(
                    "PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000; PRAGMA foreign_keys=ON;",
                )
                .map_err(|error| error.to_string())?;
            Ok(())
        })();
        let _ = std::fs::remove_file(&prepared);
        if remove_staged {
            let _ = std::fs::remove_file(temp);
        }
        result
    }

    /// Consistent online snapshot for a restore drill. `VACUUM INTO` includes
    /// committed WAL content and never exposes a half-written database.
    pub fn backup_to(&self, path: &Path) -> Result<u64, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let _ = std::fs::remove_file(path);
        let target = path.to_string_lossy().to_string();
        let conn = self.conn.lock().unwrap();
        conn.execute("VACUUM INTO ?1", params![target])
            .map_err(|error| format!("backup failed: {error}"))?;
        drop(conn);
        std::fs::metadata(path)
            .map(|meta| meta.len())
            .map_err(|error| error.to_string())
    }
}
