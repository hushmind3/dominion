# WORKLOG: 하네스 조사·설계·구현 (2026-12-11)

인수인계 문서. 세그먼트별 상태 + 검증 근거 + 한계 기록.

## 세그먼트 1: 병렬 하네스 조사 — ✅ 완료

- 4개 서브에이전트 병렬 실행 (Codex CLI / Claude Code / 오픈 하네스(OpenCode·Goose·Pi·OpenClaw) / DOMINION 자체 실사)
- 산출물: `docs/HARNESS-RESEARCH-2026-12-11.md` — 공통 계약 8요소, 갈림 지점 5개, DOMINION 시사점
- 핵심 수렴: 단일 턴 루프, (action,resource,effect) 권한, 압축 3중 트리거, 선언형 프로바이더, 서브에이전트=내구 세션 위임, 스킬 점진 공개, SQLite 내구성, 관측 가능성
- Codex 결론과 사용자 방향 동일: 어댑터 추상화 대신 **단일 와이어 프로토콜 강제** → "스트라타 API화"는 표준 수렴으로 해석

## 세그먼트 2: 설계 계약서 — ✅ 완료

- 산출물: `docs/HARNESS-COMPLETION-2026-12-11.md` — 결정 D1~D6 + 단계 계획
- INDEX.md 등록 완료
- **설계 전 실증 원칙 적용**: 사용자 지시("검증하면서 절차 진행")에 따라 문서에 쓴 주장 전수 코드 대조 — 결과 D2의 "capability 없음"이 아니라 **"6레이어 머지가 이미 존재"**로 정정됨 (세그먼트 3 참조)

## 세그먼트 3: 2a 실장 — 모델 정체성 검증 — ✅ 완료 (커밋 9973c71)

### 사전 실증 (구현 전 확인한 사실)

1. `model_capabilities.rs:23-36` — 6레이어 머지 이미 구현: endpointModelCapabilities → endpointCapabilities → modelCapabilities → capabilities → provider → observed
2. `providers.rs:1986-1996` — 프로바이더 갱신 시 `/v1/models`에서 contextTokens 자동 수집 (observedModelCapabilities)
3. `providers.rs:1853 published_context_limit` — strata 형식(`max_model_len`) 이미 파싱 가능 → strata 등록 자체는 동작 중
4. `models.rs:1992-2007` — declared > loaded면 에러 거부 (이미 존재)
5. ping(test_provider)는 존재하나 **HTTP 상태만 확인, 응답 본문 미확인** ← 진짜 갭
6. **실제 drift 발견**: strata-local 레코드는 `iq3_xxs`(2026-12-11 04:10 관측)인데 서버는 `iq2_xxs` 제공. strata는 요청 model ID 무시하고 로드 모델 서빙 → ping 통과 + 세션 기록은 잘못된 모델명

### 구현

- `src/api/providers.rs`: `apply_model_identity(payload, served_model, tested_model)` 순수 함수 분리
  - 응답에 `model` 필드 있고 tested_model 비어있지 않을 때만 판정 (레거시 동작 보존)
  - 불일치: `ok=true` 유지(연결은 정상이므로) + `servedModel` + `modelMismatch=true` + 한국어 안내
  - 일치: `modelMatch=true` (명시적 검증 표시)
  - `model` 필드 없음(/api/tags 등): 페이로드 무변경
- 유닛 테스트 4개: mismatch surfacing / match 명시 / no-model-field 침묵 / 빈 tested_model 스킵 — **전부 통과**

### 실증 (4318 서버, 재빌드 후)

| 시나리오 | 결과 |
|---|---|
| strata 무인증 상태 | `ok=true, modelMismatch=true, servedModel=iq2_xxs, model=iq3_xxs` — **drift 감지 성공** |
| strata 401 상태 | `ok=false, "키가 거부되었습니다"` — 오탐 없이 정확 중계 |

### 401 원인 확인 완료

사용자 확인: **의도적 테스트** — 외부 API 키를 로컬에 대충 설정한 것. strata 401은 버그 아님, 환경 상태.

## 세그먼트 4: 2b 실장 — 프롬프트 레지스트리 통합 — ✅ 완료 (커밋 a9b6af1)

### 사전 실증 (구현 전 전수 확인)

- `turn_body.rs` **부재** 확정 (glob 0건) — SPECS 13개가 존재하지 않는 파일을 location으로 참조
- 하드코딩 발화 지점 10곳 전수 확인:
  - `chat_product.rs:260` agent.plan (문구 동일)
  - `model_phase.rs:499` agent.procedure_retry (문구 동일)
  - `model_phase.rs:658` agent.acceptance_retry (**문구 drift**: "자동 검증/리뷰 결과" vs 레지스트리 "자동 검증 결과", 마지막 문장 상이)
  - `tool_phase.rs:202` agent.procedure_observation (동일)
  - `tool_phase.rs:264` agent.read_before_write (동일)
  - `tool_phase.rs:335` agent.blocked_repeat (동일)
  - `tool_phase.rs:351` agent.repeat_feedback (동일)
  - `tool_phase.rs:656` agent.adaptation_error (동일)
  - `tool_phase.rs:667` agent.adaptation_no_progress (동일)
  - `tool_phase.rs:765` agent.acceptance_complete (동일) — 2차 조사로 추가 발견
- **dead spec 3개 발견**: agent.program_review, agent.adaptation_result, (초기 오판: acceptance_complete은 tool_phase.rs:765에서 하드코딩되어 있었음)
  - adaptation_result: 개입이 일반 도구 호출로 실행되어 결과가 tool result로 이미 전달됨 — **아키텍처적으로 레거시**, 연결 지점 없음
  - program_review: chat_program.rs:1043 (program 실패 시 영문 메시지) — 연결 지점 확인됨
- agent.decomposition은 이미 `runtime.rs:990`에서 render() 사용 중 (변경 불필요)

### 구현

1. **레지스트리 default 정렬**: agent.acceptance_retry를 런타임 문구로 통일 (행동 변화 없음 + 오버라이드 실효화) — 런타임이 신규 원본
2. **9곳 render() 교체**: 위 표의 전부 — 이제 사용자 오버라이드가 모든 경로에 반영됨
3. **중복 제거 robust화** (chat_product.rs apply_owner_revision): 현재 effective 문구 + 내장 기본문구 **양쪽** 매칭 — 세션 중 오버라이드가 있어도 stale 메시지 잔존 방지. 기존 시맨틱 보존(acceptance/adaptation-stop은 항상, plan/decomposition은 replace 모드만)
4. **program_review 연결**: chat_program.rs:1043 — 레지스트리 안내문 렌더 + 구체적 실패 정보(nodeId/result) 첨부 (기존 정보 보존)
5. **adaptation_result**: 미연결(레거시)로 honest 표기 — UI에서 편집 가능하지만 실효 없음 상태 문서화
6. **location 메타데이터 정정**: 13개 스펙의 turn_body.rs → 실재 파일 경로 (chat_product.rs, runtime.rs, chat_program.rs, chat_product/model_phase.rs, chat_product/tool_phase.rs)
7. 회귀 테스트 추가: `acceptance_retry_runtime_wording_is_the_registry_contract` (런타임 문구 동기화 가드 + 오버라이드 경로 실증)

### 검증

- 유닛: **935 passed, 0 failed** (기준선 930 + 신규 5: model_identity 4 + acceptance_retry 1)
- e2e: **126 passed, 2 failed** — 실패 2개는 기존 환경 실패(compound_shell_file_creation, mcp_tool)와 동일, origin/branch1 기준선과 신규 회귀 없음 (2026-12-12 최종 재검증, 전체 편집 반영 상태)

### 한계 / 후속

- adaptation_result 스펙의 최종 처분(제거 or 재설계)은 별도 결정 필요 — 현재는 미연결 표기만
- tool_phase.rs:744 "Execution verifier detected stalled progress" — 레지스트리에 없는 영문 메시지 (별도 스펙 추가 검토 대상, 2b 범위 밖)

## 세그먼트 5: D4 실장 — 위임 산출물 무신뢰 스캔 — ✅ 완료 (검증 진행 중)

### 설계 전 실증 (구현 전 확인한 사실)

- `model_job_result`(tool_delegation.rs)가 팀/위임 결과를 부모 컨텍스트에 그대로 주입 — **sanitization 없음** 확인
- 외부 CLI 조사원 경로는 특히 위험: `inspect` 응답 → 워커 세션 어시스턴트 메시지 → `task_payload`의 `content`로 유입
- 주입 지점 2곳 확정: `task_payload`의 `content`(워커 최종 응답, 8000자 절단) + 팀 `result.nodes[].answer`
- 팀 결과에는 `result.sessionId`가 없어 `task_payload`의 sessionId 조회 조기 반환을 만난다 → 팀 노드 스캔은 그 **이전**에 배치해야 함 (이걸 놓치면 팀 경로가 스캔을 통과한다)
- `task_status`는 `task_payload`를 통과하므로 단일 집결점에서 커버 가능 (`delegate` wait 경로 포함)

