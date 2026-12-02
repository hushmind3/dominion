# branch3 작업 기록 — 2026-12-02

> **초기화의 직접 원인:** 이전 어시스턴트의 반복적인 Pi 전면 교체 지시 불이행과 그에 따른 사용자 분노. 사용자 명령으로 어시스턴트가 `771ad2d4`에서 브랜치 파일 전체를 삭제했다. 시간순 경위 및 재발 방지: [초기화 사건 기록](docs/INCIDENT-BRANCH3-RESET-2026-12-02.md). 여기서 '사용자 결정'만 적어 원인을 빠뜨렸던 것도 기록상 실패다.

## Pi-first 기능 복구 1: 실행 승인 + 실제 산출물 판정

사용자 결정: 기존 브랜치3 전체 제거 후 Pi 원본 중심 새 출발. Rust 엔진, JSONL 브리지, 과거 대화 랭커 재도입 금지. 사용자는 실제 완성도를 요구함.

### 실제 수정
- `src/approval.mjs`: Pi Durable `ToolTask.beforeTool`을 통해 mutating 도구 실행 전 실시간 승인. 초과 명령, 거부, 제한시간, 종료, 취소 시 차단. Nested Code Mode tool call에 동일 규칙.
- `src/engine.mjs`: Pi 하네스에 승인 확장 연결. 검증 조건·요청 키 입력 검증, 원본 제출 종료 후 실제 작업 폴더 파일 검사. 동일 requestId를 서로 다른 입력으로 재사용하는 인메모리 호출 충돌을 거부. Pi 공식 영속 requestId의 중복 요청 재사용을 활용.
- `src/verification.mjs`: 경로 탈출 및 심볼릭 링크 검사, 파일/문구/SHA256/삭제 여부 검증. 불일치 결과는 완료로 취급하지 않음.
- `src/http.mjs`: 작업 완료·검증 실패를 HTTP 200/422로 구분. 승인 조회·결정 API, 외부 Host 요청 차단.
- `web/{index.html,app.js,style.css}`: 승인 UI, 검증 조건 입력, Pi 도구 결과 표시.
- `test/approval.test.mjs`, `test/verification.test.mjs`, `test/http.test.mjs`, `test/pi.integration.test.mjs`, `test/pi.actions.integration.test.mjs`: 주요 회귀 경계 확인 추가.

### 확인과 제한
- Node v22.16.0 로컬 단독 테스트에서 승인/거부/타임아웃/취소 및 파일 성공/실패/경로 탈출 테스트 **3/3 통과**. SDK 패키지가 필요한 전체 테스트 통과와는 구별해야 함.
- 새 JS 소스/테스트의 문법을 GitHub 현재 파일 기준 V8 파서로 확인함.
- npm registry DNS EAI_AGAIN, Node 버전 22.16 < 공식 Pi 요구 22.19, 전체 npm 설치/실 Pi 통합 테스트 실행 불가. GitHub 워크플로 설치 및 검증 정의는 존재하며 실행 결과는 별도 확인 필요.
- 성능·캐시 적중률 실측 없음. 기계적 검사 기준을 모델의 성공 선언으로 대체하지 않음.

### 다음 우선순위
1. Node 24에서 `npm install`, `npm run check`, `PI_INTEGRATION_TEST=1 npm test`를 실제 실행하고 통합 불일치 수정.
2. 승인 영수증 영속화 및 중단 복구에서 불확실한 효과 재실행 금지 검증.
3. 유료 모델 예산·동시성 통제, Pi-native 다중 에이전트, 장기 기억 및 MCP/Skills를 제품 UI와 연결.


## 2026-12-02 · 순정 Pi 전면 리팩터링

**직접 원인:** 사용자가 순정 Pi를 사용하라고 명확히 지시했는데, 이전 작업에서 `pi-durable`로 자체 승인·기억·예산·작업 루프를 조립하고 임시 HTML 프론트를 만들었다. 사용자 지시대로 다시 교체.

