//! Single source of truth for record kinds.
//!
//! Every kind is a `pub const` string. Using these constants instead of
//! magic literals eliminates the typo class that silently creates orphaned
//! records. SQL queries still embed kind literals (DDL/index definitions),
//! but all Rust call sites should use these constants.
//!
//! Add new kinds here, not as scattered string literals.
//!
//! This module is a vocabulary catalog, not a call-site module: some kinds are
//! referenced only through SQL/DDL literals or raw string literals, so a few
//! constants are never read via `kinds::` in production. Allow dead_code so the
//! registry stays the complete, authoritative kind list without warnings.
#![allow(dead_code)]
pub mod room {
    pub const ROOM: &str = "room";
    pub const ROOM_KNOWLEDGE: &str = "room_knowledge";
    pub const ROOM_LEARNING_CHECKPOINT: &str = "room_learning_checkpoint";
    pub const ROOM_LEARNING_STATE: &str = "room_learning_state";
    pub const ROOM_STATE: &str = "room_state";
    pub const ROOM_TEAM_LAUNCH: &str = "room_team_launch";
}

pub mod session {
    pub const SESSION: &str = "session";
    pub const SESSION_CANCEL: &str = "session_cancel";
    pub const SESSION_COMPACTION: &str = "session_compaction";
}

pub mod job {
    pub const JOB: &str = "job";
    pub const REMOTE_JOB: &str = "remote_job";
    pub const REMOTE_WORKER: &str = "remote_worker";
    pub const DEV_JOB: &str = "dev_job";
    pub const MODEL_JOB: &str = "model_job";
    pub const SCHEDULER_RUN: &str = "scheduler_run";
}

pub mod execution {
    pub const EXECUTION: &str = "execution";
    pub const EXECUTION_OPERATION: &str = "execution_operation";
    pub const EXECUTION_FINALIZATION: &str = "execution_finalization";
    pub const AUX_MODEL_CALL: &str = "aux_model_call";
    pub const NATIVE_FRAME: &str = "native_frame";
    pub const SDK_RUN: &str = "sdk_run";
    pub const SDK_EXTENSION_REQUEST: &str = "sdk_extension_request";
    pub const SDK_EXTENSION_GRANT: &str = "sdk_extension_grant";
    pub const SDK_PLUGIN: &str = "sdk_plugin";
    pub const SDK_PLUGIN_CLAIM: &str = "sdk_plugin_claim";
    pub const SDK_START_CLAIM: &str = "sdk_start_claim";
    pub const EXTERNAL_AGENT_RUN: &str = "external_agent_run";
    pub const SDK_EXTENSION: &str = "sdk_extension";
}

pub mod memory {
    pub const MEMORY: &str = "memory";
    pub const MEMORIES: &str = "memories";
    pub const MEMORY_DOCUMENT_CHUNK: &str = "memory_document_chunk";
    pub const EXPERIENCE: &str = "experience";
    pub const EXPERIENCE_PRINCIPLE: &str = "experience_principle";
    pub const EXPERIENCE_RULE: &str = "experience_rule";
}

pub mod policy {
    pub const ADAPTATION_POLICY: &str = "adaptation_policy";
    pub const EXPERIMENT_REQUEST: &str = "experiment_request";
    pub const POLICY: &str = "policy";
    pub const POLICY_PATCH: &str = "policy_patch";
    pub const POLICY_SEARCH: &str = "policy_search";
    pub const EXTENSION_POLICY: &str = "extension_policy";
}

pub mod improvement {
    pub const IMPROVEMENT: &str = "improvement";
    pub const IMPROVEMENT_REVISION: &str = "improvement_revision";
    pub const ALGORITHM: &str = "algorithm";
    pub const ALGORITHM_USAGE: &str = "algorithm_usage";
    pub const ALGORITHM_STAT: &str = "algorithm_stat";
    pub const ALGORITHM_EVAL: &str = "algorithm_eval";
    pub const STRATEGY_COMPOSITION: &str = "strategy_composition";
    pub const STRATEGY_DECISION: &str = "strategy_decision";
    pub const STRATEGY_OBSERVATION: &str = "strategy_observation";
}

