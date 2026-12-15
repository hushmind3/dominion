# 하네스 아키텍처 조사 종합 (2026-12-11)

4개 병렬 조사: Codex CLI, Claude Code, 오픈 하네스(OpenCode/Goose/Pi/OpenClaw), DOMINION 자체 실사.
목표: 공통 계약(숲) 도출 → DOMINION gap → "스트라타 API화 + 하네스 완성" 경로 확정.

## 1. 공통 계약 — 다들 같은 것

| 요소 | 내용 |
|---|---|
| 단일 턴 루프 | 요청→컨텍스트 조립→프로바이더 스트림→툴 실행→결과 내구성 기록→다음 턴. steering(턴 중)/follow-up(대기 후) 구분 |
| 권한 3요소 | (action, resource, effect) + 매칭 규칙. 미매칭 기본값만 다름 (OpenCode allow, Goose ask) |
| 압축 3중 트리거 | 임계치(비율) + 수동 + 오류 기반. 원본 보존, 구조화 요약, 최근 N 유지 |
| 선언형 커스텀 프로바이더 | 코드 없이 baseURL+api+모델메타로 OpenAI 호환 연결. 호환 플래그를 설정 데이터로 흡수 |
| 서브에이전트 | 내구 세션 위임 + 중첩 금지(2/4) + 백그라운드 + 결과 메시지로 회귀 + 컨텍스트 격리(요약만 반환) |
| 스킬 | SKILL.md 발견 → 이름+설명만 광고 → 본문 온디맨드 로드 (점진 공개) |
| 내구성 저장 | SQLite 중심 (+JSONL 트리로 브랜칭 보충). 프로세스 시작 시 클레임 복구 |
| 관측 가능성 | 훅/이벤트 버스, usage 툴, 상태 노출 |

## 2. 서로 다른 지점 (설계 선택지)

1. **권한 강제 위치**: 프로세스 내 규칙(OpenCode) / 인스펙터 체인+LLM 판정(Goose) / OS 샌드박스(DOMINION은 Windows MXC 등) / 없음(Pi)
2. **서브에이전트 철학**: 내장 GA(Codex, Claude) vs 레시피 위임(Goose) vs 의도적 미포함(Pi)
3. **압축 주인**: 코어 내장 vs 라이브러리화(Goose) vs 훅 vs 확장
4. **저장 매체**: SQLite(복구 정확성) vs JSONL 트리(브랜칭 공짜)
5. **로컬 모델 수명주기 관리**: 하네스 소유로 깊게(Pi /llama, OpenClaw 검증 온보딩) vs 외부 서버 연결만(OpenCode/Goose)

## 3. 네 비전에 직접 대응하는 패턴

### 3.1 "스트라타를 API로" = Codex의 결론과 동일
Codex는 멀티 프로바이더를 어댑터 추상화가 아니라 **단일 와이어 프로토콜 강제**(Responses API만, chat 거부)로 처리.
프로바이더 = 엔드포인트 + 인증 + capability 플래그.
→ DOMINION gateway의 4어댑터(Codex WS/Anthropic/OpenAI호환/CLI) 중 **OpenAI 호환 하나를 표준으로 수렴**하는 방향이 유지비 최저.

### 3.2 "모델 무관" = capability 계약 + 검증 기반 온보딩
오픈 하네스 공통 약점: "로컬 모델 능력은 프로바이더 응답 또는 설정이 주장 — 검증 불가" (4개 모두 동일).
해결 조합:
- Pi의 `compat` 플래그: developer role, reasoning field, tool-result name 등 **불일치를 설정 데이터로 흡수**
- OpenClaw의 검증 온보딩: 모델 등록 후 **실제 툴 호출 성공 시에만** 기본 전환
- DOMINION 현재: 미보고 어댑터 32K 보수적 추정 (HARNESS.md §6) → capability 계약으로 승격 필요

