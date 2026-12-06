# DOMINION: 순정 Pi Web 로컬 에이전트 OS 실행 경로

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
