pub mod market;
pub mod plugin_catalog;
pub mod plugin_host;
mod response;
#[cfg(test)]
mod tests;
pub mod algorithms;
pub mod translation;
pub mod settings;
pub mod site_vault;
pub mod email;
pub mod assistant;
pub mod improvements;
pub mod executions;
pub mod tasks;
pub mod experience;
pub mod memory;
pub mod browser;
pub mod extensions;
pub mod extension_registry;
pub mod extension_process;
pub mod extension_requests;
pub mod approvals;
pub mod sessions;
pub mod agents;
pub mod sdk;
mod sdk_plugins;
pub mod providers;
pub mod cli_oauth;
pub mod cloud_auth;
pub mod cloud_link;
pub mod benchmark;
pub mod experiments;
pub mod chat;
pub mod jobs;
pub mod remote_workers;
pub mod remote_registry;
pub mod remote_artifacts;
pub mod system;
pub mod attachments;
pub mod channels;
pub mod voice;
pub mod collections;
pub mod compat;
pub mod mobile;
pub mod engine_pair;
pub mod engine_chat;
pub mod paired_sync;
pub mod key_sync;
pub mod relay;
pub mod discovery;
pub mod peer_sync;
pub mod dev;
pub mod gateways;
pub mod models;
pub mod oauth;
pub mod openrouter_auth;
pub mod personas;
pub mod rooms;

