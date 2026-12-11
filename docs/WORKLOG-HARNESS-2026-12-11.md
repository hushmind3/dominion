# WORKLOG: 하네스 조사·설계·구현 (2026-12-11)

인수인계 문서. 세그먼트별 상태 + 검증证据 + 한계 기록.

## 세그먼트 1: 병렬 하네스 조사 — ✅ 완료

- 4개 서브에이전트 병렬 실행 (Codex CLI / Claude Code / 오픈 하네스(OpenCode·Goose·Pi·OpenClaw) / DOMINION 자체 실사)
- 산출물: `docs/HARNESS-RESEARCH-2026-12-11.md` — 공통 계약 8요소, 갈림 지점 5개, DOMINION 시사점
- 핵심 수렴: 단일 턴 루프, (action,resource,effect) 권한, 압축 3중 트리거, 선언형 프로바이더, 서브에이전트=내구 세션 위임, 스킬 점진 공개, SQLite 내구성, 관측 가능성
- Codex 결론과 사용자 방향 동일: 어댑터 추상화 대신 **단일 와이어 프로토콜 강제** → "스트라타 API화"는 표준 수렴으로 해석

## 세그먼트 2: 설계 계약서 — ✅ 완료 (사용자 검토 대기)

- 산출물: `docs/HARNESS-COMPLETION-2026-12-11.md` — 결정 D1~D6 + 단계 계획
- INDEX.md 등록 완료
- **설계 전 실증 원칙 적용**: 사용자 지시("검증하면서 절차 진행")에 따라 문서에 쓴 주장 전수 코드 대조 — 결과 D2의 "capability 없음"이 아니라 **"6레이어 머지가 이미 존재"**로 정정됨 (아래 세그먼트 3)

## 세그먼트 3: 2a 실장 — 모델 정체성 검증 — ✅ 완료 (커밋 9973c71)

### 사전 실증 (구현 전 확인한 사실)

1. `model_capabilities.rs:23-36` — 6레이어 머지 이미 구현: endpointModelCapabilities → endpointCapabilities → modelCapabilities → capabilities → provider → observed
2. `providers.rs:1986-1996` — 프로바이더 갱신 시 `/v1/models`에서 contextTokens 자동 수집 (observedModelCapabilities)
3. `providers.rs:1853 published_context_limit` — strata 형식(`max_model_len`) 이미 파싱 가능 → strata 등록 자체는 동작 중
4. `models.rs:1992-2007` — declared > loaded면 에러 거부 (이미 존재)
5. ping(test_provider)는 존재하나 **HTTP 상태만 확인, 응답 본문 미확인** ← 진짜 갭
6. **실제 drift 발견**: strata-local 레코드는 `iq3_xxs`(2026-12-11 04:10 관측)인데 서버는 `iq2_xxs` 제공. strata는 요청 model ID 무시하고 로드 모델 서빙 → ping 통과 + 세션 기록은错的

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
| strata 401 상태 (이후 발생) | `ok=false, "키가 거부되었습니다"` — 오탐 없이 정확 중계 |

### 한계 / 다음 단계

- **strata 401 원인 미확인**: 테스트 중 strata가 전체 엔드포인트에 401 반환 시작 (/v1/models 포함). 외부 상태 변경 — 사용자/다른 세션이 API 키 설정했을 가능성. 확인 전까지 strata 경유 실증 불가
- **stale 레코드(iq3) 교정**: 자동 갱신 안 함(데이터 임의 변경 금지) — 사용자 판단 대기
- 툴 호출 probe(도구 스키마 1회 전송 → tool_call 확인)는 다음 단계 — 2a-minimal 범위 밖으로 의도적 분리
- 프롬프트 레지스트리 클린업(2b): `turn_body.rs` 부재 + model_phase/tool_phase 하드코딩 문구 — 실증 완료, 구현 전

## 알려진 제약 / 주의

- 푸시 금지 (사용자 지시). 로컬 커밋만.
- 검증 서버 4318 (맥북 인스턴스 4317과 분리).
- CP949 콘솔 한글 깨짐 — 데이터 검증은 바이트 단위 UTF-8 디코딩 또는 파일 경유 read.
- e2e 2개 실패(compound_shell_file_creation, mcp_tool)는 Windows `touch`/`ls` 부재 환경 문제 — origin/branch1纯净 상태에서 재현 확인, 신규 회귀 아님.
