//! Effect receipts for tool calls.
//!
//! A model answer, a tool call, and an external effect are different facts.
//! This module records the intent of a mutating tool *before* it runs, then
//! seals what was observed afterwards. It reuses the existing
//! `execution_operation` record instead of introducing a second execution log.
//!
//! The only strong guarantee here is the one we can actually verify locally:
//! a workspace/file write is re-read and hashed. Everything else is recorded
//! as `applied` (tool claimed success) or `effect_unknown`, never as verified.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const WRITE_VERIFY_LIMIT: u64 = 8 * 1024 * 1024;

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn hash_text(text: &str) -> String {
    hash(text.as_bytes())
}

fn stable_id(parts: &[&str]) -> String {
    crate::engine::memory::stable_id(parts)
}

fn canonical_arguments(value: &Value) -> String {
    // serde_json maps are ordered deterministically in this crate (no
    // preserve_order feature), so equal arguments produce equal digests.
    value.to_string()
}

/// The durable identity of one logical effect. It deliberately excludes the
/// execution id: after a restart or timeout the same session + tool + inputs
/// must resolve to the same effect, so a retry can find the earlier attempt.
pub fn effect_id(session_id: &str, tool: &str, arguments: &Value) -> Option<String> {
    is_effectful(tool, arguments).then(|| {
        format!(
            "effect-{}",
            stable_id(&[session_id, tool, &canonical_arguments(arguments)])
        )
    })
}

pub fn request_digest(tool: &str, arguments: &Value) -> String {
    let material = json!({"tool": tool, "arguments": arguments});
    format!("sha256:{}", hash_text(&canonical_arguments(&material)))
}

fn normalize_path(value: &str) -> String {
    value
        .replace('\\', "/")
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect::<Vec<_>>()
        .join("/")
}

/// A model-neutral resource identity. Different tools that operate on the same
/// underlying object can still be compared through this key.
pub fn resource_key(tool: &str, arguments: &Value) -> Option<String> {
    let path = arguments["path"].as_str();
    match tool {
        "workspace_read" | "workspace_read_range" | "workspace_write"
        | "workspace_replace" | "workspace_replace_range" | "workspace_list" => {
            path.map(|path| format!("workspace:{}", normalize_path(path)))
        }
        "file_read" | "file_write" | "file_list" => {
            path.map(|path| format!("file:{}", normalize_path(path)))
        }
        "github_api" => path.map(|path| format!("github:{}", normalize_path(path))),
        "github_file_read"|"github_file_commit" => {
            Some(format!("github:{}/{}:{}:{}",
                arguments["owner"].as_str().unwrap_or(""),
                arguments["repo"].as_str().unwrap_or(""),
                arguments["branch"].as_str().unwrap_or("default"),
                normalize_path(path.unwrap_or(""))))
        },
        "http_fetch" => arguments["url"].as_str().map(|url| format!("http:{url}")),
        // One external harness owns a separate tool loop and can mutate
        // the entire workspace. It is never a read-only status operation.
        "external_harness_run" => Some("external-harness:workspace".into()),
        "shell_exec" | "terminal_exec" => Some(format!(
            "process:{}",
            arguments["cwd"]
                .as_str()
                .map(normalize_path)
                .unwrap_or_else(|| "default".into())
        )),
        tool if tool.starts_with(dominion_agent_sdk::plugin_protocol::PREFIX) => {
            // Opaque plugin code is never implicitly read-only. Keep the
            // resource identity stable across package updates.
            tool.split("__").nth(1).map(|id|format!("extension:{id}"))
        }
        tool if tool.starts_with("mcp__") => {
            let target = ["key", "id", "path", "resource"]
                .iter()
                .find_map(|key| arguments[*key].as_str())
                .unwrap_or("default");
            // Observations and mutations of one server target must share a
            // key, otherwise a read can never resolve a pending write.
            let server = tool.rsplit_once("__").map(|(server, _)| server).unwrap_or(tool);
            Some(format!("{server}:{}", normalize_path(target)))
        }
        _ => None,
    }
}

