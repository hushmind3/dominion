# DOMINION: 순정 Pi Web 로컬 에이전트 OS 실행 경로

> 아래 이전 설계 기록보다 다음 최종 기본 경로가 우선한다.

## 2026-12-07 최종 기본 경로 — 원본 프론트/백엔드 통째로
- `npm start` → `scripts/start-pi-web.mjs` → 고정 공개 배포판 `@agegr/pi-web@0.21.0`(bundled Pi 1.8.0) → 원본 Next.js 프론트와 HTTP/SSE 백엔드 한 프로세스. http://127.0.0.1:30141. Vite 4322, `/pi-api` 프록시, 자체 API 변환, 이전 SDK 및 Desktop은 기본 실행에 포함되지 않는다.
- 기존 `web/`와 모든 소스 및 데이터 보존. `npm run start:legacy-gui`에서만 이전 혼합 프론트를 실행한다. 기존 Pi 프로필 `.data/pi-stock-agent` 및 명시적 `PI_CODING_AGENT_DIR` 유지. 디자인 개조·패키지 자동 추가 없음.
- `npm run test:stock:browser` 및 `npm run test:stock:mcp`는 기본 `npm start`의 Pi 원본 textarea에서 실제 메시지를 전송하고 모델 호출, 서버 저장 기록, 새로고침 후 원본 화면을 확인한다. MCP 검사는 원본 배포판, 실제 Chrome 방문 및 도구 결과를 유지. 이전 GUI 검사는 `test:legacy-gui:browser` / `test:legacy-gui:mcp`로 보존. 브라우저 테스트의 Playwright 의존성 설치는 제품 실행에 필요하지 않다.
- 원본 구현을 재사용하므로 DOMINION의 원본 외 기능 및 별도 프론트 기능 동등성은 제품 완료 조건에서 제외한다. 새 검증 결과 확인 전 실행 통과로 표기하지 않는다.


> 최신 2026-12-06 순정 경로 정리가 아래 이전 자동 기억 설치 기록보다 우선한다.

## 기본 실행
Node.js 22.19 이상에서 저장소 루트의 `npm start`만 실행한다. npm은 공식 사전 빌드 배포판 `@agegr/pi-web@0.21.0`을 실행한다. Electron/Tauri, Next.js 소스 빌드, 별도 데스크톱 패키징은 필요 없다. 첫 실행에는 npm 패키지 설치 네트워크가 필요하다. 기본 주소 http://127.0.0.1:30141; 모델 설정에서 계정 또는 API 키를 등록하고 UI 언어를 한국어로 선택한다.

- 새 프로필: `.data/pi-stock-agent`, 기존 Desktop DB 및 자격증명과 분리. 명시적으로 `PI_CODING_AGENT_DIR`를 지정하면 해당 Pi 프로필을 이용한다. 기존 설정/키/세션을 자동 복사하지 않는다.
- 순정 built-in subagents 신규 설정: enabled=true, maxConcurrent=8. 기존 사용자 설정은 덮어쓰지 않는다. 원본 Agents 설정에서 1~32로 조절, 변경 후 필요 시 세션 reload.
- `DOMINION_PI_WEB_PORT`로 포트 변경. `PI_WEB_NO_OPEN=1`로 브라우저 자동 열기 해제. 항상 loopback. LAN 노출은 이 런처에서 허용하지 않는다.
- `npm run check:web-launcher`는 로컬 런처 설정 검증만 수행한다.
- `npm run source:web`는 핀된 공개 원본 Git submodule을 가져온다. 실행은 공개 npm 배포판을 사용하며 submodule 빌드는 하지 않는다.
- 기존 `npm run start:desktop`, `npm run start:native-ui`, `npm run start:legacy-pi`는 보존. 기존 Electron/React 소스와 데이터는 삭제하지 않았다.

