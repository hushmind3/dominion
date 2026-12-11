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
- 재시작 후 룸 리셋 → 재실행 (세그먼트 5 결과 참조)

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

**남은 검증**: 수정 빌드 재기동 후 룸 재실행에서 다중 발화 + 상태 normal 확인.

---

## 세그먼트 6: 작업방(team_execute) 검증 — �️ 미착수

**목표**: 룸 에이전트가 작업 도중 서브에이전트 소환(위임)하는 경로 동작 확인.
- toolsEnabled=true 방 생성 → 팀 작업 위임 → Lead/Worker DAG → 증거 수집
- `team_execute`는 이미 구현 확인됨 (도구 등록 + team_dag + worktree 격리 + 승인 staging)

---

## 세그먼트 7: 최종 리포트 — �️ 미착수

- 전체 검증 증거 종합, 남은 한계, 사용 가이드(노브 목록) 정리

---

## 알려진 제약 / 주의

- PowerShell 콘솔은 CP949 → 한글 출력 깨짐 표시. 데이터 검증은 항상
  바이트 단위 UTF-8 디코딩으로 할 것 (Invoke-WebRequest .Content는 자동 디코딩 주의).
- 프론트 빌드 산출물 `web/dist`는 .gitignore됨 (로컬 전용).
- 푸시 금지 (사용자 지시). 로컬 커밋만.
- `DOMINION_PORT` 기본 4317. 맥북 인스턴스와 동일 포트이지만 별도 머신이라 충돌 없음.
