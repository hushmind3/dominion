//! Stage capability grants (blueprint §2.3, rounds 8+11).
//!
//! Permission unit is the stage, not the session or the autonomy grade.
//! At stage start the runtime issues a server-side opaque handle naming
//! exactly which tools may run and which effect ceilings apply
//! (network / shell / filesystem, mirroring the skill manifest). At
//! closure the handle is revoked: the tool list disappears *and* a stale
//! replay of the old grant is refused, because the session generation
//! has moved on and the handle sits on the revoked list. Attenuation is
//! monotone only — a child grant (subagent, next stage) can narrow tools,
//! ceilings and expiry, never widen them — and revoking a parent revokes
//! its descendants. Local single-host, so handles live in the session
//! record (server side), not as offline bearer tokens the model could
//! copy: the model never sees the handle at all.
//!
//! Enforcement is opt-in per session: a session without a grant keeps
//! the mode/rule behaviour. Once a grant exists, a tool outside it is
//! denied in every mode, including full autonomy and autoApproveAll —
//! the plan the owner approved is the boundary, and work outside the
//! plan structurally has no permission (it needs a new stage grant).

use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum FsLevel {
    #[default]
    None,
    Read,
    Write,
}

impl FsLevel {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "none" => Some(FsLevel::None),
            "read" => Some(FsLevel::Read),
            "write" => Some(FsLevel::Write),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            FsLevel::None => "none",
            FsLevel::Read => "read",
            FsLevel::Write => "write",
        }
    }
}

/// One stage's grant. `tools` is an explicit allowlist; `"*"` is refused
/// at issue time so a grant can never silently mean "everything".
#[derive(Clone, Debug, PartialEq)]
pub struct StageGrant {
    pub handle: String,
    pub session_id: String,
    pub stage: String,
    pub parent_handle: Option<String>,
    pub generation: u64,
    pub tools: BTreeSet<String>,
    pub network: bool,
    pub shell: bool,
    pub filesystem: FsLevel,
    pub issued_at: i64,
    pub expires_at: i64,
    pub revoked: bool,
    pub closure: Option<String>,
    /// Operation-count cap alongside TTL (round 12): bounds the damage
    /// window between closure and revocation regardless of call speed.
    pub max_operations: u64,
}

/// Effect ceilings a tool needs, independent of the allowlist: even a
/// listed tool is refused when the stage ceiling forbids its effect
/// (e.g. a skill ceiling of `network: false` over a listed http tool).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EffectNeed {
    pub network: bool,
    pub shell: bool,
    pub filesystem: FsLevel,
}

pub fn tool_effect(tool: &str) -> EffectNeed {
    let (network, shell, filesystem) = if tool.starts_with("mcp__") {
        (true, false, FsLevel::None) // unknown external effect
    } else {
        match tool {
            "shell_exec" | "terminal_exec" => (false, true, FsLevel::Write),
            "http_fetch" | "web_search" | "browser_control" | "computer"
            | "github_api" | "github_repositories" => (true, false, FsLevel::None),
            "github_file_read" => (true, false, FsLevel::Read),
            "github_file_update" | "github_file_replace" => (true, false, FsLevel::Write),
            "workspace_write" | "workspace_replace" | "workspace_replace_range"
            | "file_write" | "task_integrate" | "team_integrate" => {
                (false, false, FsLevel::Write)
            }
            "workspace_read" | "workspace_read_range" | "workspace_list"
            | "workspace_git_status" | "workspace_git_diff" | "code_search"
            | "file_read" | "file_list" => (false, false, FsLevel::Read),
            _ => (false, false, FsLevel::None),
        }
    };
    EffectNeed { network, shell, filesystem }
}