## 소스 고정
| 원본 | 버전 | 커밋 |
|---|---|---|
| agegr/pi-web | 0.21.0 | 0b010e2df52dfedc249a9b573190c46cd7048efb |
| bundled @earendil-works/pi-* | 1.8.0 | Pi Web package.json 고정 |
| Anbeeld/PUI | 1.3.6 | 137c8f0f03ccea45442166b40791640d3722f84f |

Pi Web 0.21.0은 순정 built-in Agent / get_subagent_result / steer_subagent, 독립 프로필·모델·리소스·대기열, 세션·중단 복구, MCP, 터미널, 모델·컨텍스트 설정, 확장 설치, 한국어 UI 및 PWA를 제공한다. 네이티브 파일·명령 실행은 로컬 서버가 담당한다. 브라우저 UI가 직접 OS 권한을 갖지 않는다.

## 이관 경계 (미완료)
- 기존 DOMINION React GUI는 보존했으나, 새 기본 실행 경로의 화면은 upstream Pi Web 순정 한국어 GUI다. 기존 GUI를 Pi Web API로 재연결했다고 주장하지 않는다. 기존 프론트의 Electron IPC를 브라우저에 노출하지 않는다.
- PUI는 Pi Web 0.8.11과 Pi 0.84.3을 대상으로 빌드 산출물까지 정확한 버전에 패치한다. 0.21.0에 강제로 적용하지 않는다. PUI 원본은 별도 참조/향후 호환 비교용이며 글로벌 installer는 자동 실행하지 않는다.
- 목표 모드, PUI 독립 세션 통신, 능동 장기 기억, 예약 실행, 음성, OS 화면/마우스 제어, 기존 Electron 전용 플러그인 네이티브 뷰의 동등성은 아직 확인/이관되지 않았다. 필요 기능은 최신 Pi 확장과 원본 API 계약으로 연결해야 하며 임의 구현 금지.
- 기존 Electron 병렬 검사에서 2개 실제 sidecar 모델 요청이 동시에 열린 검증은 성공했다. 이후 queue fixture 실패와 Linux SUID 권한 문제는 별개다. 새 웹 런타임의 상용 모델 자연어 병렬 실행 및 실제 OS 작업 검증을 수행했다고 주장하지 않는다.

- 0.21.0 공개 릴리스 태그 커밋으로 submodule 고정. `Pi Web local smoke` 검사는 실제 npm 배포판으로 기본 서버와 병렬 설정 API를 확인하며, 모델 응답 검증은 하지 않는다.

## DOMINION 기능 연결
- 기존 SQLite 장기 기억 저장소와 `before_agent_start` 구조화 프롬프트 주입을 Pi 1.8.0 native extension으로 로드. `/memory`에서 검색/추가/수정/삭제; 자연어 저장은 `dominion_memory_remember` 도구가 사용자 확인 후 실행한다. 기본 프로필은 기존 `.data/memory.sqlite`를 사용한다. 명시적 외부 Pi 프로필은 해당 프로필의 별도 DB를 사용한다. 기존 확장 파일은 검증된 관리 배포본만 갱신하고 사용자 수정본은 보호한다.
- 새 기본 프로필에 Playwright MCP 0.0.79를 원본 PUI의 고정 구성으로 추가. 기존 mcp.json이 있으면 그대로 보존. Chrome 및 npm 네트워크가 필요하며, MCP 연결과 실제 브라우저 조작은 별도 실검증 대상이다. OS 화면/마우스 조작이 아니다.
- PUI의 다른 버전 종속 패치, 독립 세션 통신, 기존 React GUI, 예약 실행, 실시간 음성, OS 화면 제어는 이번 커밋에서 이관되지 않았다.


