use super::*;

fn temp_store() -> (Store, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("dominion-db-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Store::open(&dir.join("dominion.sqlite")).unwrap();
    (store, dir)
}

#[test]
fn source_archive_keeps_exact_message_and_integrity_after_transcript_clear() {
    let (store, dir) = temp_store();
    let saved = store.write_message(&json!({
        "id":"source-user-1", "session_id":"s1", "role":"user",
        "content":"원문 그대로 보존", "metadata":{"attachments":[{"id":"file-1"}]}
    })).unwrap();
    assert_eq!(store.archived_message_count(), 1);
    assert_eq!(store.source_message("source-user-1").unwrap(), saved);
    store.clear_messages("s1");
    assert!(store.messages("s1").is_empty());
    let restored_source = store.source_message("source-user-1").unwrap();
    assert_eq!(restored_source["content"], "원문 그대로 보존");
    assert_eq!(restored_source["metadata"]["attachments"][0]["id"], "file-1");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn source_archive_migration_backfills_legacy_messages_once() {
    let (store, dir) = temp_store();
    store.conn.lock().unwrap().execute(
        "INSERT INTO messages(id,session_id,role,content,metadata) VALUES('legacy-1','s1','user','before migration','{}')", [],
    ).unwrap();
    store.conn.lock().unwrap().execute(
        "DELETE FROM adaptation_schema WHERE version=2", [],
    ).unwrap();
    drop(store);
    let path = dir.join("dominion.sqlite");
    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.source_message("legacy-1").unwrap()["content"], "before migration");
    assert_eq!(reopened.archived_message_count(), 1);
    drop(reopened);
    let reopened_again = Store::open(&path).unwrap();
    assert_eq!(reopened_again.archived_message_count(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn attachment_blob_digest_detects_corrupt_database_bytes() {
    let (store, dir) = temp_store();
    let bytes = b"exact file bytes";
    let digest = format!("{:x}", Sha256::digest(bytes));
    store.put_attachment_source(&json!({
        "id":"file-source", "name":"source.txt", "size":bytes.len(),
        "sourceSha256":format!("sha256:{digest}")
    }), bytes).unwrap();
    assert_eq!(store.attachment_source("file-source").unwrap(), bytes);
    store.conn.lock().unwrap().execute(
        "UPDATE attachment_blobs SET bytes=?1 WHERE id='file-source'", [b"tampered file!!"],
    ).unwrap();
    assert!(store.attachment_source("file-source").is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn schema_version_is_stamped_and_newer_database_is_refused() {
    let (store, dir) = temp_store();
    let path = dir.join("dominion.sqlite");
    let version: i64 = store.conn.lock().unwrap()
        .query_row("PRAGMA user_version", [], |row| row.get(0)).unwrap();
    assert_eq!(version, 1);
    store.conn.lock().unwrap()
        .pragma_update(None, "user_version", 99).unwrap();
    drop(store);
    assert!(Store::open(&path).is_err());
    let _ = std::fs::remove_dir_all(dir);
}
