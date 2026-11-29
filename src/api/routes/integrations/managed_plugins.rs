//! managed_plugins routes are a replaceable product integration adapter.
use crate::api::{plugins,extensions};
use crate::state::AppState;
use axum::{routing::{get,post},Router};

pub(super) fn router()->Router<AppState>{
 Router::new()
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
}