## 2026-12-06 — 기존 프로필의 확장 갱신 경로
- 최초 배포의 Git blob 해시와 설치 manifest를 사용하여 배포본임이 확인되는 기억 확장 파일만 갱신한다. 모든 파일 사전 검사 후 동일 디렉터리 임시 파일/rename으로 각 파일 교체. 사용자 수정 파일 또는 잘못된 manifest 발견 시 중단하며 MCP 설정과 SQLite DB는 변경하지 않는다. 동시 런처 실행/외부 편집 중 전체 디렉터리 단위 원자성은 보장하지 않으므로 단일 런처를 전제로 한다.
- 신규 회귀 테스트: 이전 관리본 갱신, 사용자 수정 파일 보존, 사전 검사 시 부분 갱신 금지, 반복 실행. 순정 Pi Web/Pi/도구 실행기 변경 없음. 이번 커밋의 실행 검증은 CI 결과 확인 전 미검증이다.


## 2026-12-06 — 사용자 지시에 따른 순정 실행 경로 정리
- `npm start` / `npm run start:pi-web`은 원본 @agegr/pi-web@0.21.0을 npm exec로 직접 받아 실행한다. 기존 DOMINION 메모리 복사기/DB/MCP 자동 시딩을 기본 런처에서 제거했다. 내장 subagent 기본 설정만 유지한다. 이전 소스, 데이터, web/ 원본, Desktop 보존 경로는 삭제하지 않았다.
- 새 기본 프로필 .data/pi-stock-agent로 과거 확장 주입이 없는 상태에서 시작한다. 기존 .data/pi-web-agent 및 명시적 PI_CODING_AGENT_DIR은 그대로 보존한다. 인증·세션·기억 자동 이관 없음. 사용자가 기존 프로필을 명시하면 해당 프로필의 확장이 로드될 수 있다.
- 공식 Pi Web 0.21.0의 package.json 및 API 소스 확인: /api/agent/new, /api/agent/:id, /api/agent/:id/events, /api/sessions, /api/models, /api/plugins. 기존 web/src/api.ts의 /api/chat 계약 및 Electron IPC와 다르므로 프론트 전송 연결은 별도 작업이다. 현재 npm start가 branch2 화면을 실행한다고 주장하지 않는다.
- 순정 런처 검사와 이전 기억 모듈 검사를 분리. smoke는 실제 순정 세션 생성·명령 조회 및 기존 DOMINION 기억 주입 부재를 검사한다. 이번 커밋의 CI 실행 결과는 아직 확인 전이다.


## 2026-12-06 — 순정 Pi 장기 기억 패키지 설치
- `npm run setup:pi`는 동일 Pi 1.8.0 CLI의 공식 install 명령을 호출하여 `git:github.com/linellazatin/openpi-memory@3e461c03d5f8b8ce6eba7329a8bcc3215d6bb581` 원본을 설치한다. 0.3.14 소스, MIT, 별도 기억 엔진 수정 없음. 기본 프로필 또는 명시한 PI_CODING_AGENT_DIR에 설치하며 사용자 설정을 직접 편집하지 않는다. 기존 메모리 데이터 자동 이관 없음.
- 원본 README 기준 Pi 1.8.0 호환성 매트릭스, 세션 간 기억 인덱스 주입, 주제별 원문, 압축 handoff/자동 통합 옵션. 독립 Dreaming/자율 추출 기능과는 구별한다. 원본 UI의 TUI 커스텀 화면이 Pi Web에서도 동일하게 동작하는지는 별도 검증 필요.
- 설치 스크립트와 고정 리비전 검사 추가. CI는 임시 프로필에 원본을 실제 설치하고 Pi Web 세션 명령 조회에서 memory 등록을 검사한다. 커밋 시점 실행 결과 미확인. 사용자의 PC에서는 npm run setup:pi 후 npm start. 기존 branch2 GUI API 연결은 미완료.


