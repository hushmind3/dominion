//! Host-side route selection only. Pi owns provider protocol, streaming and context.
use super::{ProviderRef, TurnRequest};
use crate::state::AppState;
use serde_json::Value;
#[path = "provider/routing.rs"]
mod routing;
pub(crate) use routing::select_provider;
