//! Integration API composition. Each adapter owns its own route tree.
//! New families add a module and descriptor, not conditionals in existing handlers.
use crate::state::AppState;
use axum::Router;
mod sdk_apps;
mod services;
mod openclaw;
mod managed_plugins;
mod communications;
mod extension_packages;

pub(super) struct IntegrationAdapter {
 pub id:&'static str,
 pub register:fn()->Router<AppState>,
}
const ADAPTERS:&[IntegrationAdapter]=&[
 IntegrationAdapter{id:"sdk-app",register:sdk_apps::router},
 IntegrationAdapter{id:"services",register:services::router},
 IntegrationAdapter{id:"openclaw",register:openclaw::router},
 IntegrationAdapter{id:"managed-plugins",register:managed_plugins::router},
 IntegrationAdapter{id:"communications",register:communications::router},
 IntegrationAdapter{id:"packages",register:extension_packages::router},
];
pub(super) fn router()->Router<AppState>{
 ADAPTERS.iter().fold(Router::new(),|r,adapter|r.merge((adapter.register)()))
}

#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn integration_adapters_have_unique_ids(){
  let mut ids=std::collections::HashSet::new();
  for adapter in ADAPTERS{assert!(ids.insert(adapter.id));let _routes=(adapter.register)();}
  assert_eq!(ids.len(),6);
 }
}
