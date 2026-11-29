use crate::state::AppState;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::process::{Child, Command};

const RUNTIME_PORT: u16 = 4319;
const PROVIDER_ID: &str = "dominion-native";
const MODEL_KIND: &str = "model_job";
const EXTERNAL_KIND: &str = "external_model";
const MAX_LLAMA_ARCHIVE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

struct RemoveDirectoryOnDrop(PathBuf);

impl Drop for RemoveDirectoryOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub static RUNTIME_CHANGE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static DOWNLOAD_COMMIT: Mutex<()> = Mutex::new(());
// Register a model-file owner atomically; per-job download guards cannot
// prevent separate jobs from writing to the same destination.
static DOWNLOAD_START_LOCK: Mutex<()> = Mutex::new(());
static ACTIVE_DOWNLOADS: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();

fn active_downloads() -> &'static Mutex<std::collections::HashSet<String>> {
    ACTIVE_DOWNLOADS.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
}

struct DownloadGuard(String);
impl Drop for DownloadGuard {
    fn drop(&mut self) {
        if let Ok(mut active) = active_downloads().lock() {
            active.remove(&self.0);
        }
    }
}

struct Runtime {
    child: Option<Child>,
    status: String,
    id: String,
    name: String,
    engine: String,
    backend: String,
    model_key: String,
    error: String,
    logs: Vec<String>,
}

fn runtime() -> &'static Mutex<Runtime> {
    static RUNTIME: OnceLock<Mutex<Runtime>> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        Mutex::new(Runtime {
            child: None,
            status: "idle".into(),
            id: String::new(),
            name: String::new(),
            engine: String::new(),
            backend: String::new(),
            model_key: String::new(),
            error: String::new(),
            logs: Vec::new(),
        })
    })
}

#[path = "models/inventory.rs"]
mod inventory;
pub(crate) use inventory::*;
#[path = "models/runtime_setup.rs"]
mod runtime_setup;
pub(crate) use runtime_setup::*;
#[path = "models/local_files.rs"]
mod local_files;
pub(crate) use local_files::*;
#[path = "models/runtime_lifecycle.rs"]
mod runtime_lifecycle;
pub(crate) use runtime_lifecycle::*;
#[path = "models/hf_catalog.rs"]
mod hf_catalog;
pub(crate) use hf_catalog::*;
#[path = "models/downloads.rs"]
mod downloads;
pub(crate) use downloads::*;

#[cfg(test)]
#[path = "models/tests.rs"]
mod tests;
