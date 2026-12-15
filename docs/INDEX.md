# DOMINION documentation

## Architecture and contracts
- [Core runtime architecture](../ENGINE.md)
- [Agent harness and execution contract](HARNESS.md)
- [Core / Harness / Strategies ownership and endpoint capability rules](CORE-ALGORITHM-BOUNDARY-2026.md)
- [Versioned Run/Event replay and SDK contract](RUN-EVENT-CONTRACT-2026.md)
- [Extension host boundary (2026-11-20)](EXTENSION-HOST-2026-11-20.md)
- [Remote worker and lease transport](REMOTE-WORKER-2026.md)
- [Harness design rationale (설계 2.4)](DOMINION-HARNESS-MASTER-DESIGN.md)

## Design records
- [Harness research: common contract + gaps (2026-12-11)](HARNESS-RESEARCH-2026-12-11.md)
- [Agent basics: structured web search, output compaction, worker plan memo (2026-12-13)](AGENT-BASICS-2026-12-13.md)
- [Harness completion design: D1-D6 + step plan (2026-12-11)](HARNESS-COMPLETION-2026-12-11.md)
- [Desktop control layer: computer tool + user-profile browser (2026-12-12)](DESKTOP-CONTROL-2026-12-12.md)
- [Browser control rewrite: SPA forms, hit testing, native typing (2026-12-12)](BROWSER-SPA-CONTROL-2026-12-12.md)
- [Room control: utterance dials, budgets, memory (2026-12-11)](ROOM-CONTROL-2026-12-11.md)
- [Persistent memory: audit and staged design](MEMORY-PERSISTENCE-2026.md)
- [Experience generalization](PRINCIPLE-GENERALIZATION.md)
- [Local experience retrieval](LOCAL-RERANKER.md)

## Measurements
- [Local memory embedding comparison (2026-11-29)](MEMORY-EMBEDDING-BENCHMARK-2026-11-29.md)
- [Token comparison (2026-11-29)](TOKEN-COMPARISON-2026-11-29.md)
- [Algorithm measurements (2026-11-06)](ALGORITHM-MEASUREMENTS-2026-11-06.md)
- [Real free-API + local model experiment (2026-11-06)](REAL-MODEL-EXPERIMENT-2026-11-06.md)
- [Research reports and experiment evidence](research/README.md)

## Product and setup
- [Getting started](GETTING-STARTED.md)
- [Native desktop (Tauri)](DESKTOP.md)
- [Account connections](ACCOUNT-CONNECTIONS.md)
- [Frontend design system](FRONTEND-DESIGN-SYSTEM.md)
- [Super MCP notes](SUPER-MCP.md)
- [Rust core](../crates/dominion-core/README.md)
- [TypeScript client](../packages/sdk-typescript/README.md)

## Current scope
Rust execution, verification, approval, cancellation, delegation, recovery and persistent history. Media creation uses optional external MCP adapters. Independent RSI campaigns, auto-selection and auto source adoption were removed.

## 2026-12-13 정리
아래 문서는 완료된 작업 일지·폐기된 브랜치(`codex/native-memory-harness`, `dominion-sub`) 점검 기록·현재 계약으로 대체된 중복 설계안이라 저장소에서 덜어냈다. 내용은 git 이력에 남아 있다.

- H0-H10 진행/상태 기록 11건 (`H0-BASELINE`, `H2-PROGRESS`, `H3-H6-PROGRESS`, `H3-H10-STATUS`, `H4-RUN-LEASE`, `H4-WAKE-REDUCER`, `H7-SMOKE-RESULT`, `H8-CANARY`, `H8-CLOSED-LOOP`, `H9-POLICY-SLOTS`, `H10-DURABLE-EVENTS`)
- `HARD-PROBLEMS-2026-11-05`, `S0-S4-CONTRACT-AUDIT-2026-11-05`, `DESIGN-2.4-IMPLEMENTATION-2026-11-06`, `BRANCH-AUDIT-2026-11-09`
- `HARNESS_DESIGN_2026`(→ `HARNESS.md`), `RUST-THREE-LAYER-ARCHITECTURE-2026`(→ `CORE-ALGORITHM-BOUNDARY-2026.md`), `NEW-PROJECT-STRUCTURE`(제안서, 실제 구조로 대체)