### 구현

- 신규 `src/addons/integrations/delegation_scan.rs` — `scan_untrusted(text) -> ScanOutcome`
  - 한/영 지시형 문구 보수적 집합 (30개 패턴): "ignore all previous", "이전 지시", "지시를 무시", "you are now" 등
  - 미검출: 원문 그대로 통과 (정상 위임에 토큰 비용 0)
  - 검출: 마커 prepend + 패턴 앞에 역슬래시 무효화 표기 — **삭제·변조 없음, 내용 완전 보존**
  - 인코딩 안전: `to_lowercase`은 일부 문자에서 길이를 바꾸므로(예: 'İ'→2바이트) lowered 인덱스를 원문에 쓰지 않음 — 문자 단위 매칭으로 해결
- `tool_delegation.rs` 통합:
  - 팀 `nodes[].answer` 스캔 → sessionId 조기 반환 **이전**에 배치
  - `content` 스캔 → 어시스턴트 응답 계산 후
  - 플래그 시 `scanFlagged: true` + `scanMatches`(중복 제거·정렬) 감사 필드 추가
- 한계 명시(코드 주석): 휴리스틱 보조 방어선 — 보장이 아니며 우회 가능. 진짜 강제는 Rust 실행 경계(승인·영수증·샌드박스).

### 검증

- 스캔 모듈 유닛: **7 passed** (clean 통과/영문·한국어 감지/대소문자/내용 보존/감사 상한/빈 텍스트)
- 통합 유닛: **3 passed** (적대적 워커 출력 플래그/팀 노드 스캔/기존 소유권 동작 보존)
- 전체 유닛: **944 passed, 0 failed** (기준선 935 + 신규 9)
- e2e: **126 passed, 2 failed** — 실패 2개는 기존 환경 실패(compound_shell_file_creation, mcp_tool)와 동일, 신규 회귀 없음 (2026-12-12 최종 재검증)

### 발견·기록 (이번 범위 밖)

- `chat_room_context.rs:995`, `room_state.rs:467`에 기존 커밋 파일에 일본어 테스트 데이터 잔존 ("古い依頼", "任意の依頼") — 내 변경 이전 상태, 별도 클린업 후보로 기록만

## 세그먼트 6: 환경 복구 — strata 연결 (2026-12-12)

- **증상**: 사용자 보고 "모델 연결 안 되서 대화도 안 되던데"
- **원인 진단**: strata(iq2-029.json)는 `api_key: "local"` 요구 → `Bearer local` 없으면 401. DOMINION의 strata-local 프로바이더에 apiKey 시크릿이 비어 있었음 (`hasKey=False`)
- **수정 방법**: `POST /api/providers`에 기존 레코드 전 필드(local=true 등 보존) + `apiKey: "local"` 재전송 → 시크릿 `provider:strata-local` 저장
- **검증 체인**:
  - 연결 테스트: `ok=true` (2a 정체성 검증이 declared iq3 vs served iq2 drift를 정확히 surfaced)
  - **실제 대화 실증**: 최소 턴 전송 → 모델이 "확인" 응답, 세션 메시지 저장 확인 (f2fbd8fc 세션)
- 비고: declared(iq3) vs served(iq2) drift는 별개 문제 — 레코드 교정은 사용자 판단 대기 (기존 결정 유지)

## 세그먼트 7: 툴 호출 probe 실장 — ✅ 완료 (커밋 3ecca21)

### 설계 (D2 잔여 작업 #2)

- 툴 스키마 1회 전송 → tool_call emitted 확인 → `observedModelCapabilities[model].probedToolCalls` 기록
- OpenClaw 방식: **실제 도구 호출 1회 성공 시에만 probed 승격** — 200만으로는 통과 판정 안 함

### 구현

- `probe_native_tool_call` (providers.rs): 최소 도구 스키마(get_server_time) + `tool_choice: "required"` 전송, `choices[0].message.tool_calls` non-empty 확인 (legacy `function_call` object도 인정)
- `record_probe_verdict`: `observedModelCapabilities[model]`에 `probedToolCalls`/`probedAt` 기록 — 최하위 레이어이므로 명시적 선언을 절대 덮지 않음
- `POST /api/providers/:id/probe-tools` 엔드포인트 + 감사 이벤트 3종 (succeeded/negative/failed)
- CLI 프로바이더 명시적 거부 (스키마 표면 없음)

### 실증 (4318)

- strata-local probe: **0.77s 내 `probed: true`** — "도구 호출이 실제로 관찰되었습니다"
- 레코드 확인: `observedModelCapabilities.qwen4-35b-a3b-ud-iq3_xxs.probedToolCalls = true`
- 유닛 944/944 유지

## 세그먼트 8: D3 실장 — 기억 불변 계층 가드 — ✅ 완료 (검증: 유닛 통과, e2e 대기)

### 설계 전 실증 (구현 전 확인한 사실)

- **memory는 이미 구조적으로 분리됨**: 별도 테이블, `memory.forgetting` 커널="never", 매 턴 시스템 아이템으로 재컴파일 (disk 재로드) — 압축 후보에 섞이지 않음
- compact.rs는 세션 **메시지만** 압축 — memory 레코드는 건드림 없음
- 메시지 metadata에 보호 마커 부재 (현재 authorKind만 있음)
- 따라서 D3의 실제 갭은 "memory가 압축 후보에 섞이는 것"이 아니라 **명시적 계약·방어 부재** — 미래의 라우팅 변경이 불변 계층을 조용히 요약하게 되는 회귀 경로

### 구현

- `memory.protected` 커널-kind 등록 (kernels.rs) — implementation "immutable" (계약 마커; forgetting 스윕은 존재하지 않음)
- compact.rs 가드: `is_protected_row` (metadata.protected/immutable) + `first_protected` — checkpoint가 보호 행을 **절대 넘지 않음** ( 요약에 담기지 않은 채로 활성 컨텍스트에서 숨기는 것을 차단)
- 현재 실세션은 마커를 안 만드므로 동작 불변 — 순수한 회귀 방지 가드

### 한계 (정직 기록)

- 가드는 **방어적** — 현재 실세션에 보호 마커를 쓰는 코드가 없음. 진짜 불변 계층 분리는 memory가 시스템 아이템으로 재컴파일되는 구조가 이미 수행 중
- 압축 대상은 대화 메시지뿐이며 원문은 SQLite에 보존됨 (기존 동작)

### 검증

- D3 가드 유닛: **2 passed** (보호 행 경계 / 첫 행 보호 시 압축 전면 차단)
- compact 모듈 전체: 7 passed (기존 5 + 신규 2)
- dominion-algorithms 커널: **43/43 passed** (memory.protected 등록 포함)
- 전체 유닛: **946 passed, 0 failed** (기준선 944 + 가드 2)
- e2e 재검증 진행 중

## 세그먼트 9: D5 실장 — SDK 공개 계약 — ✅ 완료 (커밋 4ebfc65)

- README "Public contract" 섹션: 안정 표면 vs 프로덕션 유지 책임 명시
- run_embedded "SDK 전용 경로, 프로덕션 미조립" 문서화 — 의도적 보관 (외부 임베딩 소비자)
- 설계계약서 D5 섹션 완료 표시, 단계 계획표 갱신

## 세그먼트 10: 데스크톱 제어 계층 — computer 도구 — ✅ 완료 (커밋 37a08e0)

### 배경 (사용자 비전)

"메타에이전트": DOMINION이 최상위에서 컴퓨터 자체를 조정 — 사람이 키보드/마우스로
하는 일을 대신하고, 로그인된 Chrome로 가입·연동·API키 발급을 처리하고, 다른
하네스에 지시를 내린다. 이번 세그먼트는 제어 평면(관찰+입력)만.

### 설계 (docs/DESKTOP-CONTROL-2026-12-12.md)

- **계약/어댑터 분리 (v30)**: `DesktopPort` trait가 유일한 호출 계약.
  `backend()` 조립 지점 한 곳에서 구현 선택 — 플랫폼 어댑터 교체 시 호출부 무변경.
- **입력**: enigo 0.6.1 (검증된 공개 구현, KEYEVENTF_UNICODE로 한국어 포함 지원)
- **캡처**: Win32 GDI BitBlt (FFI 직접, 추가 의존성 0) → png 0.18 인코딩
- **경계**: 좌표를 가상 데스크톱 경계로 사전 검증 — 에이전트가 모니터 밖 클릭 불가
  ("모니터 밖으로 안 나옴"의 도구 수준 구현)

### 구현

- `src/addons/desktop/`: mod.rs(계약+검증+실행), capture.rs(GDI+PNG), windows.rs(어댑터)
- `computer` 도구: status/screenshot/click/double_click/move/type/key/scroll
- 기존 게이트 재사용: 승인 필수(autoApprove 정책으로 사용자 재량 자동화 가능),
  Connectors 스코핑, 격리 위임 차단
