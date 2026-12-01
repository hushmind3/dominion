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

## 2026-12-02 Pi 전환 후 실행 경계 복원
- 그룹방/일반 채팅 Pi 세션 키를 모드·에이전트별로 분리. 기존 공용 복구 포인터는 사용하지 않으며 저장된 사용자/에이전트 대화에서 새 Pi 세션을 구성한다. `df796f65`.
- 준비된 그룹 문맥 보존, 숨겨진 도구 실행 시 실제 도구 이름·인자 및 결과의 UI/검증 이벤트 전달. `7e4993de`.
- Pi 1.7.0의 `ModelRuntime.streamSimple` 경계에서 요청 전 모델/스텝/토큰/시간 예산 검사를 수행한다. 요약/압축도 동일 스트림에서 계수한다. Rust가 호출 제한과 동시성 permit을 승인하고 종료 시 반환한다. 일반 채팅은 1회 모델 요청만 허용하고 자동 압축은 끈다.
- 선택한 추론 강도를 Pi SDK의 실제 모델 지원 목록으로 검사하여 반영한다. Pi 내부 finishTurn 훅을 보존한다. 초과 또는 응답 불명 상태는 재시도하지 않는다.
- 새 `pi-bridge/policy.test.mjs`를 빠른 CI에 연결하고 데스크톱 번들에 policy 모듈을 포함한다.
- 근거: [Pi v1.7.0 고정 리비전](https://github.com/earendil-works/pi/tree/fb0fe823539f6d04850f6e34748c01f01f212e1f) (MIT), `packages/coding-agent/src/core/sdk.ts`, `core/model-runtime.ts`, `core/agent-session.ts`, `packages/agent/src/agent-loop.ts`, `types.ts`, `packages/ai/src/utils/event-stream.ts`. 검색 2026-12-02: Pi SDK 1.7.0 / finishTurn / prepareRequest / streamSimple. 일반 prepareRequest는 대화 모델 요청만 포괄하므로 압축까지 같은 경계에서 제한하는 모델 런타임 스트림 래퍼를 선택했다.
- 현재 환경에는 Cargo 및 저장소 clone 네트워크가 없어 Rust/실제 Pi 통합·설치 검증은 미완료. 원본 Pi 코드 검토 및 원격 커밋과 로컬 단위 검증을 구분한다. 실제 공급자 cache/cost 비교, Codex/CLI 호환 경로, 폐기 provider 코드 참조 감사도 남았다.
