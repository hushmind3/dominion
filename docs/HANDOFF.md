# DOMINION branch3 인수인계 — 2026-12-07

## 2026-12-07 추가 개발: 비동기 모델 카탈로그 복구

- `ConversationTargetPicker`의 실제 결함 수정: 대화 상대 선택 창을 제공자 목록 로딩 전에 열면 빈 browse ID가 유지되어 정상 로딩된 모델을 선택할 수 없던 문제. 목록이 늦게 도착할 때 기존 사용자 선택을 보존하며 기본 제공자만 채우도록 수정.
- Chromium E2E는 모델 선택 실패를 임의로 건너뛰지 않고 현재 Pi 모델 목록·다이얼로그·오류 상태와 스크린샷을 남김.
- 모델 카탈로그 비동기 선택 오류 수정 후 실제 Pi SDK + 브라우저 CI가 통과했다. 상단 실행 증거 참조.

## 2026-12-07 Pi 프로필 암호화 복원 추가
- 사용자가 백업 화면에서 선택하면 제품 SQLite + 실제 순정 Pi 세션 JSONL·설정·모델·에이전트·확장·Skills·채널 암호키를 **하나의 AES-256-GCM 봉투**에 보관. Pi 인증 `auth.json`과 백업 복호화 키는 별도이며 UI에 표시.
- 파일 수·용량·SHA-256 무결성·디렉터리 심볼릭 링크·경로 이탈·중복 파일을 검사하고, 복원은 현재 실행 중인 Pi/SQLite를 변경하지 않는 **별도 디렉터리 검증 사본**으로 수행. 기존 제품 DB 단독 백업 형식과 복원 호환.
- 실제 사용자 데이터 백업을 실행한 것이 아니며, OS별 경로/대용량 실제 프로필은 추가 검증 영역.

## 2026-12-07 Pi 전용 PC 포터블 배포 추가
- 순정 Pi/Node와 기존 DOMINION UI를 포함하는 포터블 PC 아카이브, Windows(.cmd)·macOS(.command)·Linux(.sh) 실행 진입점 추가. Node.js 24 이상과 최초 온라인 의존성 설치가 필요한 형태이며 네이티브 독립 설치 프로그램으로 과장하지 않는다.
- `npm run package:portable`는 소스·설정·런처만 허용 목록으로 복사하고 실제 Pi 프로필/키/토큰/SQLite/노드 모듈을 제외, 파일 SHA-256 매니페스트를 동봉한다.
- Windows/macOS/Linux GitHub Actions 포터블 패키지 구조 시험을 별도로 추가. 실제 각 OS의 모델 API·브라우저 조작은 추후 실장비 시험이 필요.

## 2026-12-07 유한 반복 예약 기능
- `/product-api/jobs`에서 명시적 `confirmRepeat:true`, `repeat:{everyMinutes,maxRuns}`로 최소 15분, 최대 100회 유한 반복. 사용자 GUI에서 반복 주기/총 실행 횟수 선택.
- 새 Pi 세션을 각 실행별 생성하고 이전 작업의 완료 기록 및 결과 검사와 동일 SQLite 트랜잭션에서 **후속 예약 ID를 결정적으로 1개만 발급**. 프로세스 종료 시간 동안의 누적 작업을 몰아서 실행하지 않음.
- 실패·검토 필요·취소는 후속 예약하지 않음. 사용자에게 매번 모델 비용이 발생할 수 있음을 UI에 표시. 단위 회귀에서 중복/시간/상태 확인.

## 2026-12-07 현재 검증 요약 (커밋 5edf60b6 기준)