impl StageGrant {
    /// Deny-all grant used when a stored record is malformed: a grant the
    /// runtime cannot parse must fail closed, never fall back to modes.
    pub fn deny_all(session_id: &str) -> Self {
        Self {
            handle: String::new(),
            session_id: session_id.to_string(),
            stage: "invalid".into(),
            parent_handle: None,
            generation: 0,
            tools: BTreeSet::new(),
            network: false,
            shell: false,
            filesystem: FsLevel::None,
            issued_at: 0,
            expires_at: 0,
            revoked: true,
            closure: Some("malformed_record".into()),
            max_operations: 0,
        }
    }

    /// Why this grant refuses `tool` at `now`, or `None` when it allows.
    /// `session_generation`/`revoked_handles` come from the session
    /// record: a grant replayed after closure (older generation, or a
    /// handle on the revoked list) is refused even if its own fields
    /// still look live.
    pub fn refusal(
        &self,
        tool: &str,
        now: i64,
        session_generation: Option<u64>,
        revoked_handles: &[String],
        operations_used: u64,
    ) -> Option<&'static str> {
        if self.revoked || revoked_handles.iter().any(|h| h == &self.handle) {
            return Some("stage_revoked");
        }
        if session_generation.is_some_and(|current| current != self.generation) {
            return Some("stage_stale_generation");
        }
        if now >= self.expires_at {
            return Some("stage_expired");
        }
        if operations_used >= self.max_operations {
            return Some("stage_operation_cap");
        }
        if !self.tools.contains(tool) {
            return Some("stage_tool_not_granted");
        }
        let need = tool_effect(tool);
        if need.network && !self.network {
            return Some("stage_network_ceiling");
        }
        if need.shell && !self.shell {
            return Some("stage_shell_ceiling");
        }
        if need.filesystem > self.filesystem {
            return Some("stage_filesystem_ceiling");
        }
        None
    }

    /// Narrow this grant by a skill manifest ceiling (§2.9 결합): the
    /// skill's declared permissions are an upper bound, its forbidden
    /// tools are removed. Undeclared permissions count as not granted.
    pub fn intersect_skill_ceiling(&mut self, manifest: &Value) {
        if manifest["declared"] != true {
            return;
        }
        let permissions = &manifest["permissions"];
        self.network &= permissions["network"] == true;
        self.shell &= permissions["shell"] == true;
        let skill_fs = permissions["filesystem"]
            .as_str()
            .and_then(FsLevel::parse)
            .unwrap_or(FsLevel::None);
        self.filesystem = self.filesystem.min(skill_fs);
        if let Some(forbidden) = manifest["forbids"]["tools"].as_array() {
            for tool in forbidden.iter().filter_map(Value::as_str) {
                self.tools.remove(tool);
            }
        }
    }

    pub fn to_record(&self) -> Value {
        json!({
            "handle": self.handle,
            "sessionId": self.session_id,
            "stage": self.stage,
            "parentHandle": self.parent_handle,
            "generation": self.generation,
            "tools": self.tools.iter().collect::<Vec<_>>(),
            "network": self.network,
            "shell": self.shell,
            "filesystem": self.filesystem.as_str(),
            "issuedAt": self.issued_at,
            "expiresAt": self.expires_at,
            "revoked": self.revoked,
            "closure": self.closure,
            "maxOperations": self.max_operations,
        })
    }

    /// Strict parse: any missing/ill-typed field is `None` (caller maps
    /// that to [`StageGrant::deny_all`], never to "no grant").
    pub fn from_record(record: &Value) -> Option<Self> {
        let tools = record["tools"].as_array()?;
        let mut tool_set = BTreeSet::new();
        for tool in tools {
            let name = tool.as_str()?;
            if name.is_empty() || name == "*" {
                return None;
            }
            tool_set.insert(name.to_string());
        }
        Some(Self {
            handle: record["handle"].as_str()?.to_string(),
            session_id: record["sessionId"].as_str()?.to_string(),
            stage: record["stage"].as_str()?.to_string(),
            parent_handle: record["parentHandle"].as_str().map(str::to_string),
            generation: record["generation"].as_u64()?,
            tools: tool_set,
            network: record["network"].as_bool()?,
            shell: record["shell"].as_bool()?,
            filesystem: FsLevel::parse(record["filesystem"].as_str()?)?,
            issued_at: record["issuedAt"].as_i64()?,
            expires_at: record["expiresAt"].as_i64()?,
            revoked: record["revoked"].as_bool()?,
            closure: record["closure"].as_str().map(str::to_string),
            max_operations: record["maxOperations"].as_u64()?,
        })
    }
}

