# DOMINION branch3 — Pi-only executable harness (2026-12-02)

## Active runtime

- Chat, plain Chat and Rooms: `src/conversation/chat/runtime/pi_chat.rs`.
- Native jobs and SDK runs: `src/host/execution/pi_agent.rs`.
- Both execute `pi-bridge/runner.mjs` using the pinned Pi SDK, with the Rust host mediating user-approved tools.
- UI, model credentials, accounts, memory, tool effects, durable SQLite journals and owner authorization remain Rust-owned.

## Code removed

Retired Rust ReActLoop and standalone Native embedding engine were deleted, not merely bypassed. The old chat turn, plain turn, tool discovery, planning, workflow program, adaptation, kernel bridge, and their loop-specific tests are also removed. The former `dominion-agent-algorithms` Cargo package is gone.

`crates/dominion-agent-sdk` now exports **portable types, durable authority contracts, host-side dispatch and read-only historical trace replay**. It cannot launch an alternative agent planner. Users of the old embedded Rust `native::run` API must migrate to the `sdk/rust` HTTP client targeting DOMINION's Pi-backed jobs.

## Runtime setup

Node >=22.19. Install `pi-bridge` dependencies with `npm install --prefix pi-bridge --ignore-scripts`. Production OS packaging of Node/Pi as a verified sidecar is not finished.

Owner-approved Skills are bound into the current Pi turn, removed from subsequent turns after revocation. Images, PDF extracted text and UTF-8 attachments are forwarded. Existing conversation transcripts seed an empty Pi session once.

## Open validation

The Pi browser->Rust->model->SQLite integration passed before the old kernel's physical removal. New post-deletion build, Rust tests, restart/cancellation/approval and release packaging must be verified. Old tests asserting Rust ReAct behavior were removed or replaced by Pi/host tests rather than re-enabling the retired loop.

Provider-reported Pi token and cacheRead/cacheWrite statistics are persisted per turn. **No new measured cache-hit percentage is available**; the old 18% baseline is not a verified improvement.

Additional cleanup: the obsolete Rust paid-model turn dispatcher (`crates/dominion-agent-runtime/src/drive.rs`) and its `AgentLoop`/`AgentPorts` kernel-embedding API are removed; Pi exclusively owns model requests.
