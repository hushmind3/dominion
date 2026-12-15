# DOMINION 하네스 완성 설계 (2026-12-11)

목표: "어떤 모델을 물려도 잠재력을 끌어내는" 모델 무관 하네스 — PC 로컬 코어 + 공개 SDK + 여러 사람이 쓸 수 있는 구조.
조사 근거: [HARNESS-RESEARCH-2026-12-11.md](HARNESS-RESEARCH-2026-12-11.md), [CORE-ALGORITHM-BOUNDARY-2026.md](CORE-ALGORITHM-BOUNDARY-2026.md), [HARNESS.md](HARNESS.md).
원칙: AGENTS.md v30 교체 가능 모듈 설계 — 핵심 구성 요소는 독립 교체 가능, 공급자 형식 종속 금지, 실제 연결 검증 없이는 완료 기록 금지.

## 1. 현황 (이미 계약대로 구현 확인된 것)

실사 보고 (서브에이전트 4, 2026-12-11)에서 확인:

| 계약 요소 | 상태 | 근거 |
|---|---|---|
| 단일 강제 루프 (Engine::drive) | ✅ | crates/dominion-harness/src/engine.rs:16-127 |
| 효과 경계 (승인·영수증·취소·needs_review) | ✅ | src/engine/chat/runtime/tool_dispatch.rs |
| 압축 (80% 임계·고정 상한 없음, 원문 보존, 빈 요약 오류) | ✅ | src/addons/knowledge/compact.rs:88-221 |
| 위임 3형식 (단일/팀/외부 CLI) | ✅ | tool_delegation.rs, team_orchestrator.rs |
| 게이트웨이 추상화 (4어댑터) | ✅ | src/addons/integrations/gateway.rs |
| 스킬 점진 공개 | ✅ | chat_context.rs:301-334, skills.rs |
| capability 협상 | ✅ (기존) | CORE-ALGORITHM-BOUNDARY §"Model/endpoint capability negotiation" — endpoint+model→endpoint→model→provider 기본값 우선순위로 ModelCapabilities 머지, 명시 false 차단 |
| tool-catalog Rust↔React 공유 | ✅ | assets/tool-catalog.ko.json |
| 기억 evidence-lineage | ✅ | algorithms.rs:103-109 |

**결론**: 기반은 있다. 완성까지 남은 것은 "연결·검증·문구 일관성" 레이어.

## 2. 설계 결정

### D1. 단일 와이어 프로토콜 수렴 — OpenAI 호환 chat completions을 표준으로

**결정**: 프로바이더 = 엔드포인트(baseURL) + 인증 + capability 플래그. 어댑터는 전송 세부 차이의 예외로만 존재.

**근거**: Codex CLI가 동일 결론 — Responses API 하나로 수렴, `chat` 프로토콜은 설정 로드 시 거부. "모델 무관"을 어댑터 추상화가 아니라 프로토콜 강제 + 엔드포인트 파라미터화로 구현. 어댑터 계층이 적을수록 유지비 낮다.

**현황**: gateway가 Codex WS / Anthropic / OpenAI 호환 / CLI 4종 어댑터 유지.

**남은 작업**:
- strata(127.0.0.1:8080), llama.cpp, vLLM, Ollama = 모두 "OpenAI 호환 + capability 선언"으로 등록 — 별도 어댑터 없음
- Anthropic/Codex 어댑터는 레거시 경로로 유지하되 신규 등록은 OpenAI 호환만 받음 (마이그레이션 문서화)
- 프로바이더 등록 시 `api: openai-compatible` + `compat` 블록 강제 (D2)

### D2. Capability 계약 — 선언형 + 검증형

**결정**: 모델 capability는 3중 출처로 구분한다: `declared`(사용자/운영자 선언), `negotiated`(실제 협상), `probed`(검증 측정). 기본값은 declared, 승격은 probed로만.