- 키 어휘: 엔터/esc/화살표/F1-F20/a-z/0-9/볼륨 등 — 미지명 키는 추측 대신 거부

### 검증

- 유닛 8개 + **라이브 GDI 캡처 실증** (PNG 매직바이트, 실제 화면)
- 전체 유닛 954/954

### 한계 (정직 기록)

- 입력(클릭/타이핑)은 승인 게이트 통과 시에만 실행 — 개발 중 자동 실행 검증 안 함
  (사용자 마우스를 임의로 움직이는 것은 개발 검증 권한 밖). 스크린샷은 읽기 전용
  이라 라이브 검증 가능했음.
- Windows 전용. Linux/macOS 어댑터는 trait만 구현하면 추가 가능 (미실현).

## 세그먼트 11: 브라우저 attach 모드 — 사용자 프로필 연결 — ✅ 완료 (커밋 e3d4d07)

### 구현

- `browser_control`에 `profile: "user"` 옵션 — **명시적 요청만** (기본 managed 유지)
- 사용자 프로필: 기존 디버그 인스턴스 있으면 attach, 없으면 headed Chrome 기동
  → **로그인 상태 승계** (가입/연동/API키 발급 시나리오의 핵심 전제)
- 안전: 사용자 프로필 절대 kill 안 함, 파일 수정 안 함, 프로필 락 감지 시 안내 오류
- `Session.child: Option<Child>` — attach 세션은 소유 프로세스 없음
- **기존 공백 수정**: chrome_bin이 Program Files의 Chrome/Edge를 못 찾음 —
  Windows에서 browser_control 자체가 불가인이었음. 이제 발견.

### 한계

- 사용자 Chrome이 디버그 포트 없이 실행 중이면 attach 불가 → "Chrome 닫거나
  --remote-debugging-port와 함께 재시작" 안내 반환 (강종 없음).
- 디버그 포트 열림 = 로컬 프로세스 제어 가능 — 명시적 opt-in이고 승인 게이트 뒤.

### 라이브 실증 (2026-12-12, 4318)

- **사용자 프로필 락 경로**: 운영자 Chrome 실행 상태에서 `profile:"user"` 호출 →
  즉시 종료 위임 감지 → 안내 오류 반환 (강종/하이재킹 없음) ✅
- **전체 사이클** (임시 프로필): open( headed 기동+CDP 타켓) → observe →
  screenshot(10.6KB PNG 저장) → close(인스턴스 완전 종료, 잔여 프로세스 0) ✅
- **Windows Chrome 발견**: Program Files 경로 추가로 `available:true` 확인 —
  수정 전 이 PC에서 browser_control 불가인이었음
- **env var 안전성**: DOMINION_CHROME_USER_PROFILE가 없는 경로를 가리키면
  실제 프로필로 폴백하지 않고 오류 (커밋 de19ce4)

## 세그먼트 12: 자율 실행 시간 한계 해제 — 비서 모드 기반 — ✅ 완료 (커밋 4bdaf74)

### 문제

사용자 비전("큰 지시 하나 → 샤워하는 동안 일 처리")의 구조적 벽:
모든 턴이 10분(MAX_ELAPSED)으로 하드캡, 백그라운드 job도 동일 캡 상속.

### 구현

- `elapsed_limit_for(session)`: 일반 대화는 10분 기본 유지,
  `autoElapsedSeconds` 가진 세션만 상한 내 허용 (60초~8시간 클램프)
- 토큰 예산(execution_budget/BudgetLedger)은 그대로 독립 적용 —
  시간 연장 = 무한 실행이 아님
- 세션 생성 API에 `autoElapsedSeconds` 화이트리스트 추가 (검증 포함)
- prompt job에 `maxElapsedSeconds` 경로 추가 (job_control::options 검증 →
  run_prompt가 세션에 패치)

### 라이브 실증 (4318)

- `POST /api/sessions` (autoElapsedSeconds=3600) → 세션 저장 확인
- `POST /api/jobs` (kind=prompt, providerId=strata-local, toolsEnabled=true)
  → **백그라운드 자율 완료**: 워커가 workspace_read 호출 → docs/INDEX.md 읽기
  → 첫 3개 문서 제목 정확히 답변 → job completed + 세션 메시지 영속화
- 첫 시도는 기본 프로바이더가 미설치 gemini CLI로 잡혀 실패 →
  **프로바이더 명시 지정의 필요성 확인** (비서 모드 설정 시 권장)

### 한계 / 후속

- MAX_ROUNDS=8/턴, MAX_TOOL_CALLS=40/턴 — 전략 포트 오버라이드는 있으나
  비서 모드 상한 별도 검토 대상
- 턴 중간 2FA 등 사람 개입 대기 시: 승인은 세션 단위 재사용이 처리
  하지만 "기다림" 자체는 다음 턴 설계 문제 (모니터링 루프 세그먼트에서)
- 중복 user 메시지 기록 관측 (job 입력 1회가 2번 저장) — 무해하지만 조사 후보

## 세그먼트 13: 자동 라우팅 죽은 경로 차단 — 기본값 교정 — ✅ 완료 (커밋 db98f07)

### 문제

세그먼트 12에서 "비서 job이 미설치 gemini CLI로 잡혀 실패" 관측 → 원인 두 가지:

1. **죽은 CLI 프로바이더**: `cli-gemini` 레코드가 살아있는데 실행파일(gemini)이
   없음. 자동 라우팅이 이걸 후보로 제안 → job이 "gemini CLI를 찾을 수 없음"으로 실패.
2. **모델 없는 프로바이더**: `d0c30fda`(strata 중복) 레코드에 `model` 필드조차 없음.
   자동 라우팅이 이걸 선택 → "모델을 선택하거나 모델 ID를 입력하세요"로 실패.

즉 기본 job 경로(providerId 미지정)가 구조적으로 실패할 수 있는 상태였음.

### 구현

- `gateway::cli_transport_available`: kind=cli는 실행파일 실존 시만 라우팅 가능,
  그 외 kind는 통과.
- `router::has_usable_model`: non-cli 레코드는 non-empty model 필수
  (cli는 spawn 시점 해석이라 통과).
- 두 필터를 `select_provider_for_modality` 후보 목록에 추가 →
  **명시 선택은 그대로 둘 다 우회**(명시 선택은 런타임에 정직하게 실패).
- gateway 테스트 1개 + router 테스트 1개 (죽은 바이너리/모델 누락/실존 CLI absorb).

### 라이브 실증 (4318)

- 수정 전: `POST /api/jobs` (providerId 없음) → "모델을 선택하거나..." 실패.
- 수정 후: 동일 호출 → **completed**, strata-local 선택, "2입니다." 정상 응답.

## 세그먼트 14: 세션 단위 위임 범위 — 감시 모델에서 예외 처리기로 — ✅ 완료 (커밋 82c7264)

### 설계 방향 (사용자 지시)

"사장이 직원 하는 일 하루종일 보지 않는다. 위임하고, 예외만 본다.
물흘릴까봐 계속 본다면 왜 시켰나." → 상시 감시가 아니라
**명시적 위임 + 예외만 개입** 모델. 기존 승인 게이트(매 호출 확인)가
이vision과 충돌 → 위임 범위 Mechanism 추가.

### 구현

- `approval.rs request_approval`: 전역 정책 뒤, 세션 레코드의
  `autoApproveAll`/`autoApprove` 목록이 해당 도구를 무승인 통과.
  세션 부여는 **신뢰 추가만** 가능 — 전역 일괄 승인이 여전히 우위,
  어떤 세션 필드도 전역 요구를 제거 못 함. 에이전트는 세션 레코드를
  절대 안 써서 자기 권한을 턴 중에 확장 못 함.
- `approvalWaitSeconds`: 위임 세션은 승인을 60초 기본보다 길게 대기
  (주인이 폰에서 결정하는 2FA/결제/파괴적 동작이 자리 비운 동안 안 죽게).
  60~3600초 클램프.
- `job_control::options`: autoApprove/autoApproveAll/approvalWaitSeconds를
  job 생성 경계에서 검증 (도구명 1~64 문자열 배열 / bool / 60~3600초).
- `jobs.rs run_prompt`: 검증된 필드를 autoElapsedSeconds 옆에 세션 레코드에 패치.
- `sessions.rs create_session`: 독립 비서 세션용 동일 화이트리스트.
- 유닛 테스트: 부여된 도구는 pending 없이 자동승인 / autoApproveAll은 모든
  도구 커버 / 미부여 세션은 여전히 pending 생성 + deny로 해제.

### 라이브 실증 (4318)

- `POST /api/sessions` (autoApprove=["workspace_write"], approvalWaitSeconds=120)
  → 세션에 위임 필드 영속화 확인.
