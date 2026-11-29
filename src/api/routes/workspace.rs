use super::super::{compat, dev, experience, improvements, memory, settings, system};
use crate::state::AppState;
use axum::{
    routing::{get, post},
    Router,
};

pub(super) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/health", get(system::health))
        .route("/api/status", get(system::status))
        .route(
            "/api/settings/assistant",
            get(settings::assistant_settings).post(settings::save_assistant_settings),
        )
        .route(
            "/api/settings/system-prompt/preview",
            get(settings::system_prompt_preview),
        )
        .route(
            "/api/settings/system-prompt/override",
            post(settings::save_system_prompt_override),
        )
        .route("/api/settings/harness-prompts",get(settings::harness_prompts).post(settings::save_harness_prompt))
        .route(
            "/api/settings/owner-profile",
            get(settings::owner_profile).post(settings::save_owner_profile),
        )
        .route("/api/events", get(system::events))
        .route("/api/model-usage", get(system::model_usage))
        .route("/api/run-wakes", get(system::run_wakes))
        .route("/api/system/backup", post(system::create_backup))
        .route("/api/system/backup-keys", get(system::backup_keys))
        .route(
            "/api/system/backup-keys/rotate",
            post(system::rotate_backup_keys),
        )
        .route("/api/system/secret-key", get(system::secret_key))
        .route(
            "/api/system/secret-key/rotate",
            post(system::rotate_secret_key),
        )
        .route("/api/system/backups", get(system::list_backups))
        .route(
            "/api/system/maintenance",
            get(system::maintenance_status).post(system::maintenance),
        )
        .route("/api/system/restore", post(system::restore_backup))
        .route("/api/audit", get(system::audit_log))
        .route("/api/model-route", get(system::model_route))
        .route("/api/memory/overview", get(memory::memory_overview))
        .route("/api/memory/sources/:id", get(memory::source_message))
        .route("/api/memory/transitions/:id", get(memory::memory_transitions))
        .route("/api/capabilities", get(system::capabilities))
        .route("/api/commands", get(system::commands))
        .route("/api/dev/jobs/:id", get(dev::get_job))
        .route("/api/dev/update", get(dev::update_status).post(dev::update))
        .route("/api/system/pick-folder", post(compat::pick_folder))
        .route("/api/improvements", get(improvements::list))
        .route("/api/experience", get(experience::list))
        .route("/api/transfer", get(experience::transfer))
        .route("/api/improvements/:id/:action", post(improvements::decide))
}
