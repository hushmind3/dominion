//! Optional product systems. The native engine owns only execution; these
//! adapters provide knowledge, optimization, integrations and operations.
//! `crate::engine` re-exports are compatibility paths, not ownership.

pub mod runtime_hooks;
#[path = "operations/team_dag.rs"]
pub mod team_dag;
#[path = "operations/team_orchestrator.rs"]
pub mod team_orchestrator;
#[path = "integrations/room_board.rs"]
pub mod room_board;
#[path = "integrations/delegation_plan.rs"]
pub mod delegation_plan;
#[path = "strategies/turn_policy.rs"]
pub mod turn_policy;

// knowledge
#[path = "knowledge/agent_growth.rs"]
pub mod agent_growth;
#[path = "knowledge/distill.rs"]
pub mod distill;
#[path = "knowledge/experience.rs"]
pub mod experience;
#[path = "knowledge/learning.rs"]
pub mod learning;
#[path = "knowledge/memory.rs"]
pub mod memory;
#[path = "knowledge/principle.rs"]
pub mod principle;
#[path = "knowledge/reflect.rs"]
pub mod reflect;
#[path = "knowledge/room_knowledge.rs"]
pub mod room_knowledge;
#[path = "knowledge/skills.rs"]
pub mod skills;
#[path = "knowledge/promotion.rs"]
pub mod promotion;

#[path = "knowledge/compact.rs"]
pub mod compact;

// strategies
#[path = "strategies/adaptation/mod.rs"]
pub mod adaptation;
#[path = "strategies/adaptation_loop.rs"]
pub mod adaptation_loop;
#[path = "strategies/algorithm_eval.rs"]
pub mod algorithm_eval;
#[path = "strategies/algorithms.rs"]
pub mod algorithms;
#[path = "strategies/debate.rs"]
pub mod debate;
#[path = "strategies/decompose.rs"]
pub mod decompose;
#[path = "strategies/episode.rs"]
pub mod episode;
#[path = "strategies/improve.rs"]
pub mod improve;
#[path = "strategies/plan_quality.rs"]
pub mod plan_quality;
#[path = "strategies/policy_patch.rs"]
pub mod policy_patch;
#[path = "strategies/preflight_fixture.rs"]
pub mod preflight_fixture;
#[path = "strategies/procedure.rs"]
pub mod procedure;

#[path = "strategies/obligation_repair.rs"]
pub mod obligation_repair;

#[path = "strategies/program.rs"]
pub mod program;

#[path = "strategies/reasoning.rs"]
pub mod reasoning;

// desktop
#[path = "desktop/mod.rs"]
pub mod desktop;

// integrations
#[path = "integrations/attachments.rs"]
pub mod attachments;
#[path = "integrations/bridge.rs"]
pub mod bridge;
#[path = "integrations/agent_bridge.rs"]
pub mod agent_bridge;
#[path = "integrations/browser.rs"]
pub mod browser;
#[path = "integrations/channel_adapter.rs"]
pub mod channel_adapter;
#[path = "integrations/cli_model.rs"]
pub mod cli_model;
#[path = "integrations/code_index.rs"]
pub mod code_index;
#[path = "integrations/codex_oauth.rs"]
pub mod codex_oauth;
#[path = "integrations/dev.rs"]
pub mod dev;
#[path = "integrations/discord.rs"]
pub mod discord;
#[path = "integrations/extensions/mod.rs"]
pub mod extensions;
#[path = "integrations/gateway.rs"]
pub mod gateway;
#[path = "integrations/mcp.rs"]
pub mod mcp;
#[path = "integrations/models.rs"]
pub mod models;
#[path = "integrations/oauth.rs"]
pub mod oauth;
#[path = "integrations/personas.rs"]
pub mod personas;
#[path = "integrations/room_state.rs"]
pub mod room_state;
#[path = "integrations/rooms.rs"]
pub mod rooms;
#[path = "integrations/telegram.rs"]
pub mod telegram;
#[path = "integrations/owner_relay.rs"]
pub mod owner_relay;

#[path = "integrations/delegation_worktree.rs"]
pub mod delegation_worktree;

// operations
#[path = "operations/backup_keys.rs"]
pub mod backup_keys;
#[path = "operations/maintenance.rs"]
pub mod maintenance;
#[path = "operations/remote_backup.rs"]
pub mod remote_backup;
#[path = "operations/vault_rotation.rs"]
pub mod vault_rotation;
#[path = "operations/restore_transaction.rs"]
pub mod restore_transaction;
#[path = "operations/jobs.rs"]
pub mod jobs;
#[path = "operations/team_remote.rs"]
pub mod team_remote;
#[path = "operations/wake.rs"]
pub mod wake;
#[path = "operations/goal_loop.rs"]
pub mod goal_loop;
#[path = "operations/job_control.rs"]
pub mod job_control;
#[path = "operations/ladder.rs"]
pub mod ladder;
#[path = "operations/stage_hij.rs"]
pub mod stage_hij;
#[path = "operations/resident_dispatch.rs"]
pub mod resident_dispatch;
#[path = "operations/golden_runner.rs"]
pub mod golden_runner;
#[path = "operations/relay_wire.rs"]
#[allow(dead_code)] // server half runs in dominion-relay bin, client half here
pub mod relay_wire;
#[path = "operations/relay_bridge.rs"]
pub mod relay_bridge;