/// What a stage asks for at issue time. Validated before a handle exists.
#[derive(Clone, Debug)]
pub struct GrantRequest {
    pub stage: String,
    pub tools: Vec<String>,
    pub network: bool,
    pub shell: bool,
    pub filesystem: FsLevel,
    pub ttl_seconds: i64,
    pub max_operations: u64,
}

pub fn validate_request(request: &GrantRequest) -> Result<(), &'static str> {
    if request.stage.trim().is_empty() || request.stage.len() > 128 {
        return Err("stage_name_invalid");
    }
    if request.tools.is_empty() || request.tools.len() > 64 {
        return Err("stage_tools_invalid");
    }
    if request
        .tools
        .iter()
        .any(|tool| tool.is_empty() || tool.len() > 128 || tool == "*")
    {
        return Err("stage_tools_invalid");
    }
    if !(60..=86_400).contains(&request.ttl_seconds) {
        return Err("stage_ttl_invalid");
    }
    if !(1..=10_000).contains(&request.max_operations) {
        return Err("stage_operation_cap_invalid");
    }
    Ok(())
}

/// In-memory registry for one process: issue / attenuate / revoke with
/// descendant cascade. The session record is the durable copy; this
/// registry is what a live orchestrator holds while stages run.
#[derive(Default)]
pub struct Registry {
    grants: HashMap<String, StageGrant>,
}

impl Registry {
    pub fn issue(
        &mut self,
        session_id: &str,
        generation: u64,
        request: &GrantRequest,
        now: i64,
    ) -> Result<StageGrant, &'static str> {
        validate_request(request)?;
        let grant = StageGrant {
            handle: uuid::Uuid::new_v4().to_string(),
            session_id: session_id.to_string(),
            stage: request.stage.clone(),
            parent_handle: None,
            generation,
            tools: request.tools.iter().cloned().collect(),
            network: request.network,
            shell: request.shell,
            filesystem: request.filesystem,
            issued_at: now,
            expires_at: now + request.ttl_seconds,
            revoked: false,
            closure: None,
            max_operations: request.max_operations,
        };
        self.grants.insert(grant.handle.clone(), grant.clone());
        Ok(grant)
    }

    /// Child grant for a subagent/next stage. Monotone narrowing only:
    /// tools subset, ceilings not widened, expiry not extended. A parent
    /// that is revoked/expired cannot mint children.
    pub fn attenuate(
        &mut self,
        parent_handle: &str,
        request: &GrantRequest,
        now: i64,
    ) -> Result<StageGrant, &'static str> {
        validate_request(request)?;
        let parent = self.grants.get(parent_handle).ok_or("stage_parent_unknown")?;
        if parent.revoked {
            return Err("stage_parent_revoked");
        }
        if now >= parent.expires_at {
            return Err("stage_parent_expired");
        }
        let tools: BTreeSet<String> = request.tools.iter().cloned().collect();
        if !tools.is_subset(&parent.tools) {
            return Err("stage_attenuation_widens_tools");
        }
        if (request.network && !parent.network)
            || (request.shell && !parent.shell)
            || request.filesystem > parent.filesystem
        {
            return Err("stage_attenuation_widens_ceiling");
        }
        if request.max_operations > parent.max_operations {
            return Err("stage_attenuation_widens_operation_cap");
        }
        let expires_at = (now + request.ttl_seconds).min(parent.expires_at);
        let grant = StageGrant {
            handle: uuid::Uuid::new_v4().to_string(),
            session_id: parent.session_id.clone(),
            stage: request.stage.clone(),
            parent_handle: Some(parent_handle.to_string()),
            generation: parent.generation,
            tools,
            network: request.network,
            shell: request.shell,
            filesystem: request.filesystem,
            issued_at: now,
            expires_at,
            revoked: false,
            closure: None,
            max_operations: request.max_operations,
        };
        self.grants.insert(grant.handle.clone(), grant.clone());
        Ok(grant)
    }

    /// Close a stage: revoke the handle and every descendant. Returns
    /// the handles revoked (for the session's revoked list / audit).
    pub fn close(&mut self, handle: &str, closure: &str) -> Vec<String> {
        let mut revoked = Vec::new();
        let mut frontier = vec![handle.to_string()];
        while let Some(current) = frontier.pop() {
            let children: Vec<String> = self
                .grants
                .values()
                .filter(|grant| grant.parent_handle.as_deref() == Some(current.as_str()))
                .map(|grant| grant.handle.clone())
                .collect();
            if let Some(grant) = self.grants.get_mut(&current) {
                if !grant.revoked {
                    grant.revoked = true;
                    grant.closure = Some(closure.to_string());
                    revoked.push(current.clone());
                }
            }
            frontier.extend(children);
        }
        revoked
    }

    pub fn get(&self, handle: &str) -> Option<&StageGrant> {
        self.grants.get(handle)
    }
}


