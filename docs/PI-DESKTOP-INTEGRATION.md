> **역사 기록 / 현재 미사용 (2026-12-07).** 사용자 최신 결정에 따라 PI-Desktop/Rust 전체 벤더 소스와 빌드 경로는 branch3 현재 트리에서 제거하고, 순정 Pi 1.8.0 + Pi Web 0.21.0 + Node 제품 계층만 실행한다. 이전 임포트 실험의 근거와 라이선스 출처는 원본 Git 이력 및 아래 문서에서 추적 가능하다. 사용자 데이터·Pi 세션은 삭제하지 않았다.

# PI-Desktop 기반 오케스트레이션 — branch3

사용자 확정: 기존 한국어 DOMINION GUI 유지, PI-Desktop의 병렬·세션 실행 구현 재사용. 영문 GUI 교체·재번역 및 별도 오케스트레이션 엔진 창작 금지.

## 고정 원본

- [PI-Desktop v0.25.0-beta.2](https://github.com/vastsa/PI-Desktop/tree/c4ab8458c67f22fafe2cae35866bf892c4243585) (LGPL-3.0), Git tree `4a7d5321faa581dff259d6299f84aa9c4597459b`.
- [Session Orchestrator v0.9.0](https://github.com/vastsa/pi-plugin-session-orchestrator/tree/388d7a721d80430b133d568f05b41bd4bae2fd30), Git tree `bb72a0503163c4a5acb8f652ea5a414832e8b095`, 원본 LICENSE 보존.
- 두 소스는 각각 `vendor/pi-desktop`, `vendor/pi-session-orchestrator`에 정확한 Git tree로 반입한다. upstream monorepo의 빌드 의존성 및 라이선스 보존을 위해 원본 전체를 별도 경로에 보관한다. upstream Electron renderer는 DOMINION 화면으로 선택하지 않는다.
- 현재 `web/` 원본은 변경하지 않는다. 기존 Pi 1.7.0 실행 경로 및 사용자의 JSONL 데이터는 통합 성공 전까지 보존한다.

## 실제 구현 경계

- `packages/agent-runtime/src/subagent.ts`: PI-Desktop의 Task/TaskWait/TaskList/TaskStop/TaskSend. 순정 pi-agent-core 1.8.0 기반 병렬 delegate. 자체 tool, provider, context, event, 권한 처리와 결합돼 있다. 해당 파일만 기존 SDK에 복사하지 않는다.
- `packages/agent-host`, `packages/host-runtime`, `crates/host-core`: 실제 세션/작업 상태, 실행, 권한 및 영속화 구현. `apps/pi-host`는 순정 headless 조립 경로다.
- `vendor/pi-session-orchestrator/main.js`의 원본 SessionTask 등록, `runtime.js`, `actions.js`, `state.js`와 Skills 3개. 공식 manifest 기준 기본 worker 동시 실행 8, 설정 1–32. 자연어 위임을 지원한다.
- SessionTask는 Desktop plugin gateway의 `session/collaboration/{spawn,send,list,status,result,cancel}` 기능에 의존한다. 현재 headless resolver는 plugin agent/tools를 지원하지 않는다. 기존 Pi native JSONL adapter 역시 해당 협업 계약을 구현하지 않는다. 따라서 플러그인을 기존 Pi extension으로 복사하거나 가짜 host API를 만들지 않는다.
- 작업 순서: upstream runtime build → 실제 host 경계 연결 → 공식 SessionTask 권한 및 capability 확인 → 기존 한국어 GUI의 세션/이벤트 연동 → 실제 병렬 실행과 결과 회수 검증. 기존 native Pi 예제의 parallel/chain 테스트는 별도이며 SessionTask 검증으로 간주하지 않는다.

## 검증 범위

이 변경은 원본 반입 및 통합 경계를 고정한다. 아직 PI-Desktop runtime으로 기본 실행 경로를 전환하거나 SessionTask가 실제 동작한다고 주장하지 않는다. 새로운 GUI나 오케스트레이션 구현을 추가하지 않는다.

Source import completed. Exact upstream Git trees verified by this workflow. Runtime integration remains pending.


## 2026-12-06 — 실제 호스트 연결

기존 web/ 디자인을 유지한 채 `web/src/pi-desktop.ts`에서 원본 Electron preload의 제한된 IPC 채널을 직접 호출한다. `npm start`는 더 이상 기존 Node Pi HTTP 서버를 기본 실행기로 쓰지 않고, `scripts/start-desktop.mjs`를 통해 공식 PI-Desktop Electron main을 띄운다. 원본 vendor 트리는 수정하지 않는다. 모델/세션/파일 실행/승인/Task/SessionTask는 원본 호스트가 소유한다. 기존 Pi JSONL과 기존 실행 경로는 `npm run start:legacy-pi`로 별도 보존한다.

실행: Node 24, Rust, Corepack 준비 후 `npm run start:desktop:build`. 이후 `npm start`. 원본 GUI 설정이 필요하면 `npm run start:native-ui` (동일 격리 프로필, 동시에 실행하지 않음). 한글 GUI 확장 기능에서 vendor/pi-session-orchestrator 선택 후 실제 권한을 검토하여 설치. 모델 공급자 설정에서 모델 ID 등록, 새 세션의 작업 폴더 선택, 에이전트 모드로 자연어 작업 요청.

지원 연결: 실제 공급자 CRUD 및 목록/연결 검사, 세션 생성·조회·포크·이름 변경·삭제, 실행 스트림·중지·권한 확인, 원본 플러그인 로드·활성화·동시 작업 설정. 기존 GUI의 일반대화(no-tools), 첨부, 별도 검색 토글, 자체 자동 학습, 구독 OAuth 설정 화면 및 나머지 legacy API는 아직 전부 연결되지 않았다. 미지원은 명시 오류로 반환한다. 원본 호스트의 실제 빌드·구동·SessionTask E2E가 검증되기 전에는 완주로 기록하지 않는다.


### 실제 실행 경로 보강
- 순정 호스트 IPC를 사용하는 모델/세션/승인/권한 전환, 작업 폴더 선택 및 공식 협업 목록을 기존 대화 화면에 연결했다. GUI의 세션 권한 기본은 ask이며 원본의 accept-edits/auto로 명시 변경할 수 있다. 모델/작업 실행기는 추가 구현하지 않았다.
- 로컬 GUI origin은 127.0.0.1:4333으로 고정하여 renderer 설정이 재시작에도 유지된다. 격리 프로필은 .data/pi-desktop이다.
- 검증: renderer typecheck/build + IPC 계약 테스트와 원본 host/sidecar/parallel/boot E2E를 별도 CI에 등록한다. 계약 테스트는 fixture, 원본 E2E는 실제 upstream 실행기로 구분한다. 결과 확인 전 실행 성공을 주장하지 않는다.


### 기능 연결 확대 (2026-12-06)
- 원본 모드 선택(Agent/Plan/Goal), 사용자 질문 응답, 계획 승인, 예약 큐·우선순위·제거, 실행 중 steer, 턴 중지·하위 에이전트 중지, 모드 실행 상태/일시정지/재개, 작업트리 격리/미리보기/병합, 압축 및 세션 분기를 GUI에 연결했다. 원본 composerPasteFiles로 첨부를 저장하고 공식 prompt attachment 계약을 사용한다. 도구 기록을 숨기지 않고 실제 결과를 펼쳐 볼 수 있다.
- 직전 CI 47543846666: renderer typecheck/build/IPC fixture 및 upstream build, 협업 프로토콜·sidecar subagent 테스트 통과. upstream parallel steering E2E 실패; Electron boot는 미실행. 이 변경의 빌드 및 실제 통합은 별도 확인 대상.


### 네이티브 기능 관리 UI
- 기존 DOMINION 설정 메뉴와 대화 화면을 유지하고, PI-Desktop 실행에서 원본 IPC 기반의 모델 공급자/다중 모델/위임 허용/검색/기본 모델, OAuth, MCP 등록·테스트·가져오기, 스킬·하위 에이전트 CRUD, 사용자 모드 정의, AGENTS.md 지시, 프로젝트 및 기억, 예약 작업, 협업 세션 상세, 런타임·음성 공급자 설정 화면을 연다. 별도 에이전트 실행기를 구현하지 않는다. 전부 실제 호스트 호출이며, 임의 성공 상태는 기록하지 않는다.
- 이전 도미니온 전용 그룹방 기능 대신 네이티브 협업 목록을 표시한다. 이전 자체 자동학습, 모든 마켓 UI, 원격 호스트, 브라우저·컴퓨터 제어 관리, 실시간 음성 통화, 플러그인 renderer slots, 모든 고급 설정의 동등성은 아직 완료되지 않았다. 원본 UI는 start:native-ui로 계속 접근 가능하다.
- 이 커밋의 프론트 빌드 및 Electron 실구동은 검증 대기. 원본 tree는 수정하지 않았다.


### 실시간 음성 연결
PI-Desktop 원본 LiveCallController, LivePcmSession, PCM Worklet 및 voice-runtime/live 모듈을 프론트에 복사했다. 원본 runtime/media 동작은 그대로 두고 import 경계, 설정 조회와 세션 이동 adapter만 변경한다. 출처는 vendor/pi-desktop (LGPL-3.0)이며 원본 및 라이선스 보존. 한국어 통화 제어, 모델/음성 설정, 마이크 mute, 종료, 작업 상태/중지, 전사 및 세션 연결을 추가. 실제 마이크/공급자 통화는 검증하지 않았다.


### 고급 호스트 기능 연결
- 컴퓨터 제어 설정(기본 비활성, 명시 동의), OS 접근성 요청, 모델/캡처/동작 제한/금지 앱과 실행 중 revoke+abort 표시를 연결. 임의의 입력 권한이나 grant를 프론트에서 생성하지 않는다.
- RACP 직접 페어링/SSH 부트스트랩/재연결/삭제, 원격 폴더 탐색·프로젝트 등록·세션 생성, 원격 텍스트 실행·승인 이벤트·중지·큐·파일 조회를 기존 GUI로 연결. 원격 모델은 원격 호스트가 소유하며 로컬 공급자 키를 임의 전송하지 않는다. RACP가 제공하지 않는 steer/TaskStop 및 원격 첨부는 사용 불가로 표시한다.
- 작업 패널: 실제 호스트 파일/변경 내역, BrowserView 및 PluginView native surface의 표시·해제·bounds, Session Orchestrator 등 원본 context card 읽기와 generation 기반 동작을 연결. 완료/실패 알림 조회·읽음·삭제.
- 원본 vendored 트리는 그대로. 새 기능의 라이브 실구동은 확인 전이며 원격 및 native surface lifecycle 통합 테스트가 필요하다.


### 세부 모델·운영 설정 노출
- ModelBinding의 컨텍스트/출력 직접 고정, 추론 프로토콜, reasoning_effort, 이미지/PDF, 빈 추론 서명, Fast tier, 위임/웹 검색, ProviderCreateInput의 temperature/headers를 노출. 모델별 한도를 직접 입력하면 user provenance 유지. 현재 upstream에서 deprecated인 contextCompaction은 노출하지 않음.
- 실제 statsGetTokenUsageHistory, sessionUsageCost, 마지막 모델 사용량/캐시 읽기·쓰기, 원화 환산(사용자가 환율 입력) 표시. 구독 환산값은 실비와 구분. 컨텍스트 표시는 마지막 요청 기준임을 표시. 세션 검색, 모델/세션 가져오기, 프록시/네트워크 정책 및 세부 실행 옵션, 브라우저 탐색 버튼 추가.
- 이전 renderer TS7006(ComputerLimits) 수정. 원본 backend tree 유지. 이번 변경 실구동 및 빌드 확인 필요.


### 변경 이력 및 공식 마켓
원본 workspaceReviewTurns/Changes, snapshot rollback/rollbackFile, marketBrowse/GetDetail/Install을 연결. 스냅샷 및 권한 승인과 결과 상태는 호스트를 따르며, 사용자 확인 없이 롤백/설치하지 않는다. 모델 가져오기 응답은 요약 수치만 표시. 이번 변경의 검증은 별도 필요.


### 병렬 실행 검증 보강
기존 순정 E2E의 실패는 `recordTurnStart` 누락으로 실제 위임 이전에 발생했다. 현재 호스트가 요구하는 실제 `session-coordination.recordTurnStart`, `ModeRunCoordinator`, 격리된 모드 카탈로그 및 완료 알림 Set을 테스트 구성에 연결한다. 순정 원본은 수정하지 않고 테스트 복사본을 임시 생성한 뒤 삭제한다. 기존 assertions 유지, 자연어 입력을 한국어로 변경하고 실제 sidecar의 2개 모델 HTTP 요청이 동시에 열린 상태를 추가 검증한다. 응답은 결정론적 테스트 모델이며 실제 상용 LLM의 자연어 해석 능력은 별도 검증 대상이다. Electron 바이너리 누락은 lockfile의 정확한 패키지 installer 실행 및 존재 검증으로 보완한다. 성공 여부는 CI 결과 확인 전 주장하지 않는다.


> 기존 Desktop 통합은 보존 경로입니다. 현재 기본 로컬 실행은 [PI-WEB-LOCAL.md](PI-WEB-LOCAL.md)를 참조합니다.
