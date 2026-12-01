# DOMINION branch3 Pi agent harness contract — 2026-12-02

**Pi is the only active agent/model/tool iteration loop.** The former DOMINION Rust ReActLoop, independent native embedding runner and duplicated Chat upper loops have been deleted. The app preserves Rust-owned authorization and durable business effects.

## Physical execution

```text
Chat / Room → runtime/pi_chat.rs ──┐
Jobs / Rust SDK → native_agent.rs ─┤
                                  ↓
                         host/execution/pi_agent.rs
                                  ↓ process JSONL
                             pi-bridge/runner.mjs
                                  ↓
                      @earendil-works/pi-coding-agent
                                  ↕
            Rust host authorization / tool receipts / approval
```

Pi owns model streaming, assistant reasoning, tool iteration, persistent context sessions, compaction and retry behavior. It cannot directly execute the user's machine tools; the bridge only exposes typed custom tools, and Rust validates current permissions and arguments before performing each effect.

### Authority and effect journal

Host freezes the owner-allowed tool catalogue and enforces schema validation at execution time. It journals intent under `execution_operation` **before** running a tool, obtains human approval where required, and settles a receipt. Unknown effects and interrupted paid calls require review rather than silent replay. Model sessions live in Pi session storage; canonical accounts, memory, original files, approvals and run status remain in SQLite.

When a large tool catalogue would destabilize provider prefix caching, Pi receives bounded `dominion_tool_search` and `dominion_tool_call` schemas. The host may disclose a subset of allowed tools; an invoked hidden tool must have been disclosed first, and it still passes the original host authorization, schema and approval fences.

### Sessions and limits

Chat+Room Pi sessions persist across turns and can import up to 50 recent DOMINION user/assistant messages the first time. New explicit work after an unsettled paid operation is assigned a fresh Pi session ID to avoid replay. Per-turn usage tracks uncached input, cache read, cache write and output separately. Historical 18% prompt-cache hit rate is not a verified new measurement.

### Limits of verification

Live browser and SDK tests passed at an earlier Pi-only commit. The newest edits require their own regression check. macOS/Windows packaging is staged in source but has not been validated by actual signed installers. Provider support is limited to configured compatible endpoints and owner-approved tools.

[Migration and remaining checks](PI-MIGRATION.md) · [Rust host and boundaries](../ENGINE.md)
