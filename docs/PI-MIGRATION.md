# DOMINION branch3 — Pi-only executable harness (2026-12-02)

## Active runtime

- Chat, plain Chat and Rooms: `src/conversation/chat/runtime/pi_chat.rs`.
- Native jobs and SDK runs: `src/host/execution/pi_agent.rs`.
- Both execute `pi-bridge/runner.mjs` using the pinned Pi SDK, with the Rust host mediating user-approved tools.
- UI, model credentials, accounts, memory, tool effects, durable SQLite journals and owner authorization remain Rust-owned.

## Code removed

Retired Rust ReActLoop and standalone Native embedding engine were deleted, not merely bypassed. The old chat turn, plain turn, tool discovery, planning, workflow program, adaptation, kernel bridge, and their loop-specific tests are also removed. The former `dominion-agent-algorithms` Cargo package is gone.

`crates/dominion-agent-sdk` now exports **portable types, durable authority contracts, host-side dispatch and read-only historical trace replay**. It cannot launch an alternative agent planner. Users of the old embedded Rust `native::run` API must migrate to the `sdk/rust` HTTP client targeting DOMINION's Pi-backed jobs.

## Runtime setup

Node >=22.19. Install `pi-bridge` dependencies with `npm install --prefix pi-bridge --ignore-scripts`. Production OS packaging of Node/Pi as a verified sidecar is not finished.

Owner-approved Skills are bound into the current Pi turn, removed from subsequent turns after revocation. Images, PDF extracted text and UTF-8 attachments are forwarded. Existing conversation transcripts seed an empty Pi session once.

## Open validation

The Pi browser->Rust->model->SQLite integration passed before the old kernel's physical removal. New post-deletion build, Rust tests, restart/cancellation/approval and release packaging must be verified. Old tests asserting Rust ReAct behavior were removed or replaced by Pi/host tests rather than re-enabling the retired loop.

Provider-reported Pi token and cacheRead/cacheWrite statistics are persisted per turn. **No new measured cache-hit percentage is available**; the old 18% baseline is not a verified improvement.

Additional cleanup: the obsolete Rust paid-model turn dispatcher (`crates/dominion-agent-runtime/src/drive.rs`) and its `AgentLoop`/`AgentPorts` kernel-embedding API are removed; Pi exclusively owns model requests.

## 2026-12-02 요청 경계와 호환성
Pi 1.7.0 고정 소스(`fb0fe823539f6d04850f6e34748c01f01f212e1f`, MIT)의 ModelRuntime 스트림 계약을 사용한다. DOMINION은 대화 및 압축 모델 요청 전 예산·동시성·RPM을 승인하고 Pi의 모델/압축/도구 루프를 다시 구현하지 않는다. 모드와 에이전트별 세션 분리, 실제 도구 이벤트, 모델 추론 강도, 단일 일반 채팅 요청 경계를 연결했다. 이 변경의 실제 SDK 통합 검증은 미완료이며 Codex/CLI 호환과 배포 패키지를 별도로 검증해야 한다.

## Further physical cleanup
Removed old Chat provider streams, continuity and Codex WebSocket, native model and cache implementation, program executor and adaptation loop. The old Git revision `9ee848c770bd6092bb077604afe2347f7c6ac210` is the pre-Pi comparison baseline. The active provider facade resolves routes only; Pi owns conversational generation. Host-side product permissions and evidence remain in Rust.

The SDK now uses upstream DefaultResourceLoader, tool_search and codemode for broad authorized tool catalogs. Raw project extensions and independent MCP connections cannot bypass host authority. The previous custom discovery/invocation proxy was deleted. Agent system prompt and tool exposure use upstream Pi directly.

## Pi Durable 백엔드 전환
2026-12-02 사용자 결정으로 Coding Agent 실행 루프를 Durable로 대체. 공식 Pi Durable 1.7.0 SQLite 파일이 대화/생성/도구 작업/압축/사용량의 실행 원장이다. Rust는 외부 효과의 허가와 기존 제품 API projection을 담당한다. 이전 DB와 Git 이력을 보존하며 신규 작업은 Pi Durable 단일 루프를 사용한다. 재개 안전 경계, 실환경 통합 및 나머지 제품 기능의 교체 검증은 아직 완료되지 않았다.

## Pi 네이티브 도구 선택과 남은 백엔드 경계 (2026-12-02)
- 명시적으로 허가된 모든 도구의 필요 여부는 Pi가 판단한다. Rust는 사용자 문장의 형태/키워드로 허가된 도구를 숨기지 않는다.
- 도구 카탈로그는 이름 순으로 결정적으로 정렬하며, 큰 명시적 allowlist에도 Pi의 upstream `tool_search`를 사용한다. 스키마·승인·실행 영수증은 Rust의 소유권 경계다.
- 교체가 끝나지 않은 부분: Rust의 기존 Chat/Room 컨텍스트 구성, UI/실행 기록 projection, 1회 요청마다 Node/Pi 브리지 실행, Codex CLI 공급자 연동, 플랫폼 설치 패키지와 실모델 성능 검증. 이들은 Pi Durable의 대체 실행 루프가 아니라 호스트 통합·제품 경계이며 단계적으로 축소해야 한다.
- 2026-12-02 변경 `87eacaef`, `e5cd1306`, `18bf86cc`. 새 변경의 E2E 결과 미확정.

## Pi-native Room 입출력 교체 (2026-12-02)
- 실제 Pi chat/Room 경로가 `room_context::compile`(Rust 과거 이력 랭킹·토큰 선택)을 더 이상 호출하지 않는다. Room static identity만 `pi_system_prompt`에서 호스트 데이터로 작성하고 Pi Durable 자체 transcript를 재사용한다. 빈 Pi 세션일 때에는 기존 owner/actor 대화를 1회 이관한다.
- Rust는 현재 요청 기준 동료 발언, 외부 참가자 발언, 공유 상태, 확정 주인 상태, 승인된 기억과 workboard만 **참고 데이터**로 준다. 신규 사용자 발화는 Pi root.submit로 1회 전달된다. 과거 데이터·영수증·권한은 삭제하지 않았다.
- Pi가 해야 할 대화 압축 및 이력 선택을 Rust가 다시 결정하지 않으며, 호스트가 해야 하는 참여자별 데이터 권한·근거 출처만 별도 관리한다.
- 미완료: 전체 제품 통합/실모델 E2E, 런타임 상주형 Pi Sidecar, 중복 Rust projection 제거, Codex CLI 연결. 이 변경의 성능 개선은 미측정.
