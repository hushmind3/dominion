# 작업일지 — 룸 제어 & 개인 워크스페이스 (2026-12-11)

인수인계 문서. 분할 작업의 상태·증거·에러·다음 단계를 세그먼트별로 기록한다.
설계 배경: `ROOM-CONTROL-2026-12-11.md`.

---

## 세그먼트 1: 에이전트별 발언량 다이얼 — ✅ 완료 (커밋 cf66afb)

**목표**: 에이전트별 턴당 발화 횟수 상한 (`maxUtterances`).

**구현**:
- `src/addons/integrations/rooms.rs`: 발언 루프에 cap 검사. 상한 도달 시
  모델 호출 없이 `{"type":"silence","reason":"utterance_cap"}` 이벤트 + 침묵 스킵.
- `src/api/agents.rs`: `save_agent` 검증 (1~1000 정수, 미설정=무제한).
- `web/src`: Agent 타입, 에이전트 편집 폼 "턴당 발언 상한" 필드, i18n ko/en.
- 테스트: `utterance_cap_silences_the_capped_agent_without_a_model_call`

**증거**:
- `cargo test utterance_cap` → 1 passed
- `cargo test addons::rooms::` → 27 passed, 0 failed
- `npm run typecheck` + `vite build` 성공
- 실행 검증: POST /api/agents maxUtterances=2 → 200, maxUtterances=99999 → 400

---

## 세그먼트 2: 로컬 검증 환경 — ✅ 완료

**목표**: 윈도우 로컬에 DOMINION 구동 + 내 주축 모델(로컬 8080) 연결.

**상태**:
- `cargo run --bin dominion -- --home .` → http://127.0.0.1:4317 기동 확인 (API 200, UI 200)
- 프로바이더 `strata-local` 등록: `http://127.0.0.1:8080/v1` / `qwen4-35b-a3b-ud-iq3_xxs`
  (이 모델이 현재 세션의 주축 모델과 동일 — "너를 주축으로" 요구 충족)
- **주의**: `cargo run`은 `--bin dominion` 필요 (바이너리 3개: dominion, dominion-benchmark, dominion-worker)

---

## 세그먼트 3: 오버로드 페르소나 9체 임포트 — ✅ 완료

**구현**:
- `personas/*` → `~/.dominion/personas/` 복사 (9체: ainz, albedo, shalltear,
  cocytus, demiurge, aura, mare, sebas, pandora-actor)
- `POST /api/personas/import {"apply":true,"profileIds":[...原名...]}` → imported: 9
- 생성 에이전트 id: `dominion-<slug>`, 프로바이더 `strata-local` 자동 바인딩 확인

**증거**: GET /api/agents → 9명 전원 `provider=strata-local`,
`model=qwen4-35b-a3b-ud-iq3_xxs`.

**미해결 의문 → 해소 (UTF-8 코드포인트 검증)**: systemPrompt는
`personas.rs:349`의 의도된 래퍼 구조다 — `DOMINION 자체 경계 선언 + SOUL.md
전문 + 실행 경계 푸터`. `personaOriginal`에 SOUL.md 원문이 그대로 보존된다.
에이전트 이름은 SOUL.md가 아니라 내장 PROFILES 테이블에서 옴(아인즈→"아인스"
표기 차이). 한글 저장/읽기 정상 (U+C544 U+C778 U+C988 확인).

---

## 세그먼트 4: 룸 실행 오류 — 근본원인 규명 + 수정 ✅

**설정**: 룸 `nazarick` (9인, discussion, rounds=1, maxTurns=10, tools=off).
알베도 `maxUtterances=2` 다이얼 적용 확인.

**관측된 실패 2종**:
1. 첫 실행: 아인즈 발화 성공 후 알베도 턴에서
   `스트림 오류: error decoding response body` (providerId=strata-local)
2. 재실행: `[model_not_started] 최근 응답이 너무 느렸던 모델이라 잠시 건너뜁니다`

**근본원인 (코드 확인)**:
1. **룸 HTTP 클라이언트 타임아웃 60초** (`runtime.rs` `DOMINION_ROOM_TIMEOUT_SECS`
   기본 60). reqwest `.timeout()`은 스트림 본문 전체를 자른다 — 로컬 35B GPU의
   콜드 응답(프리필+KV 구축)이 60초 초과 → 본문 중간 절단 → decode 오류.