### 실제 변경
- `@earendil-works/pi-coding-agent@1.7.0`의 공식 `createAgentSession` 사용. `SessionManager.open`으로 Pi JSONL 재개, `ModelRuntime`으로 기존 Pi 모델 인증, `subscribe` 이벤트→SSE.
- 공식 SDK 샘플의 `DefaultResourceLoader`, `SettingsManager`, `createCodemodeExtension`, `createToolSearchExtension`, `createMcpExtension` 사용. 별도 에이전트 엔진 구현 없음.
- React 19.3 + TypeScript 7 + Vite 8.4 + Tailwind 4.3.5 `frontend/` 신설. 작업 공간 대화, 실시간 응답, 도구 이벤트/결과, 세션, 모델 변경, 실행 중단, 사용량·설정 패널 구현.
- 사용자의 Rust 재도입 금지 지시에 따라 Rust 추가하지 않음. 이전 `src/models.mjs`, `src/approval.mjs`, `src/audit.mjs`, `src/budget.mjs`, `src/memory.mjs`, `src/subagent.mjs`, `src/verification.mjs`와 `web/` 임시 프론트, 이에 묶인 테스트 7종 제거.
- `README.md`, `AGENTS.md`, `docs/HANDOFF.md`, `docs/ARCHITECTURE.md`, `.github/workflows/pi-bootstrap.yml`, 테스트 및 실제 파일 검증 평가기 갱신.

### 검증 구분
- **공식 원본 코드 확인:** `earendil-works/pi` 태그 `v1.7.0`의 `packages/coding-agent/package.json`, `docs/sdk.md`, `examples/sdk/11-sessions.ts`, `examples/sdk/14-codemode-mcp.ts`, `src/core/sdk.ts`, `src/core/session-manager.ts`.
- **로컬 직접 실행:** Node 22.16.0에서 구성 파서 검증 및 설정 테스트 2/2 통과. 엔진 통합/프론트 실제 구동 완료라고 주장하지 않는다.
- **미검증:** 최신 Pi 설치, Node24 `npm run check`, React TSX 빌드, 모델 응답, MCP/Code Mode 실제 요청, UI 브라우저 실행. npm registry 접근 불가로 검증하지 못했다. 실제 빌드 실패가 나오면 새 모듈을 만들지 말고 우선 공식 SDK 연결 부분을 수정할 것.

### 다음 단계
Node24 설치환경에서 `npm install && npm run check && npm test && npm run build`로 실제 오류를 잡은 뒤 Pi 실모델·파일 작업 검증과 프론트 UX 고도화를 진행. **새 자체 하네스 구축 금지.**

## 2026-12-02 · Pi 내장 기능 우선 + 제품 프론트 모듈화

사용자 지적: Pi에 이미 있는 세션/도구/MCP/Skills를 사용하면서 기능을 다시 만들거나 그 현황을 UI에 연결하지 않은 점, `App.tsx` 단일 대형 컴포넌트가 된 점.

### 코드 반영
- `src/pi/session-factory.mjs`: 공식 Pi 코딩 에이전트 `createAgentSession` + ResourceLoader + Code Mode, Tool Search, MCP 팩토리. 읽기 전용 모드에서도 공식 codemode/tool_search를 안전한 도구 목록과 함께 사용.
- `src/pi/session-store.mjs`: 세션 열기/중복 열기 방지/종료, 이벤트 리스너 생명주기. SDK가 설치되지 않아도 mock factory로 테스트하도록 공식 factory import 지연.
- `src/pi/presentation.mjs`: Pi 실행 이벤트와 영속 메시지를 UI 형식으로만 변환.
- `src/engine.mjs`: Pi SDK 메서드를 그대로 호출하는 89줄 어댑터. 가짜 도구 레지스트리·자체 에이전트 루프 없음.
- React 컴포넌트 분리: `frontend/src/App.tsx` 175줄 → 23줄 조립; `hooks/usePiWorkspace.ts` + `components/{Brand,MessageBubble,SessionSidebar,WorkspaceHeader,QuickStarts,ConversationPane,ModelDialog,InspectorPanel}.tsx`.
- 새 Pi 리소스 API/화면: 도구, Skills, Prompt templates, Extensions, AGENTS/Context 파일의 실제 발견 결과 조회.
- 회귀: `test/pi.presentation.test.mjs`, `test/pi.session-store.test.mjs`, `test/http.test.mjs` 확장, `npm run check`에 신규 백엔드 모듈 포함.