## 2026-12-06 — 기존 GUI의 Pi Web 직접 연결 1차
- 기본 npm start는 Pi Web 0.21.0 원본 서버(30141)와 기존 branch2 기반 Vite GUI(4322)를 실행한다. Pi 원본 GUI 진단은 npm run start:pi-web. Vite loopback proxy /pi-api → upstream /api, 기존 React API 계약 변환은 web/src/pi-web.ts에 한정. Pi backend/원본 package 코드 변경 없음.
- 세션 목록·생성(공식 default cwd)·삭제·이름 변경, 모델/공급자 목록, 기록/사용량, 실제 prompt/SSE, 중지, confirm 승인 연결. 미지원 API는 501, 기타 확장 입력은 취소 후 오류 표시. 첨부/그룹/설정 전체/자동 복구/독립 협업 UI 등 완전 연결 아님. 기본 GUI dev 서버 실행 경로이며 배포 빌드/실제 LLM 실사용 미검증. upstream 원본 화면으로 전체 기능 확인 가능.
- 이전 CI 47653669558의 기억 설치 및 서버 기동은 진행됐으나 마지막 shell 인용 오류로 ReferenceError(memory is not defined) 발생. 인용 오류 수정, 원래 등록 검증 유지. 신규 CI 및 GUI typecheck/실행은 확인 전.

## 2026-12-06 — 단일 실행 경로 및 Pi 원본 기능 연결 일괄 정리
- npm start 기본 프로필에서 최초 1회 공식 Pi 패키지 관리자로 openpi-memory와 pi-routines를 설치하고 기존 파일이 없는 경우 native MCP 설정으로 Playwright MCP 0.0.79 등록. 명시적 외부 프로필은 자동 설치하지 않는다. 사용자 데이터 및 기존 설정 보존. Pi-routines는 신뢰된 프로젝트에서 열린 Pi 세션이 필요하며 저장된 예약은 재시작 후 복구하지만 OS가 꺼져 있거나 Pi가 종료된 동안 실제 실행하지 못한다. Chrome 설치 필요.
- branch2 GUI의 기존 스타일/레이아웃 유지, Pi 원본 API로 계정 키, 모델 목록, 병렬 설정, 패키지 설치/제거, MCP 조회, 하위 세션 목록, 분기·압축, 첨부 텍스트/이미지, 확장 입력/알림 연결. 원본 백엔드 및 패키지 미수정. OAuth/커스텀 모델 설정, 고급 MCP 관리, Skills 및 프로필 편집은 같은 프로필의 Pi 원본 화면으로 접근. 그룹 페르소나 토론, 독립 세션 간 메시지, 음성/OS 컴퓨터 제어, 전역 무인 예약은 동등 기능 완료 아님.
- 직전 커밋 492d8ed의 Pi Web smoke(47654688507)와 shared GUI preview(47654688548) 성공. 구형 SDK CI(47654688498) 실패는 루트 의존성 lucide-react 1.84.0의 Github 아이콘 export 차이. 새 순정 경로는 web/ lockfile 설치로 검사한다. 이전 CI 및 구형 코드는 보존.
- 실제 Chromium + 원본 Pi Web + 로컬 OpenAI 호환 fixture 모델 왕복 및 저장된 기록을 DOMINION 화면에서 확인하는 별도 E2E와 screenshot artifact 추가. 이번 커밋의 CI 실행 전이며 성공으로 표기하지 않는다.

