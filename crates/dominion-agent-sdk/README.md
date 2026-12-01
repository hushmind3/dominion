# DOMINION portable host contracts and read-only trace replay

This crate exports run/receipt/tool schemas, durable journal and host dispatch
contracts, plus historical evidence replay. **It no longer ships or starts the
retired Rust ReAct agent loop or its parallel Native embedding engine.**

The active autonomous agent runtime is the pinned Pi SDK process in
`pi-bridge/runner.mjs`, invoked by `src/host/execution/pi_agent.rs`. External
Rust clients use the `sdk/rust` DOMINION HTTP SDK for Pi-backed jobs.
Approval, effects and verification remain in the DOMINION host.