use crate::state::AppState;
use axum::{
    extract::{OriginalUri, Request, State},
    http::{header, HeaderName, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{any, get, post},
    Json, Router,
};
use serde_json::json;
use tower_http::{cors::CorsLayer, services::ServeDir};

pub fn router(state: AppState) -> Router {
    let mut router = Router::new()
        // core
        .route("/api/health", get(system::health))
        .route("/api/benchmark/strategies", post(benchmark::seed_strategy))
        .route("/api/benchmark/experiments", post(benchmark::record_experiment))
        .route("/api/benchmark/policies", post(benchmark::register_policy))
        .route(
            "/api/benchmark/policies/experiment",
            post(benchmark::policy_experiment),
        )
        .route(
            "/api/benchmark/policies/state",
            post(benchmark::policy_state),
        )
        .route("/api/benchmark/policy-search", post(benchmark::policy_search))
        .route("/api/benchmark/policy-patches", post(benchmark::register_patch))
        .route(
            "/api/benchmark/policy-patches/experiment",
            post(benchmark::patch_experiment),
        )
        .route("/api/benchmark/identity", get(system::benchmark_identity))
        .route("/api/status", get(system::status))
        .route(
            "/api/settings/assistant",
            get(settings::assistant_settings).post(settings::save_assistant_settings),
        )
        .route(
            "/api/settings/key-sync",
            get(crate::api::key_sync::settings_status).post(crate::api::key_sync::settings_set),
        )
        .route(
            "/api/settings/relay",
            get(crate::api::relay::settings_get).post(crate::api::relay::settings_set),
        )
        .route(
            "/api/settings/site-logins",
            get(site_vault::list).post(site_vault::save),
        )
        .route("/api/settings/site-logins/:id", axum::routing::delete(site_vault::remove))
        .route(
            "/api/settings/email-accounts",
            get(email::list).post(email::save),
        )
        .route("/api/settings/email-accounts/test", post(email::test))
        .route("/api/settings/email-accounts/connect", get(email::connect_status))
        .route("/api/settings/email-accounts/connect/:id/complete", post(email::connect_complete))
        .route("/api/settings/email-accounts/connect/:id/cancel", post(email::connect_cancel))
        .route("/api/settings/email-accounts/:id", axum::routing::delete(email::remove))
        .route("/api/assistant/today", get(assistant::today))
        .route("/api/assistant/events", get(assistant::list_events).post(assistant::save_event))
        .route("/api/assistant/events/:id", axum::routing::delete(assistant::delete_event))
        .route("/api/assistant/feeds", get(assistant::list_feeds).post(assistant::save_feed))
        .route("/api/assistant/feeds/:id", axum::routing::delete(assistant::delete_feed))
        .route("/api/assistant/feeds/:id/sync", post(assistant::sync_feed))
        .route("/api/assistant/automations", get(assistant::list_automations).post(assistant::save_automation))
        .route("/api/assistant/automations/:id", axum::routing::delete(assistant::delete_automation))
        .route("/api/assistant/automations/:id/run", post(assistant::run_automation))
        .route("/api/settings/system-prompt/preview",get(settings::system_prompt_preview))
        .route("/api/settings/system-prompt/override",post(settings::save_system_prompt_override))
        .route("/api/settings/harness-prompts",get(settings::harness_prompts).post(settings::save_harness_prompt))
        .route(
            "/api/settings/owner-profile",
            get(settings::owner_profile).post(settings::save_owner_profile),
        )
        .route("/api/attachments", post(attachments::upload))
        .route("/api/attachments/:id/content", get(attachments::content))
        .route("/api/voice/status", get(voice::status))
        .route(
            "/api/voice/transcribe",
            post(voice::transcribe).layer(axum::extract::DefaultBodyLimit::max(25 * 1024 * 1024)),
        )
        .route("/api/voice/speak", post(voice::speak))
        .route("/api/events", get(system::events))
        .route("/api/model-usage", get(system::model_usage))
        .route("/api/run-wakes", get(system::run_wakes))
        .route("/api/experiment-requests", get(system::experiment_requests))
        .route("/api/algorithms", get(algorithms::list).post(algorithms::register))
        .route("/api/algorithms/evaluate", get(algorithms::evaluate))
        .route("/api/algorithms/evaluations", get(algorithms::evaluations))
        .route("/api/algorithms/generate", post(algorithms::generate))
        .route("/api/algorithms/:id/activate", post(algorithms::activate))
        .route("/api/algorithms/:id/disable", post(algorithms::disable))
        .route("/api/experiment-requests/claim", post(experiments::claim))
        .route(
            "/api/experiment-requests/release-runner",
            post(experiments::release_runner),
        )
        .route("/api/experiment-requests/:id/complete", post(experiments::complete))
        .route("/api/experiment-requests/:id/release", post(experiments::release))
        .route(
            "/api/benchmark/experiment-requests",
            post(experiments::enqueue),
        )
        .route("/api/policies", get(system::policies))
        .route("/api/scheduler-runs", get(system::scheduler_runs))
        .route("/api/policy-searches", get(system::policy_searches))
        .route("/api/policy-patches", get(system::policy_patches))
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
        .route("/api/chat", post(chat::chat))
        // Home-PC engine pairing for dominion-app (docs/TAILSCALE-PLAN.md).
        // Admin routes (approve/devices/code) live only on the loopback admin
        // listener built by engine_pair::admin_router.
        .route("/api/pair/start", post(engine_pair::pair_start))
        .route("/api/pair/status", get(engine_pair::pair_status))
        .route("/api/pair/revoke", post(engine_pair::pair_revoke))
        .route(
            "/v1/chat/completions",
            // Phone image turns carry bounded base64 image data URLs (≤ 8M
            // chars validated in the handler); leave room for message/JSON.
            post(engine_chat::chat_completions)
                .layer(axum::extract::DefaultBodyLimit::max(10 * 1024 * 1024)),
        )
        .route("/v1/identity", get(engine_chat::paired_identity))
        .route("/v1/pc/sync", post(crate::api::paired_sync::sync))
        .route("/v1/pc/memories/sync", post(crate::api::paired_sync::memory_sync))
        .route("/v1/pc/keys/sync", post(crate::api::key_sync::sync))
        .route("/v1/pc/conversations", get(engine_chat::paired_conversations))
        .route(
            "/v1/pc/conversations/:id/messages",
            get(engine_chat::paired_conversation_messages),
        )
        // Cloud-free PC-to-PC linking and sync on the local network.
        .route("/api/peer/pair/start", post(peer_sync::pair_start))
        .route("/api/peer/pair/status", get(peer_sync::pair_status))
        .route("/api/peer/sync", post(peer_sync::sync))
        .route("/api/peer/unlink", post(peer_sync::unlink))
        .route("/api/notebook", post(crate::addons::notebook::api))
        .route("/api/knowledge/skills", post(crate::addons::skill_authoring::api))
        // Pickle-compatible mobile surface (hushmind3/A-4).
        .route("/v1/me", get(mobile::me).patch(mobile::update_me))
        .route("/v1/characters", get(mobile::characters))
        .route("/v1/conversations", get(mobile::conversations))
        .route(
            "/v1/conversations/:id/messages",
            get(mobile::messages).post(mobile::send_message),
        )
        .route("/v1/conversations/:id/calls", post(mobile::start_call))
        .route("/v1/tasks", get(mobile::tasks))
        .route("/v1/schedules", get(mobile::schedules))
        .route("/v1/memories", get(mobile::memories))
        .route("/v1/friends", get(mobile::friends))
        .route("/v1/friends/requests", get(mobile::friend_requests))
        .route("/v1/friends/requests/:id/accept", post(mobile::accept_friend))
        .route("/v1/connections", get(mobile::connections))
        .route("/v1/connections/:id/connect", post(mobile::connect))
        .route("/v1/connections/:id/disconnect", post(mobile::disconnect))
        .route("/v1/explore", get(mobile::explore))
        .route("/v1/vault", get(mobile::vault))
        .route("/v1/credits/transactions", get(mobile::transactions))
        .route("/v1/inbox", get(mobile::notifications))
        .route("/v1/auth/:provider", post(mobile::sign_in))
        .route("/v1/auth/phone/start", post(mobile::start_phone_sign_in))
        .route("/v1/auth/phone/verify", post(mobile::verify_phone_sign_in))
        .route("/api/sdk/plugins",get(sdk_plugins::list).post(sdk_plugins::enroll))
        .route("/api/sdk/plugins/:id/state",post(sdk_plugins::set_state))
        .route("/api/sdk/plugins/:id/rotate",post(sdk_plugins::rotate))
        .route("/api/sdk/plugins/:id/heartbeat",post(sdk_plugins::heartbeat))
        .route("/api/sdk/plugins/:id/runs",post(sdk_plugins::start))
        .route("/api/sdk/plugins/:id/runs/:run_id",get(sdk_plugins::one))
        .route("/api/extensions/releases",get(extension_process::releases))
        .route("/api/extensions/apps",get(extension_registry::list).post(extension_registry::register))
        .route("/api/extensions/apps/:id",get(extension_registry::one).delete(extension_registry::remove))
        .route("/api/extensions/apps/:id/state",post(extension_registry::set_state))
        .route("/api/extensions/apps/:id/grant",get(extension_registry::grant_status).post(extension_registry::issue_grant).delete(extension_registry::revoke_grant))
        .route("/api/extensions/apps/:id/history",get(extension_registry::history))
        .route("/api/extensions/apps/:id/requests",get(extension_requests::list).post(extension_requests::submit))
        .route("/api/extensions/apps/:id/requests/:request",get(extension_requests::read))
        .route("/api/extensions/apps/:id/requests/:request/review",post(extension_requests::review))
        .route("/api/extensions/apps/:id/requests/:request/publish",post(extension_requests::publish))
        .route("/api/extensions/apps/:id/requests/:request/artifacts",post(extension_requests::share_artifact))
        .route("/api/extensions/apps/:id/requests/:request/artifacts/:artifact",get(extension_requests::artifact))
        .route("/api/extensions/apps/:id/package",get(extension_process::status).post(extension_process::install).delete(extension_process::uninstall))
        .route("/api/extensions/apps/:id/process/start",post(extension_process::start))
        .route("/api/extensions/apps/:id/process/stop",post(extension_process::stop))
        .route("/api/extensions/apps/:id/runs",post(extension_registry::scoped_start))
        .route("/api/extensions/apps/:id/runs/:run",get(extension_registry::scoped_one))
        .route("/api/sdk/runs", get(sdk::list).post(sdk::start))
        .route("/api/sdk/runs/source/:kind", get(sdk::by_source))
        .route("/api/sdk/runs/:id", get(sdk::one))
        .route("/api/sdk/runs/:id/resume", post(sdk::resume))
        .route("/api/sdk/runs/:id/approve", post(sdk::approve))
        .route("/api/sdk/runs/:id/reconcile", post(sdk::reconcile))
        .route("/api/sdk/runs/:id/cancel", post(sdk::cancel))
        .route("/api/sdk/runs/:id/steer",post(sdk::steer))
        .route("/api/remote/jobs",get(remote_workers::list).post(remote_workers::create))
        .route("/api/remote/jobs/:id",get(remote_workers::one))
        .route("/api/remote/jobs/:id/review",post(remote_workers::review))
        .route("/api/remote/jobs/:id/cancel",post(remote_workers::cancel))
        .route("/api/remote/jobs/:id/artifact",get(remote_artifacts::get))
        .route("/api/remote/jobs/:id/artifact/upload",post(remote_artifacts::upload))
        .route("/api/remote/jobs/:id/artifact/review",post(remote_artifacts::accept))
        .route("/api/remote/workers",get(remote_registry::list).post(remote_registry::enroll))
        .route("/api/remote/workers/:id/state",post(remote_registry::state))
        .route("/api/remote/workers/:id/rotate",post(remote_registry::rotate))
        .route("/api/remote/claim",post(remote_workers::claim))
        .route("/api/remote/reconcile",post(remote_workers::reconcile))
        .route("/api/remote/jobs/:id/heartbeat",post(remote_workers::heartbeat))
        .route("/api/remote/jobs/:id/finish",post(remote_workers::finish))
        .route("/api/jobs",get(jobs::list).post(jobs::create))
        .route("/api/jobs/:id",get(jobs::one))
        .route("/api/jobs/:id/team-steps",get(jobs::team_steps))
        .route("/api/jobs/:id/cancel",post(jobs::cancel))
        .route("/api/jobs/:id/steer",post(jobs::steer))
        .route("/api/jobs/:id/resume-external",post(jobs::resume_external))
        .route("/api/tasks", get(tasks::list))
        .route("/api/tasks/:id", get(tasks::one))
        .route("/api/tools", get(extensions::list_tools))
        .route("/api/extensions/runtime",
            get(extensions::runtime_extensions).post(extensions::set_runtime_extensions))
        .route("/api/browser/status", get(browser::status))
        .route("/api/browser/screenshot", get(browser::screenshot))
        .route("/api/browser/action", post(browser::action))
        .route("/api/browser/login", get(browser::login_status))
        .route("/api/browser/login/:id/complete", post(browser::login_complete))
        .route("/api/browser/login/:id/cancel", post(browser::login_cancel))
        .route("/api/policy", get(approvals::get_policy).post(approvals::save_policy))
        .route("/api/audit", get(system::audit_log))
        .route("/api/model-route", get(system::model_route))
        .route("/api/memory/overview", get(memory::memory_overview))
        .route("/api/memory/sources/:id", get(memory::source_message))
        .route("/api/memory/transitions/:id", get(memory::memory_transitions))
        .route("/api/translate", post(translation::translate))
        .route("/api/translate/config", get(translation::translate_config))
        .route("/api/upload", post(compat::upload))
        // providers
        .route(
            "/api/providers",
            get(providers::list_providers).post(providers::save_provider),
        )
        .route(
            "/api/providers/:id",
            axum::routing::delete(providers::delete_provider),
        )
        .route("/api/cloud-link/status", get(cloud_link::status))
        .route(
            "/api/cloud-link/session",
            get(cloud_link::get_session)
                .post(cloud_link::set_session)
                .delete(cloud_link::clear_session),
        )
        .route("/api/cloud-link/share", post(cloud_link::share))
        .route("/api/cloud-link/sync", post(cloud_link::sync_now))
        .route("/api/providers/catalog", get(providers::provider_catalog))
        .route("/api/providers/catalog/:id/models", get(providers::public_catalog_models))
        .route("/api/providers/openrouter/free-models", get(providers::public_openrouter_free_catalog))
        .route("/api/providers/openrouter/oauth/start", get(openrouter_auth::start))
        .route("/api/providers/openrouter/oauth/status", get(openrouter_auth::status))
        .route("/api/providers/openrouter/oauth/callback", get(openrouter_auth::callback))
        .route("/api/providers/free-catalog", get(providers::free_catalog))
        .route("/api/providers/free-catalog/refresh", post(providers::free_catalog_refresh))
        .route("/api/providers/cli", get(providers::cli_credentials))
        .route("/api/providers/cli/:source/model", post(providers::set_cli_model))
        .route("/api/providers/cli/:source/login", post(cli_oauth::start))
        .route("/api/providers/cli/:source/login/status", get(cli_oauth::status))
        .route("/api/providers/cli/:source/login/input", post(cli_oauth::input))
        .route("/api/providers/cli/:source/login/cancel", post(cli_oauth::cancel))
        .route("/api/providers/codex/login", get(providers::codex_login_start))
        .route("/api/providers/codex/device", post(providers::codex_device_start))
        .route("/api/providers/codex/login/status", get(providers::codex_login_status))
        .route("/api/providers/cli/import", post(providers::import_cli_credential))
        .route("/api/providers/:id/models", get(providers::provider_models))
        .route("/api/providers/:id/test", post(providers::test_provider))
        .route("/api/providers/:id/probe-tools", post(providers::probe_tools))
        .route("/api/gateways/freellmapi", get(gateways::freellmapi))
        .route("/api/providers/:id/gateway", get(gateways::inspect))
        // agents
        .route("/api/agents", get(agents::list_agents).post(agents::save_agent))
        .route("/api/agents/bulk-model", post(agents::bulk_agent_model))
        .route("/api/personas/import/preview", get(personas::preview))
        .route("/api/personas/import", post(personas::import))
        .route("/api/agents/:id/growth", get(agents::growth))
        .route("/api/synergy", get(agents::synergy))
        .route("/api/agents/:id/avatar", get(personas::avatar))
        .route("/api/agents/:id", axum::routing::delete(agents::delete_agent))
        .route("/api/rooms", get(rooms::list).post(rooms::save))
        .route(
            "/api/rooms/:id",
            get(rooms::one).post(rooms::update).delete(rooms::remove),
        )
        .route(
            "/api/rooms/:id/messages",
            get(rooms::messages).post(rooms::send_message),
        )
        .route("/api/rooms/:id/events", get(rooms::events))
        .route("/api/rooms/:id/state", get(rooms::state))
        .route("/api/rooms/:id/knowledge", get(rooms::knowledge))
        .route("/api/rooms/:id/system-prompt", get(rooms::system_prompt))
        .route("/api/rooms/:id/knowledge/learn", post(rooms::learn))
        .route("/api/rooms/:id/run", post(rooms::run))
        .route("/api/rooms/:id/team-launches", post(rooms::team_launch))
        .route("/api/rooms/:id/team-launches/:launch_id", get(rooms::team_launch_status))
        .route("/api/rooms/:id/reset", post(rooms::reset))
        .route("/api/rooms/:id/stop", post(rooms::stop))
        // sessions
        .route(
            "/api/sessions",
            get(sessions::list_sessions).post(sessions::create_session),
        )
        .route(
            "/api/sessions/:id",
            get(sessions::get_session)
                .delete(sessions::delete_session)
                .post(sessions::rename_session),
        )
        .route("/api/sessions/:id/messages", get(sessions::session_messages))
        .route("/api/sessions/:id/extensions", post(sessions::set_session_extensions))
        .route("/api/sessions/:id/usage", get(sessions::session_usage))
        .route("/api/sessions/:id/rename", post(sessions::rename_session))
        .route("/api/sessions/:id/clear", post(sessions::clear_session))
        .route("/api/sessions/:id/fork", post(sessions::fork_session))
        .route("/api/sessions/:id/compact", post(sessions::compact_session))
        .route("/api/sessions/:id/cancel", post(sessions::cancel_session))
        .route("/api/sessions/:id/checkpoint", post(sessions::checkpoint))
        .route("/api/sessions/:id/archive", post(sessions::archive_session))
        .route("/api/sessions/:id/learn", post(sessions::learn))
        .route(
            "/api/executions/:id/operations",
            get(executions::execution_operations),
        )
        .route("/api/skills/:id/export", get(extensions::export_skill))
        // approvals
        .route(
            "/api/approvals",
            get(approvals::list_approvals).post(approvals::resolve_approval),
        )
        // capabilities + commands
        .route("/api/capabilities", get(system::capabilities))
        .route("/api/commands", get(system::commands))
        // compatibility surface
        .route("/api/market/ai-trends", get(market::ai_trends))
        .route("/api/market/manifests", get(market::manifests))
        .route("/api/market/install", post(market::install))
        .route("/api/plugins/catalog", get(plugin_catalog::catalog))
        .route("/api/plugins/artwork", get(plugin_catalog::artwork))
        .route("/api/plugins/host", get(plugin_host::status))
        .route("/api/plugins/host/start", post(plugin_host::start))
        .route("/api/plugins/host/stop", post(plugin_host::stop))
        .route("/api/plugins/host/plugins", get(plugin_host::plugins))
        .route("/api/plugins/host/action", post(plugin_host::action))
        .route("/api/plugins/host/plugin/:id", get(plugin_host::inspect))
        .route("/api/plugins/host/plugin/:id/config", get(plugin_host::read_configuration).post(plugin_host::configuration))
        .route("/api/plugins/install", post(plugin_host::install))
        .route("/api/plugins/operations", get(plugin_host::operations))
        .route("/api/plugins/operations/:id", get(plugin_host::operation))
        .route("/api/mcp/presets", get(extensions::mcp_presets))
        .route("/api/mcp/catalog", get(extensions::mcp_catalog))
        .route("/api/mcp/discover", get(extensions::mcp_discover))
        .route("/api/skill-catalog", get(extensions::skill_catalog))
        .route("/api/skill-catalog/meta", get(extensions::skill_catalog_meta))
        .route("/api/skill-catalog/import", post(extensions::import_skill))
        .route("/api/skills/import-repo", post(extensions::import_skill_repo))
        .route("/api/model-library/catalog", get(models::catalog))
        .route("/api/model-library/details", get(models::details))
        .route("/api/model-library/installed", get(models::installed))
        .route("/api/model-library/installed/:id", axum::routing::delete(models::remove_installed))
        .route("/api/model-library/pick-file", post(compat::pick_model))
        .route("/api/model-library/jobs", get(models::jobs))
        .route("/api/model-library/runtime", get(models::runtime))
        .route("/api/model-library/runtime/load", post(models::load))
        .route("/api/model-library/runtime/unload", post(models::unload))
        .route("/api/model-library/runtime/install", post(models::install_runtime))
        .route("/api/model-library/runtimes", get(models::runtimes))
        .route("/api/model-library/download", post(models::download))
        .route("/api/model-library/import", post(models::import))
        .route(
            "/api/model-library/jobs/:id/:action",
            post(models::job_action),
        )
        .route("/api/dev/jobs/:id", get(dev::get_job))
        .route("/api/dev/update", get(dev::update_status).post(dev::update))
        .route("/api/app-update", get(dev::app_update))
        // DOMINION Cloud desktop sign-in: browser OAuth, loopback state and PKCE.
        .route("/api/cloud-auth/google/start", post(cloud_auth::start))
        .route("/api/cloud-auth/google/status", get(cloud_auth::status))
        .route("/api/cloud-auth/google/ack", post(cloud_auth::acknowledge))
        .route("/api/cloud-auth/google/callback", get(cloud_auth::callback))
        .route("/api/oauth/providers", get(oauth::providers))
        .route("/api/oauth/connections", get(channels::connections))
        .route("/api/oauth/providers/:id", post(oauth::save))
        .route("/api/oauth/:id/start", get(oauth::start))
        .route("/api/oauth/:id/open", post(oauth::open))
        .route("/api/oauth/:id/callback", get(oauth::callback))
        .route("/api/oauth/:id", axum::routing::delete(oauth::disconnect))
        .route("/api/system/pick-folder", post(compat::pick_folder))
        .route("/api/channels/catalog", get(channels::catalog_handler))
        .route("/api/channels", get(channels::list).post(channels::save))
        .route(
            "/api/channels/:id",
            get(channels::one)
                .post(channels::update)
                .delete(channels::remove),
        )
        .route("/api/channels/:id/diagnose", post(channels::diagnose))
        .route("/api/executions", get(executions::list))
        .route("/api/executions/active", get(executions::active_executions))
        .route("/api/improvements", get(improvements::list))
        .route("/api/experience", get(experience::list))
        .route("/api/transfer", get(experience::transfer))
        .route("/api/improvements/:id/:action", post(improvements::decide))
        .route("/api/executions/:id", get(executions::one))
        .route("/api/executions/:id/events", get(executions::run_events))
        .route("/api/executions/:id/decisions",get(executions::decisions))
        .route("/api/executions/:id/budget/reconcile",post(executions::reconcile_budget))
        .route("/api/executions/:id/cancel", post(executions::cancel))
        .route("/api/webhooks/:id", post(compat::webhook));

    for kind in collections::COLLECTIONS {
        router = router
            .route(
                &format!("/api/{kind}"),
                get(collections::list).post(collections::save),
            )
            .route(
                &format!("/api/{kind}/:id"),
                get(collections::one)
                    .delete(collections::remove)
                    .post(collections::save),
            )
            .route(
                &format!("/api/{kind}/:id/:action"),
                post(collections::action),
            );
    }

    let uses_disk_web = state.config.web_dir.join("index.html").is_file();
    let static_files =
        ServeDir::new(state.config.web_dir.clone()).append_index_html_on_directories(true);

    let port = state.config.port;
    let origins = vec![
        format!("http://127.0.0.1:{port}")
            .parse::<HeaderValue>()
            .expect("origin"),
        format!("http://localhost:{port}")
            .parse::<HeaderValue>()
            .expect("origin"),
    ];
    let cors = CorsLayer::new()
        .allow_origin(origins)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::CONTENT_TYPE,
            header::AUTHORIZATION,
            HeaderName::from_static("x-dominion-token"),
        ]);

    let router = router.route("/api/*rest", any(api_not_found));
    let router = if uses_disk_web {
        router.fallback_service(static_files)
    } else {
        router.fallback(embedded_web)
    };
    router
        .layer(middleware::from_fn(no_stale_ui))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            maintenance_guard,
        ))
        .layer(middleware::from_fn_with_state(state.clone(), guard_writes))
        .layer(cors)
        .layer(middleware::from_fn_with_state(state.clone(), guard_owner_host))
        .layer(axum::extract::DefaultBodyLimit::max(12 * 1024 * 1024))
        .with_state(state)
}

