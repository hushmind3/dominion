# DOMINION branch3 제품 요구사항 · 2026-12-02

## 정본·범위
- 제품: PC용 모델 비종속 범용 자율 AI 에이전트 플랫폼/제품/SDK `hushmind3/dominion` **branch3**.
- 사용자 확정: **하네스 그 자체는 순정 Pi Coding Agent 1.7.0**, 백엔드 Node.js, 프론트 React 19·TypeScript·Vite·Tailwind CSS 4. Rust 실행기 복원 금지. Pi가 가진 에이전트 상태/추론/대화/도구/세션/압축/확장은 Pi 원본 사용.
- 공통 v29의 평가 범위: 실사용 과제의 **완수·정확성·실패 복구·기억·도구·협업·성능·비용·UI/UX**. 다른 브랜치에 영향 금지, 출시/합병은 사용자가 결정.
- DOMINION은 Pi **호스트 제품 계층**: 설정, UI, OS 파일 작업 공간, 허용/거부, 업무 결과 검사, 사용성, 배포, 관찰성. 자체 대체 하네스 구축 금지.

## 필수 기능과 검증 기준

| ID | 제품 능력 | 검증 가능한 완료 조건 | 2026-12-02 기준 |
|---|---|---|---|
| R01 | 모델 비종속 Pi | Pi SDK로 대화·모델 변경·기본 에이전트 실행, JSONL 세션 복원 | **실행 증거 있음** (로컬 테스트 모델) |
| R02 | 실제 파일/도구 작업 | Pi write/read/bash 등 도구 실행 후 결과 파일 존재/내용 독립 검사 | **실행 증거 있음** (로컬 테스트 모델/파일) |
| R03 | 멀티 에이전트 | 공식 Pi Subagent 원본의 단일·병렬·체인 수행, 단계 간 결과 전달 | **실행 증거 있음** (Pi CLI child) |
| R04 | Tool/Skills/MCP | 공식 Pi Code Mode, Tool Search, MCP/Skills 발견·작동/인증·문서 | **MCP stdio 실동작**; 실 Skills/원격 MCP 별도 |
| R05 | Plan Mode | 공식 Pi 원본 계획 생성·웹 단계 선택·Todo/상태 연동 | **실행 증거 있음** |
| R06 | 진행 중 변경·후속 작업 | Pi native steer/followUp/queue/clear/abort 와 UI | **API 실제 E2E**; UI 실제 E2E 회귀 중 |
| R07 | 모델 계정·현지 모델 | API key 메모리 입력, 공식 Pi 계정/모델 정보, Ollama/LM Studio 선택 UI | key 입력·선택 **브라우저 검증**; 로컬 제공자 GUI 별도 |
| R08 | 영속 기억 | 기존 Pi 세션/원본 파일/중요 사실 기억·검색·버전/권한·수정·재조회 | Pi JSONL **실동작**; 세션 간 의미 기억 미구현 |
| R09 | 업무 회복·품질 | 외부 실패·취소·재시도·세션 전환·복원, 결과 기준 수락/거부 | 파일 수락 **실제 검증**; 장애/장시간 복구 미완 |
| R10 | 데스크톱/모바일 크기 UI | 반응형 탐색·대화·도구 기록·설정·파일·Pi 확장 요청·실행 상태 | Chromium **실동작**, 모바일 inspector 검증 |
| R11 | 제품 배포 | Node/Pi 본체 + React UI를 OS에 설치·시작·종료·업데이트, Windows/macOS | **미완** |
| R12 | 독립 비교평가 | 동일 과제의 파일 산출물 검증·토큰/시간/비용·실패 원인·기술 근거 | CI fixture/E2E 존재; 실제 모델별 비교 미완 |
| R13 | 개인정보·보안 | 로컬 접근제어, 도구 범위, 프로젝트 신뢰/키 노출, 경로 격리 | localhost·Pi 예제 권한·파일 보호, 완전 샌드박스 아님 |
| R14 | 외부 연동 | 실제 프로젝트/원격 MCP/인증/Skills를 사용자 설정으로 연결 | 외부 계정/서버 실사용 별도 |

**표기는 사용자 요구와 구분한다:** 이 문서의 R01~R14 구분과 테스트 기법은 branch3의 제품화 체크리스트이며, 원래 사용자의 발언을 그대로 인용한 목록이 아니다. Pi 원본은 모델/에이전트 엔진, DOMINION 코드는 표시·제품 연결만 담당한다.

## 직접 실행한 평가
- [실제 Pi Subagent CI 46847505565](https://github.com/hushmind3/dominion/actions/runs/46847505565): 부모→분리 Pi CLI 자식→응답 수신.
- [실제 Pi MCP/Chromium CI 46848625738](https://github.com/hushmind3/dominion/actions/runs/46848625738): MCP stdio/도구 호출, Chromium 사용.
- [동일 branch3 CI 46850138375](https://github.com/hushmind3/dominion/actions/runs/46850138375): Pi 병렬/체인, 실제 키 연결 UI, 모바일 메뉴/Plan Mode.
- [Pi native queue CI 46850998233](https://github.com/hushmind3/dominion/actions/runs/46850998233): 실제 호출 중 Steer·FollowUp.
- **주의:** E2E의 모델 답변은 로컬 OpenAI 호환 fixture로 생성된 결정적 응답. 추론 품질/실제 사용자의 과제 완수율은 별도 평가 대상.

## 완료 판정 방식
코드·화면 존재만으로 완성 인정하지 않는다. 각 R의 **실제 사용자 실행 경로**를 테스트하고 성공·실패·미실행을 기록한다. 하네스가 제공하는 기능을 DOMINION이 가짜로 대체하지 않는다. 작업 우선순위와 실제 최신 결과는 [HANDOFF.md](HANDOFF.md), 실험 이력은 [WORKLOG.md](WORKLOG.md), 근거는 [RESEARCH.md](RESEARCH.md), 제품 경계는 [ARCHITECTURE.md](ARCHITECTURE.md).