### 3.3 "공공재처럼 여러 명이 쓸 수 있게"
Claude Code: CLI/SDK/워크플로우가 동일 루프 엔진 공유. Pi: "하네스가 아니라 부속품을 조립".
→ DOMINION의 `dominion_agent_sdk::run` / `dominion-agent-sdk` 크레이트가 이미 이 방향 — 프로덕션 경로(`run_embedded` 미사용) 제외하고 SDK를 공개 계약으로 밀면 됨.

### 3.4 위임 강제하면 비용만 늘어난다 (Claude 공식)
Claude Code 블로그: 강제 위임은 벤치마크 +55% 비용. Codex도 "컨텍스트 오염 회피용"으로 위치 명시.
→ DOMINION의 "명시적 위임이 단순 작업 기본값보다 우선"(aa2154c) 방향이 맞음. 자동 병렬은 읽기 전용에 한해서.

### 3.5 컨텍스트는 통화
Claude: auto-compact window(모델별 튜닝, 서브 단위), 압축 후 디스크 재로드 불변 계층.
Codex: usable 95% / auto-compact 90% 비율, Overflow 시 앞쪽 제거+캐시 보존, Memento.
→ DOMINION은 90% 임계치를 80% 비율로 조정(2026-12-13). 고정 토큰 상한 없이 라우트가 보고한 문맥에 비례해 압축하므로 256K 엔진은 그 여유를 그대로 쓴다. "불변 계층(지침/메모리) vs 요약되는 대화 계층" 이원 보존이 다음 단계.

## 4. DOMINION gap (실사 결과)

**이미 계약대로 구현 확인**: 단일 루프, 효과 경계(승인/영수증/취소), 압축(before_turn, 80% 비율), 위임 3형식, 게이트웨이, 스킬 점진 공개, tool-catalog 공유, 기억 evidence-lineage, 예산 게이트.

**미해결 항목 (우선순위)**:
1. **프롬프트 레지스트리↔런타임 문구 분리** — `turn_body.rs` 부재, model_phase/tool_phase에 유사 문구 하드코딩 → 오버라이드가 전 경로 반영 안 됨 (부분 갭, 즉각 수정 가능)
2. **모델별 실측 검증 부재** — HARNESS.md 스스로 "단일 사례 실측" 인정. 벤치 자동화 없음 (갭, 큰 일)
3. **capability 계약 없음** — 어댑터 추정치에 머물러 있음 (갭, 큰 일 — 네 방향과 직결)
4. task_result 잔존 참조, 압축 이중 기록 경로, 레거시 슬롯 마이그레이션 종료, run_embedded 미사용 (사소한 정리)

## 5. 확정 제안: 다음 작업 순서

**1단계 — 계약 정의 (문서)**: DOMINION 하네스 계약서 v0.2 작성
- 공통 계약 8요소 + DOMINION 기존 구현 매핑
- OpenAI 호환 수렴 선언 (Codex 방식), 프로바이더=엔드포인트+인증+capability
- capability 스키마: compat 플래그(Pi) + 검증 온보딩(OpenClaw) + 도구/비전/ reasoning_effort 지원
- 서브에이전트 계약: 요약 반환, 출력 스캔, 예산 상한, 중첩 깊이

**2단계 — 스트라타 API화 = capability 계약 실장**: strata(127.0.0.1:8080)를 표준 프로바이더로 등록, 도구 호출 실증 검증으로 자동 설정.

**3단계 — 프롬프트 레지스트리 통합** (사소한 갭 클린업).

**이후**: 기억 계층 확장, 폰 thin client, Cloudflare — "언제든 할 수 있는 것들"(네 표현대로).

## 출처
- Codex: github.com/openai/codex (codex-rs/*), developers.openai.com/codex
- Claude Code: code.claude.com/docs (sub-agents, permissions, hooks, skills, context-window, best-practices), anthropic 블로그
- OpenCode: github.com/anomalyco/opencode, docs.opencode.ai
- Goose: github.com/block/goose (→ aaif-goose), docs
- Pi: github.com/badlogic/pi-mono (earendil-works/pi), docs.pi.dev
- OpenClaw: docs.openclaw.ai
