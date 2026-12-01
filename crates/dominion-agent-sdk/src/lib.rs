//! Stable DOMINION Rust SDK facade. No agent turn loop or database.
//! The executable agent, scheduling and checkpoint engine is upstream Pi Durable.
pub use dominion_agent_runtime as runtime;
pub use dominion_agent_runtime::run_contract::{RunPhase,RunRef,RunSurface,RunTransition,
    RoomEvent,RoomAgentBinding,RunEvent,RUN_CONTRACT_VERSION};
pub use dominion_agent_runtime::{Action,Receipt,Strategy,ToolSpec,BoxFuture,Limits,
    CriterionKind,Criterion,RunRequest,Decision,Status,CheckResult,Snapshot};
pub use dominion_agent_runtime::schema::validate_arguments;
pub mod replay; // Read-only durable trace reconstruction, never a model/tool loop.