async fn embedded_web(OriginalUri(uri): OriginalUri) -> Response {
    if !crate::web_assets::available() {
        return (StatusCode::NOT_FOUND, "web client is not embedded in this build").into_response();
    }
    match crate::web_assets::lookup(uri.path()) {
        Some((bytes, mime)) => (
            [
                (header::CONTENT_TYPE, mime),
                (header::CACHE_CONTROL, "no-store"),
            ],
            bytes,
        ).into_response(),
        None => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

async fn api_not_found(OriginalUri(uri): OriginalUri) -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(json!({
            "error": format!("Rust 백엔드에 없는 API 경로입니다: {}", uri.path()),
            "ported": false,
        })),
    )
        .into_response()
}

/// HTML is served without a long-lived cache so a rebuilt UI is picked up
/// immediately instead of showing an old bundle after a restart.
async fn no_stale_ui(request: Request, next: Next) -> Response {
    // Engine/mobile routes own their Cache-Control (pairing and completion
    // responses are `no-store`); everything else is uncached UI/API HTML.
    let engine_route = is_engine_public_path(request.uri().path());
    let mut response = next.run(request).await;
    if !engine_route {
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    }
    response
}

/// While maintenance mode is on, only reads and `/api/system/*` mutations are
/// allowed. Restore cannot race with normal writes.
async fn maintenance_guard(State(state): State<AppState>, request: Request, next: Next) -> Response {
    // A failed rollback or a crash during restore leaves a durable marker.
    // Do not serve potentially mismatched database/key state until restart
    // recovery has settled that marker before Store and Vault are opened.
    if request.uri().path().starts_with("/api/")
        && crate::engine::restore_transaction::pending(&state.config.data_dir)
    {
        return (StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"error":"backup restore recovery pending; restart required"}))
        ).into_response();
    }
    if !state.maintenance_mode() {
        return next.run(request).await;
    }
    if request.method() == Method::GET || request.uri().path().starts_with("/api/system/") {
        return next.run(request).await;
    }
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({
            "error": "유지보수 모드입니다. 복구가 끝난 뒤 다시 시도하세요.",
            "maintenance": true
        })),
    )
        .into_response()
}

