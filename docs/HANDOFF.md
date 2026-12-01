# branch3 handoff — 2026-12-02

User directive: replace old in-house harness outright with Pi; preserve DOMINION product data and tools, not its old agent loops.

Branch HEAD prior to this documentation update: fb98480658b3f91c5ab6cc99cd5887582db57d72.
Pi 1.7.0 now executes all active native jobs, Chat, plain Chat and Rooms. See docs/PI-MIGRATION.md.

Next steps:
1. Check GitHub Actions build and fix real Pi SDK dependency/import/runtime errors.
2. Install and package pi-bridge and Node for supported macOS/Windows desktop distributions.
3. Test Pi Chat+Room streaming, human approvals, tool effect receipts and local mock model end-to-end. Modernize old ReAct-specific tests to Pi-relevant assertions.
4. Delete dead old Chat loops and Rust algorithm implementations once other non-harness call sites are mapped; preserve data and outward API contracts.
5. Verify the newly added one-time import of up to 50 DOMINION messages, then implement attachment forwarding and richer history/tool-result conversion.
6. Measure provider-reported prompt cache hit ratio against the reported 18% baseline.
7. Validate restart/recovery and cumulative token budget rigorously; unknown effects must be reviewed.

Do not call this fully tested or completely removed until the above is actually done.
