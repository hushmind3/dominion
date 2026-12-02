# branch3 — fresh Pi-native bootstrap (2026-12-02)

## 초기화의 실제 원인 — 필독
**branch3 초기화는 사용자의 임의적인 설계 변경이 아니다.** 이전 어시스턴트가 'Pi로 전면 교체' 지시를 반복해서 불완전하게 이행하고 Rust 래퍼를 잔존시켜 사용자가 분노한 결과이다. 사용자가 빈 브랜치로 다시 시작하라고 명령했고 어시스턴트가 `771ad2d4`로 전부 삭제했다. 사용자 책임으로 돌리거나 단순히 Owner decision으로 축약해서는 안 된다.

**원인, 실제 사용자 발언, 부분 수정 누적, 삭제 및 재설치 커밋, 기록 누락까지:** [초기화 사건 경위](docs/INCIDENT-BRANCH3-RESET-2026-12-02.md)

## 새 시작 지시
빈 branch3에서 Pi 원본 중심으로 재구축한다. 기존 Rust 하네스·Node 브리지·중복 실행기를 복원하지 않는다. 다른 브랜치는 별도다.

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
This is a clean Pi-first **foundation**, not a full recreation of DOMINION: model/cost budgets, owner approval audit/recovery across host crashes, durable multi-agent coordination, searchable long-term memory, skills/MCP, desktop packaging and richer UI are not complete. Preserve Pi's own transcript and tasks; implement only genuinely missing product capabilities around it. Do not fake task success.

## Bootstrap follow-up (same session)
- Confirmed GitHub HEAD contains all 20 new files and exact Pi 1.7.0 package entries; source-level syntax checked with V8 parsing (module import.meta separately normalized for the parser). This is not an npm installation or typecheck.
- Fixed SSE watch lifetime: tie cleanup to ServerResponse.close rather than IncomingMessage.close; the latter can fire immediately after reading the GET request. Added an HTTP streaming regression test.
- Commits: 135815a2 initial Pi-native engine, 0628e5cc console/tests/CI, 15005d5c SSE lifecycle fix, 9927a15a SSE lifetime test.
- GitHub checks API currently returns no statuses and the available workflow lookup exposes no matching run. Do not infer CI passed or failed. Local npm registry is unreachable (EAI_AGAIN), so the Pi packages were declared and the remote installation workflow submitted, but actual dependency installation is not verified here.

## 2026-12-02 Pi-native approval + deterministic artifact verification
**Implemented in branch3 only:**
- Official `ToolTask.beforeTool` hook blocks `write`, `edit`, `bash`, `powershell` until the owner explicitly approves the specific validated tool call. Nested Code Mode tool invocations flow through the same upstream Pi hook. Abort/timeout/host close/explicit rejection all fail closed. Unreviewably long arguments are rejected. Read-only remains the initial configuration; no implicit mutation authority.
- `GET /api/approvals` and `POST /api/approvals/:uuid` serve owner confirmation from the local browser; a new UI panel displays the exact command arguments with one-shot allow/deny controls. HTTP Host filter blocks DNS rebinding attempts. Decisions are NOT replayed after process restart.
- `src/verification.mjs`: owner-defined checks `fileExists`, `fileAbsent`, `fileContains`, `fileSha256`, up to 8. After Pi settles its native submission, the app checks the actual file, bounds reads to 16 MiB, and enforces canonical workspace paths/symlink containment. Missing/incorrect files yield status `verification_failed` / HTTP 422 regardless of the model's "done" response. Without explicit checks `verified:null` and only conversational completion is claimed.
- Pi tool-result messages are projected separately from assistant/user text into the UI; the model's narrative is not silently counted as execution evidence.
- Tests: independent approval gate timeout/deny/allow/abort, filesystem content/SHA256/traversal, API statuses, genuine Pi Durable SQLite mock-provider acceptance and requestId dedup after reopen, genuine Pi native write with denial and approval.

**Validation actually performed:** Local Node v22.16 isolated deterministic approval/verification smoke checks: 3/3 passed (on mirrored standalone source). GitHub files passed static V8 syntax parse (actual modules not loaded). Those DO NOT constitute upstream Pi runtime integration. Current container cannot reach npm registry (EAI_AGAIN), and Node 22.16 is below the 22.19 minimum. New Pi/SQLite integration and remote GitHub Actions result remain unverified here. Do not report CI pass or full product completion.

**Primary next work:** get official dependency install + full native Pi integration passing on Node 24; eliminate any fixture/API mismatch; durable owner approval receipt and failure reconciliation; model/turn cost guard; real multi-agent tasks, scoped memory and Skills/MCP.

## 2026-12-02 Pi-first deeper implementation
- `src/subagent.mjs`: upstream-native `delegate_task` Pi tool. Parent ToolTask owns a child Pi conversation; replay-safe repeated invocations reattach to the same child and same requestId. Child cannot delegate recursively; its result is read from Pi's committed child `AssistantEntry` through a session transaction.
- `src/engine.mjs`: each SQLite session has its own registry and approval gate, so parent **and all owned children** share the same owner consent scope. Calls `harness.resume()` for committed unfinished tasks, and `root.abort()` for user cancellation. No Rust worker or alternate agent execution state machine.
- `src/memory.mjs`: session-scoped Pi document for long-term owner-approved memory, `remember`, `memory_search`, `forget_memory`, and native prompt section. Prevents a separate DOMINION memory database. Memory edits require owner approval; session-local scope prevents cross-owner leakage.
- `src/budget.mjs`: official Pi `GenerationTask.beforeRequest` hook reads Pi `UsageDoc` and stops **further** model requests when cumulative conversation tokens exceed configured threshold. This is an admission ceiling; it does not promise a provider's last generation cannot cross it.
- `src/audit.mjs`: before any mutating tool is permitted, fsync a one-shot decision receipt with SHA-256 of exact requested arguments. The audit deliberately omits raw command and file body; failed fsync fails the tool approval. SHA-256 on ordinary file checks stays optional.
- API/UI: native Pi abort, memory inspector, approval decisions, token budget, structured JSON acceptance. `jsonFieldEquals` verifies parsed JSON field types/values; textual substring matches in malformed JSON no longer pass the structured evaluation.
- `scripts/evaluate.mjs` + `evaluation/cases.json`: opt-in manual, real-model acceptance tasks for note, webpage and JSON. No fabricated benchmark score, and the harness cannot autonomously bypass tool approvals.
- Source parse checked via V8 for changed backend/UI/tests; isolated local Node 22.16 approval/file verification smoke tests 3/3 passed. **Not** a real upstream Pi integration pass. npm registry unreachable and official Pi needs Node 22.19+. Github commits reflect code; connected Actions tool currently cannot verify full CI run for branch pushes. Real approval/subagent/SQLite E2E and production platform testing remain open.
- No other branches modified or merged.

## Next validation blockers
- Execute Node 24 `npm install`, `npm run check`, `PI_INTEGRATION_TEST=1 npm test` in an internet-enabled runner; reconcile any incompatibilities with upstream Pi 1.7.0 without restoring the old Rust harness.
- Durable unknown-outcome provider-billing reconciliation and post-crash operator review; Pi's own recovery may retry interrupted **model** requests, so exactly-once billed model calls is **not guaranteed**.
- Skills/MCP integration, production desktop distribution and broad 1st-place benchmark coverage are not yet implemented. Do not describe branch3 as a finished desktop product or verified top score.