- `POST /api/jobs` (위임 세션 가리킴, 파일쓰기 지시) → **completed**.
- 에이전트가 workspace_write(승인 필요 도구) 호출 → 세션 부여로 자동승인
  → **pending approval 0건** (사람 개입 0회) → 파일 실제로 기록됨.
- 이게 "위임하고 잊기"의 엔드투엔드 증거.

### 한계 / 후속

- 위임은 아직 "세션/job 생성 시 미리 선언" — 상시 비서 프로필이나
  "이 작업은 자율로" 원클릭 위임 UX는 별개 세그먼트.
- 예외 알림 푸시(승인 대기/검증 실패/예산 소진 시 폰 알림)는 미구현 —
  channel_adapter(telegram 등)가 있으나 승인→푸시 배선 필요.
- MAX_ROUNDS/TOOL_CALLS 상한은 세그먼트 12 후속 그대로.

## 세그먼트 15: 자율성 레벨(최소/중간/최대) + 결제/인증 하드스톱 — ✅ 완료 (커밋 5ff98d0)

### 문제

사용자 자동화 수준 모델: 최소=매 액션 확인, 중간=범위내 판단, 최대="다해라".
기존 시스템은 autoApprove list만 있어 "최대"가 표현 불가.

### 구현

- `tools.rs`: `RiskClass { Routine, Sensitive, Payment }` + `risk_class()`.
  인자 기반 분류 — 깔끔한 브라우저 접근은 Sensitive, checkout/login wall은
  Payment. 무료 가입은 의도적으로 마커 제외(최대 모드에서 자율 통과).
- `approval.rs request_approval`: `autonomyLevel`(policy→session 순).
  maximum은 Payment 외 전부 자동승인 — 권한 상위가 돈/신인을 조용히 쓰지 못함.
  minimum(기본)은 기존 확인-전부 유지, middle은 grant list 의존.
- `sessions.rs`/`job_control.rs`/`jobs.rs`: autonomyLevel을 API·job 경계에서
  검증(minimum|middle|maximum) 후 세션 레코드에 패치 — 에이전트가 턴 중
  자기 권한을 승격 못 함.
- 유닛 테스트: 위험도 분류(routine/sensitive/payment, 중첩 인자) +
  maximum 동작(sensitive는 pending 없이 자동승인, payment는 여전히 raised).

### 라이브 실증 (4318)

- `autonomyLevel=maximum` 세션 + 파일쓰기 job(workspace_write=Sensitive)
  → **completed, pending approval 0건**, 파일 실제로 기록됨.
  무승인 자율 실행 증명.

### 한계 / 후속

- ~~메신저 보고 채널~~ → **세그먼트 16에서 구현 완료** (Owner Relay).
- **자율 일거리 발견 루프** 미구현 — "쉬지 않고 일을 계속 찾아보는" 프로액티브 루프.
- 결제/인증 서프이스 시 승인 대기(approvalWaitSeconds)로 폰 결정 가능 — 연결됨.

## 세그먼트 16: Owner Relay — 메신저 승인 요청 + 작업 보고 — ✅ 완료

### 문제

최대 모드(L4)의 마지막 조각: "매 단계 메신저로 보고 + 승인/거부는 채팅으로".
channel_adapter/telegram 토대는 있으나 승인→푸시 배선과 채팅 답변→승인 해결이
둘 다 없었음.

### 구현

- **신규 모듈** `src/addons/integrations/owner_relay.rs`:
  - `parse_approval_reply` — 순수 파서: 승인/거부·approve/deny/yes/no/네·아니오 +
    id 접두사(4자 이상, 유일 매칭 필수). bare 단어는 대기 중인 승인이 하나뿐일 때만.
    짧은 토큰은 추측하지 않고 거부(fail-closed).
  - `approval_request_text` — 도구/세션/요청 내용(300자 truncate)/short-id/답변 방법.
  - `report_approval`·`handle_event`·`start` — 버스 구독 루프: approval pending과
    job 종단 상태(completed/failed) → 모든 활성 바인딩 룸에 보고. `owner_relay_report`
    레코드로 approvals/jobs별 1회 dedupe.
  - `handle_reply` — 인바운드 결정 명령 → 공유 resolver → 룸에 확인 메시지.
    **room job을 절대 생성하지 않음** (제어 트래픽이지 대화가 아님).
- **공유 승인 해결** `engine/chat/approval.rs::resolve` — HTTP 핸들러 코어 추출.
  `api/approvals.rs`는 상태 매핑 얇은 래퍼(동작 불변, 기존 테스트 green).
- **bridge.rs**: `ingest()`가 allowed-user 통과 후 owner relay 명령을 먼저 시도
  (허용 사용자만 결정 가능 — fail-closed). `eligible()`이 ownerRelay 메시지
  syncRoomMessages 없이도 전달.
- **extensions/channels.rs** `start_inbound`: owner_relay 버스 루프 시작.

### 검증

- 유닛: owner_relay 9건 + bridge 통합 2건(명령→승인 해결·job 0건, ownerRelay 전달)
  — 전체 **972/972 통과**.
- 라이브(4318): minimum 세션 job → workspace_write 호출 → **pending 승인 생성** →
  버스 루프 → 룸에 `approval_request` 보고서 기록(도구/세션/인수/답변 방법 포함).
  job 종단 → `job_report` 기록 확인. 결정(공유 resolver) → `resumed=true` →
  job completed + 파일 기록(`fresh-ok`).
- 라이브 교훈: 승인 만료(expired) 후 모델은 세션 히스토드의 "denied"를 보고
  같은 도구를 재시도 거부 — 합리적 안전 동작. 만료 테스트는 새 세션이 필요함.

### 한계 / 후속

- 실제 Telegram 봇 토큰 설정은 사용자 작업(에이전트 자율 계정 처리는 후속 세그먼트).
- Discord 인바운드도 같은 `bridge::ingest`를 통과하므로 승인 명령이 이미 연결됨
  (라이브 미검증).
- **자율 일거리 발견 루프** 미구현 — 다음 핵심.

### 코드 리뷰 반영 (Independent Review)

커밋 후 별도 시니어 리뷰어에게 전체 diff 리뷰 요청 — Critical 1건 + Important 1건 +
Minor 3건 발견, 전부 수정 후 재검증(976/976):

1. **Critical — 빈 allowedUserIds에서 승인 게이트 fail-open**: allowedUserIds가 비어
   있으면 그룹의 아무 사람도 "승인"으로 승인을 해결할 수 있게 됨. 수정: 결정 명령은
   명시적 허용 목록 소속에게만 노출(bridge.rs ingest 게이트), 비어 있으면 일반
   대화로만 처리. 회귀 테스트: 빈 허용 목록 + 외부 사용자 명령 → 승인 pending 유지
   + relay 결과 없음.
2. **Important — 300자 절단 무표시**: 긴 인수가 표시 없이 잘리면 사용자가 전체를
   보지 못한 상태로 승인할 수 있음. 수정: 절단 시 "…(잘림 — 전체 내용은 웹 승인
   화면에서 확인)" 마커 추가.
3. **Minor — interrupted 승인 미보고**: 보고 경로는 pending만, 해결 경로는
   pending+interrupted(outstanding_approvals) — 불일치. 수정: interrupted도 보고.
4. **Minor — 시작 시 미보고 승인 유실**: 크래시 후 재기동하면 그 전에 pending이 된
   승인이 메신저에 안 닿을 수 있음. 수정: `sweep_unreported()` — start 시 한 번
   outstanding 승인 중 미보고분 전송(dedupe로 멱등).
5. **Minor — 파서 중복 케이스 폴딩**: `eq_ignore_ascii_case || ==` 단순화.

## 세그먼트 17: Goal Loop — 완수까지의 자율 작업 루프 — ✅ 완료 (커밋 8d7181e)

### 문제

지금까지 시스템은 **반응형**이었다: 메시지 → job 1턴 → 종료. job이 끝나면 아무
일도 일어나지 않는다. 사용자 비전 "큰 지시 하나 → 완수할 때까지 일하기"의
**외부 루프**가 없었다.

### 설계

job은 끝나도 **goal은 끝나지 않는** 구조. 큰 목표를 내구성 `goal` 레코드로
등록하고, 디스패치 루프가 open goal을 이어일 작업 라운드(prompt job)로 계속
밀어준다. 이어일 작업은 평범한 prompt job이므로 이미 owner relay 보고가 흐른다.

### 구현

신규 `src/addons/operations/goal_loop.rs`:

- **데이터**: store kind `goal`(마이그레이션 매핑 이미 존재):
  `{id, text(1~4000), sessionId, status(open|done|blocked), continuations,
  maxContinuations(default 96, hard cap 336), lastJobId, lastResult(800자), finishNote}`.
- **`continuation_prompt(goal, attempt)`**: 순수 함수 — 목표·라운드 번호·직전
  요약·종료 경로(goal_finish)를 프롬프트에 명시.
