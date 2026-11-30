//! SQLite schema operations: one independent inherent impl on Store.
use super::*;

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            if path.exists(){std::fs::set_permissions(path,std::fs::Permissions::from_mode(0o600))
                .map_err(|error|rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;}
        }
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA busy_timeout=5000;
             PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS records(
                 kind TEXT NOT NULL,
                 id TEXT NOT NULL,
                 data TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (datetime('now')),
                 updated_at TEXT NOT NULL DEFAULT (datetime('now')),
                 PRIMARY KEY(kind, id)
             );
             CREATE TABLE IF NOT EXISTS messages(
                 id TEXT PRIMARY KEY,
                 session_id TEXT NOT NULL,
                 role TEXT NOT NULL,
                 content TEXT NOT NULL DEFAULT '',
                 reasoning TEXT NOT NULL DEFAULT '',
                 agent_id TEXT,
                 tool_calls TEXT,
                 tool_call_id TEXT,
                 metadata TEXT NOT NULL DEFAULT '{}',
                 created_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id, created_at);
             CREATE TABLE IF NOT EXISTS message_archive(
                 id TEXT PRIMARY KEY,session_id TEXT NOT NULL,role TEXT NOT NULL,
                 payload TEXT NOT NULL,sha256 TEXT NOT NULL,
                 archived_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             CREATE INDEX IF NOT EXISTS idx_message_archive_session
                 ON message_archive(session_id,archived_at);
             CREATE TABLE IF NOT EXISTS attachment_blobs(
                 id TEXT PRIMARY KEY,data BLOB NOT NULL,sha256 TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             CREATE TABLE IF NOT EXISTS memory_transitions(
                 id TEXT PRIMARY KEY,partition_key TEXT NOT NULL,agent_id TEXT NOT NULL,
                 memory_key TEXT NOT NULL,from_memory_id TEXT NOT NULL,to_memory_id TEXT NOT NULL,
                 occurred_at TEXT NOT NULL,transition_kind TEXT NOT NULL,source_message_ids TEXT NOT NULL,
                 evidence_quote TEXT NOT NULL,before_snapshot TEXT NOT NULL,after_snapshot TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_memory_transition_key_time
                 ON memory_transitions(partition_key,agent_id,memory_key,occurred_at);
             CREATE TRIGGER IF NOT EXISTS memory_transitions_no_update BEFORE UPDATE ON memory_transitions BEGIN
                 SELECT RAISE(ABORT,'memory transition ledger is append-only'); END;
             CREATE TRIGGER IF NOT EXISTS memory_transitions_no_delete BEFORE DELETE ON memory_transitions BEGIN
                 SELECT RAISE(ABORT,'memory transition ledger is append-only'); END;
             -- An ordered RoomEvent is committed by the same SQLite INSERT
             -- that creates its source message, including owner and agents.
             CREATE TABLE IF NOT EXISTS room_events(
                 session_id TEXT NOT NULL,
                 seq INTEGER NOT NULL,
                 event_id TEXT NOT NULL UNIQUE,
                 author TEXT NOT NULL,
                 reply_to TEXT,
                 origin_run TEXT,
                 kind TEXT NOT NULL,
                 PRIMARY KEY(session_id,seq)
             );
             CREATE TRIGGER IF NOT EXISTS room_events_message_commit
             AFTER INSERT ON messages WHEN NEW.session_id LIKE 'room:%'
             BEGIN
                 INSERT INTO room_events(session_id,seq,event_id,author,reply_to,origin_run,kind)
                 VALUES(
                     NEW.session_id,
                     (SELECT COALESCE(MAX(seq),0)+1 FROM room_events
                      WHERE session_id=NEW.session_id),
                     NEW.id,COALESCE(NULLIF(NEW.agent_id,''),'owner'),
                     json_extract(NEW.metadata,'$.replyToMessageId'),
                     COALESCE(json_extract(NEW.metadata,'$.executionId'),
                              json_extract(NEW.metadata,'$.jobId')),
                     CASE WHEN NEW.role='user' THEN 'owner_message'
                          WHEN NEW.role='assistant' THEN 'agent_message'
                          ELSE 'message' END
                 );
             END;
             CREATE TABLE IF NOT EXISTS audit(
                 id TEXT PRIMARY KEY,
                 event TEXT NOT NULL,
                 detail TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             CREATE TABLE IF NOT EXISTS secrets(
                 name TEXT PRIMARY KEY,
                 value TEXT NOT NULL,
                 updated_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             CREATE TABLE IF NOT EXISTS event_log(
                 seq INTEGER PRIMARY KEY,
                 data TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             -- The durable sequence cannot be inferred from a process-local
             -- counter, especially after retention or process restart.
             CREATE TABLE IF NOT EXISTS event_clock(
                 id INTEGER PRIMARY KEY CHECK(id=1),
                 last_seq INTEGER NOT NULL CHECK(last_seq>=0)
             );
             CREATE TABLE IF NOT EXISTS adaptation_schema(
                 version INTEGER PRIMARY KEY,
                 applied_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS adaptation_finalizations(
                 attempt_id TEXT NOT NULL,
                 evaluation_revision TEXT NOT NULL,
                 payload_hash TEXT NOT NULL,
                 applied_at TEXT NOT NULL,
                 PRIMARY KEY(attempt_id, evaluation_revision)
             );
             CREATE TABLE IF NOT EXISTS adaptation_updates(
                 observation_id TEXT NOT NULL,
                 projection_version TEXT NOT NULL,
                 PRIMARY KEY(observation_id, projection_version)
             );
             CREATE INDEX IF NOT EXISTS idx_records_kind_updated
                 ON records(kind, updated_at DESC);
             -- Only current work is scanned by workers; historical job JSON
             -- cannot grow the polling cost.
             CREATE INDEX IF NOT EXISTS idx_job_active_status
                 ON records(kind, json_extract(data,'$.status'), json_extract(data,'$.queuedAt'))
                 WHERE kind='job';
             CREATE INDEX IF NOT EXISTS idx_learning_job_history
                 ON records(updated_at DESC,id DESC)
                 WHERE kind='job' AND json_extract(data,'$.kind')='learn';
             CREATE INDEX IF NOT EXISTS idx_learning_job_failed
                 ON records(updated_at DESC,id DESC)
                 WHERE kind='job' AND json_extract(data,'$.kind')='learn'
                   AND json_extract(data,'$.status')='failed';
             CREATE INDEX IF NOT EXISTS idx_learning_draft_skill_history
                 ON records(updated_at DESC,id DESC)
                 WHERE kind='skill' AND json_extract(data,'$.source')='learn'
                   AND json_extract(data,'$.enabled')=0
                   AND json_extract(data,'$.status')='draft';
             CREATE INDEX IF NOT EXISTS idx_operation_run
                 ON records(json_extract(data,'$.runId'))
                 WHERE kind='execution_operation';
             CREATE INDEX IF NOT EXISTS idx_operation_session
                 ON records(json_extract(data,'$.sessionId'))
                 WHERE kind='execution_operation';
             -- Startup recovery touches only unresolved effects and running
             -- receipts, not an ever-growing historical operation ledger.
             CREATE INDEX IF NOT EXISTS idx_operation_recovery_unknown
                 ON records(kind,json_extract(data,'$.sessionId'),json_extract(data,'$.runId'))
                 WHERE kind='execution_operation'
                   AND json_extract(data,'$.outcomeUnknown')=1;
             CREATE INDEX IF NOT EXISTS idx_operation_recovery_running
                 ON records(kind,json_extract(data,'$.status'))
                 WHERE kind='execution_operation'
                   AND json_extract(data,'$.status')='running';
             -- Owner dashboards must not deserialize all historical jobs
             -- every time they show the latest few runs.
             CREATE INDEX IF NOT EXISTS idx_native_panel_job_history
               ON records(json_extract(data,'$.queuedAt') DESC,id DESC)
               WHERE kind='job' AND json_extract(data,'$.kind')='prompt'
                 AND json_extract(data,'$.input.clientSurface')='native_agent_panel'
                 AND COALESCE(json_extract(data,'$.input.harnessCompat'),0)<>1;
             CREATE INDEX IF NOT EXISTS idx_sdk_compat_job_history
               ON records(updated_at DESC,id DESC)
               WHERE kind='job' AND json_extract(data,'$.kind')='prompt'
                 AND json_extract(data,'$.input.clientSurface')='native_agent_panel'
                 AND json_extract(data,'$.input.harnessCompat')=1;
             CREATE INDEX IF NOT EXISTS idx_sdk_archive_history
               ON records(updated_at DESC,id DESC) WHERE kind='sdk_run';
             CREATE INDEX IF NOT EXISTS idx_team_job_history
               ON records(json_extract(data,'$.queuedAt') DESC,id DESC)
               WHERE kind='job' AND json_extract(data,'$.kind')='team';
             CREATE INDEX IF NOT EXISTS idx_remote_task_history
               ON records(json_extract(data,'$.queuedAt') DESC,id DESC)
               WHERE kind='remote_task';
             CREATE INDEX IF NOT EXISTS idx_unresolved_approvals
               ON records(json_extract(data,'$.status'),updated_at DESC)
               WHERE kind='approval'
                 AND json_extract(data,'$.status') IN ('pending','interrupted');
             CREATE INDEX IF NOT EXISTS idx_approval_reuse_lineage
               ON records(json_extract(data,'$.sessionId'),json_extract(data,'$.taskId'),
                   json_extract(data,'$.taskRevision'),json_extract(data,'$.operationKey'),
                   json_extract(data,'$.tool'),json_extract(data,'$.argsDigest'),updated_at DESC,id DESC)
               WHERE kind='approval' AND json_extract(data,'$.status')='approved'
                 AND json_type(data,'$.orphaned')='true'
                 AND json_type(data,'$.consumed') IS NOT 'true';
             CREATE INDEX IF NOT EXISTS idx_native_approval_pending_run
                 ON records(json_extract(data,'$.runId'),json_extract(data,'$.sessionId'))
                 WHERE kind='approval' AND json_extract(data,'$.status')='pending';
             CREATE INDEX IF NOT EXISTS idx_execution_task
                 ON records(json_extract(data,'$.taskId'))
                 WHERE kind='execution';
             -- Indexed execution timeline and live-only operator views.
             CREATE INDEX IF NOT EXISTS idx_execution_page
                 ON records(COALESCE(json_extract(data,'$.startedAt'),created_at) DESC,
                     updated_at DESC,id DESC)
                 WHERE kind='execution';
             CREATE INDEX IF NOT EXISTS idx_execution_active_status
                 ON records(json_extract(data,'$.status'),updated_at DESC,id DESC)
                 WHERE kind='execution';
             CREATE INDEX IF NOT EXISTS idx_execution_session_running
                 ON records(json_extract(data,'$.sessionId'))
                 WHERE kind='execution' AND json_extract(data,'$.status')='running';
             CREATE INDEX IF NOT EXISTS idx_task_episode_page
                 ON records(json_extract(data,'$.createdAt') DESC,id DESC)
                 WHERE kind='task_episode';
             CREATE INDEX IF NOT EXISTS idx_native_job_route_completed
                 ON records(json_extract(data,'$.nativeRoute.binding'))
                 WHERE kind='job' AND json_extract(data,'$.status')='completed';
             -- Indexed executable policy lookup, not full history/stat scans.
             CREATE INDEX IF NOT EXISTS idx_algorithm_kind_lookup
                 ON records(json_extract(data,'$.kind'),id)
                 WHERE kind='algorithm';
             -- Memory recall starts from the active conversation's scope.
             -- Keep partition and agent candidates indexed so each prompt
             -- does not deserialize the owner's entire memory history.
             CREATE INDEX IF NOT EXISTS idx_memory_partition_scope
                 ON records(json_extract(data,'$.partitionKey'),json_extract(data,'$.scope'))
                 WHERE kind='memory';
             CREATE INDEX IF NOT EXISTS idx_memory_agent_scope
                 ON records(json_extract(data,'$.agentId'),json_extract(data,'$.scope'))
                 WHERE kind='memory';
             CREATE INDEX IF NOT EXISTS idx_remote_active_lease
                 ON records(json_extract(data,'$.leaseExpiresAtMs'))
                 WHERE kind='remote_task'
                   AND json_extract(data,'$.status')='running';
             -- Room status polls must use the owner room/session, not load all
             -- task, execution, approval and operation history into memory.
             CREATE INDEX IF NOT EXISTS idx_room_status_jobs
                 ON records(json_extract(data,'$.input.roomId'),updated_at DESC)
                 WHERE kind='job' AND json_extract(data,'$.kind')='room';
             CREATE INDEX IF NOT EXISTS idx_room_status_jobs_queued
                 ON records(json_extract(data,'$.input.roomId'),json_extract(data,'$.queuedAt') DESC,id DESC)
                 WHERE kind='job' AND json_extract(data,'$.kind')='room';
             CREATE INDEX IF NOT EXISTS idx_room_queued_jobs
                 ON records(json_extract(data,'$.input.roomId'))
                 WHERE kind='job' AND json_extract(data,'$.kind')='room'
                   AND json_extract(data,'$.status')='queued';
             CREATE INDEX IF NOT EXISTS idx_room_running_jobs
                 ON records(json_extract(data,'$.input.roomId'),json_extract(data,'$.queuedAt') DESC,id DESC)
                 WHERE kind='job' AND json_extract(data,'$.kind')='room'
                   AND json_extract(data,'$.status')='running';
             CREATE INDEX IF NOT EXISTS idx_room_status_learning
                 ON records(json_extract(data,'$.input.sessionId'),updated_at DESC)
                 WHERE kind='job' AND json_extract(data,'$.kind')='learn';
             CREATE INDEX IF NOT EXISTS idx_room_status_executions
                 ON records(json_extract(data,'$.sessionId'),updated_at DESC)
                 WHERE kind='execution';
             CREATE INDEX IF NOT EXISTS idx_room_status_approvals
                 ON records(json_extract(data,'$.sessionId'),updated_at DESC)
                 WHERE kind='approval';",
        )?;
        // Older databases predate reasoning/tool columns.
        for (column, decl) in [
            ("reasoning", "TEXT NOT NULL DEFAULT ''"),
            ("agent_id", "TEXT"),
            ("tool_calls", "TEXT"),
            ("tool_call_id", "TEXT"),
            ("metadata", "TEXT NOT NULL DEFAULT '{}'"),
        ] {
            let _ = conn.execute(
                &format!("ALTER TABLE messages ADD COLUMN {column} {decl}"),
                [],
            );
        }
        // Backfill pre-trigger transcripts once. The new trigger covers every
        // later writer without a process-local room counter.
        conn.execute_batch(
            "INSERT OR IGNORE INTO room_events(
                 session_id,seq,event_id,author,reply_to,origin_run,kind)
             SELECT session_id,
                    ROW_NUMBER() OVER (PARTITION BY session_id ORDER BY rowid),
                    id,COALESCE(NULLIF(agent_id,''),'owner'),
                    json_extract(metadata,'$.replyToMessageId'),
                    COALESCE(json_extract(metadata,'$.executionId'),
                             json_extract(metadata,'$.jobId')),
                    CASE WHEN role='user' THEN 'owner_message'
                         WHEN role='assistant' THEN 'agent_message'
                         ELSE 'message' END
             FROM messages WHERE session_id LIKE 'room:%';"
        )?;
        conn.execute(
            "INSERT OR IGNORE INTO adaptation_schema(version, applied_at) VALUES(1, datetime('now'))",
            [],
        )?;
        let store=Self {
            conn: Arc::new(Mutex::new(conn)),
            path: path.to_path_buf(),
            cache_identity: uuid::Uuid::new_v4(),
        };
        store.backfill_message_archive()?;
        Ok(store)
    }
}