/// Parse a stage spec from a job/session request body. The handle is
/// never client-supplied; it is minted server-side at issue time.
pub fn parse_request(spec: &Value) -> Result<GrantRequest, &'static str> {
    let tools = spec["tools"].as_array().ok_or("stage_tools_invalid")?;
    let mut names = Vec::new();
    for tool in tools {
        names.push(tool.as_str().ok_or("stage_tools_invalid")?.to_string());
    }
    let request = GrantRequest {
        stage: spec["stage"].as_str().ok_or("stage_name_invalid")?.to_string(),
        tools: names,
        network: spec["network"].as_bool().ok_or("stage_ceiling_invalid")?,
        shell: spec["shell"].as_bool().ok_or("stage_ceiling_invalid")?,
        filesystem: FsLevel::parse(spec["filesystem"].as_str().unwrap_or(""))
            .ok_or("stage_ceiling_invalid")?,
        ttl_seconds: spec["ttlSeconds"].as_i64().unwrap_or(3600),
        max_operations: spec["maxOperations"].as_u64().unwrap_or(200),
    };
    validate_request(&request)?;
    Ok(request)
}

/// Issue a grant into a session record: previous handle is tombstoned
/// (revoked list), generation bumps, operation counter resets. This is
/// the stage transition — old permissions do not carry over.
pub fn issue_into_session(
    session: &mut Value,
    request: &GrantRequest,
    now: i64,
) -> Result<StageGrant, &'static str> {
    validate_request(request)?;
    let session_id = session["id"].as_str().unwrap_or("").to_string();
    let generation = session["stageCapabilityGeneration"].as_u64().unwrap_or(0) + 1;
    let mut revoked: Vec<String> = session["stageRevokedHandles"]
        .as_array()
        .map(|list| list.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    if let Some(old) = session["stageCapability"]["handle"].as_str() {
        if !old.is_empty() && !revoked.iter().any(|h| h == old) {
            revoked.push(old.to_string());
        }
    }
    // Keep the tombstone list bounded; generation check covers older ones.
    if revoked.len() > 64 {
        revoked.drain(..revoked.len() - 64);
    }
    let mut registry = Registry::default();
    let grant = registry.issue(&session_id, generation, request, now)?;
    session["stageCapability"] = grant.to_record();
    session["stageCapabilityGeneration"] = json!(generation);
    session["stageRevokedHandles"] = json!(revoked);
    session["stageOperationsUsed"] = json!(0);
    Ok(grant)
}

