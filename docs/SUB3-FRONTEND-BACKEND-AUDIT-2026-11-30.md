# branch3 — 프론트엔드·백엔드 계약 및 지침 대조 감사

검사 기준: 2026-11-30, `branch3`. 공통지시문 v24, branch3 지시문, `docs/HARNESS.md`, 실제 Rust API·SDK와 React UI 소스를 대조했습니다. **소스 전체의 존재·라우트 정적 커버리지**와 **실제 통합 실행의 증명 범위**는 구별합니다.

## 1. 전체 인벤토리와 자동 계약 검사

- 시작 커밋 `cc77ce08`의 Git 트리: 644개 blob, `web/` 177, `src/` 235, `crates/` 39, 기타 193.
- `web/tests/api-route-contract.test.mjs`의 실제 테스트 출력: 프론트 타입스크립트 소스 **134개**에서 **343개 API 호출**을 추출하고 Rust **330개 라우트/메서드**의 존재와 매칭을 확인. 일치하지 않는 URL/HTTP 메서드 **0개**.
- 이 숫자는 343개 응답 JSON의 타입/의미까지 보증하는 것이 아닙니다. 반복 호출·매개변수 변형·공용 라우트가 포함되어 있습니다.
- 점검한 UI 경로: 대화/그룹, 맡긴 작업/네이티브 SDK, 모델·OAuth, 서비스/MCP/플러그인, 메모리·프롬프트, 권한, 활동·실행, 연결/채널. Rust 근거는 `src/api/routes/*.rs`, `src/api/sdk_runs.rs`, `src/api/collections.rs`, `src/api/settings.rs` 및 `src/host/execution/`.

## 2. 전수 대조 과정에서 발견한 실제 계약 결함과 조치

| 분류 | 프론트에서 실제 발견한 현상 | Rust 측 근거 | 대응 |
| --- | --- | --- | --- |
| MCP HTTP 자격증명 | 연결 관리 UI가 `token`으로 POST해 토큰이 사라짐 | `src/api/collections.rs`는 `apiKey`만 읽어 vault 저장 | POST 키를 `apiKey`로 수정. Rust 테스트 및 Chromium 비밀키 회전 테스트 추가 |
| MCP 설정 파괴 | 토글·저장 시 연결의 `env` 등 숨겨진 설정이 지워짐 | `/api/mcp`는 전체 레코드 교체 | `...record`를 보존해 저장. 기존 env 불변 테스트 추가 |
| MCP 발견 결과 픽스처 | 모의 발견 결과에 `server`가 없어 실제 성공 경로를 오류로 테스트 | Rust `mcp_discover`의 결과에 `server` 필드 존재 | 브라우저 픽스처를 실제 응답 형태로 교정 |
| 네이티브 자율 작업 | Rust `/api/sdk/runs`는 동작하지만 사용자 메뉴에 `NativeAgentPanel`이 연결되지 않음 | `src/api/sdk_runs.rs`는 별도 큐가 아닌 기존 `job` 실행 | 맡긴 작업의 자율 실행 탭에 실질적 조작 화면 연결 |
| SDK 승인 거절 | UI는 범용 승인 `resolveApproval`을 사용하여 특정 실행/도구 소유권 결합을 우회 | `POST /api/sdk/runs/:id/deny`는 현재 실행·`callId`를 검증 | 정확한 실행 범위 거절 API 호출로 변경. Chromium 도구 거절 테스트 추가 |
| 자율 알고리즘·한도 | Rust가 `algorithmId`, `maxRounds` 지원하지만 UI에서 입력 경로 삭제됨 | `src/api/sdk_runs.rs::create`가 실제 `maxSteps`/`maxModelCalls`에 반영 | 고급 설정을 복원하고 SDK 요청 전달 검증 |
| 네이티브 모델 목록 | 도구 호출 미지원/CLI/compat 제공자가 실행 가능 모델처럼 노출됨 | `native_panel_provider`는 해당 설정을 명시적으로 거절 | 알려진 비호환 설정은 목록 제외; Rust 최종 권한 확인 유지 |
| 다른 화면의 승인 처리 | SDK 승인 대기 상태의 폴링이 종료돼 외부 화면에서 승인 시 상태가 멈춤 | Rust의 승인 상태는 공유 저장 상태 | 승인 대기 동안 느린 폴링 유지, 종료된 실행에만 중단 |

## 3. 프론트 지시문 적합성

- **구현 스택 적합:** React 19 + TypeScript 5.9 + Vite 7 + Tailwind CSS 4, 공유 `Primitives`·`WorkspaceUI`, 기존 Tauri 2 패키징. 자체 별개 UI/실행 서버 신설 없음.
- **실행 주체 적합:** 프론트는 `/api/jobs`·`/api/sdk/runs`·`/api/chat`·`/api/runs`를 사용하며 서버의 상태/영수증을 읽습니다. 모델이 말한 완료를 무조건 완료로 쓰지 않습니다.
- **메뉴·운영 경계:** 공통 메뉴와 통합 설정/연결 화면을 사용합니다. 수정은 `branch3`에만 적용합니다.
- **기억·프롬프트:** 공통 지침의 `/api/settings/assistant` 저장/예상값 충돌과 런타임 `plain_context.rs` 합성을 대조. 기억의 `edit`·`correct` 경로 분리, 이력·증거 표시는 실제 Rust 기억 API에 연결됩니다.
- **권한:** 실행 권한은 프론트 스위치가 아닌 Rust 승인/정책/실행 커널에서 집행되며, Native 거절은 실제 실행의 도구 ID에 묶도록 수정했습니다.

## 4. 검증 단계별 의미와 잔여 경계

1. **정적 전 경로:** `api-route-contract.test.mjs`가 확인한 범위의 URL/HTTP 메서드 일치. JSON 전체 필드 계약의 자동 증명은 아닙니다.
2. **브라우저 실동작:** `web/scripts/workspace-visual.mjs`로 Chromium 화면 1440/820/390 폭에서 실제 컴포넌트를 클릭하고 자격증명 저장·도구 거절·알고리즘/한도 전달을 관찰합니다. **백엔드는 결정적 모의 응답**입니다.
3. **백엔드 실제 동작:** Rust 단위/통합 테스트가 실제 저장소·비밀 vault·검증된 SDK 실행 경로를 검사합니다. 제품 CI의 성공은 개별 커밋을 기준으로만 확정합니다.
4. **현재도 분리된 상위 루프:** `docs/HARNESS.md`에 명시된 그대로 직접 채팅/그룹 스트리밍의 상위 모델 루프는 Native SDK `AgentLoop`와 물리적으로 아직 하나가 아닙니다. 공통 저널/도구 집행이 곧 모델 루프의 완전 단일화를 의미하지는 않습니다.
5. **이번 검사로 확증하지 못한 범위:** 사용자의 실제 OAuth·API 키, 유료 클라우드/로컬 모델 응답, 실기기 Tauri 권한/알림/다중 OS, 장시간 메모리/자동 작업, 제3자 플러그인의 실제 네트워크 상태, 전 API DTO의 1:1 전수 실행. 이런 조건에서는 추가 실증이 필요합니다.

**결론:** UI 기술 스택과 핵심 사용자 동선은 지시문 방향에 맞지만, URL만 맞고 기능이 끊어지는 사례가 실제로 발견되었습니다. 발견된 연결·작업 실행 불일치를 코드와 다층 테스트로 교정했고, 정적 URL 검사 성공을 실사용 전 기능 성공으로 과장하지 않습니다.
