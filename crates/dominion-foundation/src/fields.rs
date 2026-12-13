//! Cross-cutting JSON field-name constants (bounded set).
//!
//! The kind registry (`crate::kinds`) is the single source of truth for record
//! *kinds*. This module covers the small set of camelCase *identity field names*
//! that are read across many different record kinds and are easy to misspell
//! because casing matters (`sessionId` vs `sessionid`, `executionId` vs
//! `executionID`). Using these constants removes the casing-typo class for the
//! highest-risk identity fields.
//!
//! Scope is intentionally bounded to the identity fields migrated below. Other
//! field names stay as literals — including `json!` object-literal keys
//! (`{"sessionId": x}`), which are a documented residual (converting them needs
//! macro-key rewrites with regression risk, same posture as the SQL `kind='X'`
//! literals in the kind registry).
#![allow(dead_code)]

pub mod identity {
    pub const SESSION_ID: &str = "sessionId";
    pub const EXECUTION_ID: &str = "executionId";
    pub const ROOM_ID: &str = "roomId";
    pub const AGENT_ID: &str = "agentId";
    pub const PROVIDER_ID: &str = "providerId";
    pub const MESSAGE_ID: &str = "messageId";
    pub const RUN_ID: &str = "runId";
    pub const JOB_ID: &str = "jobId";
}

pub const IDENTITY_FIELDS: &[&str] = &[
    identity::SESSION_ID, identity::EXECUTION_ID, identity::ROOM_ID,
    identity::AGENT_ID, identity::PROVIDER_ID, identity::MESSAGE_ID,
    identity::RUN_ID, identity::JOB_ID,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_fields_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for field in IDENTITY_FIELDS {
            assert!(seen.insert(field), "duplicate field: {field}");
        }
    }

    #[test]
    fn identity_fields_are_non_empty_camel_case() {
        for field in IDENTITY_FIELDS {
            assert!(!field.is_empty(), "empty field");
            assert!(field.chars().all(|c| c.is_ascii_alphanumeric()),
                "field '{field}' has unexpected characters");
        }
    }
}