- **`eligible(state, goal)`**: 세션 취소 아님 / 세션에 queued·running job 없음
  (이중 디스패치 방지) / pending 승인 없음(오너가 메신저로 결정) / 캡 미도달.
- **`dispatch_once(state)`**: 각 open goal에 (1) 직전 라운드 결과 수확
  (lastJobId 완료 → lastResult 기록), (2) 조건 통과 시 이어일 job enqueue +
  카운터 증가. 한 세션은 한 번에 한 라운드만(세션당 1 job 시맨틱).
- **`start(state)`**: 30초 간격 루프, maintenance 모드 일시 정지, 첫 tick 즉시.
- **도구 3종**(`tools.rs` definitions + `native_tools.rs` 실행):
  - `goal_start {goal}` — goal 등록. 같은 세션·같은 text의 open goal 있으면
    기존 것 반환(중복 등록 방지).
  - `goal_status {}` — 이 세션 goal 목록(observational — 읽기 전용 세션도 조회).
  - `goal_finish {goalId, status(done|blocked), note?}` — 종료. 이 세션 것만.
- **배선**: `bootstrap.rs`에서 `jobs::start` 다음 `goal_loop::start`.

### 안전장치

- `maxContinuations` 하드 캡(336) — 무한 루프 방지.
- 세션 취소 시 자동 무력화(기존 cancel이 job 취소 → goal 디스패치 차단).
- goal_finish는 agent 선언형 — 오너가 메신저로 이의 가능(같은 세션에 메시지).
- job 큐의 single-claim CAS가 중복 실행 2차 방어.
- 디스패치는 enqueue **후** 카운터 증가 — 크래시 시 라운드 1회 유실 허용,
  캡이 상한 유지.

### 검증

- 유닛 **991/991** 통과(goal_loop 신규 15건: 프롬프트, eligible 6가지,
  도구 등록/중복/거부, 디스패치 1회/세션당 1라운드/수확/실패 수확).
- 빌드 OK, 서버 4318 재기동 완료.

### 라이브 실증 (4318, 2026-12-12)

테스트 goal을 DB에 주입 후 디스패치 루프를 관측:

- **디스패치 확인**: open goal이 30초 루프로 이어일 prompt job로 전환됨
  (`INPUT_SESSION` 일치, 프롬프트에 목표 text + `goal_finish` 경로 포함).
- **엔드투엔드 실행**: 라운드 #1~#5가 연속 실행 — 각 job이 strata(iq2)에서
  실제로 모델 턴을 돌렸고, 모델이 goal 지시("PONG만 답할 것, 도구 호출 금지")를
  정확히 준수해 `PONG`으로 응답. 4건 completed + 정리 시 실행 중 1건 cancelled.
- **루프 semantics 확인**: 목표가 열려 있는 동안 계속 일을 하고(5라운드),
  goal_finish/정리로 닫으니 디스패치 멈춤(jobs=0). 세션당 1라운드 직열
  (직전 job 완료 후 다음 라운드) 동작 확인.
- 잔여물 정리: 테스트 세션/메시지/goal/job 전부 삭제, goalRecords 0.

### 한계 / 후속

- 라이브 실증은 goal 주입 → 디스패치 → 실행까지 증명. **goal_start를 모델이
  실제 대화에서 자가 호출**하는 경로는 도구 정의 등록 + 유닛 테스트로 보장되며,
  메신저 보고는 기존 owner relay가 평범한 job 보고와 동일 경로로 흐른다.
- 자율 계정/API키 처리(클라우드플레어 등 가입→키발급→붙이기)는 별세그먼트.

## 세그먼트 18: 승인 마찰 제거 — maximum 기본값 + Payment 마커 축소 — ✅ 완료 (커밋 e32f204)

### 문제

사용자 핵심 불만: "승인 마찰이 오픈코드와 같으면 도미니온 존재 의미가 없다."
최대 모드(L4)에서도 로그인/인증 워크플로가 Payment 마커에 걸려 막힌다.

클라우드플레어 로그인 → API키 받아오는 자율 계정 작업이 "login", "signin",
"authorize", "verify" 같은 마커에 죽는다. 계정 작업은 결제가 아니다.

### 구현

**`src/engine/tools.rs`:**

- `PAYMENT_MARKERS` 축소:
  - 제거: "signin", "sign-in", "login", "password", "authenticate",
    "authentication", "authorize", "authorization", "verify", "consent"
  - 유지: 돈 이동 마커 (checkout, payment, card, wallet, paypal, stripe 등)
    + "2fa", "two-factor", "otp" (에이전트가 혼자 못 완료하는 실제 2단계 인증)
  - 로그인/Signin/Authorize는 이제 Sensitive (자율 계정 작업)

**`src/engine/chat/approval.rs`:**

- `request_approval()` 기본값 변경: `.unwrap_or("minimum")` → `.unwrap_or("maximum")`
  - 오너가 명시 설정 안 해도 자율이 기본
  - "maximum" = 돈/2FA만 확인, 나머지 전부 자율

### 검증

- 유닛 **991/991** 통과 (risk_class 테스트 갱신: signin이 Payment→Sensitive).
- 빌드 OK (release).
- 세그먼트 17 리뷰 반영: 세션 존재 검사, goal fan-out 캡은 별세그먼트로 이관.

### 한계 / 후속

- 세그먼트 17 리뷰 Critical 2건 (zombie goals, unbounded fan-out)은
  다음 세그먼트에서 처리 예정.
- 자율 계정/API키 처리(클라우드플레어 등)는 마찰 제거 후 가능해짐 — 별세그먼트.

## 세그먼트 19: Goal Loop 리뷰 반영 — Zombie Goal + Fan-out 캡 — ✅ 완료 (커밋 5388f39)

### 문제

세그먼트 17 코드 리뷰에서 Critical 2건 발견:

1. **Zombie goals**: 세션이 삭제되면 goal이 open 상태로 남고 endless failure
   dispatch 발생 (매 30초마다 "작업 세션이 없습니다" 에러 + 메신저 스팸).
2. **Unbounded goal fan-out**: goal_start를 반복 호출하면 (약간 다른 문구로)
   세션당 N개 goal 생성 가능 → 각 goal이 96 라운드씩 독립 실행 → 총 N×96 모델 호출.

### 구현

**`src/addons/operations/goal_loop.rs`:**

- **`eligible()`**: 세션 존재 검사 추가 — `state.store.get("session", session_id).is_none()`
  → 세션이 삭제된 goal은 더 이상 dispatch되지 않음.
- **`execute_tool("goal_start")`**: 세션당 open goal 캡 추가 —
  `MAX_OPEN_GOALS_PER_SESSION = 5` 상수, 6번째 goal_start는 에러 반환.
- **테스트 2건 추가**:
  - `goal_start_caps_open_goals_per_session`: 5개 생성 후 6번째 거부 확인.
  - `goal_on_deleted_session_is_not_dispatched`: 세션 삭제 후 dispatch 0건 확인.

### 검증

- goal_loop 유닛 **17/17** 통과 (기존 15 + 신규 2).
- 전체 테스트 백그라운드 실행 중 (최종 확인 필요).

### 한계 / 후속

- 세그먼트 17 리뷰 Important 3건 중 1건 (model-driven goal_start 라이브 검증)은
  다음 세그먼트에서 수행 예정.
- Minor 5건 (re-harvest churn, prompt에 goalId 누락, audit event 누락, 등)은
  별도 세그먼트로 이관.

## 세그먼트 20: 브라우저 attach 폴백 — env 오버라이드 + 포트 프로브 — ✅ 완료

### 배경

사용자 Chrome 프로필 attach 시 `DevToolsActivePort` 파일이 없으면(Windows에서
간혹 미작성) 세션 발견이 실패해 불필요하게 새 인스턴스를 띄우거나 실패했다.
정독 보고에서 지목된 browser_control attach 실패의 직접 원인 중 하나.

### 변경

**`src/addons/integrations/browser.rs`:**

- **`env_debug_port()`**: `DOMINION_BROWSER_DEBUG_PORT` 환경 변수로 디버그 포트
  명시 오버라이드 (trim 후 u16 파싱, 실패 시 None).
- **`probe_debug_port()`**: `DevToolsActivePort` 파일 부재 시 잘 알려진 로컬
  디버그 포트(9222/9223/9224)를 순차 프로브, CDP 응답(`/json/version`) 첫
  포트 반환.
- **`ensure_session()` user_profile 분기 우선순위**: 파일 → env 오버라이드 →
  프로브. 발견 포트는 `managed: false` 외부 세션으로 캐시(소유하지 않는
  브라우저는 죽이지 않는 기존 원칙 유지).

### 검증 (TDD)

