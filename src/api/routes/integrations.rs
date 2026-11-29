//! HTTP routes for integrations. Handler behavior is unchanged.
use crate::api::{browser, channels, compat, extensions, extension_registry, extension_process, extension_requests, gateways, plugins, plugin_catalog, plugin_host};
use crate::state::AppState;
use axum::{
    routing::{get, post},
    Router,
};

pub(super) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/tools", get(extensions::list_tools))
        .route("/api/extensions/apps", get(extension_registry::list).post(extension_registry::register))
        .route("/api/extensions/apps/:id", get(extension_registry::one).delete(extension_registry::remove))
        .route("/api/extensions/apps/:id/state", post(extension_registry::set_state))
        .route("/api/extensions/apps/:id/grant", get(extension_registry::grant_status).post(extension_registry::issue_grant).delete(extension_registry::revoke_grant))
        .route("/api/extensions/apps/:id/history", get(extension_registry::history))
        .route("/api/extensions/apps/:id/requests", get(extension_requests::list).post(extension_requests::submit))
        .route("/api/extensions/apps/:id/requests/:request", get(extension_requests::read))
        .route("/api/extensions/apps/:id/requests/:request/review", post(extension_requests::review))
        .route("/api/extensions/apps/:id/requests/:request/publish", post(extension_requests::publish))
        .route("/api/extensions/apps/:id/requests/:request/artifacts", post(extension_requests::share_artifact))
        .route("/api/extensions/apps/:id/requests/:request/artifacts/:artifact", get(extension_requests::artifact))
        .route("/api/extensions/apps/:id/package", get(extension_process::status).post(extension_process::install).delete(extension_process::uninstall))
        .route("/api/extensions/apps/:id/process/start", post(extension_process::start))
        .route("/api/extensions/apps/:id/process/stop", post(extension_process::stop))
        .route("/api/extensions/apps/:id/runs", post(extension_registry::scoped_start))
        .route("/api/extensions/apps/:id/runs/:run", get(extension_registry::scoped_one))
        .route("/api/extensions/releases", get(extension_process::releases))
        .route("/api/browser/status", get(browser::status))
        .route("/api/browser/screenshot", get(browser::screenshot))
        .route("/api/browser/action", post(browser::action))
        .route("/api/gateways/freellmapi", get(gateways::freellmapi))
        .route("/api/skills/:id/export", get(extensions::export_skill))
        .route("/api/mcp/runtime", get(extensions::mcp_runtime))
        .route("/api/mcp/presets", get(extensions::mcp_presets))
        .route("/api/mcp/catalog", get(extensions::mcp_catalog))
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
        .route("/api/plugins/search", get(extensions::plugin_search))
        .route("/api/plugins/market", get(plugins::market::search))
        .route("/api/plugins/market/details", get(plugins::market::details))
        .route("/api/plugins/market/install", post(plugins::market::install))
        .route("/api/plugins/market/update", post(plugins::market::update))
        .route("/api/plugins/managed", get(plugins::list).post(plugins::install))
        .route("/api/plugins/package/install", post(plugins::package::install))
        .route("/api/plugins/proposals", get(plugins::agent::list))
        .route("/api/plugins/proposals/:id/approve", post(plugins::agent::approve))
        .route("/api/plugins/proposals/:id/dismiss", post(plugins::agent::dismiss))
        .route("/api/plugins/managed/:id/start", post(plugins::start))
        .route("/api/plugins/managed/:id/stop", post(plugins::stop))
        .route("/api/plugins/managed/:id/logs", get(plugins::logs))
        .route("/api/plugins/managed/:id/update", post(plugins::versions::update))
        .route("/api/plugins/managed/:id/scheduled-update", post(plugins::scheduled::queue).delete(plugins::scheduled::cancel))
        .route("/api/plugins/managed/:id/rollback", post(plugins::versions::rollback))
        .route("/api/plugins/managed/:id/bridge/pull", post(plugins::bridge::pull))
        .route("/api/plugins/managed/:id/configuration", get(plugins::bridge::configuration::read).post(plugins::bridge::configuration::write))
        .route("/api/plugins/managed/:id/tools", get(plugins::bridge::tools::status).post(plugins::bridge::tools::change))
        .route("/api/plugins/managed/:id/tools/discover", get(plugins::bridge::tools::discover))
        .route("/api/plugins/managed/:id/capabilities", get(plugins::bridge::v2::capabilities))
        .route("/api/plugins/managed/:id/connection", get(plugins::bridge::v2::status).post(plugins::bridge::v2::change))
        .route("/api/plugins/managed/:id/auto-chat", get(plugins::bridge::auto_chat::status).post(plugins::bridge::auto_chat::change))
        .route("/api/plugins/managed/:id/bridge/:request", get(plugins::bridge::status))
        .route("/api/plugins/managed/:id/bridge/:request/approve", post(plugins::bridge::approve))
        .route("/api/plugins/managed/:id/bridge/:request/deliver", post(plugins::bridge::deliver))
        .route("/api/plugins/managed/:id", axum::routing::delete(plugins::remove))
        .route("/api/mcp/discover", get(extensions::mcp_discover))
        .route(
            "/api/skills/import-repo",
            post(extensions::import_skill_repo),
        )
        .route("/api/channels/catalog", get(channels::catalog_handler))
        .route("/api/channels", get(channels::list).post(channels::save))
        .route(
            "/api/channels/:id",
            get(channels::one)
                .post(channels::update)
                .delete(channels::remove),
        )
        .route("/api/channels/:id/diagnose", post(channels::diagnose))
        .route(
            "/api/channels/:id/delivery/reviews",
            get(channels::delivery_reviews),
        )
        .route(
            "/api/channels/:id/delivery/:delivery_id/reconcile",
            post(channels::reconcile_delivery),
        )
        .route("/api/webhooks/:id", post(compat::webhook))
}
