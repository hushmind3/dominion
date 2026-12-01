//! Stable DOMINION Rust SDK facade. No agent turn loop or database.
//! Executable policies are provided by the separate algorithms crate;
//! the trusted contracts, authority fences and scheduling live in runtime.
pub use dominion_agent_runtime as runtime;
pub use dominion_agent_runtime::run_contract::{RunPhase,RunRef,RunSurface,RunTransition,
    RoomEvent,RoomAgentBinding,RunEvent,RUN_CONTRACT_VERSION};
pub use dominion_agent_runtime::{Action,Receipt,Strategy,ToolSpec,BoxFuture,Limits,
    CriterionKind,Criterion,RunRequest,Decision,ModelReply,ModelTurn,Model,
    Tools,Evidence,Journal,DispatchResult,Dispatcher,Status,CheckResult,Snapshot,
    AgentPorts,AgentLoop,dispatch_batch,dispatch_fence,DispatchFence,HarnessDrive,DriveAdmission,
    ModelAttempt,dispatch_model_turn,settle_model_turn,settle_rejected_model_turn};
pub use dominion_agent_runtime::schema::validate_arguments;
pub mod replay; // Read-only durable trace reconstruction, never a model/tool loop.
