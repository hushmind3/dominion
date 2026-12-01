# DOMINION branch3 — Pi harness replacement (2026-12-02)

## Active execution path

- Native SDK/jobs: src/host/execution/native_agent.rs -> pi_agent.rs -> pi-bridge/runner.mjs.
- Chat, plain Chat, Room: src/conversation/chat/runtime.rs -> runtime/pi_chat.rs -> the **same** pi_agent::run_with_sink -> Pi SDK.
- Pi 1.7.0 owns model generation, context/session management, compaction, tool iteration and retries. No active product entry invokes the old Rust ReActLoop.
- Rust remains the host for UI, accounts, Vault, memory retrieval, approvals, allowed tools, effect write-ahead receipts and DOMINION storage. These are not second agent loops.

## Installation and model routes

Requires Node >=22.19 and: `npm install --prefix pi-bridge --ignore-scripts`.
The Pi SDK version is pinned in pi-bridge/package.json; a dependency lockfile and release bundling are still outstanding. Override executable with DOMINION_PI_NODE and sidecar path with DOMINION_PI_BRIDGE.

A selected OpenAI Chat Completions or Anthropic Messages-compatible route is serialized to the Pi models.json config. Its key is supplied by the Vault via child environment, never written as literal JSON. Codex CLI and incompatible transports are rejected rather than misrepresented as supported.

## Cache measurement

Pi's own session.getSessionStats() records input, output, cacheRead and cacheWrite tokens. The bridge now also emits **per-turn delta** (turnTokens) to prevent counting all preceding Pi chat messages again. DOMINION stores these fields in nativePiStats and emits nativePiStats.turnTokens.
**The previous 18% cache hit baseline has not been remeasured against a real provider.**

## Important migration gaps

- The old Rust chat/algorithm functions remain physically present for existing tests and non-harness library APIs. Their active product entry has been rerouted, but dead code removal is not finished.
- Pi chat sessions now seed up to 50 recent DOMINION user/assistant messages only when the corresponding Pi session is empty. Historical tool receipts and rich media are not imported into Pi; the DOMINION database remains authoritative for those records. New Pi chat uses per-agent persistent Pi sessions.
- Chat attachment conversion is not yet implemented; the Pi chat adapter explicitly rejects unsupported attachments rather than silently ignoring them.
- External tool contracts, exact multi-turn crash reconciliation, provider billing, SDK dependency packaging, real Pi integration tests, browser/SSE compatibility and native cache results need verification. Pi by itself does not implement DOMINION's effect authorization.
- Existing source architecture tests asserted the old Rust ReActLoop must run. They have been rewritten to assert Pi's active route, rather than pretending the old engine is still active.

Status: **Pi is the sole active product-level agent loop in source. Full cleanup, installation and runtime verification incomplete.**
