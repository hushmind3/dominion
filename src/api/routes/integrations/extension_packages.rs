//! Revision-bound package manager routes. The host owns authentication and admission.
use crate::{api::extension_packages,state::AppState};
use axum::{routing::{get,post},Router};

pub(super) fn router()->Router<AppState>{
 Router::new()
   .route("/api/extensions/registries",get(extension_packages::sources).post(extension_packages::save_sources))
   .route("/api/extensions/catalog",get(extension_packages::catalog))
   .route("/api/extensions",get(extension_packages::list).post(extension_packages::install))
   .route("/api/extensions/import",post(extension_packages::import_local))
   .route("/api/extensions/:id",axum::routing::delete(extension_packages::remove))
   .route("/api/extensions/:id/enable",post(extension_packages::enable))
   .route("/api/extensions/:id/status",get(extension_packages::diagnose))
   .route("/api/extensions/:id/versions",get(extension_packages::versions))
}