/// Reads are observations; writes, shells and non-GET API calls may change the
/// world. A read can still have side effects (locks, billing reservations), so
/// callers must not treat this classification as a safety proof.
pub fn is_effectful(tool: &str, arguments: &Value) -> bool {
    if tool.starts_with(dominion_agent_sdk::plugin_protocol::PREFIX)
        || matches!(tool, "shell_exec" | "terminal_exec" | "external_harness_run") {
        return true;
    }
    if tool == "github_file_read" {return false;}
    if tool == "github_file_commit" {return true;}
    if tool == "github_api" {
        return arguments["method"]
            .as_str()
            .map(|method| !method.eq_ignore_ascii_case("GET"))
            .unwrap_or(true);
    }
    if tool == "http_fetch" {
        return false;
    }
    if tool.starts_with("mcp__"){
        // MCP tool declarations are arbitrary provider-controlled names.
        // Treat an unknown verb as an external effect: "charge", "send",
        // "publish" and many payment/email verbs lack write/update suffixes.
        let name=tool.rsplit("__").next().unwrap_or("").to_ascii_lowercase();
        let change=["write","update","delete","remove","patch","put","post",
            "create","move","rename","edit","commit","push","archive",
            "insert","replace","exec","send","charge","pay","purchase",
            "publish","approve","cancel","submit","transfer","book"];
        if change.iter().any(|word|name.contains(word)){return true;}
        let reads=["read","get","list","search","inspect","query",
            "fetch","describe","status","check","verify"];
        return !reads.iter().any(|verb|name==*verb||
            name.starts_with(&format!("{verb}_")));
    }
    [
        "write", "update", "delete", "remove", "patch", "put", "post", "create", "move",
        "rename", "edit", "commit", "push", "archive", "insert", "replace", "exec",
    ]
    .iter()
    .any(|word| tool.to_ascii_lowercase().contains(word))
}

fn is_read(tool: &str, arguments: &Value) -> bool {
    if tool.starts_with(dominion_agent_sdk::plugin_protocol::PREFIX){return false;}
    if tool == "http_fetch" {
        return true;
    }
    if tool == "github_api" {
        return !is_effectful(tool, arguments);
    }
    if tool.starts_with("mcp__"){
        return !is_effectful(tool,arguments);
    }
    [
        "read", "list", "get", "status", "head", "search", "inspect", "show", "diff",
        "fetch", "verify", "check", "query", "describe",
    ]
    .iter()
    .any(|word| tool.to_ascii_lowercase().contains(word))
}

/// Content-addressed file writes are safe to repeat: the effect id already
/// includes the exact bytes. Shell commands are recorded but not blocked,
/// because their effects cannot be confirmed generically and a false block
/// would permanently strand a common read-only command.
fn replay_is_safe(tool: &str) -> bool {
    matches!(tool, "workspace_write" | "file_write" | "shell_exec" | "terminal_exec")
}

/// Only tools whose target can be observed again are allowed to block a retry.
/// File writes are idempotent; shell effects are opaque; API and MCP mutations
/// expose a resource that an observation can resolve.
fn gated(tool: &str, arguments: &Value) -> bool {
    is_effectful(tool, arguments)
        && (matches!(tool,"github_api"|"github_file_commit")
            || tool.starts_with("mcp__")
            || tool.starts_with(dominion_agent_sdk::plugin_protocol::PREFIX)
            || tool.contains("http_request"))
}

fn operation_version(operation: &Value) -> Option<(String, String)> {
    let version = operation["observedVersion"]
        .as_str()
        .map(str::to_string)
        .or_else(|| {
            operation["fileObservation"]["sha256"]
                .as_str()
                .map(|sha| format!("sha256:{sha}"))
        })
        .or_else(|| {
            operation["result"]["fileObservation"]["sha256"]
                .as_str()
                .map(|sha| format!("sha256:{sha}"))
        })?;
    let id = operation["id"].as_str().unwrap_or("").to_string();
    Some((version, id))
}