/// Close the session's stage: tombstone the handle, bump generation,
/// keep the revoked record in place so later calls deny instead of
/// falling back to mode rules. Returns false when no grant existed.
pub fn close_in_session(session: &mut Value, closure: &str) -> bool {
    if !session["stageCapability"].is_object() {
        return false;
    }
    let generation = session["stageCapabilityGeneration"].as_u64().unwrap_or(0) + 1;
    let mut revoked: Vec<String> = session["stageRevokedHandles"]
        .as_array()
        .map(|list| list.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    if let Some(handle) = session["stageCapability"]["handle"].as_str() {
        if !handle.is_empty() && !revoked.iter().any(|h| h == handle) {
            revoked.push(handle.to_string());
        }
    }
    session["stageCapability"]["revoked"] = json!(true);
    session["stageCapability"]["closure"] = json!(closure);
    session["stageCapabilityGeneration"] = json!(generation);
    session["stageRevokedHandles"] = json!(revoked);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(tools: &[&str]) -> GrantRequest {
        GrantRequest {
            stage: "implement".into(),
            tools: tools.iter().map(|t| t.to_string()).collect(),
            network: false,
            shell: false,
            filesystem: FsLevel::Write,
            ttl_seconds: 3600,
            max_operations: 100,
        }
    }

    #[test]
    fn grant_allows_listed_and_refuses_everything_else() {
        let mut registry = Registry::default();
        let grant = registry
            .issue("s1", 1, &request(&["workspace_read", "workspace_write"]), 1000)
            .unwrap();
        assert_eq!(grant.refusal("workspace_write", 1001, Some(1), &[], 0), None);
        assert_eq!(
            grant.refusal("shell_exec", 1001, Some(1), &[], 0),
            Some("stage_tool_not_granted")
        );
        // Listed but ceiling-forbidden: network tool under network=false.
        let mut registry = Registry::default();
        let grant = registry.issue("s1", 1, &request(&["http_fetch"]), 1000).unwrap();
        assert_eq!(
            grant.refusal("http_fetch", 1001, Some(1), &[], 0),
            Some("stage_network_ceiling")
        );
        // Wildcard and empty grants never issue.
        assert!(registry.issue("s1", 1, &request(&["*"]), 1000).is_err());
        assert!(registry.issue("s1", 1, &request(&[]), 1000).is_err());
    }

    #[test]
    fn closure_revokes_descendants_and_stale_replay_is_refused() {
        let mut registry = Registry::default();
        let parent = registry
            .issue("s1", 1, &request(&["workspace_read", "workspace_write"]), 1000)
            .unwrap();
        let child = registry
            .attenuate(&parent.handle, &request(&["workspace_read"]), 1001)
            .unwrap();
        // Attenuation cannot widen.
        assert!(registry
            .attenuate(&parent.handle, &request(&["shell_exec"]), 1001)
            .is_err());
        let mut widened = request(&["workspace_read"]);
        widened.network = true;
        assert!(registry.attenuate(&parent.handle, &widened, 1001).is_err());

        let revoked = registry.close(&parent.handle, "tests_passed");
        assert_eq!(revoked.len(), 2, "parent and child both revoked");
        let parent_after = registry.get(&parent.handle).unwrap();
        assert_eq!(
            parent_after.refusal("workspace_read", 1002, Some(1), &[], 0),
            Some("stage_revoked")
        );
        // A replayed copy of the pre-closure grant (revoked=false in the
        // copy) is still refused: generation moved on / handle listed.
        assert_eq!(
            parent.refusal("workspace_read", 1002, Some(2), &[], 0),
            Some("stage_stale_generation")
        );
        assert_eq!(
            parent.refusal("workspace_read", 1002, Some(1), &revoked, 0),
            Some("stage_revoked")
        );
        // Expired grants refuse and cannot mint children.
        assert_eq!(
            parent.refusal("workspace_read", parent.expires_at, Some(1), &[], 0),
            Some("stage_expired")
        );
        assert!(registry
            .attenuate(&parent.handle, &request(&["workspace_read"]), 1002)
            .is_err());
    }

    #[test]
    fn skill_ceiling_narrows_grant() {
        let mut registry = Registry::default();
        let mut req = request(&["workspace_read", "workspace_write", "http_fetch"]);
        req.network = true;
        let mut grant = registry.issue("s1", 1, &req, 1000).unwrap();
        grant.intersect_skill_ceiling(&json!({
            "declared": true,
            "permissions": {"network": false, "shell": false, "filesystem": "read"},
            "forbids": {"tools": ["workspace_write"]},
        }));
        assert!(!grant.network);
        assert_eq!(grant.filesystem, FsLevel::Read);
        assert_eq!(
            grant.refusal("workspace_write", 1001, Some(1), &[], 0),
            Some("stage_tool_not_granted")
        );
        assert_eq!(
            grant.refusal("http_fetch", 1001, Some(1), &[], 0),
            Some("stage_network_ceiling")
        );
        assert_eq!(grant.refusal("workspace_read", 1001, Some(1), &[], 0), None);
        // Undeclared (owner) skill does not narrow.
        let before = grant.clone();
        grant.intersect_skill_ceiling(&json!({"declared": false}));
        assert_eq!(grant, before);
    }

    #[test]
    fn record_round_trip_and_malformed_fails_closed() {
        let mut registry = Registry::default();
        let grant = registry.issue("s1", 3, &request(&["workspace_read"]), 1000).unwrap();
        let parsed = StageGrant::from_record(&grant.to_record()).unwrap();
        assert_eq!(parsed, grant);
        assert!(StageGrant::from_record(&json!({"handle": "x"})).is_none());
        let mut wildcard = grant.to_record();
        wildcard["tools"] = json!(["*"]);
        assert!(StageGrant::from_record(&wildcard).is_none());
        let deny = StageGrant::deny_all("s1");
        assert_eq!(
            deny.refusal("workspace_read", 1001, None, &[], 0),
            Some("stage_revoked")
        );
    }
    #[test]
    fn operation_cap_and_session_issue_close_cycle() {
        let mut session = json!({"id": "s1"});
        let spec = json!({
            "stage": "implement", "tools": ["workspace_read"],
            "network": false, "shell": false, "filesystem": "read",
            "ttlSeconds": 3600, "maxOperations": 2,
        });
        let request = parse_request(&spec).unwrap();
        let grant = issue_into_session(&mut session, &request, 1000).unwrap();
        assert_eq!(session["stageCapabilityGeneration"], 1);
        assert_eq!(grant.refusal("workspace_read", 1001, Some(1), &[], 1), None);
        assert_eq!(
            grant.refusal("workspace_read", 1001, Some(1), &[], 2),
            Some("stage_operation_cap")
        );
        // Next stage tombstones the old handle and bumps generation.
        let grant2 = issue_into_session(&mut session, &request, 1100).unwrap();
        assert_ne!(grant.handle, grant2.handle);
        assert_eq!(session["stageCapabilityGeneration"], 2);
        assert!(session["stageRevokedHandles"].as_array().unwrap()
            .iter().any(|h| h == &grant.handle));
        // Closure keeps a revoked record: deny, never mode fallback.
        assert!(close_in_session(&mut session, "job_completed"));
        assert_eq!(session["stageCapability"]["revoked"], true);
        assert_eq!(session["stageCapabilityGeneration"], 3);
        let closed = StageGrant::from_record(&session["stageCapability"]).unwrap();
        assert_eq!(
            closed.refusal("workspace_read", 1200, Some(3), &[], 0),
            Some("stage_revoked")
        );
        assert!(!close_in_session(&mut json!({"id": "s2"}), "x"));
        // Client cannot smuggle a wildcard or a handle.
        assert!(parse_request(&json!({
            "stage": "x", "tools": ["*"], "network": true, "shell": true,
            "filesystem": "write",
        })).is_err());
    }
}
