//! DOMINION-owned memory boundaries, evidence validation and local retrieval.
//! Optional semantic scoring uses the installed local Ollama embedding model;
//! lexical retrieval remains the offline fallback.
use crate::db::Store;
use serde_json::{json, Value};
use std::{collections::{BTreeSet, HashMap, HashSet}, sync::{Mutex, OnceLock}};

/// Upper bound for a single retrieval. Callers that need a narrower prompt
/// apply their own token budget after this candidate stage.
const MAX_RETRIEVAL_CANDIDATES: usize = 128;

#[path = "memory/scope.rs"]
mod scope;
pub(crate) use scope::*;
#[path = "memory/normalization.rs"]
mod normalization;
pub(crate) use normalization::*;
#[path = "memory/retrieval.rs"]
mod retrieval;
pub(crate) use retrieval::*;
#[path = "memory/maintenance.rs"]
mod maintenance;
pub(crate) use maintenance::*;
#[path = "memory/repair.rs"]
mod repair;
pub(crate) use repair::*;
#[path = "memory/context.rs"]
mod context;
pub(crate) use context::*;
#[path = "memory/grounding.rs"]
mod grounding;
pub(crate) use grounding::*;
#[path = "memory/write.rs"]
mod write;
pub(crate) use write::*;
#[cfg(test)]
#[path = "memory/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "memory/memory_algorithm_tests.rs"]
mod memory_algorithm_tests;
#[cfg(test)]
#[path = "memory/per_agent_memory_learning_tests.rs"]
mod per_agent_memory_learning_tests;
#[cfg(test)]
#[path = "memory/regression_memory_visibility_tests.rs"]
mod regression_memory_visibility_tests;
#[cfg(test)]
#[path = "memory/semantic_memory_cache_tests.rs"]
mod semantic_memory_cache_tests;
