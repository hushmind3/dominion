# branch3 handoff — Pi-only migration, 2026-12-02

The user chose to replace the custom Rust agent harness entirely with the Pi SDK and delete legacy executable code.

- Active Chat/Room/native job loops route to Pi only.
- Old Rust chat, ReActLoop and native embedding implementation deleted.
- Read-only trace replay preserved under `crates/dominion-agent-sdk/src/replay.rs`.
- Old legacy algorithmId values are aliases accepted by API admission; execution is Pi.
- Rust still owns authority, tool permissions, effect journals, memory and verification.
- Browser integration succeeded prior to legacy-code removal; latest deletion needs compilation and regression checks.

Next: fix any post-deletion compiler and stale test contracts, exercise real browser approvals and cancellation, bundle Pi/Node for releases, and measure provider-side prompt-cache hits and token costs.