/// Worker-only ingress has its own mandatory per-device or legacy secret.
/// It must not require the separate owner admin credential.
fn worker_ingress(path:&str)->bool{
    path=="/api/remote/claim"||(path.starts_with("/api/remote/jobs/")
        &&(path.ends_with("/heartbeat")||path.ends_with("/finish")
            ||path.ends_with("/artifact/upload")))
}
/// Browser DNS rebinding and forwarded Host spoofing must not make owner
/// GET endpoints readable. The listener binds loopback; remote Worker ingress
/// has its own credential, while remote owner control always needs admin auth.
fn is_local_owner_host(host: &str, port: u16) -> bool {
    let normalized=host.to_ascii_lowercase();
    normalized==format!("localhost:{port}")
        || normalized==format!("127.0.0.1:{port}")
}
/// Paths that carry their own credential (or are deliberately minimal) and
/// are reachable through Tailscale Serve with a forwarded ts.net Host.
pub(crate) fn is_engine_public_path(path: &str) -> bool {
    matches!(
        path,
        "/api/health" | "/api/pair/start" | "/api/pair/status" | "/api/pair/revoke"
            | "/v1/chat/completions" | "/v1/identity" | "/v1/pc/sync" | "/v1/pc/memories/sync" | "/v1/pc/keys/sync" | "/v1/pc/conversations"
            | "/api/peer/pair/start" | "/api/peer/pair/status"
            | "/api/peer/sync" | "/api/peer/unlink"
    ) || path.starts_with("/v1/pc/conversations/")
}
/// Pairing/admin namespaces must fall through to the router's 404 on the
/// public listener instead of being rejected as an untrusted Host. Admin
/// routes are simply never registered on the public router.
pub(crate) fn is_engine_untrusted_host_route(path: &str) -> bool {
    is_engine_public_path(path)
        || path.starts_with("/api/pair/")
        || path.starts_with("/api/engine/")
        || path.starts_with("/api/peer/")
}
/// Owner authority is loopback-only. The public listener binds all interfaces
/// for same-Wi-Fi pairing/peer sync, so a remote client could otherwise forge a
/// `Host: 127.0.0.1` header and pass the browser DNS-rebinding check.
fn is_local_owner_peer(address: Option<std::net::SocketAddr>) -> bool {
    match address {
        Some(address) => address.ip().is_loopback(),
        None => cfg!(test),
    }
}
async fn guard_owner_host(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let path=request.uri().path();
    // Remote coordinator endpoints are handled by their dedicated admin token
    // guard; device ingress is authenticated by per-device credentials.
    if path.starts_with("/api/remote/") {
        return next.run(request).await;
    }
    // Paired-phone engine surface: authenticated by pair codes / device
    // bearer tokens inside each handler, never by the owner Host check.
    if is_engine_untrusted_host_route(path) {
        return next.run(request).await;
    }
    let host=request.headers().get(header::HOST)
        .and_then(|value|value.to_str().ok());
    let local=host.is_some_and(|host|is_local_owner_host(host,state.config.port));
    // In-process Router::oneshot unit tests omit the Host header entirely.
    // Network binaries are compiled without cfg(test) and reject that case.
    let internal_test_request=cfg!(test) && host.is_none();
    // The listener binds all interfaces so phones/PCs on the same Wi-Fi can
    // reach the engine/peer routes. Owner routes stay loopback-only: a remote
    // client can forge `Host: 127.0.0.1`, so the peer address must also be local.
    let peer = request
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|info| info.0);
    let peer_local = is_local_owner_peer(peer);
    if (local && peer_local) || internal_test_request {
        return next.run(request).await;
    }
    // Explicitly authenticated reverse-proxied owner control is permitted.
    // Merely choosing a different Host or supplying an Origin cannot grant it.
    let configured=std::env::var("DOMINION_ADMIN_TOKEN").unwrap_or_default();
    let presented=request.headers().get("x-dominion-token")
        .and_then(|value|value.to_str().ok()).unwrap_or("");
    if !configured.trim().is_empty() && presented==configured {
        return next.run(request).await;
    }
    (StatusCode::FORBIDDEN,
        Json(json!({"error":"untrusted Host for local owner API"}))
    ).into_response()
}