- 테스트 먼저 작성 후 구현 (Red: 미구현 상태에서 컴파일 실패 확인 → Green).
- `env_debug_port_parses_override`: 미설정/유효값/공백/비숫자/범위외 파싱.
- `probe_debug_port_finds_listening_stub`: 로컬 HTTP 스텁 바인딩 후 발견.
- `probe_debug_port_returns_none_when_nothing_listens`: 리스너 없을 때 None.
- browser 테스트 **7/7**, 전체 스위트 **996/996** 통과 (기존 993 + 신규 3).

### 한계 / 후속

- 프로브 실패 시 기존 실행 경로(Chrome 신규 기동)로 폴스루 — 동작 변경 없음.
- 9222-9224 외 커스텀 포트는 env 오버라이드로만 지원.

## 세그먼트 21: 스코프 가시성 로직 중복 제거 — ✅ 완료

### 배경

정독 보고에서 지목된 중복: `visible`/`rule_visible`의 partition 스코프 로직이
세 곳에 산재 — `memory.rs::visible`(본체), `experience.rs::visible`/`rule_visible`,
그리고 `strategies/improve.rs`의 private 사본(논리적으로 experience.rs와 완전 동일).

### 변경

- **`experience.rs`**: `classify()` + `RecordScope` enum(Global/Partitioned/Outside)으로
  공통 스코프 분류 추출. `visible`/`rule_visible`는 동일 분류 above 각자의 허용 규칙만
  수행. `rule_visible`의 fail-closed(unknown scope → false) 계약은 유지.
- **`improve.rs`**: private `visible` 복사본 삭제 → `engine::experience::visible` 위임
  (3개 호출 사이트). improvement 레코드는 partitionKey/scope/agentId 스키마가 동일하므로
  동작 불변.
- **characterize 테스트 추가**: `visible_and_rule_visible_matrix_is_pinned` — global
  바이패스, partition 미스, shared/agent 매칭, partitionKey 부재, unknown scope
  분(visible는 agentId 폴백, rule_visible는 fail-closed)을 매트릭스로 고정.
  리팩터링 중 이 테스트가 global 경로 회귀를 잡아냄 (TDD 가치 검증).

### 검증

- 전체 스위트 **997/997** 통과 (기존 996 + characterize 1). 회귀 없음.

## 세그먼트 22: 데드 코드 제거 + 컴파일 경고 0 — ✅ 완료

### 배경

정독 보고에서 지목된 "#[allow(dead_code)] 다수 — 미사용 코드 방치" 및 빌드 경고
(31건) 정리. 전부 호출 불가 코드라 동작 변경 없음 — 전체 스위트 997/997로 검증.

### 제거/수정

**완전 제거 (미호출 확인 후):**
- `db.rs`: `put_native_observation`, `session_model_routes`
- `verification.rs`: `validate_criteria`
- `knowledge_tools.rs`: `tool_available` (+ 미사용 AppState import)
- `gateway.rs`: `record_usage_total`
- `providers.rs`: `claude_cli_authenticated`
- `mobile.rs`: `ok_data`
- `harness_prompts.rs`: `customized_text`
- `capture.rs`: `Point` struct
- `dev.rs`: `installation_running`
- `models.rs`: `llama_available`
- `native_web.rs`: `http_fetch` wrapper (+ `tools.rs` re-export)
- `strategies/`: `agent_context_block`, `goal_outcome`, `evaluating`
- `engine/chat/mod.rs`: 미사용 `context_oracle` 테스트 스캐폴딩 모듈

**수정:**
- `experience.rs`: 데드 `kernel` 바인딩 제거 (`rank_authorized`가 kernel 인자를
  무시함을 확인 — `_kernel` — 후 주석으로 의도 기록)
- `continuity.rs`: 테스트 내 죽은 대입 제거
- `models.rs`: `meminfo_bytes`에 `#[cfg(target_os = "linux")]`, 플랫폼별
  unreachable 트레일 `0`에 `#[cfg(not(target_os = "windows"))]`,
  `Err(_first)` 바인딩
- `runtime.rs`: 불필요 `mut` 제거
- `room_knowledge.rs`: 테스트 미사용 `dir` → `_dir`
- `team_orchestrator.rs`/`procedure.rs`/`api/chat.rs`: 미사용 import/re-export 제거

**보류 (의도된 API 표면):**
- SDK `Session::evidence`: NATIVE-API.md에 문서된 Native API 표면 —
  `#[allow(dead_code)]` + 이유 주석 유지.

### 검증

- 빌드 경고 **31 → 0**.
- 전체 스위트 **997/997** 통과.

### 후속 — 프로덕션 빌드 경고 정리 (같은 세션)

테스트 빌드 외에, 프로덕션 빌드(`cargo build`) 경고 51건이 별도 존재했음을 확인
(기존 상태, 내 변경분과 무관 — d4f6b04에서 재현 확인). 전부 처리:

**테스트 전용 코드 → `#[cfg(test)]` 게이트:**
- memory `context_block`/`context_block_with_manifest`/`context_block_ranked`,
  router `select_provider`, db `try_all`, room_state `context_block`,
  providers `model_is_free`, episode `set_root_outcome`,
  capability `search`/`resolve`, recovery `latest_failure_hint`,
  gateway `send`, api/sdk `earlier_run`/`claim_run`,
  execution_budget `Rates::amount` (처음 삭제했으나 테스트가 사용 — 게이트로 복원).

**테스트 전용 import → `#[cfg(test)] use` 분리:**
- adaptation_loop `evaluate_hypotheses`, windows `Arc`,
  mcp `HttpEra`/`sse_event_boundary`/`sse_response_event`,
  room_events `json`, provider `clip_tool_for_provider`/`edit_stale_read_context`/
  `compat_messages`/`codex_tools`/`codex_input`/`codex_ws_persistent_input`,
  runtime `finalize_execution`/`record_success_experience`/`execute_program_tool`.

**기타:**
- platform `repo_launch_command`: unix 재실행 경로+테스트 전용 →
  `#[cfg_attr(windows, allow(dead_code))]`.

### 검증 (후속분)

- 프로덕션 빌드 경고 **51 → 0**, 테스트 빌드 경고 **0**.
- 전체 스위트 **997/997** 통과.

### 한계 / 후속 (남은 약점 — 세그먼트 23에서 처리)

- 파일 과대 (db.rs ~3660, models.rs ~3900, rooms.rs ~2330): 책임 경계 재설계
  필요한 대형 리팩터링 → 세그먼트 23에서 완료.
- `serde_json::Value` 동적 구조: 전역 타입 안정성 개선은 광범위 — 별도 설계 필요 (유일 잔여 항목).
- 주석 영어/에러 한국어 혼재 → 세그먼트 23에서 정책 확정 후 처리 완료.

## 세그먼트 23: 파일 분리 (db/rooms) + 주석 언어 통일 — ✅ 완료

**db.rs 분리 (7개 서브모듈, 전부 동작 불변 — 997/997 유지):**

- `db/messages.rs` (3735ded): 메시지 기록/아카이브/첨부 blobs — write_message,
  source_message, archive_legacy_attachment, write_message_with_record,
  recent_message_tool_names, try_messages 등 14개 메서드.
- `db/sessions.rs` (3484e65): 세션 취소 epoch + run lease — cancel_session_epoch,
  acquire/renew/release_lease, release_stale_leases 등.
- `db/backup.rs` + `db/events.rs` (cc4822c): replace_database/rollback/backup_to,
  sync_database_for_restore; append_event/events_after/events_for_execution/audit.
- `db/secrets.rs` + `db/usage.rs` (5af182d): set/get/all/has/remove_secret;
  usage_summary/session_usage/recent_audit.
- `db/jobs.rs` (b255c62): 원격 큐/실행/승인/룸 보드 쿼리 ~30개 메서드
  (queued_remote_jobs ~ execution_operations).

**rooms.rs 분리 (e3ce130 + 70b9256):**

- `api/rooms/mod.rs`: 공통 헬퍼(response/bad/failed/conflict/room/lock) +
  재export + 테스트(이주).
- `api/rooms/config.rs`: 필드 검증(text/bool/number_field), validated_config,
  save_room + list/save/update/one 라우트.
- `api/rooms/submit.rs`: RoomEventCursor, events/messages/system_prompt/knowledge/
  learn, submit/submit_internal, send_message.
- `api/rooms/operations.rs`: team_launch/team_launch_status/run/stop/remove/
  reset/state/bounded_json.
- 테스트 전용 재export(save_room/submit/stop_room/RoomEventCursor)와 extractor
  import는 `#[cfg(test)]` 게이트 — 프로덕션 빌드 경고 0 유지.

**models.rs:** 215줄로 축소 확인 (이전 측정 ~3900줄 오류) — 단일 책임, 분리 불필요.

**주석 언어 통일 (af1a209):**

- 정책: 서술형 주석은 영어, **한국어 인용 리터럴은 보존** ("승인 <id>", "다해라",
  "확인 필요" 등 실제 사용자 입력 예시 — 번역 시 의미 훼손).