fn latest_version(operations: &[Value], resource: &str) -> Option<(String, String, String)> {
    operations.iter().rev().find_map(|operation| {
        if operation["resourceKey"].as_str() != Some(resource) {
            return None;
        }
        let (version, id) = operation_version(operation)?;
        let observed_at = operation["finishedAt"]
            .as_str()
            .or_else(|| operation["startedAt"].as_str())
            .unwrap_or("")
            .to_string();
        Some((version, id, observed_at))
    })
}

/// Builds the pre-execution contract from the session-scoped operation history.
pub fn prepare(
    session_id: &str,
    tool: &str,
    arguments: &Value,
    operations: &[Value],
) -> Value {
    let resource = resource_key(tool, arguments);
    let effect_id = effect_id(session_id, tool, arguments);
    let before = resource
        .as_deref()
        .and_then(|resource| latest_version(operations, resource));
    let before_version = before.as_ref().map(|(version, operation_id, observed_at)| {
        json!({
            "version": version,
            "sourceOperationId": operation_id,
            "observedAt": observed_at,
        })
    });
    json!({
        "effectId": effect_id,
        "resourceKey": resource,
        "requestDigest": request_digest(tool, arguments),
        "beforeVersion": before_version,
        "effectState": "prepared",
        "tool": tool,
        "gated": gated(tool, arguments),
    })
}

/// Returns the earlier attempt that makes an immediate retry unsafe. Only
/// outcomes that were never observed, or attempts still running, block the
/// call; a completed write is content-addressed and can be replayed.
pub fn unresolved(effect: &Value, operations: &[Value]) -> Option<Value> {
    let effect_id = effect["effectId"].as_str()?;
    if effect["gated"].as_bool() != Some(true)
        || replay_is_safe(effect["tool"].as_str().unwrap_or_default())
    {
        return None;
    }
    operations.iter().rev().find_map(|operation| {
        let same_effect=operation["effectId"].as_str()==Some(effect_id);
        // A different payload on the same remote resource is not necessarily
        // a different business effect. Following an ambiguous POST/PATCH/MCP
        // mutation with a changed payload could duplicate a payment or edit.
        // The scope is limited to this session's durable operation history.
        // Only prior effectful calls participate; read observations cannot
        // create a false mutation barrier.
        let same_remote_resource=effect["resourceKey"].as_str().is_some_and(|key|
            operation["resourceKey"].as_str()==Some(key))
            && operation["effectId"].is_string()
            && is_effectful(operation["tool"].as_str().unwrap_or(""),
                &operation["arguments"]);
        if !same_effect && !same_remote_resource {
            return None;
        }
        let state = operation["effectState"].as_str().unwrap_or("");
        matches!(
            state,
            "effect_unknown" | "needs_review" | "started" | "prepared"
        )
        .then(|| operation.clone())
    })
}

fn failure_layer(ok: bool, denied: bool, result: &Value, effectful: bool) -> Option<&'static str> {
    if denied {
        return Some("authority");
    }
    if ok {
        return None;
    }
    let error = result
        .get("error")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_ascii_lowercase();
    if result["outcomeUnknown"].as_bool() == Some(true) {
        return Some("execution");
    }
    if error.contains("timed out")
        || error.contains("timeout")
        || error.contains("interrupted")
        || error.contains("중단")
    {
        return Some("execution");
    }
    if error.contains("permission")
        || error.contains("denied")
        || error.contains("허가")
        || error.contains("거부")
    {
        return Some("authority");
    }
    if error.contains("missing argument")
        || error.contains("invalid")
        || error.contains("schema")
    {
        return Some("tool_arguments");
    }
    if error.contains("conflict")
        || error.contains("stale")
        || error.contains("sha mismatch")
        || error.contains("preflight")
        || error.contains("not found")
        || error.contains("no such file")
        || error.contains("does not exist")
    {
        return Some("state");
    }
    if effectful {
        Some("execution")
    } else {
        Some("tool")
    }
}