/// Rejects cross-origin writes so a random website cannot drive the local
/// computer-control API. Owner-controlled distributed endpoints require an
/// explicit admin secret whenever exposed, regardless of the local default.
async fn guard_writes(State(state): State<AppState>, request: Request, next: Next) -> Response {
    // Engine pairing / paired-phone routes enforce their own code/bearer
    // credentials; unregistered admin routes fall through to 404.
    if is_engine_untrusted_host_route(request.uri().path()) {
        return next.run(request).await;
    }
    let is_worker=worker_ingress(request.uri().path());
    let is_plugin=sdk_plugins::ingress(request.method(),request.uri().path());
    let is_remote_owner=request.uri().path().starts_with("/api/remote/")&&!is_worker;
    let configured=std::env::var("DOMINION_ADMIN_TOKEN").unwrap_or_default();
    if is_remote_owner{
        if configured.trim().is_empty(){
            return (StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error":"Remote coordinator requires DOMINION_ADMIN_TOKEN"}))
            ).into_response();
        }
        let presented=request.headers().get("x-dominion-token")
            .and_then(|v|v.to_str().ok()).unwrap_or("");
        if presented!=configured{
            return (StatusCode::UNAUTHORIZED,
                Json(json!({"error":"remote owner admin token required"}))).into_response();
        }
    }
    let method = request.method().clone();
    if !matches!(method, Method::GET | Method::HEAD | Method::OPTIONS) {
        let port = state.config.port;
        if let Some(origin) = request
            .headers()
            .get(header::ORIGIN)
            .and_then(|value| value.to_str().ok())
        {
            let allowed = origin == format!("http://127.0.0.1:{port}")
                || origin == format!("http://localhost:{port}");
            if !allowed {
                return (
                    StatusCode::FORBIDDEN,
                    Json(json!({ "error": "cross-origin write blocked" })),
                )
                    .into_response();
            }
        }
        if !is_worker&&!is_plugin&&!configured.trim().is_empty(){
                let token=configured;
                let provided = request
                    .headers()
                    .get("x-dominion-token")
                    .and_then(|value| value.to_str().ok())
                    .unwrap_or("");
                if provided != token {
                    return (
                        StatusCode::UNAUTHORIZED,
                        Json(json!({ "error": "admin token required" })),
                    )
                        .into_response();
                }
        }
    }
    next.run(request).await
}

