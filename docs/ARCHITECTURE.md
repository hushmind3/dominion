# DOMINION branch3 현재 아키텍처 — Pi only

## 실행 계층

```text
DOMINION PC GUI (React / Vite :4322)
   ├─ /pi-api/*       → stock Pi Web 0.21.0 (:30141)
   │                   └─ stock Pi Coding Agent 1.8.0
   │                       models / model auth / sessions / tools / MCP / Skills / native subagents
   └─ /product-api/*  → DOMINION Node.js productMiddleware
                       SQLite 제품 데이터 / jobs / rooms / memory / teams / verification
                       channels / remote workers / attachments / experiments / backup
                       └─ src/product/pi-run.mjs → Pi Web native API
```

기본 실행: `scripts/start-dominion-pi-web.mjs`; `scripts/start-desktop.mjs`은 동일 Node 실행 별칭. Pi Web 설치/프로필 준비: `scripts/start-pi-web.mjs`. UI 전송 계약: `web/src/pi-web.ts`. 웹/API origin은 loopback으로 제한한다.

## 경계

- 공식 Pi 원본: 모델 호출, 추론, 도구 루프, 하위 에이전트, 세션 JSONL, 컨텍스트 압축, 캐시. 이를 DOMINION 제품 코드로 대체하지 않는다.
- DOMINION 제품 코드: 작업 예약, 품질 검사, 다중 참가자에게 Pi 세션 할당, 범위별 기억, 명시적 외부 전송, 외부 Worker 승인/결과 검사, 제품 SQLite 및 단일 DB 백업.
- 기억: 수동 CRUD는 제품 DB. 옵트인 native Pi 확장은 `before_agent_start`에서 현재 요청에 관련되고 확인된 기억을 매 세션 1회 참고 메시지로 추가. 도구 검색은 별도 명시 요청으로 유지. 정정은 새 ID로 이어지고 과거 ID는 비활성. 본 확장이 설치되지 않았거나 사용자가 수정한 확장은 자동 변경하지 않는다.
- 실모델 검사: `scripts/evaluate.mjs`는 `POST /product-api/jobs`로 실제 단일 Pi 작업을 요청하고 단순 답변 대신 파일/도구 oracle로 채점. 제공자가 보내지 않은 캐시 토큰은 0으로 날조하지 않고 null로 처리.
- 원격 Worker: 별도 인증/허용 목록/임대, 실행/적용 불확실은 재실행 대신 검토. OS 계정 및 파일시스템의 완전한 격리와 동등하지 않음.
- 백업: 제품 SQLite 단독 v1과 Pi 세션·설정·확장·Skills·채널 암호키를 포함하는 AES-256-GCM 통합 v2 지원. 사용자 확인 시에만 통합 백업. 복원은 무결성 검증 후 별도 staging 디렉터리에 기록하고 라이브 파일 자동 덮어쓰기 금지. `auth.json`과 복호화 키는 제외, 완전 이전에는 별도 보존 필요.

## 검증한 것과 남은 것

현재 CI: Node/npm 테스트, 프론트 타입·빌드, 실제 Pi Web HTTP/브라우저 GUI와 로컬 fixture 모델, 일부 MCP·Subagent·그룹·예약·기억 영속 경로. 별도 장치 2대, 외부 계정·모델, GPU별 속도 및 캐시, OS 배포/장애 복구는 실전 검증 단계가 남아 있다.

판정표: `docs/PRODUCT-REQUIREMENTS.md`. 상세 이전 실험 기록: Git 이력의 이전 `docs/ARCHITECTURE.md` 및 현재 `docs/WORKLOG.md`.
