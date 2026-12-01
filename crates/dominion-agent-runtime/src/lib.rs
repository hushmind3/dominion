//! Portable DOMINION host authorization and durable run contracts.
//! Pi SDK is the sole executable agent/model loop; this crate cannot issue model generations.
use serde_json::Value;
use serde::{Serialize,Deserialize};

/// Reserved operation-id namespace for verified kernel checks.
pub const KERNEL_VERIFICATION_PREFIX:&str="kernel-verify-";
pub mod run_contract;
pub mod schema;
pub mod contracts;
pub use contracts::*;
pub mod acceptance;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Strategy { #[default] Balanced, VerifyFirst, LowCost }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub schema: Value,
    /// Declared by the host, not the LLM. Only truly read-only operations may parallelize.
    pub read_only: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    pub id: String,
    pub tool: String,
    #[serde(default)] pub arguments: Value,
    #[serde(default)] pub depends_on: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub id: String,
    pub tool: String,
    pub arguments: Value,
    pub success: bool,
    pub result: Value,
    pub step: usize,
}


/// Shared classification for built-in host tools. A name not explicitly
/// known here is effectful by default, including every MCP tool. Only
/// inspection/search/GET/status functions may join a parallel read batch.
pub fn builtin_is_read_only(name:&str)->bool {
    matches!(name,
        "workspace_list" | "workspace_read" | "workspace_read_range" |
        "code_search" | "file_list" | "file_read" |
        "web_search" | "http_fetch" | "memory_search" |
        "skill_search" | "skill_read" | "skill_resource_read" |
        "task_status" | "task_result" | "account_status"
        | "github_work_read" | "google_workspace_read"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_tool_effect_policy_is_consistent_and_fails_closed() {
        for name in [
            "workspace_list","workspace_read","workspace_read_range",
            "code_search","file_list","file_read","web_search","http_fetch",
            "memory_search","skill_search","skill_read","skill_resource_read","task_status","task_result","account_status",
            "github_work_read","google_workspace_read"
        ] {
            assert!(builtin_is_read_only(name),"expected read-only: {name}");
        }
        for name in [
            "workspace_write","workspace_replace","shell_exec","terminal_exec",
            "delegate_task","github_api","github_work_write","google_workspace_write","mcp__server__search",
            "unrecognized_tool",""
        ] {
            assert!(!builtin_is_read_only(name),"unknown/effectful: {name}");
        }
    }

}