### 검증 수준
- GitHub 파일 생성/수정 확인 및 백엔드 JS 구문 확인. 순수 모듈과 가짜 Pi fixture의 회귀 테스트 **추가**.
- 이 환경의 Node 22.16 및 npm 패키지 부재로 실제 전체 TSX 컴파일과 Pi SDK 연결 테스트 미실행. 새 테스트를 작성한 것과 통과한 것은 구분한다.
- 다음 검증 지점: Node 24, Pi 1.7.0 설치, `npm run check && npm test && npm run build`, 프론트 세션 전환, MCP/Skills 인덱스, 모델 응답. CI는 대기보다 기능 구현과 함께 진행.

### 결정
Pi 코딩 에이전트 순정 SDK를 최우선 활용한다. Subagent/Plan Mode처럼 Pi **예제로 제공하지만 기본 탑재되지 않은** 기능은 실제 설치된 확장을 통해서만 노출한다.

## 2026-12-02 · 사용자 지시: Pi에 이미 있는 기능을 전부 확인하고 직접 가져오기

- 실제 최신 웹 검색(2026-12-02)과 `earendil-works/pi@v1.7.0` 공식 소스 확인. 본문 검색어/후보 URL/채택/기각 상세는 `RESEARCH.md` 참조.
- 공식 Pi `examples/extensions/subagent`와 `examples/extensions/plan-mode`는 npm 패키지의 examples 목록에 포함됨을 확인. `src/pi/package-features.mjs` 추가하여 설치된 패키지 내부 원본 TypeScript 확장을 경로로 로딩, 이식 복사·자체 구현 제거.
- Pi의 프로젝트 에이전트 샘플 4종과 워크플로 3종을 `.pi/agents/`, `.pi/prompts/`에 설정으로 도입. 하드코딩 유료 모델 제거, 본인 Pi 모델 상속. 원본 MIT 고지 보존.
- `src/pi/session-factory.mjs`: `DOMINION_ENABLE_ACTIONS=1`에서 공식 subagent/plan-mode 예제 확장 등록. 기본 read-only 모드에는 Subagent/Plan Mode/MCP 비활성화.
- `src/pi/session-controls.mjs` 신설. 생각 수준 변경·문맥 압축·확장 다시 로드·세션 트리 조회/이동을 **공식 Pi 메서드 호출**로만 구현.
- `src/engine.mjs`·`src/http.mjs`: Pi 네이티브 상태를 API로 전달. `/plan` 같은 공식 확장 명령이 새 모델 텍스트 없이 처리되면 이전 답변을 새 답변으로 돌려주지 않도록 수정.
- `frontend/src/components/PiNativeControls.tsx`: 공식 Pi의 사고 수준·문맥·리소스·분기 화면 연결. `QuickStarts.tsx`: 실제 발견한 Pi 템플릿을 우선 표시.
- `test/pi.package-features.test.mjs`, `test/pi.session-controls.test.mjs`: 원본 경로·누락시 실패·정품 Pi 메서드 위임 테스트. `package.json` 정적 검사 대상 확장.
- **실제 확인:** GitHub 소스 기반 V8 순수 메서드/경로/프론트 연결 체크 10/10 통과. 라이브 패키지 설치 및 React TypeScript 빌드와 실제 서브에이전트 실행은 검증하지 않음.
- **차기 검증:** Node 24에서 `npm install --ignore-scripts && npm run check && npm test && npm run build`. `DOMINION_ENABLE_ACTIONS=1` 후 공식 Pi CLI 하위 프로세스 구동과 프로젝트 스코프 `/implement`/Plan Mode·MCP 동작을 실제 확인. 특히 Pi Plan Mode의 TUI 대화 UI는 별도 연결 검증 필요.

