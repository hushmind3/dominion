# DOMINION branch3 development

**MANDATORY INCIDENT CONTEXT:** Read [why branch3 was wiped](docs/INCIDENT-BRANCH3-RESET-2026-12-02.md) before making architectural decisions. The reset was caused by the prior assistant repeatedly failing to implement the user's explicit demand for a COMPLETE Pi-native migration, not an arbitrary owner preference. Do not conceal that failure behind "owner decision", restore the old Rust wrapper, or claim completion for partial changes.

Branch3 is an intentionally fresh Pi-native implementation. Do not restore the deleted Rust harness, its hidden model loops, or the old Node JSONL bridge. The official @earendil-works/pi-durable 1.7.0 owns dialogue, compaction, tool tasks and usage; @earendil-works/pi-ai owns providers.

Only edit branch3. Do not merge or force-update other branches. Keep commits tested and update docs/HANDOFF.md. Node 24 CI installs exact pinned packages. Server is localhost-only by default; owner approval must gate external effects in future integrations. Keep secrets out of commits. Product goal remains a model-agnostic general agent with robust memory, tools, collaboration and UI, measured by real task completion.

Start from source and pinned upstream documentation, not historical Rust architecture.