pub mod approval {
    pub const APPROVAL: &str = "approval";
}

pub mod agent {
    pub const AGENT: &str = "agent";
    pub const AGENT_GROWTH: &str = "agent_growth";
    pub const AGENT_GROWTH_RECEIPT: &str = "agent_growth_receipt";
    pub const PARTICIPANT_CONVERSATION: &str = "participant_conversation";
    pub const SKILL: &str = "skill";
}

pub mod provider {
    pub const PROVIDER: &str = "provider";
    pub const PROVIDER_CATALOG: &str = "provider_catalog";
    pub const PROVIDER_CATALOG_MODELS: &str = "provider_catalog_models";
    pub const PROVIDER_WIRE_FEATURE: &str = "provider_wire_feature";
    pub const FREE_CATALOG: &str = "free_catalog";
    pub const CODEX_MODEL_CATALOG: &str = "codex_model_catalog";
    pub const PUBLIC_FREE_MODELS: &str = "public_free_models";
}

pub mod channel {
    pub const CHANNEL: &str = "channel";
    pub const CHANNEL_IDENTITY: &str = "channel_identity";
    pub const CHANNEL_OUTBOX: &str = "channel_outbox";
    pub const CHANNEL_SENT: &str = "channel_sent";
    pub const DISCORD_DELIVERY: &str = "discord_delivery";
    pub const DISCORD_CURSOR: &str = "discord_cursor";
    pub const TELEGRAM_CURSOR: &str = "telegram_cursor";
    pub const BRIDGE_CURSOR: &str = "bridge_cursor";
}

pub mod budget {
    pub const BUDGET_BINDING: &str = "budget_binding";
    pub const BUDGET_TREE: &str = "budget_tree";
}

pub mod personal {
    /// User vault items kept in the local record store (mobile /v1/vault).
    pub const VAULT_ITEM: &str = "vault";
    /// Local credit/usage ledger rows (mobile /v1/credits/transactions).
    pub const TRANSACTION: &str = "transaction";
    /// Local inbox notices (mobile /v1/inbox); pending approvals are merged in.
    pub const NOTIFICATION: &str = "notification";
    /// Site login credentials; password and TOTP secret are sealed by Vault.
    pub const SITE_CREDENTIAL: &str = "site_credential";
    /// IMAP/SMTP mailbox connection; the app password is sealed by Vault.
    pub const EMAIL_ACCOUNT: &str = "email_account";
    /// Locally composed mail drafts waiting for explicit owner-approved send.
    pub const EMAIL_DRAFT: &str = "email_draft";
    /// Calendar events (local entries and synced ICS subscriptions).
    pub const CALENDAR_EVENT: &str = "calendar_event";
    /// Encrypted ICS calendar subscription URLs.
    pub const CALENDAR_FEED: &str = "calendar_feed";
}

pub mod engine {
    /// A paired phone/device credential for the local engine (token hash only).
    pub const DEVICE: &str = "engine_device";
}

pub mod learning {
    pub const LEARNING_CASE: &str = "learning_case";
    pub const LEARNING_CHECKPOINT: &str = "learning_checkpoint";
    pub const LEARNING_FEEDBACK: &str = "learning_feedback";
    pub const LEARNING_REVIEW_STATE: &str = "learning_review_state";
    pub const DISTILL_CHECKPOINT: &str = "distill_checkpoint";
    pub const SUCCESS_EXPERIENCE_MARKER: &str = "success_experience_marker";
    pub const SEARCH_EPISODE: &str = "search_episode";
}

