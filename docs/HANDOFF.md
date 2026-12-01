# branch3 handoff — Pi-only migration, 2026-12-02

The user chose to replace the custom Rust agent harness entirely with the Pi SDK and delete legacy executable code.

- Active Chat/Room/native job loops route to Pi only.
- Old Rust chat, ReActLoop and native embedding implementation deleted.
- Read-only trace replay preserved under `crates/dominion-agent-sdk/src/replay.rs`.
- Old legacy algorithmId values are aliases accepted by API admission; execution is Pi.
- Rust still owns authority, tool permissions, effect journals, memory and verification.
- Browser integration succeeded prior to legacy-code removal; latest deletion needs compilation and regression checks.

Next: fix any post-deletion compiler and stale test contracts, exercise real browser approvals and cancellation, bundle Pi/Node for releases, and measure provider-side prompt-cache hits and token costs.

## 2026-12-02 additional Pi work
- Replaced the obsolete planner test filter in the product CI workflow.
- Updated the OpenAI-completions SSE explanation fixture and added tool-free explanation catalog selection.
- Bundle Node + Pi SDK dependencies with Tauri resources and pass explicit sidecar paths to the Rust host (platform installer builds not yet observed).
- Plain-chat Pi model-call limit, thinking/reasoning metadata, per-turn usage, paid cancellation review fence and explicit new-turn Pi session rotation.
- Restore owner/agent/room system and dynamic context, scoped memory IDs, room usage breakdown and input image capabilities.
- Owner-authorized progressive tool search/invocation added for large catalogs with original Rust host schema/approval checks; targeted regression tests still required.
- Historical README/SDK/ENGINE/HARNESS references updated to declare Pi's active ownership and removed Rust loop API.

- Disabled Pi automatic paid model retries; unknown provider outcomes must be manually reconciled rather than silently retried.

## 2026-12-02 Pi child settlement fix

- Bounded the Pi child wait and the stderr diagnostics reader in `src/host/execution/pi_agent.rs`. If the bridge refuses to exit after the JSONL stream settles, Rust sends a kill request and reaps with a second bounded wait; a stuck stderr reader is aborted instead of blocking the job indefinitely.
- Commits: `c4aa8d59`, `481262a6`.
- Source-level change committed; Rust compilation, cancellation integration and platform release packaging remain unverified this session.
