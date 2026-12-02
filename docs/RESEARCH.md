# Pi baseline references — 2026-12-02

Primary upstream source: https://github.com/earendil-works/pi (tag v1.7.0, MIT).
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/durable/README.md — inspected official Harness.open, root, submit, wait, AssistantEntry, SQLite, tools, Code Mode, watches and compaction.
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/durable/package.json — confirmed exact version 1.7.0 and Node >=22.19.
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/durable/src/tools/index.ts — native Pi CodingTools exports and read/write/edit/bash.
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/ai/README.md — inspected built-in providers and createProvider for local Ollama.
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/ai/src/providers/openai.ts — provider factory source.
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/durable/src/storage/sqlite/node.ts — SQLite storage factory.

Selection: Pi Durable 1.7.0, per user's prior decision, for one authoritative transcript/execution. Rejected: restore old DOMINION Rust harness; user explicitly requested full reset and Pi-first reinstallation. Do not infer measured cache rates or performance from source.