**2026-12-11 실증 결과 (설계 전 확인):**
- 6레이어 머지 이미 구현됨: `endpointModelCapabilities → endpointCapabilities → modelCapabilities → capabilities → provider → observed` (model_capabilities.rs:23-36) — 설계 문서의 "선언형은 있다"가 아니라 **"6레이어 전부 있다"**
- `observedModelCapabilities` 자동 수집 확인: `/v1/models` 응답에서 contextTokens 추출 (providers.rs:1986-1996), strata 형식(`max_model_len`)은 `published_context_limit`(providers.rs:1853)이 이미 파싱 가능 — **strata 등록 자체는 이미 동작 중**
- declared > loaded면 에러 거부 (models.rs:1992-2007) — "주장이 실측보다 크면 거부" 이미 존재
- 연결 ping 존재 (providers.rs test_provider, openai형 max_tokens=4 ping) — **그러나 HTTP 상태만 확인, 응답 본문 미확인**
- **실제 발견한 drift 사례**: strata 프로바이더 레코드는 `qwen4-35b-a3b-ud-iq3_xxs` (2026-12-11 04:10 관측)인데 현재 서버는 `qwen4-35b-a3b-ud-iq2_xxs` 제공. strata는 요청한 model ID를 **무시하고 로드된 모델을 서빙**하므로 ping은 통과하고, 세션 기록은 iq3로 남지만 실제 추론은 iq2로 Happens — "선언≠실측"이 추상 문제가 아니라 **실제로 깨진 상태**임을 실증

**근거**: 오픈 하네스 공통 약점 — "로컬 모델 능력은 프로바이더 응답 또는 설정이 주장하며 검증 불가" (OpenCode, Goose, Pi 3개 모두 동일). 해법:
- Pi의 `compat` 플래그: API 불일치(developer role, reasoning 필드명, tool_result name 요구 등)를 **코드 수정이 아니라 설정 데이터**로 흡수
- OpenClaw의 검증 온보딩: 모델 등록 후 **실제 도구 호출 1회 성공 시에만** `probed` 승격, 실패 시 기본 전환 거부

**현황**: ModelCapabilities 머지 로직은 있음 (선언형 + observed 레이어). probed 레이어 없음. 정체성 검증 없음 (2a에서 추가 중).

**남은 작업 (2a 범위 축소 확정 — 실증 기반):**
1. ~~연결 테스트에 모델 정체성 검증~~ → **구현 완료**: `apply_model_identity` (providers.rs) — ping 응답의 `model` 필드 vs 요청 모델 비교, 불일치 시 `modelMismatch`+한국어 경고, ok는 true 유지(연결은 정상이므로). 유닛 4개 통과.
2. 툴 호출 probe (별도 단계): 도구 스키마 1회 전송 → tool_call emitted 확인 → `observedModelCapabilities[model].probedToolCalls` 기록. **2a-minimal 범위 밖, 다음 단계**
3. stale 레코드 교정 경로: ping이 mismatch 발견 시 사용자에겐 표시하되 자동 갱신은 하지 않음 (데이터 임의 변경 금지 원칙) — UI가 판단
4. `/models` 상태에 출처 표시: declared / observed / probed — 다음 단계

### D3. 압축·기억 이원화 — 불변 계층 vs 대화 계층 — ✅ 가드 완료

**결정**: 지침/정기 기억/프로젝트 컨텍스트는 디스크에서 재로드되는 불변 계층. 대화만 압축 대상. 압축 시 불변 계층은 절대 요약하지 않는다.

**근거**: Claude Code "What survives compaction" 표 — CLAUDE.md·메모리·플랜은 디스크 재로드, 스킬은 토큰 예산 재부착. Codex의 usable 95%/auto 90% 비율 + Overflow 시 앞쪽 제거+캐시 보존.

**설계 전 실증 (2026-12-12):**
- memory는 이미 구조적으로 분리됨: 별도 테이블, `memory.forgetting` 커널="never", 매 턴 시스템 아이템으로 재컴파일 — 압축 후보에 안 섞임
- compact.rs는 세션 메시지만 압축, 원문 SQLite 보존
- 실제 갭 = 명시적 계약·방어 부재 (미래 라우팅 변경 시 회귀 경로)

**구현 완료:**
- `memory.protected` 커널-kind 등록 (kernels.rs, implementation "immutable")
- compact.rs 가드: `is_protected_row`/`first_protected` — checkpoint가 보호 행을 절대 넘지 않음
- 회귀 테스트 2개 추가 (보호 행 경계 / 첫 행 보호 시 압축 전면 차단)

**한계 (정직 기록)**: 가드는 방어적 — 현재 실세션에 보호 마커를 쓰는 코드 없음. 진짜 분리는 memory 재컴파일 구조가 수행 중.

### D4. 서브에이전트 계약 — 격리·요약·예산 — ✅ 스캔 완료

