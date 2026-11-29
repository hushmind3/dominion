    use super::*;
    use crate::{config::Config, db::Store, vault::Vault};

    #[test]
    fn terminal_execution_cannot_be_revived_by_kernel_checkpoint() {
        let dir = std::env::temp_dir().join(format!("dominion-kernel-cas-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = Config {
            port: 0, data_dir: dir.clone(), web_dir: dir.join("web"), workspace: dir.clone(),
        };
        let state = AppState::new(
            config.clone(), Store::open(&config.db_path()).unwrap(),
            Vault::open(&config.key_path()),
        );
        state.store.put("execution", &json!({
            "id":"terminal", "sessionId":"checkpoint-session", "status":"cancelled",
            "evidence":{"receipt":"must-survive"},
        }));
        let snapshot = dominion_core::hosted::Snapshot::new("terminal", "test intent", 1).unwrap();
        let journal = ChatKernelJournal {
            state:&state, execution_id:"terminal", session_id:"checkpoint-session",
            generation:state.cancellation_generation("checkpoint-session"),
        };
        let result = dominion_core::hosted::Journal::save(&journal, &snapshot);
        assert!(result.unwrap_err().contains("종료"));
        let saved = state.store.get("execution", "terminal").unwrap();
        assert_eq!(saved["status"],"cancelled");
        assert_eq!(saved["evidence"]["receipt"],"must-survive");
        drop(state);
        let _ = std::fs::remove_dir_all(dir);
    }
