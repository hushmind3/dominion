# DOMINION branch3 · 순정 Pi 기반 개발

## 최우선 확정 사항
- 사용자가 하네스를 **순정 Pi Coding Agent**로 지정했다. 자체 에이전트 런타임·Rust 실행기·Pi Durable 조립 하네스를 다시 만들지 않는다.
- 백엔드는 Node.js + 공식 `@earendil-works/pi-coding-agent` SDK. React·TypeScript·Vite·Tailwind CSS 4가 UI다.
- 담당 수정 범위는 `branch3`만이다. 다른 브랜치는 읽기 전용이다.
- 제품 전체 완성 책임을 유지한다. SDK 적용을 전체 제품 완성으로 말하지 않는다.
- 실제 실행·검증 결과와 소스 반영·커밋·CI 시도는 구분한다.
- 공통지시문 v29를 지키고 한국어로 docs/의 기존 문서를 갱신한다.

**재발 방지 필독:** [branch3 초기화 사고](docs/INCIDENT-BRANCH3-RESET-2026-12-02.md). 부분 교체를 완성이라고 표현하고 사용자의 지시를 따르지 않아 기존 branch3을 삭제했던 경위를 반드시 확인한다.

시작 순서: `docs/HANDOFF.md` → `docs/ARCHITECTURE.md` → 실제 소스. 새 기능은 공식 Pi SDK·확장·Skills·MCP를 먼저 확인하고 부족한 제품 기능만 만든다.

## 2026-12-05 사용자 확정
- 프론트는 branch2의 `web/` 원본 전체를 복사하여 사용한다. 이전 branch3 `frontend/`를 복원하거나 자체 UI를 새로 구현하지 않는다. 순정 Pi 하네스는 유지한다.


## 2026-12-06 사용자 확정 — PI-Desktop 실행 구조 재사용
기존 한국어 web/를 유지하고 PI-Desktop 실제 런타임 및 공식 Session Orchestrator 원본을 재사용한다. 원본 반입/호스트 연결/GUI 실행 검증은 서로 다른 단계다. 별도 오케스트레이션 엔진을 구현하거나 미연결 기능을 완료로 표시하지 않는다. [통합 경계](docs/PI-DESKTOP-INTEGRATION.md)


## 2026-12-06 최신 사용자 확정 — 순정 Pi 원본 우선, 프론트만 DOMINION
- 기존 branch2 기반 web/ 화면 및 디자인을 보존한다. 기본 제품의 목표는 해당 화면 + Pi Web 로컬 백엔드 + 순정 Pi다. PI-Desktop, Rust 및 기존 자체 기억/에이전트 백엔드를 기본 실행에 다시 연결하지 않는다.
- 원본 배포판 `@agegr/pi-web@0.21.0` (bundled Pi 1.8.0)을 그대로 다운로드/실행한다. 백엔드를 개조하는 대신 GUI의 전송 계약만 upstream API에 연결한다. 원본 설치·실행과 GUI 재연결을 구분한다.
- 장기 기억, 예약, 협업, 기타 기능은 Pi 패키지/확장/Skills/MCP 원본을 우선 사용한다. 별도 구현을 자동 설치하지 않는다. 기존 코드 및 사용자 데이터는 보존하되 기본 실행 경로에서 제외한다.
- 현재 순정 서버의 UI는 upstream 진단 화면이다. branch2 GUI API 연결 미완료를 완료로 표시하지 않는다.


## 2026-12-07 사용자 확정 — 검증된 기능만 기본 탑재
명령 등록이나 README/스타 수는 검증 완료가 아니다. Pi 1.8.0에서 실제 기능 및 캐시 회귀 검증을 통과하기 전 실험 확장 자동 설치 금지. 기존 사용자 데이터 및 설정 삭제 금지. 순정 원본 우선, branch2 디자인 보존.