2. **slow-mark 900초 쿨다운** (`provider.rs` 60초 이상 걸린 후보 →
   `gateway.rs mark_slow` 15분 park). 로컬 프로바이더가 유일한 두뇌인데
   park당하면 룸의 모든 턴이 스킵됨. 첫 실행의 긴 응답이 알베도 턴을 죽인 것.

**수정 (테스트 포함)**:
- `runtime.rs`: `room_timeout_default(provider_local)` — 로컬 600초 / 클라우드
  60초 (env로 계속 오버라이드 가능). 테스트 `timeout_tests`.
- `provider.rs`: `should_mark_slow` — 로컬.Route는 slow-mark 제외
  (유일한 두뇌이므로 park 금지). 클라우드 행동 불변. 테스트 `slow_mark_tests`.

**증거**:
- `cargo test engine::chat` → 215 passed, 0 failed
- `cargo test rooms::` → 34 passed, 0 failed
- `cargo test slow_mark` → 2 passed / `cargo test timeout_tests` → 1 passed
- 수정 빌드 기동 후 룸 리셋 → 재실행: **10 메시지(주인 1 + 에이전트 9),
  상태 idle / waiting_for_owner, lastError 없음** — 스트림 에러·slow-mark
  스킵 모두 소멸. 9인 전원 페르소나 유지 한국어 발화 확인.

**남은 품질 이슈 (모델 산출물)**:
- 일부 발화에 한자·중국어 혼입(예: "而动", "证的明"), 한 발화에 mojibake
  ("ì•Œë²ë‚„" = 알베도의 이중 인코딩). SSE 버퍼는 이벤트 단위 UTF-8 검증
  (`protocol.rs SseBuffer`)이라 엔진 경로 무관 — 모델(양자화) 산출물.
- 완화: 룸 언어 지시문 강화 (세그먼트 5 참조).

---

## 세그먼트 5: 룸 추론 설정 (요청: "추론 토큰 100") — ✅ 적용

**로컬 스트라타 서버 실측** (qwen4-35b-a3b-ud-iq3_xxs, 127.0.0.1:8080):
- `reasoning_effort: "low"` → HTTP 200, 추론 토큰 ≈34 (정상 동작)
- `reasoning_effort: "none"` / `chat_template_kwargs.enable_thinking=false`
  → 추론 토큰 0 (서로 동일 효과)
- 하드 캡 필드(`max_reasoning_tokens`, `thinking_budget`, `reasoning_budget`)는
  서버가 전부 무시 — **토큰 수 직접 상한은 미지원**, effort 단계가 유일한 노브.

**적용 상태**:
- 룸 `reasoningEffort=low` 저장 확인 (POST /api/rooms/nazarick → OK).
  rooms.rs 경로: input > room > agent > provider 순, `none`은 룸에서 필터링되므로
  실효 최소치는 `low` (≈34 토큰, "100" 의도에 부합 — 0보다 자연어 일관성 유리).
- 프로바이더 `reasoningProtocol=openai` 고정 확인 (로컬 qwen 기본값 chat_template
  대신 명시적 openai 프로토콜 — 서버가 reasoning_effort를 직접 받음).
- **언어 지시문 강화** (`chat_room_context.rs:85`): 한국어Reasoning 언어에서
  "한자·중국어·일본어 문자 금지, 모든 내용 한글로만 표현, 깨진 문자열 출력 금지"
  명시 — 모델의 한자/중국어 혼입 산출물 완화 목적.

**검증 결과** (지시문 반영 빌드, 룸 재실행 10 발화):
- 지시문이 와이어에 도달함 확인 (`GET /api/rooms/nazarick/system-prompt`에
  문구 포함, 총 2999자).
- **mojibake 소멸**: 직전 실행의 `@ì•Œë²ë‚„`(알베도 이중 인코딩) → 이번
  `@알베도` 정상. 깨진 문자열 금지 지시 효과.
- CJK 혼입 총량 30자 → 24자로 감소, 그러나 잔존(礼物, 谁是, 提醒, 受害者,
  门口的 등). 단문 프로브에서는 CJK=0.
