//! sdk_apps routes are a replaceable product integration adapter.
use crate::api::{extension_registry, extension_process, extension_requests};
use crate::state::AppState;
use axum::{routing::{get,post},Router};

pub(super) fn router()->Router<AppState>{
 Router::new()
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
}
