//! Monotone permission inheritance for delegated children.
use serde_json::{json, Value};

/// Monotone permission inheritance for delegated children: a child
/// session starts from its parent's scope, never from the global
/// default. Only narrowing facts are copied; nothing here can widen
/// beyond what the parent already held. Missing parent fields stay
/// missing (global policy still applies underneath).
pub fn inherit_permission_scope(parent: &Value, child: &mut Value) {
    for field in [
        "permissionMode",
        "autonomyLevel",
        "autoApprove",
        "autoApproveAll",
        "permissionRules",
        "stageCapability",
        "approvalWaitSeconds",
    ] {
        if !parent[field].is_null() {
            child[field] = parent[field].clone();
        }
    }
    if parent["readOnly"] == true {
        child["readOnly"] = json!(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_inherits_parent_permission_scope_without_widening() {
        let parent = json!({
            "permissionMode": "plan",
            "autonomyLevel": "minimum",
            "autoApprove": ["workspace_read"],
            "autoApproveAll": false,
            "permissionRules": [{"effect": "deny", "tool": "shell_exec"}],
            "stageCapability": {"tools": ["workspace_read"]},
            "readOnly": true,
        });
        let mut child = json!({"id": "c1", "readOnly": false});
        inherit_permission_scope(&parent, &mut child);
        assert_eq!(child["permissionMode"], "plan");
        assert_eq!(child["autonomyLevel"], "minimum");
        assert_eq!(child["autoApprove"], json!(["workspace_read"]));
        assert_eq!(child["autoApproveAll"], false);
        assert_eq!(child["permissionRules"][0]["effect"], "deny");
        assert_eq!(child["stageCapability"]["tools"], json!(["workspace_read"]));
        assert_eq!(child["readOnly"], true);

        // A parent without explicit scope leaves the child untouched:
        // global policy remains the floor, nothing is invented.
        let mut bare = json!({"id": "c2"});
        inherit_permission_scope(&json!({"id": "p"}), &mut bare);
        assert!(bare.get("permissionMode").is_none());
        assert!(bare.get("autoApproveAll").is_none());
    }
}
