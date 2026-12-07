# DOMINION branch3 인수인계 — 2026-12-07

## 2026-12-08 — Windows 로컬 추론 제품 기능 복원 (사용자 실화면 지적)

- 기존 ModelExplorer가 호출하던 폐기된 /api/model-library/* 경로를 순정 Pi 화면에서 제외하고, Node 제품 계층의 실제 /product-api/local-models에 Windows용 모델 관리 화면을 연결.
- 공식 WinGet 패키지 llama.cpp, Ollama, LM Studio 설치 버튼; llama.cpp 실행 파일 탐색, Windows 파일 선택기와 기존 GGUF 경로 참조, 영속 모델 목록, 분할 GGUF 확인, GPU 레이어/컨텍스트/출력 제한 및 직접 llama-server 실행·로그·중지. 원본 Pi models.json HTTP 계약으로 등록하고 실제 모델 목록을 확인. 기존 Pi 하네스는 수정하지 않음.
- 공개 Hugging Face GGUF 검색/리비전 고정/파일 선택/스트리밍 다운로드/크기·제공 SHA-256 검사/취소, 실행 중인 로컬 서버의 /v1/models 자동 조회 및 선택형 Pi 등록. 파일은 기본 Pi 프로필 또는 사용자가 선택한 기존 저장 폴더에 저장, 원본 외부 파일은 복사/삭제하지 않음.
- 대화 상대 선택창의 로컬 탭도 같은 Node 모델 라이브러리·실행 상태를 사용하도록 연결; 실행된 모델의 실제 Pi provider/model로 선택. 기존 Rust 표시 제거 및 '내 모델'에 로컬 연결 포함. 런타임 관리 화면과 대화 화면의 동일 계약을 프론트 회귀 검사에 반영.
- Windows 실기기·실제 GPU·WinGet 설치·실물 모델 및 HF 대용량 다운로드는 이 환경에서 실행하지 못함. 신규 회귀는 파일/카탈로그 계약에 한정. 다운로드 재개·제한 모델 인증·멀티모달·Ollama/LM Studio 직접 서버 기동·이전 모델 라이브러리 자동 이관 및 기존 전체 UI API 전수 연결은 남음.

## 2026-12-08 — 로컬 모델 등록 회귀 수정

- 순정 Pi 전환 후 API 키 없는 Ollama/LM Studio/llama.cpp 등의 GUI 등록은 모델 설정만 저장하고 Pi가 요구하는 인증 표시값을 누락했다. [Pi 공식 모델 문서](https://docs.pi.dev/latest/models)와 기존 fixture의 명시적 키 사용을 대조.
- 로컬 주소(루프백·사설 IPv4·.local)의 OpenAI 호환 연결에 실제 키가 없을 때만 Pi용 placeholder를 설정. 사용자가 입력한 키와 기존 키는 보존하며 클라우드/Anthropic 연결에 임의 키를 부여하지 않는다.
- Pi 모델 목록에 아직 나타나지 않는 설정도 API 관리 목록에서 수정 가능하게 표시. 로컬 연결을 접지 않고 직접 등록 버튼 제공. 기존 모델 다운로드/추론 서버 기동을 복원한 것은 아니다.
- 임시 프로필에서 키 없는 연결 등록→Pi 모델 목록→실제 로컬 HTTP fixture 작업→등록 제거의 브라우저 회귀를 추가했다. 이번 변경의 CI 및 사용자의 실제 PC 모델 검증은 아직 수행하지 않았다.

## 2026-12-07 — 27개 항목 동시 통합 개발 및 증거

- 실행 경계: `package.json`에 남았던 `dev:server`, `start:shared`, `start:legacy-pi` 시작 별칭까지 **순정 Pi Web + DOMINION React** 런처에 연결. 이전 자체 실행 하네스를 제품 시작 명령으로 사용하지 않음.
- 성능·심판(2/12/19/20/27): `scripts/evaluate-paired.mjs`에서 2~8개 모델의 동일 5개 과제, 각각 분리된 workspace, 순정 Pi 실행 및 독립 파일 oracle, cacheRead/cacheWrite, 성공/실패 쌍대 비교, 지연 p50/p95, 원화로 제공된 토큰 단가 기준 비용(미상은 null) 구현. **실유료 모델 수행은 별도**.
- 원격·협업·복구(8~13/24): 로컬 실제 HTTP coordinator에 서로 다른 Worker 2개를 인증하고 소유 임대·침범 차단·SQLite 재시작 후 unknown outcome의 needs_review 처리 검증. 물리적 2대 PC는 여전히 실장치 검증 필요.
- 예약(14): 15분~7일 유한 반복과 더불어 **작업 폴더 상대 파일의 SHA-256 변경 조건부 실행** 추가. 1MiB 제한·심볼릭 링크 거부·자동 재시도 방지·실패 상태 영속화; React 폼에서 선택. CLI/단위 회귀 통과. 외부 webhook·조건 이벤트 전체는 남음.
- 데이터 이전(22/23): v2 통합 암호화 백업에서 복구한 `product-backups/restored-*` **검증 사본만** 새 폴더로 오프라인 가져오는 `npm run restore:offline -- --source ... --destination ... --confirm` 구현. 기존 프로필·SQLite·OAuth 인증·세션을 덮어쓰지 않으며 실제 사용자 프로필 전환 검증은 남음.
- 화면(3/15~18/21/26): 실제 Pi Web이 붙은 Chromium에서 9개 설정 경로 및 채팅·그룹 화면 진입과 JS 오류 여부 검사 추가.
- 27개 전체 계약: `evaluation/qualification-27.json`에 정수 1~27의 소스·회귀 테스트·실전 검증 조건 연결. `npm run qualify:27`은 **모든 항목의 회귀 테스트 파일**을 한번에 실행해 `artifacts/qualification-27.json`으로 실패 포함 기록. 통과 = 해당 테스트 계약 통과, **외부 실사용 완성 선언 아님**.

### 실행 증거
- [27개 항목 실제 Node 계약검사 47793484690](https://github.com/hushmind3/dominion/actions/runs/47793484690) 성공 (조건부 파일 변경 및 오프라인 이전 테스트 포함).
- [전체 Pi SDK·React·Chromium 47793424549](https://github.com/hushmind3/dominion/actions/runs/47793424549) 성공.
- [원격 Worker 2개 로컬 HTTP 및 GUI 경로 순회 47792726897](https://github.com/hushmind3/dominion/actions/runs/47792726897) 성공.
- [3개 OS Pi/GUI 빌드 및 포터블 배포 47791255862](https://github.com/hushmind3/dominion/actions/runs/47791255862) 성공.
- **미완 실전 근거:** 사용자 인증된 여러 모델의 동일 예산 성공률·캐시/가격, 물리 PC 2대, Discord·Telegram·외부 MCP 실제 계정, 스캔 PDF OCR, OS 설치 후 GUI 조작과 자동 업데이트, 장시간 실사용 장애. 이 범위를 누락하거나 합격으로 대체하지 않음.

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
