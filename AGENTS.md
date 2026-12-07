# DOMINION branch3 · 순정 Pi 기반 PC 플랫폼

## 2026-12-07 최신 사용자 지시 (최우선)
- DOMINION은 PC용 모델 비종속 범용 AI 에이전트 플랫폼이다. 모바일 앱·생활비서 프로젝트와 혼동하지 않는다.
- 실행 엔진은 순정 Pi Coding Agent 1.8.0 / Pi Web 0.21.0이다. 기존 DOMINION React/TypeScript/Vite/Tailwind GUI를 그대로 발전시킨다.
- **Rust·PI-Desktop·Tauri·Cargo·별도 에이전트 하네스를 다시 연결하거나 추가하지 않는다.** PC 명령은 Node + 공식 Pi Web 실행을 사용한다.
- Node 제품 계층에 이미 있는 기억, 그룹, 팀, 작업, 채널, PDF, 검증, 원격 Worker, 백업은 실제 Pi API로 연결·검증한다. 과거 구현을 기준으로 비교할 수 있으나 Rust 재이식 자체는 목표가 아니다.
- 오직 `branch3`만 수정한다. 다른 브랜치 및 `hushmind3/A-4`는 읽기 전용이다. 사용자 데이터·Pi 세션·인증·설정·기존 Git 이력을 삭제하지 않는다.
- 기능 수나 CI 녹색 표시를 완성으로 주장하지 않는다. 실모델 과제 완수·정확성·복구·기억·도구·협업·성능·비용·UI/UX를 따로 검증한다.
- 검증되지 않은 실험 확장 자동 설치 금지. Pi 도구/모델 실행/세션/캐시 소유권은 반드시 공식 Pi에 유지한다.

## 개발 재개 순서
1. `docs/HANDOFF.md`, `docs/PRODUCT-REQUIREMENTS.md`, `docs/ARCHITECTURE.md`의 최신 섹션 및 실제 실행 소스 확인.
2. `npm start`: 공식 Pi Web 백엔드와 DOMINION GUI, `npm run start:desktop`: 동일 PC 실행 경로, `npm run start:native-ui`: 공식 Pi Web 자체 UI.
3. `npm run check`, `npm test`, `npm --prefix web test`, `npm run test:browser`와 실제 모델/PC 조건 검증을 구분.
4. 작업별 기능 구현 → 실제 계약 검사 → 문서/커밋. CI 통과만을 목적으로 검증 기준을 낮추지 않는다.

이전 PI-Desktop 실험·초기화 이력은 `docs/PI-DESKTOP-INTEGRATION.md`, `docs/INCIDENT-BRANCH3-RESET-2026-12-02.md` 및 Git 이력에 기록되어 있다. **현재 실행 아키텍처로 간주하지 않는다.**