async fn read_back(workspace: &Path, tool: &str, arguments: &Value) -> Option<(String, u64)> {
    use tokio::io::AsyncReadExt;
    let path = arguments["path"].as_str()?;
    let path: PathBuf = match tool {
        "workspace_write" | "workspace_replace" | "workspace_replace_range" | "workspace_read" | "workspace_read_range" => {
            crate::engine::tools::resolve_workspace(workspace, path).ok()?
        }
        "file_write" | "file_read" => PathBuf::from(path),
        _ => return None,
    };
    let file = tokio::fs::File::open(&path).await.ok()?;
    let metadata = file.metadata().await.ok()?;
    if !metadata.is_file() || metadata.len() > WRITE_VERIFY_LIMIT {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(WRITE_VERIFY_LIMIT + 1)
        .read_to_end(&mut bytes)
        .await
        .ok()?;
    let len = bytes.len() as u64;
    if len > WRITE_VERIFY_LIMIT || len != metadata.len() {
        return None;
    }
    Some((format!("sha256:{}", hash(&bytes)), len))
}

fn expected_version(tool: &str, arguments: &Value, result: &Value) -> Option<String> {
    if matches!(tool, "workspace_write" | "file_write") {
        return arguments["content"].as_str().map(|content| {
            format!("sha256:{}", hash_text(content))
        });
    }
    if matches!(tool, "workspace_replace" | "workspace_replace_range") && result["written"] == true {
        return result["postSha256"].as_str().map(|digest| format!("sha256:{digest}"));
    }
    None
}

/// Seals the call with the evidence actually available. This is the only place
/// that decides `verified`; a model message never does.
pub async fn seal(
    workspace: &Path,
    tool: &str,
    arguments: &Value,
    result: &Value,
    ok: bool,
    denied: bool,
    blocked: bool,
    effect: &Value,
) -> Value {
    let effectful = is_effectful(tool, arguments);
    let mut observed_version = None;
    let mut verified = false;
    let mut verifier = "none";
    let mut cost_bytes = 0u64;
    let mut effect_state = if blocked {
        "needs_review"
    } else if denied {
        "denied"
    } else if !ok {
        if result["outcomeUnknown"].as_bool() == Some(true) {
            "effect_unknown"
        } else {
            "failed"
        }
    } else if effectful {
        "applied"
    } else {
        "observed"
    };

    if ok && matches!(tool, "workspace_write" | "workspace_replace" | "workspace_replace_range" | "file_write") {
        if let Some(expected) = expected_version(tool, arguments, result) {
            match read_back(workspace, tool, arguments).await {
                Some((actual, len)) => {
                    cost_bytes = len;
                    observed_version = Some(actual.clone());
                    verifier = "sha256_readback";
                    verified = actual == expected;
                    effect_state = if verified { "verified" } else { "effect_unknown" };
                }
                None => {
                    verifier = "sha256_readback_unavailable";
                    effect_state = "applied";
                }
            }
        }
    } else if ok && is_read(tool, arguments) {
        if let Some(content) = result["content"].as_str() {
            observed_version = Some(format!("sha256:{}", hash_text(content)));
            verifier = "sha256_content";
            verified = true;
            effect_state = "observed";
        } else if let Some(observation) = result["fileObservation"]["sha256"].as_str() {
            observed_version = Some(format!("sha256:{observation}"));
            verifier = "tool_observation";
            verified = true;
            effect_state = "observed";
        }
    }

    let mut layer = failure_layer(ok, denied, result, effectful);
    if blocked {
        // The call was stopped before execution because a prior effect was
        // unresolved; the defect is the missing state confirmation.
        layer = Some("state");
    } else if ok && effect_state == "effect_unknown" {
        layer = Some("verification");
    }
    let receipt = json!({
        "effectId": effect["effectId"],
        "tool": tool,
        "requestDigest": effect["requestDigest"],
        "resourceKey": effect["resourceKey"],
        "status": effect_state,
        "verified": verified,
        "verifier": {"kind": verifier, "revision": "effect-v1"},
        "beforeVersion": effect["beforeVersion"],
        "observedVersion": observed_version,
        "observedAt": chrono::Utc::now().to_rfc3339(),
        "cost": {"readBytes": cost_bytes},
        "failureLayer": layer,
        "outcomeUnknown": result["outcomeUnknown"].as_bool() == Some(true),
    });
    json!({
        "effectState": effect_state,
        "observedVersion": observed_version,
        "toolReceipt": receipt,
    })
}

/// A successful observation of the same resource resolves a pending effect to
/// `inspected`. It does not prove the effect was applied or absent; it only
/// removes the blind-retry block and leaves the evidence trail intact.
pub fn mark_inspected(operations: &[Value], resource: &str, inspector_id: &str) -> Vec<Value> {
    operations
        .iter()
        .filter(|operation| {
            operation["id"].as_str() != Some(inspector_id)
                && operation["resourceKey"].as_str() == Some(resource)
                && matches!(
                    operation["effectState"].as_str().unwrap_or(""),
                    "effect_unknown" | "needs_review" | "started" | "prepared"
                )
        })
        .map(|operation| {
            let mut updated = operation.clone();
            updated["effectState"] = json!("inspected");
            if !updated["toolReceipt"].is_object() {
                updated["toolReceipt"] = json!({});
            }
            updated["toolReceipt"]["status"] = json!("inspected");
            updated["toolReceipt"]["inspectedBy"] = json!(inspector_id);
            updated["toolReceipt"]["inspectedAt"] = json!(chrono::Utc::now().to_rfc3339());
            updated
        })
        .collect()
}

/// Aggregate evidence attached to a finalized execution. `unverifiedEffects`
/// is the signal the learning gate uses: a task can succeed while one of its
/// effects is still unknown, and that run must not teach a positive rule.
pub fn summary(operations: &[Value]) -> Value {
    let mut observed = 0u64;
    let mut verified = 0u64;
    let mut applied = 0u64;
    let mut inspected = 0u64;
    let mut unknown = 0u64;
    let mut failed = 0u64;
    let mut denied = 0u64;
    let mut layers = std::collections::BTreeMap::<String, u64>::new();
    for operation in operations {
        match operation["effectState"].as_str().unwrap_or("") {
            "observed" => observed += 1,
            "verified" => verified += 1,
            "applied" => {
                // The tool claimed success, but no independent observation
                // confirmed the external change.
                applied += 1;
                unknown += 1;
            }
            "inspected" => {
                inspected += 1;
                unknown += 1;
            }
            "effect_unknown" | "needs_review" => unknown += 1,
            "started" | "prepared" => unknown += 1,
            "failed" => failed += 1,
            "denied" => denied += 1,
            _ => {}
        }
        if let Some(layer) = operation["toolReceipt"]["failureLayer"].as_str() {
            *layers.entry(layer.to_string()).or_default() += 1;
        }
    }
    json!({
        "observed": observed,
        "verifiedEffects": verified,
        "appliedEffects": applied,
        "inspectedEffects": inspected,
        "unverifiedEffects": unknown,
        "failedEffects": failed,
        "deniedEffects": denied,
        "failureLayers": layers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(id: &str, tool: &str, args: Value, state: &str, effect: &Value) -> Value {
        json!({
            "id": id,
            "tool": tool,
            "arguments": args,
            "effectId": effect["effectId"],
            "resourceKey": effect["resourceKey"],
            "effectState": state,
            "finishedAt": "2026-11-07T00:00:00Z",
        })
    }

    #[test]
    fn external_harness_is_always_effectful_and_has_one_workspace_resource(){
        let a=json!({"harnessId":"pi","prompt":"edit file"});
        let b=json!({"harnessId":"opencode","prompt":"edit file"});
        assert!(is_effectful("external_harness_run",&a));
        assert_eq!(resource_key("external_harness_run",&a),
            resource_key("external_harness_run",&b));
        assert!(effect_id("session-a","external_harness_run",&a).is_some());
    }

    #[test]
    fn effect_identity_survives_a_new_run_and_rejects_new_content() {
        let args = json!({"path":"src/lib.rs","content":"hello"});
        let first = prepare("session-1", "workspace_write", &args, &[]);
        let retry = prepare("session-1", "workspace_write", &args, &[]);
        assert_eq!(first["effectId"], retry["effectId"]);
        let changed = prepare(
            "session-1",
            "workspace_write",
            &json!({"path":"src/lib.rs","content":"hello!"}),
            &[],
        );
        assert_ne!(first["effectId"], changed["effectId"]);
        let other_path = prepare(
            "session-1",
            "workspace_write",
            &json!({"path":"src/other.rs","content":"hello"}),
            &[],
        );
        assert_ne!(first["effectId"], other_path["effectId"]);
    }

    #[test]
    fn resources_are_normalized_across_tool_spellings() {
        assert_eq!(
            resource_key("workspace_write", &json!({"path":"./a/../b.txt"})).as_deref(),
            Some("workspace:a/../b.txt")
        );
        assert_eq!(
            resource_key("workspace_replace_range", &json!({"path":"./src/example.rs"})).as_deref(),
            Some("workspace:src/example.rs")
        );
        assert_eq!(
            resource_key("workspace_read_range", &json!({"path":"./src/example.rs"})).as_deref(),
            Some("workspace:src/example.rs")
        );
        assert_eq!(
            resource_key("github_api", &json!({"path":"/repos/o/r"})).as_deref(),
            Some("github:repos/o/r")
        );
        assert_eq!(
            resource_key("mcp__db__write", &json!({"id":"row-1"})).as_deref(),
            Some("mcp__db:row-1")
        );
        assert_eq!(
            resource_key("mcp__db__read", &json!({"id":"row-1"})).as_deref(),
            Some("mcp__db:row-1")
        );
    }

    #[test]
    fn unknown_effect_blocks_a_non_idempotent_retry() {
        let args = json!({"method":"POST","path":"/charges","body":{"amount":10}});
        let effect = prepare("s", "github_api", &args, &[]);
        let prior = op("op-1", "github_api", args.clone(), "effect_unknown", &effect);
        assert!(unresolved(&effect, &[prior]).is_some());

        let write = json!({"path":"a.txt","content":"x"});
        let write_effect = prepare("s", "workspace_write", &write, &[]);
        let prior = op("op-2", "workspace_write", write, "effect_unknown", &write_effect);
        assert!(
            unresolved(&write_effect, &[prior]).is_none(),
            "identical file bytes are idempotent"
        );
    }

    #[test]
    fn unknown_remote_effect_blocks_changed_payload_on_same_resource(){
        let old=json!({"method":"POST","path":"/charges",
            "body":{"customer":"same","amount":10}});
        let new=json!({"method":"POST","path":"/charges",
            "body":{"customer":"same","amount":12}});
        let first=prepare("same-session","github_api",&old,&[]);
        let second=prepare("same-session","github_api",&new,&[]);
        assert_ne!(first["effectId"],second["effectId"]);
        let unsettled=op("op-old","github_api",old,"effect_unknown",&first);
        assert!(unresolved(&second,&[unsettled.clone()]).is_some(),
            "a changed amount must not circumvent an ambiguous charge");
        let examined=mark_inspected(&[unsettled], "github:charges", "readback");
        assert!(unresolved(&second,&examined).is_none(),
            "a recorded inspection must release the barrier");
        let unrelated=prepare("same-session","github_api",
            &json!({"method":"POST","path":"/unrelated","body":{}}),&[]);
        assert!(unresolved(&unrelated,&[op("old","github_api",
            json!({"method":"POST","path":"/charges"}),
            "effect_unknown",&first)]).is_none(),
            "independent remote resources must remain available");
    }

    #[test]
    fn github_file_commit_is_gated_until_ambiguous_remote_write_is_inspected(){
        let first=json!({"owner":"o","repo":"r","branch":"branch2",
            "path":"src/lib.rs","content":"first","message":"commit one"});
        let second=json!({"owner":"o","repo":"r","branch":"branch2",
            "path":"src/lib.rs","content":"second","message":"commit two"});
        let effect_a=prepare("chat","github_file_commit",&first,&[]);
        let effect_b=prepare("chat","github_file_commit",&second,&[]);
        assert_eq!(effect_a["gated"],true);
        assert_eq!(effect_b["gated"],true);
        let unknown=op("pending","github_file_commit",first,
            "effect_unknown",&effect_a);
        assert!(unresolved(&effect_b,&[unknown]).is_some(),
            "a different file body cannot bypass an unresolved GitHub commit");
    }
    #[test]
    fn unknown_mcp_verbs_are_effectful_unless_explicitly_observational(){
        let args=json!({"customerId":"customer-1","amount":500});
        for tool in [
            "mcp__billing__charge","mcp__mail__send_message",
            "mcp__calendar__book_slot","mcp__admin__approve",
            "mcp__service__get_and_delete","mcp__payment__transfer_money",
            "mcp__unfamiliar__place_order",
        ]{
            assert!(is_effectful(tool,&args),"{tool} could double-execute externally");
            assert!(!is_read(tool,&args));
        }
        for tool in ["mcp__docs__read","mcp__docs__search_query",
            "mcp__docs__list_items","mcp__docs__inspect"]{
            assert!(!is_effectful(tool,&args),"{tool}");
            assert!(is_read(tool,&args));
        }
        let unknown=prepare("chat","mcp__billing__charge",&args,&[]);
        assert_eq!(unknown["gated"],true);
        let prior=op("charge-attempt","mcp__billing__charge",args.clone(),
            "effect_unknown",&unknown);
        assert!(unresolved(&unknown,&[prior]).is_some(),
            "ambiguous charge must not be automatically repeated");
    }

    #[test]
    fn unknown_mcp_effect_cannot_be_evaded_with_a_new_argument_value(){
        let original=json!({"id":"row-7","value":"before"});
        let changed=json!({"id":"row-7","value":"after"});
        let first=prepare("session","mcp__db__write",&original,&[]);
        let second=prepare("session","mcp__db__write",&changed,&[]);
        assert!(unresolved(&second,&[op("op-1","mcp__db__write",
            original,"effect_unknown",&first)]).is_some());
        let separate=json!({"id":"row-8","value":"after"});
        let third=prepare("session","mcp__db__write",&separate,&[]);
        assert!(unresolved(&third,&[op("op-1","mcp__db__write",
            changed,"effect_unknown",&second)]).is_none());
    }

    #[tokio::test]
    async fn write_receipt_is_verified_by_independent_readback() {
        let dir = std::env::temp_dir().join(format!("dominion-effect-{}", uuid::Uuid::new_v4()));
        tokio::fs::create_dir_all(&dir).await.unwrap();
        let args = json!({"path":"note.txt","content":"verified bytes"});
        tokio::fs::write(dir.join("note.txt"), "verified bytes")
            .await
            .unwrap();
        let effect = prepare("s", "workspace_write", &args, &[]);
        let sealed = seal(
            &dir,
            "workspace_write",
            &args,
            &json!({"written":true}),
            true,
            false,
            false,
            &effect,
        )
        .await;
        assert_eq!(sealed["effectState"], "verified");
        assert_eq!(sealed["toolReceipt"]["verified"], true);
        assert_eq!(sealed["toolReceipt"]["verifier"]["kind"], "sha256_readback");
        let _ = tokio::fs::remove_dir_all(dir).await;
    }

    #[tokio::test]
    async fn range_edit_receipt_confirms_actual_target_bytes_not_model_claims() {
        let dir=std::env::temp_dir().join(format!("dominion-range-receipt-{}",uuid::Uuid::new_v4()));
        tokio::fs::create_dir_all(dir.join("src")).await.unwrap();
        let path=dir.join("src/example.rs");
        tokio::fs::write(&path,"fn active() { 42 }\n").await.unwrap();
        let digest=hash(b"fn active() { 42 }\n");
        let args=json!({"path":"src/example.rs","startLine":1,"endLine":1,
            "newText":"fn active() { 42 }","expectedSha256":"before"});
        let effect=prepare("s","workspace_replace_range",&args,&[]);
        let outcome=json!({"written":true,"postSha256":digest});
        let success=seal(&dir,"workspace_replace_range",&args,&outcome,true,false,false,&effect).await;
        assert_eq!(success["effectState"],"verified","{success}");
        assert_eq!(success["toolReceipt"]["verifier"]["kind"],"sha256_readback");
        let forged=seal(&dir,"workspace_replace_range",&args,
            &json!({"written":true,"postSha256":"0".repeat(64)}),true,false,false,&effect).await;
        assert_eq!(forged["effectState"],"effect_unknown","{forged}");
        tokio::fs::remove_dir_all(dir).await.unwrap();
    }

    #[tokio::test]
    async fn a_missing_readback_is_applied_not_verified() {
        let dir = std::env::temp_dir().join(format!("dominion-effect-{}", uuid::Uuid::new_v4()));
        tokio::fs::create_dir_all(&dir).await.unwrap();
        let args = json!({"path":"missing/note.txt","content":"x"});
        let effect = prepare("s", "workspace_write", &args, &[]);
        let sealed = seal(
            &dir,
            "workspace_write",
            &args,
            &json!({"written":true}),
            true,
            false,
            false,
            &effect,
        )
        .await;
        assert_eq!(sealed["effectState"], "applied");
        assert_eq!(sealed["toolReceipt"]["verified"], false);
        let _ = tokio::fs::remove_dir_all(dir).await;
    }

    #[test]
    fn opaque_shell_effects_are_recorded_but_never_block_the_session() {
        let args = json!({"command":"ls"});
        let effect = prepare("s", "shell_exec", &args, &[]);
        assert_eq!(effect["gated"], false);
        let prior = op("op-1", "shell_exec", args, "effect_unknown", &effect);
        assert!(unresolved(&effect, &[prior]).is_none());
    }

    #[test]
    fn an_observation_resolves_a_pending_retry_block() {
        let args = json!({"method":"POST","path":"/charges","body":{"amount":10}});
        let effect = prepare("s", "github_api", &args, &[]);
        let prior = op("op-1", "github_api", args, "effect_unknown", &effect);
        assert!(unresolved(&effect, &[prior.clone()]).is_some());
        let resolved = mark_inspected(&[prior], "github:charges", "op-2");
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0]["effectState"], "inspected");
        assert_eq!(resolved[0]["toolReceipt"]["inspectedBy"], "op-2");
        assert!(
            unresolved(&effect, &resolved).is_none(),
            "inspection removes the blind retry block"
        );
    }

    #[test]
    fn summary_counts_unknown_effects_for_the_learning_gate() {
        let summary = summary(&[
            json!({"effectState":"verified","toolReceipt":{"failureLayer":null}}),
            json!({"effectState":"effect_unknown","toolReceipt":{"failureLayer":"execution"}}),
            json!({"effectState":"applied","toolReceipt":{"failureLayer":null}}),
        ]);
        assert_eq!(summary["verifiedEffects"], 1);
        assert_eq!(summary["appliedEffects"], 1);
        assert_eq!(
            summary["unverifiedEffects"], 2,
            "tool-claimed success without independent verification is not evidence"
        );
        assert_eq!(summary["failureLayers"]["execution"], 1);
    }
}
