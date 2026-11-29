//! services routes are a replaceable product integration adapter.
use crate::api::{browser,extensions,gateways};
use crate::state::AppState;
use axum::{routing::{get,post},Router};

pub(super) fn router()->Router<AppState>{
 Router::new()
        .route("/api/tools", get(extensions::list_tools))
        .route("/api/browser/status", get(browser::status))
        .route("/api/browser/screenshot", get(browser::screenshot))
        .route("/api/browser/action", post(browser::action))
        .route("/api/gateways/freellmapi", get(gateways::freellmapi))
        .route("/api/skills/:id/export", get(extensions::export_skill))
        .route("/api/mcp/runtime", get(extensions::mcp_runtime))
        .route("/api/mcp/presets", get(extensions::mcp_presets))
        .route("/api/mcp/catalog", get(extensions::mcp_catalog))
}