**결정**: (1) 서브에이전트는 독립 세션 + 부모 세션 ID 연결, (2) 부모에게 **답변+근거 ID만** 반환 (전체 도구 출력 금지), (3) 출력 스캔 — 지시형 패턴 마커 처리, (4) 예산 상한: 동시 수, 깊이, 토큰/시간 게이트, (5) 위임은 명시적 요청 시만 강제 실행.

**근거**: Claude Code — 서브에이전트 요약 반환 + 출력 스캔(`[harness:...]` 마커) + `max_budget_usd` 포함 상한. Codex — `spawn_agent` + `fork_turns` 이식량 제어 + "강제 위임은 비용 +55%" 공식 가드. Goose — 중첩 금지, 자식 mode 강제.

**현황**: 위임 3형식 구현됨, 팀 예산 전파(1113bd0) 완료. 병렬 실측 21.3초 기록(HARNESS.md).

**구현 완료 (2026-12-12):**
- `delegation_scan.rs` — 한/영 지시형 패턴 30개, 미검출 시 무통과(토큰 비용 0), 검출 시 마커 + 역슬래시 무효화 표기(내용 보존)
- `task_payload` 통합: 팀 `nodes[].answer`(sessionId 조회 전) + `content`(워커 응답) 스캔, `scanFlagged`/`scanMatches` 감사 필드
- 유닛 9개 추가 (모듈 7 + 통합 2), 전체 944 passed/0 failed

**한계 (정직 기록)**: 휴리스틱 보조 방어선 — 보장 아니며 우회 가능. 진짜 강제는 Rust 실행 경계(승인·영수증·샌드박스). 오탐 시에도 삭제·변조 없이 표기만 추가.

**남은 작업**: 깊이 상한은 현재 ≤4 — 유지. 출력 스캔의 감사 기록 영속화(job 이벤트 기록)는 검토 단계.

### D5. SDK 공개 계약 — 공공재 방향 — ✅ 완료

**결정**: `dominion-agent-sdk`를 외부 개발자가 쓰는 공개 계약으로 문서화한다. 내장 SDK 호출 경로(`run_embedded`)를 프로덕션에 명시적으로 조립하거나 제거 결정.

**근거**: Claude Code — CLI/SDK/워크플로우가 동일 루프 엔진 공유. Pi — "하네스가 아니라 부속품을 조립". 사용자가 지시한 "공공재처럼 여러 명이 쓸 수 있게".

**run_embedded 의도 확인 (2026-12-12)**: `native/backend.rs:1` 주석 "Adapter to the existing embedded execution path, not an agent loop" — SDK 외부 호스트용 임베디드 경로. 프로덕션(src/)은 `run`+MainTurn 경로만 사용하며 `NativeHost`/native backend 참조 0건.

**결정**: 제거하지 않고 "SDK 전용 경로, 프로덕션 미조립"으로 명시 — 외부 임베딩이 의도된 소비자.

**구현 완료**:
- README에 "Public contract" 섹션 추가 — 안정 표면(run/run_embedded/Snapshot/BudgetLedger/핵심 reexport) vs 비계약(프로덕션 SQLite 스키마, 프로바이더 어댑터, NativeHost) 명시
- run_embedded "프로덕션 미조립, 의도적 보관" 문서화 — src/ 부재를 제거 신호로 오독 금지
- 재개 규칙(미정산 의도 재개 금지) 계약에 포함

### D6. 프롬프트 레지스트리 통합 (클린업) — ✅ 2b 완료

**결정**: PromptSpec의 `location` 필드가 가리키는 파일은 실존해야 하고, 런타임 문구는 레지스트리 렌더링과 같은 출처여야 한다.

**실증 결과 (2026-12-11, 구현 전 전수 확인):**
- `turn_body.rs` 부재 확정 — SPECS 13개가 참조
- 하드코딩 발화 10곳 발견 (9곳 문구 동일, 1곳 drift: acceptance_retry)
- dead spec 2개: agent.adaptation_result (아키텍처적으로 레거시 — 개입이 일반 도구 호출로 실행되어 결과가 이미 tool result로 전달됨), agent.program_review (연결 지점 존재: chat_program.rs program 실패 경로)
- agent.decomposition은 이미 render() 사용 중