pub mod plugin {
    pub const PLUGIN_INSTALL: &str = "plugin_install";
    pub const PLUGIN_INVENTORY: &str = "plugin_inventory";
    pub const PLUGIN_CHANGED: &str = "plugin_changed";
    pub const MCP: &str = "mcp";
}

pub mod auth {
    pub const OAUTH_CONFIG: &str = "oauth_config";
    pub const OAUTH_STATE: &str = "oauth_state";
    pub const CODEX_LOGIN: &str = "codex_login";
}

pub mod task {
    pub const TASK_EPISODE: &str = "task_episode";
    pub const GOAL: &str = "goal";
    pub const RUN_LEASE: &str = "run_lease";
    pub const RUN_WAKE: &str = "run_wake";
}

pub mod sync {
    pub const SYNC_OP: &str = "paired_sync_op";
    pub const SYNC_META: &str = "paired_sync_meta";
    pub const SYNC_DOC: &str = "paired_sync_doc";
    pub const SYNC_MEMORY: &str = "paired_sync_memory";
    pub const SYNC_MEMORY_META: &str = "paired_sync_memory_meta";
    pub const SYNC_KEY: &str = "paired_sync_key";
    pub const SYNC_KEY_META: &str = "paired_sync_key_meta";
    pub const RELAY_CONFIG: &str = "engine_relay_config";
}

pub mod infrastructure {
    pub const MIGRATION: &str = "migration";
    pub const CODEX_INDEX: &str = "code_index";
    pub const CODEX_INDEX_FILE: &str = "code_index_file";
    pub const AUTOMATION: &str = "automation";
    pub const REMOTE_ARTIFACT: &str = "remote_artifact";
    pub const PIPELINE_TAG: &str = "pipeline_tag";
    pub const SELECTION_SNAPSHOT: &str = "selection_snapshot";
    pub const OWNER_PROFILE: &str = "owner_profile";
    pub const OWNER_RELAY_REPORT: &str = "owner_relay_report";
    pub const HARNESS_PROMPT_OVERRIDE: &str = "harness_prompt_override";
    pub const ASSISTANT_SETTINGS: &str = "assistant_settings";
    pub const MODEL_CONVERSATION: &str = "model_conversation";
    pub const PRINCIPLE_USAGE: &str = "principle_usage";
    pub const TOOL_STAT: &str = "tool_stat";
    pub const ATTACHMENT: &str = "attachment";
    pub const ATTACHMENT_EXTRACTION: &str = "attachment_extraction";
    pub const CAPABILITY: &str = "capability";
    pub const WEBHOOK: &str = "webhook";
}