- [Stock Pi SDK + React — 47791653661](https://github.com/hushmind3/dominion/actions/runs/47791653661): Node/Pi SDK, 제품 단위 검사, React, 브라우저 원본 Pi 실행 **성공**. Chromium은 그룹·예약·기억 저장→Pi 코딩 세션 모델 입력, 유한 반복 예약의 실제 신규 Pi 실행→다음 예약 생성→취소까지 검증했다.
- [Pi Web local smoke — 47791653425](https://github.com/hushmind3/dominion/actions/runs/47791653425): 성공.
- [Pi-only PC integration — 47791459342](https://github.com/hushmind3/dominion/actions/runs/47791459342): 성공.
- [Shared GUI preview — 47791459513](https://github.com/hushmind3/dominion/actions/runs/47791459513): 성공.
- [Portable 3 OS matrix — 47791255862](https://github.com/hushmind3/dominion/actions/runs/47791255862): Windows/macOS/Linux에서 Pi SDK 설치, 기존 GUI 타입 검사·실제 Vite 빌드, 무비밀 배포 아카이브 생성 **모두 성공**. 포터블 아카이브는 GitHub Actions artifact로 배포되며 로컬 사용자의 프로필·비밀 키·DB를 포함하지 않는다.
- [통합 백업 단위·회귀 — 47790134201](https://github.com/hushmind3/dominion/actions/runs/47790134201): Pi 세션+모델 설정+제품 SQLite/채널 키를 암호화한 v2 백업, 별도 스테이징 복원, 이전 v1 복원 호환 및 위변조 거부 시험 성공.
- [5종 독립 산출물 판정 — 47790642177](https://github.com/hushmind3/dominion/actions/runs/47790642177): 새 문서/웹페이지/JSON 생성, 기존 JSON 복구, 복수 파일 작성에 대한 평가기 스키마·파일 oracle 테스트 성공. **실 유료 모델의 5개 과제 완수율을 측정한 것이 아님**.

**실사용 미검증:** 실제 모델별 비용·캐시/성능, 물리 PC 2대 원격 협업, 사용자 외부 채널·MCP 인증, 장시간 장애 복구, 각 OS의 실제 UI 실행/설치·업데이트, 스캔 PDF/OCR, 모든 미연결 GUI API. 이 항목은 제품 완성으로 기록하지 않는다.

## 현재 유효 아키텍처

DOMINION은 PC용 모델 비종속 AI 에이전트 플랫폼입니다. **순정 Pi Coding Agent 1.8.0 + Pi Web 0.21.0 + 기존 DOMINION React GUI + Node.js/SQLite 제품 계층**입니다. 실행 루프/모델/도구/세션/캐시는 순정 Pi 소유입니다. 이전 엔진·호스트 실험은 Git 이전 커밋에서만 참고합니다.

- `npm start` / `npm run start:desktop`: 동일 DOMINION GUI (http://127.0.0.1:4322) + 공식 Pi Web (127.0.0.1:30141).
- `npm run start:native-ui`: 순정 Pi Web 진단 UI.
- `npm run check`, `npm test`, `npm --prefix web test`, `npm run test:browser`: 타입·제품·브라우저 계약 테스트.
- `npm run evaluate:dry-run`: 케이스 구성 점검. `npm run evaluate -- --allow-effects`: 선택한 실제 Pi 모델과 파일 도구를 실행하며 결과 파일을 독립 검사하고 캐시 사용량을 기록. 외부 비용과 파일 변경 발생 가능.

## 이번 진행 반영

- 이전 불필요 호스트/벤더·빌드·실험용 소스 현재 트리에서 제거. Pi Web 실행 경로 하나로 정리. 사용자 Pi 프로필, JSONL, 기존 제품 DB 및 Git 이력 유지.
- 저장만 하던 사용자 기억을 Pi 공식 `before_agent_start`에서 관련 내용 검색 후 **일반 참고 메시지로** 전달하는 opt-in 확장 경로 추가. 시스템 프롬프트 전면 치환 없음. 기억 범위, 사용자 확인, 중복 사용, 정정된 기억 우선.
- 로컬 사용자 확인을 거치는 기존 확장 설치 방식 보존. 기존 파일 내용이 다르면 자동 교체 거부.
- 평가기를 현재 `/product-api/jobs`·순정 Pi 세션·파일 oracle로 교체, 모델별 실측 캐시·토큰 집계 추가. 이전 모의 서버 메시지 API를 현재 평가에서 사용하지 않음.
- 실제 Pi Web/Chromium에서 **기억 저장 → 후속 코딩 세션 요청 → 모델로 전달되는 원문** 전체를 검증했으며, 상단 CI 성공 근거를 남겼다.
- `docs/PRODUCT-REQUIREMENTS.md`에 27개 평가 영역별 구현/실전 검증 단계를 분리. 자격증명·원격 실장치·외부 서비스는 임의 사용하지 않음.

## 확인된 CI 증거

- 기준선 [run 47779924382](https://github.com/hushmind3/dominion/actions/runs/47779924382): Pi SDK·Node·DOMINION Chromium GUI 등 성공.
- [run 47779924356](https://github.com/hushmind3/dominion/actions/runs/47779924356): Pi-only PC 빌드 및 경계 성공.
- [run 47779924416](https://github.com/hushmind3/dominion/actions/runs/47779924416): Pi Web smoke 성공.
- [run 47779924503](https://github.com/hushmind3/dominion/actions/runs/47779924503): React GUI preview 성공.
- 평가기 문법 오류를 CI로 검출한 뒤 `1bf7e571`에서 수정. 해당 수정의 [run 47780786157](https://github.com/hushmind3/dominion/actions/runs/47780786157)은 성공.

## 남은 결정적 실전 시험

1. 실제 제공자(유료·로컬) 모델의 파일 작업·Subagent·그룹·계정 전환; 동일 과제 독립 채점.
2. 실제 모델의 cacheRead/cacheWrite 비율, Prompt-prefix 변동, 확장 설치 전후 대조, 비용/속도/메모리.
3. 원격 PC 2대 인증·임대·결과 승인·다중 파일 적용, 네트워크 단절/재접속, OS 격리.
4. 외부 MCP/Skills/Telegram/Discord/다른 연결 계정의 실서비스 메시지·권한 검증.
5. 장기 실행·재시작·취소·실패 복구·백업 복원과 Windows/macOS 배포 패키지.
6. 모든 React 메뉴/미연결 Pi 기능 및 현재 Node 제품 API 실제 브라우저 여정 전수 검증.

**중요:** 소스가 있거나 fixture CI에 통과한 항목을 실제 계정·장치·서비스 완성으로 확대하지 않습니다. 이전 실험 상세 이력은 브랜치 Git 커밋에서 조회 가능합니다.
