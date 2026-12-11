# 개인 워크스페이스용 룸 제어 설계 — 2026-12-11

주인 소유의 DOMINION을 "내맘대로 굴리는 작업장"으로 쓰는 비전의 요구사항과
현재 구현 상태, 이번 패치의 변경점을 기록한다.

## 목표 (주인 요구)

1. 외부 에이전트(예: 코딩 하네스)를 DOMINION에 초대해 함께 일한다.
2. 에이전트별 **발언량 다이얼**을 조절한다.
3. 티키타카식 무한 대화가 가능하되, 턴당 **합산 발화 상한**이 있다
   (예: 9명이어도 한 턴 최대 10발화).
4. 대화 내용 자체가 기억으로 남는다.
5. 로컬 GPU(RTX 3070)로 돌리되 대화가 빨라야 한다. 유료 API에 종속되지 않는다.
6. 대화가 많은 에이전트 하나( single brain )가 여러 역할을兼任할 수 있다.
7. 작업(태스크)은 병렬로, 대화(턴)는 순차로 굴린다.

## 기존 구현이 이미 커버하는 것 (변경 없음)

| 요구 | 기존 메커니즘 |
|---|---|
| 턴당 합산 상한 | `room.maxTurns` (0=자동), 체크포인트 `turnBudget`, `tokenBudget` |
| 라운드 제어 | `room.rounds`, `routingMode` (discussion/round_robin/mentioned) |
| 티키타카 자동 진행 | 주인 메시지 1개 → 라운드 루프, `route_peers` 멘트 재라우팅, `newer_owner_message` 양보 |
| 대화 기억 | `autoLearning` → `room_knowledge::enqueue_automatic` (룸 지식 추출·검증·상속) |
| 원본 보존 | `messages` + `message_archive` (SHA-256 검증) |
| 단일 브레인 다역할 | `room.models` 풀이 1개면 `pool_slot`이 전 에이전트 동일 모델 배정 |
| 외부 에이전트 초대 | `dominion-agent-sdk`, MCP, CLI 프로바이더(codex_ws), `agent_bridge` |
| 작업 병렬/대화 순차 | `team_execute` (Lead/Worker DAG, 위임 깊이 ≤4), 룸 턴은 직렬 실행 |

## 이번 패치 추가: 에이전트별 발언량 다이얼

**필드**: `agent.maxUtterances` (정수 1~1000, 미설정/0 = 무제한)

**의미**: 한 룸 턴(주인 메시지 1개의 실행)에서 해당 에이전트가 실제로 발화한
횟수 상한. 상한 도달 시:

- 모델 호출을 하지 않는다 (토큰/비용/VRAM 절약).
- `{"type":"silence","reason":"utterance_cap"}` 이벤트를 방출한다.
- 트랜스크립트에 메시지를 남기지 않는다.
- 스케줄은 다음 참가자로 넘어간다 (`pending` 유지).

**변경 파일**:

- `src/addons/integrations/rooms.rs`: 발언 루프에 cap 검사 추가
  (`pass_marker` 침묵 경로와 동일한 checkpoint 유지 패턴).
- `src/api/agents.rs`: `save_agent` 검증 (1~1000 정수).
- 테스트: `utterance_cap_silences_the_capped_agent_without_a_model_call`
  — 2라운드 방에서 cap=1 에이전트는 1회 발화 후 침묵, 모델 호출 5회로 확인.

**호환**: 미설정 에이전트는 기존과 동일 (무제한). 기존 룸/에이전트 데이터 무수정.

## 설계 원칙 (교체 가능 모듈 — v30 준수)

- 다이얼은 에이전트 레코드(스키마리스 JSON)의 선택 필드다. 공급자 형식에
  종속되지 않으며, 룸 재시작/중간 재개 시 체크포인트로 복원된다.
- 캐시亲和성은 기존대로 프로바이더+모델+정체성 해시를 유지한다
  (`continuity.rs`). cap 침묵은 workingView 프레임을 건드리지 않는다.
- 단일 브레인 모드는 신규 코드가 아니라 기존 모델 풀 라우팅의 부분 케이스다.
  별도 실행기를 만들지 않는다.

## 다음 단계 (미착수,主人 승인 대기)

1. **workingView 슬롯화**: 주인 턴마다 `room_snapshot_rotated`로 전체
   리베이스되는 것을 슬롯 교체式으로 변경. 로컬 KV 캐시 재사용률(속도) 직결.
2. **라운드 요약 기억**: 라운드 종료 시 결정/사실/정정만 추출해
   `room_knowledge`로 승격 (컴파일 경로는 모델 호출 금지 원칙 유지,
   별도 백그라운드 잡).
3. **로컬 프로파일 문서화**: Ollama `keep_alive` 상주 + 단일 모델 풀 =
   티키타카 캐시 hit 최적 구성 가이드.
4. **기억 시간순 레저**: supersede 체인 추적 (MEMORY-PERSISTENCE-2026.md
   "Remaining work" 항목).
