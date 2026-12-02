# branch3 — fresh Pi-native bootstrap (2026-12-02)

## Owner decision
The previous branch3 contents were deliberately erased (parent commit 771ad2d4). Build Pi first from a blank branch, not a Rust host with Pi embedded. Do not resurrect deleted files. Other branches remain separate.

## Actual implementation
- Packages pinned to official @earendil-works/pi-durable, pi-ai, chord and pi-codemode 1.7.0; Node >=22.19.
- src/models.mjs: official built-in provider registrations or standard Ollama OpenAI-compatible provider.
- src/engine.mjs: one durable SQLite-backed Harness per session in a long-lived Node process. Pi root handles model generation, tool tasks, history, code mode, compaction and usage. Pi-native read-only tools by default, optional full coding tools for trusted local use.
- src/http.mjs: local-only HTTP API plus SSE subscription to Pi conversation views. No Rust compatibility facade.
- web/: minimal desktop/mobile console. Sessions and usage query official Pi APIs.
- test/: config, HTTP and genuine SQLite/HTTP mock model integration. Github workflow installs packages in CI.

## Validation status
The application source and installation workflow are committed. Local container Node v22.16.0 is below upstream >=22.19.0 requirement and cannot resolve registry.npmjs.org (EAI_AGAIN), so no claim that actual npm installation or Pi integration has succeeded locally. GitHub CI is the authoritative integration attempt; inspect the run result before claiming it works.
Verify npm install, npm run check, npm test with PI_INTEGRATION_TEST=1; fix errors without replacing official Pi APIs.

## What remains
This is a clean Pi-first **foundation**, not a full recreation of DOMINION: persistent idempotency after host crash, owner approvals for effects, model/cost budgets, durable multi-agent coordination, searchable long-term memory, skills/MCP, desktop packaging and richer UI are not complete. Preserve Pi's own transcript and tasks; implement only genuinely missing product capabilities around it. Do not fake task success.

## Bootstrap follow-up (same session)
- Confirmed GitHub HEAD contains all 20 new files and exact Pi 1.7.0 package entries; source-level syntax checked with V8 parsing (module import.meta separately normalized for the parser). This is not an npm installation or typecheck.
- Fixed SSE watch lifetime: tie cleanup to ServerResponse.close rather than IncomingMessage.close; the latter can fire immediately after reading the GET request. Added an HTTP streaming regression test.
- Commits: 135815a2 initial Pi-native engine, 0628e5cc console/tests/CI, 15005d5c SSE lifecycle fix, 9927a15a SSE lifetime test.
- GitHub checks API currently returns no statuses and the available workflow lookup exposes no matching run. Do not infer CI passed or failed. Local npm registry is unreachable (EAI_AGAIN), so the Pi packages were declared and the remote installation workflow submitted, but actual dependency installation is not verified here.