## 2026-12-07 — 검증된 원본 우선 / 미검증 확장 격리
- 최신 확인 3b2a084: 순정 서버·subagent 설정·기억/예약 명령 등록·GUI typecheck/build는 통과, 실제 브라우저 E2E 47655514961 실패(result.models.some is not a function). Pi Web /api/models는 cwd 생략 시 서버 process.cwd를 사용하고 공식 allowed-root 검사를 수행한다. 기본 GUI가 공식 cwd/validate 절차를 생략했다. upstream 권한을 완화하지 않고 default-cwd → cwd/validate → models?cwd=... 로 연결. 모델 오류/응답 타입을 즉시 검사하고 E2E의 HTTP 오류 본문을 출력한다. 실제 실패 응답 본문은 이전 로그에 없으므로 수정 원인의 최종 입증은 새 E2E 결과에 달려 있다.
- 기존 openpi-memory 0.3.14 원본 docs/architecture.md: before_agent_start에서 전체 systemPrompt를 반환해 주입 시 prefix cache miss 가능. pi-routines 0.1.1은 실제 로그에 typebox를 host peerDependencies "*"가 아닌 dependencies에 선언한 호환성 경고가 있음. 등록 성공은 기능·캐시·안정성 통과가 아니다.
- 신규 기본 실행에서 실험 패키지와 MCP 자동 설치 제거. npm run setup:pi는 순정 프로필 준비만 수행. npm run setup:pi:experimental은 명시적 PI_CODING_AGENT_DIR 격리 프로필을 요구한다. 이미 설치된 사용자 패키지, 인증, 세션, 기억 및 설정은 수정/삭제하지 않으므로 기존 프로필에서는 이전 확장이 계속 로드될 수 있다. 원본 GUI/공식 패키지 관리자 사용.
- samfoy/pi-memory 1.7.0 HEAD 0d6339d CI 43096980485 canceled, 이전 실패 다수. 기본 채택 금지. sting8k/pi-workspace-memory 0.8.0 HEAD de35db7 CI 46817170855 성공, append-only 기본이나 Pi 0.78.x 개발 의존성 및 프로젝트 스코프이므로 1.8.0 개인 기억 검증 완료로 간주하지 않는다. jayzeng/pi-memory 최신 CI 확인 불충분. 대체 기억 확장은 승인하지 않음.
- 승격 기준: 정확한 배포판/commit에서 실제 Pi 1.8.0 로딩 및 호스트 경고 없음, 두 세션 간 쓰기/검색/수정/삭제, 원본 모델 입력 prefix 비교(기억 변경 및 미변경), 사용자 범위 격리, 실제 모델 캐시 사용량 비교, 재시작 및 실패 복구. 예약은 실제 타이머 발화/취소/재시작/중복 방지. MCP는 실제 연결·도구 호출. 각 결과가 통과하기 전 기본 설치 금지. 이번 변경의 새 CI는 별도 확인.

## 2026-12-07 — 실제 기본 경로 통과 및 MCP 분리 검증
- 03bd4df / [CI 47679264786](https://github.com/hushmind3/dominion/actions/runs/47679264786): 순정 Pi Web HTTP, 병렬 8 설정, 순정 세션 생성, branch2 GUI 타입 검사/빌드, 실제 Chromium의 GUI transport → Pi Web → 로컬 fixture 모델 SSE → 저장된 transcript 화면 확인 → screenshot artifact 모두 성공. 이전 models 오류 해결 확인. 상용 모델 실사용 및 병렬 작업의 실제 동시 수행 자체는 이 검사 범위 밖이다.
- 신규 별도 검증: 기존에 사용했던 Microsoft Playwright MCP 0.0.79 원본을 임시 Pi 프로필에서 직접 연결. 로컬 fixture HTTP 페이지 실제 Chrome 방문 → MCP 도구 결과에 고유 페이지 표식이 돌아오는지 → 모델 후속 턴 → 저장된 대화/GUI 화면 확인. MCP 연결 성공만으로 합격 처리하지 않는다. 기존 기본 프로필·사용자 데이터·순정 엔진·GUI 변경 없음. 새 검증 통과 전 MCP 기본 승격 없음. direct 노출로 실행 검증하며 codemode와의 캐시 비교는 별도다.
- 기억 후보 교체 확정 없음: sting8k/pi-workspace-memory는 원본 CI가 통과했지만 실제 index.ts 및 memoryMdCore.ts가 홈 ~/.pi/agent/settings.json을 직접 참조하고 프로젝트 단위로 분리해 DOMINION의 격리 프로필 및 사용자 장기 기억 계약과 다름. 기존 rejected 기억/예약 확장 자동 설치는 계속 제외.