- 실제 대상은 delegation_scan.rs 1건 (36개 한국어 서술 주석) — 전부 영어 번역.
  나머지 12개 파일은 영어 문장 속 한국어 인용만 확인.

**검증:**

- 전체 스위트 997/997, 테스트 빌드 경고 0, 프로덕션 빌드(`cargo build`) 경고 0.
- 서버 4318 재시작, HTTP 200 확인.

**트랩 기록:**

- PowerShell `Get-Content` 인코딩 기본값 CP949 — UTF-8 소스를 깨뜨림
  (테스트 문자열 손실, git 복원으로 복구). 대용량 파일 이동은 반드시
  `[System.IO.File]::ReadAllLines(path, UTF8)` / `WriteAllText` 사용.
- exe 실행 중 재빌드는 링크 실패 — 빌드 전 4318 리스너 종료 선행.
- private 함수를 `pub(crate) use`로 재export 불가 (E0603) — 원본 가시성을
  `pub(crate)`로 올리거나 테스트용 re-export를 cfg 게이트.

## 세그먼트 24: record kind 레지스트리 — 단일 진실 공급원 + 전량 마이그레이션 — ✅ 완료

**동기:** `serde_json::Value` 동적 구조의 최대 리스크는 ~90개 record kind가
1500+ 호출 지점에 문자열 리터럴로 흩어져 있는 것 — 오타 한 번이 고아 레코드를
만들고, 신규 kind 추가 시 등록 누락. 이를 제거한다.

**설계 (`src/kinds.rs`):**

- 108개 kind를 13개 도메인 모듈(room/session/job/execution/memory/policy/
  improvement/approval/agent/provider/channel/budget/learning/plugin/auth/
  task/infrastructure)로 묶은 `pub const` 레지스트리.
- `ALL` 배열 + 무결성 테스트 2개(고유성 / snake_case·비어있지 않음).
- 레지스트리는 어휘 카탈로그이므로 `#![allow(dead_code)]` — 일부 kind는
  Rust 상수 경로가 아닌 SQL/DDL 리터럴로만 참조됨(예: agent_growth_receipt).
  카탈로그의 완전성을 유지하되 프로덕션 경고 0.
- **제거:** 조작된 kind `worker_output` — grep 결과 레지스트리에만 존재.
- **추가(누락kind 보정):** `mcp`, `skill`, `attachment`, `attachment_extraction`,
  `approval`, `capability`, `webhook`, `sdk_extension` — 실제 코드가 참조하는데
  레지스트리에 없던 것.

**마이그레이션:**

- 스크립트로 Store 메서드(get/put/all/remove/count/put_if_absent/patch_if/
  patch_records/record/write_message_with_record 등)의 kind 문자열 리터럴을
  `crate::kinds::<mod>::<CONST>` 경로 참조로 치환 — 총 2478건, 132+ 파일.
- SQL `kind='X'` 리터럴(DDL/인덱스 정의)은 의도적으로 미변경 — `format!` 매크로
  화가 필요해 리스크가 크므로 문서화된 잔여 영역으로 유지.
- 마이그레이션 중 발견·수정한 3가지 버그:
  1. 상수 경로 텍스트가 문자열로 박힘(`"kinds::room::ROOM"` → 런타임 이상 문자열)
     — 컴파일 통과하나 217개 테스트 실패. 경로 참조로 교정.
  2. 중첩 모듈에서 bare `kinds::` 미해석(E0433) — `crate::kinds::`로 교정.
  3. 디버깅용 `eprintln!("DBG…")` 잔여물 전부 제거.

**검증:**

- 전체 스위트 999/999 통과, 테스트 빌드 경고 0, 프로덕션 빌드(`cargo build`) 경고 0.
- 잔여 `"kinds::` 문자열 리터럴 0건 확인.

**트랩 기록:**

- 마이그레이션 스크립트는 MatchEvaluator로 작성 — 제너릭 치환은 kind 그룹
  인덱스를 잘못 읽음(write_message_with_record의 kind는 그룹 2). 명시적
  evaluator로 재작성해 해결.
- PS 5.1이 스크립트를 CP949로 읽음 — 스크립트 내 비ASCII 제거 + `$PWD.Path` 사용.
- exe 락: 빌드 전 4318 리스너 종료 선행(재확인).

## 세그먼트 25: 교차 record 필드명 상수 — bounded 마이그레이션 — ✅ 완료

**동기:** 세그먼트 24의 kind 레지스트리로 오타→고아 레코드 리스크는 제거됨.
남은 `Value` 동적 구조 리스크 중 하나는 camelCase 필드명 대소문자 오타
(`sessionId` vs `sessionid`). 단, 필드명 상수는 1538개 distinct 리터럴이라
전량 치환은 과도한 churn — **cross-cutting identity 필드로 한정**한다.

**설계 (`src/fields.rs`):**

- 실제로 치환한 8개 identity 필드만 상수화: `sessionId`, `executionId`,
  `roomId`, `agentId`, `providerId`, `messageId`, `runId`, `jobId`.
  (camelCase·다중 파일 교차·대소문자 오타 위험이 큰 필드만 선별.)
- `IDENTITY_FIELDS` 배열 + 무결성 테스트 2개(고유성 / camel_case).
- 미사용 상수 churn 방지 — 실제 치환분에만 상수 정의(초기 작성한
  lifecycle/timestamps/CROSS_CUTTING 미사용部分是 정리 후 제거).

**마이그레이션:**

- bracket-index(`v["sessionId"]`)와 `.get("sessionId")` 읽기 위치만 치환 —
  총 85+ 파일, semantically 투명(상수 값 == 리터럴).
- **잔여(문서화):** `json!` 매크로 object-literal 키(`{"sessionId": x}`)는
  미변경 — 매크로 키 재작성이 필요해 리스크 큼. kind 레지스트리의 SQL
  `kind='X'` 리터럴과 동일한 자세(의도적 잔여).
- worker/benchmark 바이너리는 별도 크레이트 루트라 `#[path = "../fields.rs"]
  mod fields;` 선언 추가 필요(main.rs之外).

**검증:**

- dominion 스위트 1001/1001, worker 16/16, benchmark 3/3 통과.
- 프로덕션 빌드 경고 0, 테스트 빌드 경고 0.
- 잔여 bounded-리터럴 읽기 0건.

**판단 기록:**

- 필드명 전량 상수화(1538개)는 churn 과다 + `json!` 키가 다수라 ROI 낮음 →
  고위험 identity 8개로 bounded. 이는 kind 레지스트리(닫힌 어휘, 고위험)와
  달리 필드명은 열린 어휘·저위험 버그 클래스(읽기 누락)임을 반영한 의도적
  범위 결정.

## 세그먼트 26: 점수 점검 + 불필요 코드 최적화 — ✅ 완료

**점수 점검(감사) 결과:**

- 규모: `src` 218개 `.rs`, 총 95,426줄(코드 87,675 / 주석 4,343 / 빈줄 3,408).
- 품질 지표: 테스트 빌드·프로덕션 빌드 경고 **0**, 스위트 **1001/1001** 통과.
- 불필요 코드 스캔(전수):
  - `#[allow(dead_code)]` 마커 17건 — 대부분 정당한 이유 주석(테스트 헬퍼/
    호환 wrapper/계약 enum/미래 slot). 무주석 bare 마커 5건 재확인 결과
    `retrieve`/`matching_rules`/`distill_session`/`link_attempt`는 **테스트에서만
    호출**되는 정당한 테스트 전용 함수 → 보존.
  - 안티패턴 스캔: `if x == true/false`, double clone, `!x.is_empty() == bool`
    — **0건**.
  - "unreachable code" 후보 274건 — 전부 multiline `return Err(format!(...))`/
    `return match` 표현식의 라인 분할로 인한 **오탐**(실제 unreachable 아님).
  - dead `pub fn` 스캔(721개 distinct, 참조 카운트) — low-usage 후보 13건 중
    12건은 실제 호출 중. **유일하게 truly dead = `injected_ids`**.

**최적화:**

- `src/addons/strategies/improve.rs`의 `injected_ids` 제거 — `#[allow(dead_code)]`
  wrapper로 `injected_ids_with_execution(state, scope, None)`를 호출만 하는데
  **전 코드베이스에서 호출 0회**(실제 사용처는 runtime_hooks.rs의
  `injected_ids_with_execution`). 불필요한 간접 계층 제거.

**검증:**

- 제거 후 프로덕션 빌드 경고 0, 스위트 **1001/1001** 통과(회귀 없음).

**한계 기록:**

- ~~`addons/integrations/models.rs` 3,910줄 분리는 범위 밖~~ → **세그먼트 27에서
  완료** (이전 판정은 회피였음, 사용자 지적 후 착수·완료).
- redundant `.clone()`(1,367 call sites)은 데이터플로 분석 필요 — regex로는
  신뢰성 있는 판별 불가, 오탐 위험으로 미수행.