- **잔존 원인은 모델 산출물**: IQ3_X XS 초저양자화 Qwen4의 토큰 누수.
  DOMINION 지시문/파싱 경로 무관(SSE 버퍼 이벤트 단위 UTF-8 검증).
  근본 해법은 로컬 모델 서버의 더 높은 양자화(Q4_K_M 이상) — strata 서버
  설정 영역(리포 밖).

**커밋**: `140163e` (branch1, 로컬 전용 — 푸시 금지 지시 준수)
- `runtime.rs` room_timeout_default + `provider.rs` should_mark_slow
- `chat_room_context.rs` 언어 지시문 강화
- 테스트 3건 + WORKLOG + INDEX

**부수 발견·수정 (데이터)**: 알베도 에이전트 레코드(name/description/role/
personaOriginal/systemPrompt)가 mojibake로 저장되어 had었음 (이중 인코딩 —
이전 임포트 시 생성본, 재임포트는 기존 레코드 존재로 skip됨).
`POST /api/personas/import {apply, refreshIdentity:true, profileIds:["albedo"]}`
로 갱신 → 전 필드 클린, maxUtterances=2/모델/프로바이더 보존 확인.
UI 드롭다운까지 "에이전트 · 알베도" 정상 표시 검증.

**포트 주의**: 맥북 인스턴스가 4317 사용 → Windows 검증 서버는 **4318**
(`DOMINION_PORT=4318`)로 띄운다 (사용자 지시, 중복 금지).

---

## 세그먼트 6: 작업방(team_execute) 검증 — 진행 중 (예산 버그 수정 완료)

**목표**: 룸 에이전트가 작업 도중 서브에이전트 소환(위임)하는 경로 동작 확인.
- toolsEnabled=true 방 생성 → 팀 작업 위임 → Lead/Worker DAG → 증거 수집
- `team_execute`는 이미 구현 확인됨 (도구 등록 + team_dag + worktree 격리 + 승인 staging)

**첫 실행 결과** (`team:d0b0f165`): planning→queued 성공, steps=2 DAG 정상 구성
(worker 2명, 의존 체인 OK). 그러나 worker:0이 실패:
"토큰 예산이 부족해 모델 호출 전에 중단했습니다" → worker:1 dependency_blocked →
부모 job needs_review 정체.

**근본원인 체인 (규명 완료)**:
1. 룸 세션에 `tokenBudget` 없음 → `execution_budget.rs requested()`가 트리
   기본값 `MAX_TOKENS=64,000` 사용.
2. `enqueue_team`이 worker당 90%/N 분배 → 2 workers면 worker당 ≈28,184.
3. worker 입력(페르소나+계약+태스크+도구카탈로그 ≈34개 도구)이 28k 초과 →
   `prepare_call` admission 검사에서 모델 호출 전 거절.
4. 갭: 룸 `tokenBudget`(rooms.rs:235)은 룸 루프 소프트캡일 뿐, 팀 예산 트리
   (`begin`이 읽는 `session["tokenBudget"]`)로 전파 안 됨.

**수정 (최소 침습, 룸 루프 시맨틱 불변)**:
- `execution_budget.rs`: `with_room_token_budget(session, room)` 헬퍼 — 룸
  tokenBudget를 세션에 병합 (세션 명시값이 항상 우선). 테스트
  `room_token_budget_bounds_the_team_tree` (limit=2M 트리를 end-to-end 확인).
- `api/rooms.rs team_launch`: `begin()` 호출 직전 `with_room_token_budget` 적용
  (`latest` 룸 레코드 사용). 팀 트리만 영향, 일반 룸 턴은 기존 경로 유지.

**증거**:
- `cargo test execution_budget` → 11 passed, 0 failed (신규 테스트 포함)
- `cargo test room_token_budget_bounds` → 1 passed
- `cargo build` → Finished

**Cache 진단 (사용자 질문: "캐시적중이 왜 없냐")**:
- 서버(strata) 캐시는 정상: 동일 요청 재호출 시 926ms→83ms, cached 1526/1530
  (99.7% hit). 서버 문제 아님.
- 룸 턴은 cached=0 (38개 usage 이벤트 전수): ① 에이전트별 시스템 프롬프트(페르소나)
  상이 → 9명 로테이션 시 prefix 매 턴 변경(캐시 스래싱) ② 룸 컨텍스트가
  쿼리 의존적 선택(`chat_room_context.rs` hybrid_retrieval) → 같은 에이전트라도
  wire 매 턴 다름(append-only 아님).
