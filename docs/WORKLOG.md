# DOMINION branch3 — 현재 작업기록 (2026-12-07)

## Pi 전용 경로 확정

- 더 이상 실행하지 않는 호스트·벤더 및 별도 빌드/CI를 제거하고, `npm start`와 PC 실행 별칭을 동일 Node/Pi Web 런처로 통합.
- React GUI와 실제 Pi Web 0.21.0, Pi Coding Agent 1.8.0을 보존하고 루트 SDK 의존성도 1.8.0으로 정리.
- 현재 배포 트리에 Rust 소스 파일 0개. 기존 소스는 Git 이력에 보존. 사용자 Pi/제품 DB 삭제 없음.
- 독립 CI에서 Pi-only PC 빌드, 공식 Pi SDK 기능, 브라우저 그룹·예약·기억 기본 경로 통과.

## 기억과 실전 채점

- 제품 SQLite 기억의 기본 CRUD 및 페이지 재로드 영속성 검증.
- 선택형 Pi 기억 확장에서 공식 `before_agent_start`에 범위별 관련 기억 메시지를 주입. 시스템 프롬프트 교체 금지, 사용자 지시 대신 참고 데이터로만 사용. 원문 정정·세션 범위·중복·기밀 필터 적용.
- 임시 Pi 프로필에서 원본 모델로 실제 전달되는지 검사하는 Chromium 회귀 추가. CI 결과 확인 전 성공으로 표기하지 않음.
- `scripts/evaluate.mjs`: 현재 제품 작업 API와 Pi 원본 기록으로 채점. 케이스별 별도 작업 폴더, 실제 파일/JSON/SHA 기준, 미보고 캐시는 null. dry-run 기본 실험 안전 장치 및 명시적 `--allow-effects` 실행. 초기 문법 오류를 CI에서 발견해 수정하고 재검증.

## 남아 있는 실전 조건

실제 외부 유료 모델, 원격 장치 2대, 실제 채널/외부 MCP 계정, Windows/macOS 설치 패키징, 장기간 장애 복구와 동일 비용 조건 모델 대조 성능은 아직 전체 완료 판정 근거가 없음.

이전 상세 시행착오와 과거 구현은 Git 이력에서 확인. 현재 아키텍처와 평가 표는 `docs/ARCHITECTURE.md`, `docs/PRODUCT-REQUIREMENTS.md`, 최신 실행 증거는 `docs/HANDOFF.md` 참조.