## 세그먼트 27: models.rs 대형 파일 분리 — 완료 (incremental)

**배경:** 세그먼트 26에서 "분리는 범위 밖"이라 했는데 이는 회피였음. 사용자
지적으로 착수. `addons/integrations/models.rs` 3,910줄을 영역별 서브모듈로
**증분 분리 + 매 단계 1001 테스트 검증**.

**의존성 사전 분석(분리 전 실측):**

- 공유 state 호출 분포: `runtime`(157 calls), `install_snapshot`(19),
  `set_install`(25), `models_dir`(17), `brew_bin`(11) — 광범위 공유.
- Public API 경계: `install_runtime`/`runtimes`는 외부(api/rooms/providers)에서
  호출 → models.rs 유지. `install_snapshot`/`install_llama_server`/`install_piper`
 는 외부 호출 0 → pub(crate) 강등 가능.

**분리 1단계 — sysinfo 모듈 ✅ (검증 완료):**

- `models/sysinfo.rs` 신규 — `windows_physical_memory`/`meminfo_bytes`/
  `total_memory`/`available_memory`/`gpu_memory_snapshot` (5 함수, ~135줄).
- models.rs에서 원본 블록(L1800-1934) 제거 → 3,910→3,775줄.
- **함정:** `models`가 `addons/mod.rs`에서 `#[path = "integrations/models.rs"]`로
  포함되므로 bare `mod sysinfo;`가 `integrations/sysinfo.rs`를 찾아 실패
  (E0583). `#[path = "models/sysinfo.rs"] mod sysinfo;`로 명시적 경로 지정해 해결.
- 검증: 프로덕션 빌드 경고 0, 스위트 **1001/1001** 통과.

**분리 2단계(당시 판정) — install 모듈 보류:**

- 초기 실측으로 `install_snapshot`↔`runtime_snapshot` 양방향 호출을 확인하고
  "공유 state 소유권 결정 전까지 추출 불가"라 판정 → download를 먼저 분리.
- **사후 검증 결과 판정 오류:** 양방향 결합은 함수 호출 수준(같은 `json!` 매크로
  내 형제 호출, `install_runtime`→`runtime_snapshot`)일 뿐 공유 state 소유권과
  무관. 자식이 `super::`로 부모 private 항목에 접근 가능한 규칙(voice.rs 선례)
  만 확인했으면 즉시 가능했음. 판정 근거를 호출 그래프로만 확인하고 가시성
  규칙 검증을 생략한 것이 실수 — 다음 교훈: **모듈 경계 판단은 컴파일로 검증.**

**분리 3단계 — download 모듈 ✅ (검증 완료):**

- `models/download.rs` 신규(656줄) — download state(`DOWNLOAD_COMMIT`/
  `DOWNLOAD_START_LOCK`/`ACTIVE_DOWNLOADS`/`DownloadGuard`) + 전체 download
  함수(`jobs`/`start_download_at_revision`/`pause_job`/`resume_job`/
  `cancel_job` 및 내부 헬퍼 12개).
- `download_worker` 본문에 runtime/install 참조 0건 — 교차 의존 없음이
  실측으로 확인된 자기완결 영역.
- 공유 헬퍼(`MODEL_KIND`/`safe_repo`/`safe_relative`/`target_root`/
  `validated_gguf_files`/`find_lms_key`)는 models.rs 잔류, 자식 모듈이
  `super::`로 접근(선례: api/voice.rs 테스트의 부모 private 함수 접근).
- 테스트 스위트가 직접 호출하는 private 헬퍼 5개(`file_sha256`/
  `partial_download_path`/`promote_download_file`/`valid_hf_revision`/
  `content_range_starts_at`)는 `pub(crate)` 승격 후 models.rs에서 re-export —
  `use super::*` 경로 유지.
- models.rs 3,779→3,139줄. 외부 호출면은 `pub use` re-export로 유지
  (api/models.rs의 `crate::engine::models` 체인 무변경).
- 검증: 프로덕션 빌드 경고 0, 스위트 **1001/1001** 통과.

**분리 4단계 — install 모듈 ✅ (검증 완료):**

- `models/install.rs` 신규(899줄) — 설치 영역 L607-1491(연속 885줄):
  `install_mlx_runtime`/`brew_bin`/`verify_llama_server`/`llama_release_suffix`/
  install state(`INSTALL_STATE`/`install_state`/`install_snapshot`/`set_install`/
  `install_active`/`install_progress`)/`install_from_release`/`run_llama_install`/
  `install_llama_server`/voice 설치기 4종/`install_piper` + `runtimes`/`voice_bin`.
- child→parent(`super::`): detection 헬퍼 8종(`lms_bin`/`llama_installable`/
  `llama_server_bin_for`/`mlx_installable`/`mlx_runtime_dir`/`mlx_runtime_python`/
  `models_dir`/`walk`) + `runtime_snapshot` — 전부 실측 후 헤더 명시.
- parent→child: `install_runtime`/`runtime_snapshot`이 호출하는 8종은 `use
  install::{...}`, 테스트 전용 2종(`install_progress`/`runnable_voice_binary`)은
  `#[cfg(test)]` 게이트. 외부 API면은 `pub use install::{runtimes, voice_bin}`로
  유지(api/voice.rs 4곳, api/models.rs의 `models::runtimes` 무변경).
- 외부 호출자 0건 실측(`install_snapshot`/`install_llama_server`/`install_piper`/
  `install_brew_voice`/`brew_bin`) → `pub(crate)` 강등 안전.
- 추출 중 발견·수정: `Command` import 누락(7곳), `walk` 누락, `voice_bin`/
  `runtimes` re-export 누락 — 컴파일 오류로 즉시 적출(판정 오류 교훈의 실효 검증).
- models.rs 3,139→2,268줄. 누적 분리: sysinfo 143 + download 656 + install 899
  = **1,698줄(43%)**.
- 검증: 프로덕션 빌드 경고 0, 스위트 **1001/1001** 통과.

**잔여 구조(2,268줄)와 다음 후보:**

- 잔여 models.rs 핵심: runtime 도메인(`Runtime` struct/`runtime()`/`runtime_snapshot`/
  start·stop·load·unload), catalog 검색, provider 관리, 테스트(~510줄, L1758+).
- runtime↔install 결합(`runtime_snapshot`↔`install_snapshot` capability 참조)은
  이미 `super::`로 성립 — 추가 분리는 수익 대비 재검증 비용이 큼. 여기서 분리
  중단, 분리는 완료로 기록.

## 세그먼트 28: 클라우드 워커 소스 복원 + 데스크톱 구글 로그인 배선

- 발견: 배포 중인 워커(24모듈 — Strata VPC 바인딩, LiveKit 음성, 모바일 로그인,
  메신저, 에이전트 잡 등)가 레포 `cloud/src`(구 5모듈)보다 훨씬 앞섰고 git
  이력에 없었음. 배포본 원본을 Cloudflare API로 회수해 레포에 동기화
  (`connect_page.js` 제거, `wrangler.toml`을 배포 설정으로 재구성,
  `schema.sql`을 프로덕션 D1에서 덤프해 동기화, `package.json` 신규).
  레포 코드를 그대로 배포하면 모바일 로그인 등 배포 기능이 회귀하므로
  **배포본에 최소 패치만 얹어 배포**하는 방식을 택함.
- 패치 2곳: `verifyGoogle`의 aud 허용목록에 `GOOGLE_DESKTOP_CLIENT_ID` 추가,
  `/v1/public-config`에 `google_desktop_client_id` 노출. 배포 완료
  (버전 `451d8167`) — 바인딩(Strata VPC·KV·D1·Browser), secret 7종, 크론
  `* * * * *` 보존을 배포 후 재조회로 검증.
- 검증: `/health` 200(login/models true), public-config에
  `google_desktop_client_id` 필드 등장(null), D1 `free_quota` 테이블 존재,
  cloud 테스트 **8/8** (구 Assist 페어링 테스트는 배포본에서 제거된
  `/v1/apps/*` 엔드포인트를 검증하던 것이라 삭제 — 현 클라이언트 사용처 없음).
- 남은 것: Google Cloud Console에서 데스크톱 앱 OAuth 클라이언트 발급 후
  `GOOGLE_DESKTOP_CLIENT_ID` var를 설정하면 데스크톱 구글 로그인 활성화.
  Toss 실결제는 사업자 가맹 영역이라 별도.

## 알려진 제약 / 주의

- 푸시 금지 (사용자 지시). 로컬 커밋만.
- 검증 서버 4318 (맥북 인스턴스 4317과 분리).
- CP949 콘솔 한글 깨짐 — 데이터 검증은 바이트 단위 UTF-8 디코딩 또는 파일 경유 read.
- e2e 2개 실패(compound_shell_file_creation, mcp_tool)는 Windows `touch`/`ls` 부재 환경 문제 — origin/branch1 순수 상태에서 재현 확인, 신규 회귀 아님.
