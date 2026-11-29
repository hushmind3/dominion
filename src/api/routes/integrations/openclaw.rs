//! openclaw routes are a replaceable product integration adapter.
use crate::api::{plugin_catalog,plugin_host};
use crate::state::AppState;
use axum::{routing::{get,post},Router};

pub(super) fn router()->Router<AppState>{
 Router::new()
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
}