pub const ALL: &[&str] = &[
    room::ROOM, room::ROOM_KNOWLEDGE, room::ROOM_LEARNING_CHECKPOINT,
    room::ROOM_LEARNING_STATE, room::ROOM_STATE, room::ROOM_TEAM_LAUNCH,
    session::SESSION, session::SESSION_CANCEL, session::SESSION_COMPACTION,
    job::JOB, job::REMOTE_JOB, job::REMOTE_WORKER, job::DEV_JOB,
    job::MODEL_JOB, job::SCHEDULER_RUN,
    execution::EXECUTION, execution::EXECUTION_OPERATION,
    execution::EXECUTION_FINALIZATION, execution::AUX_MODEL_CALL,
    execution::NATIVE_FRAME, execution::SDK_RUN, execution::SDK_EXTENSION_REQUEST,
    execution::SDK_EXTENSION_GRANT, execution::SDK_PLUGIN, execution::SDK_PLUGIN_CLAIM,
    execution::SDK_START_CLAIM, execution::EXTERNAL_AGENT_RUN,
    execution::SDK_EXTENSION,
    memory::MEMORY, memory::MEMORIES, memory::MEMORY_DOCUMENT_CHUNK,
    memory::EXPERIENCE, memory::EXPERIENCE_PRINCIPLE, memory::EXPERIENCE_RULE,
    policy::ADAPTATION_POLICY, policy::EXPERIMENT_REQUEST, policy::POLICY,
    policy::POLICY_PATCH, policy::POLICY_SEARCH, policy::EXTENSION_POLICY,
    improvement::IMPROVEMENT, improvement::IMPROVEMENT_REVISION,
    improvement::ALGORITHM, improvement::ALGORITHM_USAGE, improvement::ALGORITHM_STAT,
    improvement::ALGORITHM_EVAL, improvement::STRATEGY_COMPOSITION,
    improvement::STRATEGY_DECISION, improvement::STRATEGY_OBSERVATION,
    agent::AGENT, agent::AGENT_GROWTH, agent::AGENT_GROWTH_RECEIPT,
    agent::PARTICIPANT_CONVERSATION, agent::SKILL,
    approval::APPROVAL,
    provider::PROVIDER, provider::PROVIDER_CATALOG, provider::PROVIDER_CATALOG_MODELS,
    provider::PROVIDER_WIRE_FEATURE, provider::FREE_CATALOG,
    provider::CODEX_MODEL_CATALOG, provider::PUBLIC_FREE_MODELS,
    channel::CHANNEL, channel::CHANNEL_IDENTITY, channel::CHANNEL_OUTBOX,
    channel::CHANNEL_SENT, channel::DISCORD_DELIVERY, channel::DISCORD_CURSOR,
    channel::TELEGRAM_CURSOR, channel::BRIDGE_CURSOR,
    budget::BUDGET_BINDING, budget::BUDGET_TREE,
    engine::DEVICE,
    personal::VAULT_ITEM, personal::TRANSACTION, personal::NOTIFICATION,
    personal::SITE_CREDENTIAL, personal::EMAIL_ACCOUNT, personal::EMAIL_DRAFT,
    personal::CALENDAR_EVENT, personal::CALENDAR_FEED,
    learning::LEARNING_CASE, learning::LEARNING_CHECKPOINT, learning::LEARNING_FEEDBACK,
    learning::LEARNING_REVIEW_STATE, learning::DISTILL_CHECKPOINT,
    learning::SUCCESS_EXPERIENCE_MARKER, learning::SEARCH_EPISODE,
    plugin::PLUGIN_INSTALL, plugin::PLUGIN_INVENTORY, plugin::PLUGIN_CHANGED,
    plugin::MCP,
    auth::OAUTH_CONFIG, auth::OAUTH_STATE, auth::CODEX_LOGIN,
    task::TASK_EPISODE, task::GOAL, task::RUN_LEASE, task::RUN_WAKE,
    infrastructure::MIGRATION, infrastructure::CODEX_INDEX,
    infrastructure::CODEX_INDEX_FILE, infrastructure::AUTOMATION,
    infrastructure::REMOTE_ARTIFACT, infrastructure::PIPELINE_TAG,
    infrastructure::SELECTION_SNAPSHOT, infrastructure::OWNER_PROFILE,
    infrastructure::OWNER_RELAY_REPORT, infrastructure::HARNESS_PROMPT_OVERRIDE,
    infrastructure::ASSISTANT_SETTINGS, infrastructure::MODEL_CONVERSATION,
    infrastructure::PRINCIPLE_USAGE, infrastructure::TOOL_STAT,
    infrastructure::ATTACHMENT, infrastructure::ATTACHMENT_EXTRACTION,
    infrastructure::CAPABILITY, infrastructure::WEBHOOK,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_kinds_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for kind in ALL {
            assert!(seen.insert(kind), "duplicate kind: {kind}");
        }
    }

    #[test]
    fn all_kinds_are_non_empty_snake_case() {
        for kind in ALL {
            assert!(!kind.is_empty(), "empty kind");
            assert!(kind.chars().all(|c| c.is_lowercase() || c == '_' || c.is_numeric()),
                "kind '{kind}' is not snake_case");
        }
    }
}