#[cfg(test)]
mod remote_worker_route_tests{
    use super::*;
    #[test]
    fn only_loopback_host_and_exact_listener_port_are_local_owner_authority(){
        assert!(is_local_owner_host("127.0.0.1:4317",4317));
        assert!(is_local_owner_host("LOCALHOST:4317",4317));
        for rejected in ["evil.example:4317","localhost.evil:4317",
            "127.0.0.1:9999","localhost:4318","127.0.0.1",
            "[::1]:4317","127.0.0.1:4317.evil"] {
            assert!(!is_local_owner_host(rejected,4317),"{rejected}");
        }
    }
    #[test]
    fn owner_routes_require_a_loopback_peer_not_only_a_localhost_host_header(){
        assert!(is_local_owner_peer(Some("127.0.0.1:54000".parse().unwrap())));
        assert!(is_local_owner_peer(Some("[::1]:54000".parse().unwrap())));
        assert!(!is_local_owner_peer(Some("192.168.1.50:54000".parse().unwrap())));
        assert!(!is_local_owner_peer(Some("100.64.0.9:54000".parse().unwrap())));
        assert!(is_engine_untrusted_host_route("/api/peer/sync"));
        assert!(is_engine_untrusted_host_route("/api/pair/start"));
        assert!(is_engine_public_path("/api/peer/pair/status"));
        assert!(!is_engine_untrusted_host_route("/api/settings/assistant"));
    }
    #[test]
    fn remote_machine_write_paths_never_bypass_owner_admin_policy(){
        assert!(worker_ingress("/api/remote/claim"));
        assert!(worker_ingress("/api/remote/jobs/remote:123/heartbeat"));
        assert!(worker_ingress("/api/remote/jobs/remote:123/finish"));
        assert!(worker_ingress("/api/remote/jobs/remote:123/artifact/upload"));
        assert!(!worker_ingress("/api/remote/jobs/remote:123/artifact/review"));
        for path in ["/api/remote/workers","/api/remote/workers/a/rotate",
            "/api/remote/workers/a/state","/api/remote/jobs","/api/remote/reconcile",
            "/api/remote/jobs/a/review","/api/remote/jobs/a/cancel"]{
            assert!(!worker_ingress(path),"{path}");
        }
    }
}