**구현 완료:**
1. acceptance_retry 레지스트리 default를 런타임 문구로 정렬 (행동 불변 + 오버라이드 실효)
2. 하드코딩 10곳 → render() 교체 (plan, procedure_retry, acceptance_retry, procedure_observation, read_before_write, blocked_repeat, repeat_feedback, adaptation_error, adaptation_no_progress, acceptance_complete)
3. 중복 제거 로직 robust화: effective + builtin 양쪽 매칭 (중간 세션 오버라이드에도 stale 잔존 없음, 기존 시맨틱 보존)
4. program_review 연결: 레지스트리 안내 + 구체적 실패 정보 첨부
5. adaptation_result: "미연결(레거시)" honest 표기
6. location 메타데이터 13개 정정 → 실재 파일 경로
7. 회귀 테스트 추가 (런타임 문구 동기화 가드)

**검증**: 유닛 935 passed/0 failed, 라이브 카탈로그에서 turn_body 참조 0건 확인. e2e 재검증은 WORKLOG 세그먼트 4 참조.

**남은 결정 사항**: adaptation_result 스펙 처분(제거 or 재설계). tool_phase.rs:744 "Execution verifier detected stalled progress"는 레지스트리 미등록 영문 메시지 — 별도 스펙화 검토.

## 3. 단계별 실행 계획

| 단계 | 내용 | 산출물 | 검증 |
|---|---|---|---|
| 1 | 계약서 작성 (이 문서) + INDEX 등록 | docs/HARNESS-COMPLETION-2026-12-11.md | ✅ 완료 |
| 2a | 모델 정체성 검증 (ping 응답 model 비교) | providers.rs apply_model_identity | ✅ 커밋 9973c71, 유닛 4개 |
| 2b | 프롬프트 레지스트리 클린업 (D6) | 문구 통합 + 테스트 | ✅ 커밋 a9b6af1, 유닛 935→944 |
| 3a | 서브에이전트 출력 스캔 (D4) | delegation_scan.rs + task_payload 통합 | ✅ 커밋 cf5ca93, 유닛 9개 |
| 3b | 툴 호출 probe (D2) | providers.rs probe_tools | ✅ 커밋 3ecca21, strata 실증 probed=true |
| 3c | 기억 불변 계층 가드 (D3) | kernels.rs + compact.rs 가드 | ✅ 유닛 946/946, e2e 대기 |
| 4 | SDK 문서화 + run_embedded 결정 (D5) | README 공개 계약 섹션 | ✅ 문서 완료 |

**순서 근거**: 2a가 "스트라타 API화"에 해당 —capability 계약이 실장되면 strata는 그냥 등록만 된다. 2b는 즉각 가능하고 작음. 3은 이후. 4는 마지막.

## 4. 수용 기준

- strata 프로바이더 등록 시 probe 실증 통과 → declared가 아니라 probed 승격 확인
- 미보고 문맥 모델의 fallback 경로(32K 추정) 유지 — 기존 HARNESS.md 계약 보호
- 전체 unit 테스트 통과 (현재 930개 기준선)
- e2e 2개 실패는 Windows touch/ls 부재 환경 문제 — CI 기준선과 동일하게 유지 (로컬 재현 불가, 신규 회귀 아님)
- 푸시 금지 — 로컬 커밋만

## 5. 남은 결합 (Rollback 대상)

- Anthropic/Codex 어댑터: OpenAI 호환으로 전환 실패 시 재전환 가능 — 어댑터 자체는 제거하지 않음
- probe 실패 시: declared 상태로 폴백 가능 (검증 강제가 등록을 막지 않음, 경고만)
- 프롬프트 문구 교체: legacy_slot 오버라이드 mechanism 유지 (HARNESS.md §레거시 정리)

## 6. 미확인 사항

- CI 매트릭스 실측 (HARNESS.md:320 주장 vs .github/workflows 내용) — 이번 범위 밖
- ~~run_embedded의 원래 의도~~ → **확인 완료 (2026-12-12)**: `crates/dominion-agent-sdk/src/native/backend.rs:1` 주석 "Adapter to the existing embedded execution path, not an agent loop" — SDK 외부 사용자를 위한 임베디드 실행 경로. 프로덕션(src/)은 `run`+MainTurn 경로만 사용하며 `NativeHost`/native backend 참조 0건. D5 결정: 제거하지 않고 "SDK 전용 경로, 프로덕션 미조립"으로 문서화
- 도구 예산 커널 파라미터(12/80/900)와 MAX_ROUNDS 상수의 연결 — algorithms.rs:194-214 vs mod.rs:138-145
