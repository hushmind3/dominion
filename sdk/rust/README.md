# DOMINION Rust SDK — branch3 Pi runtime

The former embedded Rust `Kernel` and `dominion_agent_sdk::native::run` **were deleted** during the Pi harness migration. They are not supported API entry points.

DOMINION now exposes autonomous tasks through its running Rust HTTP host with the pinned Pi SDK engine. `dominion_sdk::Dominion` is the Rust HTTP/SSE client; `dominion_sdk::harness` re-exports portable action/receipt/status/authorization contracts, **not** an executable agent planner.

## Development

```sh
npm install --prefix pi-bridge --ignore-scripts
cargo check --locked --workspace
cargo test --locked -p dominion-sdk --lib
```

Configure a model/provider using DOMINION's UI or API, then use the SDK to create jobs and inspect runs, receipts and messages. The Rust host owns durable execution, identity, approval, tool argument validation and evidence verification. Pi owns model calls and tool iteration through `src/host/execution/pi_agent.rs`.

For exact SDK method and argument types, use [sdk/rust/src/lib.rs](src/lib.rs). TypeScript clients are documented at [sdk/typescript](../typescript/README.md). [Execution architecture](../../docs/HARNESS.md).

No new model-cache percentage or cross-platform packaging result is claimed without measured evidence.