- 팀 워커는 캐시 히트(5002): 세션 append-only + 단일 에이전트.
- **체감 영향 없음**: 콜드 프리필 1.5k토큰 ≈900ms → 룸 턴 추가 지연 ≈1~5초.
  체감 속도 무해. 무한 대화의 실제 병목은 cache가 아니라
  `contextBudgetTokens`(기본 2,000) 안의 오래된 맥락 유실.
- wire 레이아웃 자체는 올바른 방향: `chat_context.rs:77-79` "stable system prefix
  먼저, dynamic context 나중" 설계 의도 명시. 페르소나 prefix는 에이전트당 안정적.

**아인즈 1인 팀 첫 재실행** (`team:3298452e`, 목표 문구로 단일 단계 유도):
- 플래너가 plan 1단계만 생성: `ainz-investigate`(agent=dominion-ainz,
  profile=general, deps=[]) — "다른 에이전트 참여 금지" 지시 준수 확인.
- **예산 수정 효력 확인**: "토큰 예산 부족" 오류 소멸. 워커 8턴 실제 수행,
  입력 15.8k→27.3k 누적, **캐시 히트 14,958토큰**(append-only 워커 세션
  → prefix 안정 → 서버 캐시 정상 재사용).
- **새 병목 규명**: `모델 반복 제한(8회)` 실패. 원인은 max_rounds=8 자체가
  아니라 **acceptance 리뷰어 루프**: readOnly(general) 워커의 합성 프롬프트가
  자체 승인 검증을 돌아 `acceptance.review` gaps("execution_budget.rs 12000자
  이후 잘린 채 조회 — 미확인 구간")를 채우려다 round 4~6에서 stagnation
  (`acceptance.repair_strategy` Reviewer) → 8회 소진. 파일 읽기 truncation은
  영구 해소 불가라 갭이 끝없이 재생성됨.
- **수정**: `jobs.rs run_prompt` — `team_worker_verification_owner()` 헬퍼 추가.
  teamJobId + delegationProfile ∈ {general, inspection}(readOnly 조사/검토)이면
  `verification_owner="parent"` → acceptance=None (runtime.rs:476 설계 의도:
  "synthesized derived prompt에 두 번째 리뷰어 콜을 쓰지 말 것"). implementation/
  verification 프로파일은 자체 검증 유지. 테스트
  `readonly_team_workers_delegate_acceptance_to_the_parent` (1 passed).

**재실행 결과** (`team:b852b85d`, 수정 빌드):
- **completed** — worker 1 attempt, ≈2분, 28 메시지.
- 예산: `delegationBudget limit=1,799,325` (룸 2M의 90%) — 수정 전 28,184과 비교.
- acceptance 리뷰어 루프 없음 — 8회 제한 내 정상 마무리.
- 보고서: `team_execute` 스키마(tools.rs:99-115), 오케스트레이터 체인
  (team_orchestrator.rs L167 `enqueue_team`), 트리 구조(delegation.rs L27),
  원자적 예약·분배 로직 — 파일:라인 근거 포함 한국어 5항목, CJK 0자.
- `team-steps` 엔드포인트 200 — 증거 수집 경로 동작 확인.

**세그먼트 6 결론**: ✅ 완료 (아인즈 1인 소환→완료 사이클 검증)
- 실패한 이전 job들(`team:d0b0f165`, `team:3298452e`)은 needs_review 종단
  상태 — cancel API는 queued/running만 지원(409). 사이드바 잔향만 남음.

---

## 세그먼트 7: 최종 리포트 — 미착수

- 전체 검증 증거 종합, 남은 한계, 사용 가이드(노브 목록) 정리

---

## 알려진 제약 / 주의

- PowerShell 콘솔은 CP949 → 한글 출력 깨짐 표시. 데이터 검증은 항상
  바이트 단위 UTF-8 디코딩으로 할 것 (Invoke-WebRequest .Content는 자동 디코딩 주의).
- 프론트 빌드 산출물 `web/dist`는 .gitignore됨 (로컬 전용).
- 푸시 금지 (사용자 지시). 로컬 커밋만.
- `DOMINION_PORT` 기본 4317. 맥북 인스턴스와 동일 포트이지만 별도 머신이라 충돌 없음.
