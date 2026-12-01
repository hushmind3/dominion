# branch3 handoff — 2026-12-02

User directive: delete the old in-house agent harness and replace its operation entirely with Pi, not a parallel Pi wrapper. Scope remains only branch3.

Committed:
- Pi SDK 1.7.0 process package and JSONL tool bridge in pi-bridge/.
- Native SDK/job execution no longer calls ReActLoop; native_agent.rs reexports pi_agent.rs::run.
- pi_agent.rs routes the pinned model, exposes existing native tool catalogue through Pi custom tools and preserves Rust tool approval, write-ahead operation intent and acceptance verification.
- docs/PI-MIGRATION.md records actual boundary, installation and limits.

NEXT MUST DO:
1. Compile and run basic native no-tool task and host tool write/read fixture. Fix actual Pi SDK 1.7.0 import and API type errors; do not claim tests passed before observed.
2. Move conversation/chat/runtime.rs, including Room, to the same Pi SDK model loop. Reuse one product-owned identity/history/approval mechanism; remove the old upper loops.
3. Remove unused Rust ReActLoop/planner crates and old prompts after all live entry points no longer import them, preserving existing product APIs, UI, memory, accounts and stored records.
4. Cache A/B: use identical prompt and provider/model, record provider-reported input/cache-read tokens; optimize Pi prompt prefix and context, and measure against existing reported 18%.
5. Package Node + Pi runtime on macOS/Windows and exercise shutdown, cancellation, approval, crash reconciliation and session continuity.

Current status: source-level **native-job switch only**, not a product-wide complete migration.
