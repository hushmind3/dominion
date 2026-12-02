# branch3 현재 아키텍처 · 순정 Pi

```
React 19 + TypeScript + Vite 8 + Tailwind 4
           │ local HTTP / SSE
           ▼
DOMINION transport (src/http.mjs, src/engine.mjs)
           │ Official SDK API ONLY
           ▼
@earendil-works/pi-coding-agent 1.7.0
  ├─ createAgentSession / ModelRuntime
  ├─ SessionManager (official Pi JSONL)
  ├─ official tools: read / bash / edit / write / ls / find / grep
  ├─ official resource loader: Skills / instructions / extension discovery
  └─ official extensions: Code Mode / Tool Search / MCP
```

## 경계
- `src/engine.mjs`는 세션 이름→공식 `AgentSession` 객체, UI 이벤트 구독, 모델 전환 및 중단을 연결하는 **얇은 전송 어댑터**다. 에이전트의 도구 실행, 계획, 재시도, 문맥 압축, 기억, 스케줄러는 별도로 구현하지 않는다.
- 영속 기록: `.data/pi-sessions/<id>.jsonl`. Pi `SessionManager.open`으로 직접 연다.
- 로컬 API: `GET /api/health`, `GET /api/sessions`, `GET /api/models`, `GET|POST /api/sessions/:id/messages`, `GET|POST /api/sessions/:id/model`, `POST /api/sessions/:id/abort`, `GET /api/sessions/:id/events`.
- 이벤트: 공식 Pi SDK `session.subscribe`를 SSE로 전달. 텍스트 델타, 도구 시작/종료, 에이전트 종료. 별도 LLM 완료 루프는 없다.
- 보안: 서버 로컬 루프백 바인딩, Host/Origin 검사, 세션 이름 화이트리스트. 기본 도구 read-only, 전체 도구는 환경변수로 명시적 선택.
- 개발: Vite :5173 → API :4322. 배포 빌드 결과 `frontend/dist`를 Node에서 제공.
- Rust 프로세스, Tauri 의존, 자체 메모리/승인/툴 런타임은 없다.

## 검증 범위
SDK 원본 문서·코드 API 확인, Node 구문 및 최소 설정 테스트만 확인. 실빌드/통합실행은 미검증. 조작한 README나 자체 테스트를 공식 Pi 통합 통과로 취급하지 않는다.

## 2026-12-02 모듈 분리 — 실제 파일

```
src/
  config.mjs                # 환경설정과 ID 입력 검증
  main.mjs                  # 단일 진입점
  engine.mjs                # Pi API를 UI용으로 노출하는 얇은 Facade
  http.mjs                  # HTTP/SSE 및 정적 React 전달
  pi/
    session-factory.mjs     # Pi createAgentSession / ResourceLoader / MCP (공식 SDK)
    session-store.mjs       # 이름→실제 Pi 세션 객체, 동시 열기 방지, 종료
    presentation.mjs        # 순정 Pi 이벤트·도구 결과의 UI 투영
frontend/src/
  App.tsx                   # 23줄 조립 컴포넌트
  api.ts                    # 서버 계약 및 SSE 연결
  hooks/usePiWorkspace.ts   # 세션·실행·모델·UI 상태 관리
  components/
    Brand.tsx
    SessionSidebar.tsx
    WorkspaceHeader.tsx
    ConversationPane.tsx
    MessageBubble.tsx
    QuickStarts.tsx
    InspectorPanel.tsx      # Pi의 실제 Tools/Skills/Extensions/Context 표시
    ModelDialog.tsx
```

### 실제 Pi 재사용 경계
- Pi 자체: `createAgentSession`, `SessionManager`, `ModelRuntime`, `SettingsManager`, `DefaultResourceLoader`, `createCodemodeExtension`, `createToolSearchExtension`, `createMcpExtension`.
- Pi의 `ResourceLoader.getSkills()`, `getPrompts()`, `getExtensions()`, `getAgentsFiles()` 및 `AgentSession.getAllTools()` 결과를 **그대로 근거로** API/화면에 표시한다. 별도 DOMINION 리소스 레지스트리 금지.
- DOMINION: 로컬 서버, 세션 이름 매핑, UI 이벤트 전달, 컴포넌트 표시, 로컬 실행 상태만 보관. 에이전트 생성·계획·컴팩션·도구 검색·Skills 처리 재구현 금지.
- 공식 Pi Extension의 Subagent/Plan mode **예제**는 기본 설치에 자동 포함된다고 취급하지 않는다. 설치된 확장은 실제 `getExtensions()` 결과로 구별한다.

### HTTP 추가
- `GET /api/sessions/:id/resources`: Pi가 실제 로딩한 도구/Skills/템플릿/확장/컨텍스트 파일의 목록. 텍스트 전문이나 비밀 키를 반환하지 않는다.

### 모듈 경계 검증
- `test/pi.session-store.test.mjs`: 가짜 Pi 세션으로 동시 열기·이벤트 전달·정상 종료·경로 검증
- `test/pi.presentation.test.mjs`: 사용자/모델/도구 결과 구분과 SSE 이벤트 투영
- `test/http.test.mjs`: 리소스 조회 API 회귀
- SDK import를 세션 생성까지 지연해 순수 모듈 단위 테스트를 공식 Pi 패키지 설치 없이 실행할 수 있게 했다. 실제 Pi 모델 검증과 구분한다.

## Pi 원본 기능의 직접 연결 (2026-12-02)

- **공식 Pi 1.7.0 npm 패키지**: `@earendil-works/pi-coding-agent`의 기본 AgentSession/SessionManager/ModelRuntime/SettingsManager를 그대로 실행한다.
- **공식 코드 모드·MCP·도구 검색**: `createCodemodeExtension`, `createMcpExtension`, `createToolSearchExtension`. DOMINION이 별도 에이전트 루프나 MCP 프로토콜 엔진을 생성하지 않는다.
- **공식 Subagent/Plan Mode 예제**: `src/pi/package-features.mjs`은 설치된 패키지 `dist/index.js`를 기준으로 `../examples/extensions/subagent/index.ts` 및 `../examples/extensions/plan-mode/index.ts`를 찾아 Pi `DefaultResourceLoader.additionalExtensionPaths`에 전달한다. 원본 TypeScript 확장을 복제하지 않는다. 패키지 누락 시 실패한다.
- **프로젝트 에이전트 프로필·워크플로**: `.pi/agents/` 및 `.pi/prompts/`의 공식 예제 기반 설정. 예제의 고정 Claude 모델 제거. 다른 작업 디렉터리에서는 해당 경로의 Pi 원래 탐색/Trust 규칙을 따름.
- **순정 Pi 세션 조작**: `src/pi/session-controls.mjs`: `getAvailableThinkingLevels()/setThinkingLevel()`, `compact()`, `reload()`, `SessionManager.getTree()`, `navigateTree()`. 프론트는 `PiNativeControls.tsx`에서 직접 API 호출한다.
- **작업별 권한 스코프**: 기본은 SDK의 읽기 전용 도구 집합과 Pi Code Mode/Tool Search만 활성화. 외부 자식 에이전트/계획 확장 및 MCP 서버 연결은 `DOMINION_ENABLE_ACTIONS=1`에서 활성화한다. 프로젝트의 임의 확장/Skills 자체는 실제 코드이므로 Pi 원래 Trust 경계도 적용.
- **전송 API 추가**: `POST /api/sessions/:id/thinking`, `POST .../compact`, `POST .../reload`, `GET .../tree`, `POST .../navigate`. 리소스 API는 공식 Pi의 현재 설치된 도구/Skills/Extension/Prompt/Context 상태를 전달.
- **Plan Mode 제약**: 원본 예제의 선택 창/Widget은 터미널 UI에 의존한다. SDK가 웹 UI를 공급하지 않는 상황에서는 실제 상호작용의 완전성을 확인하지 못했다. 공식 예제 등록을 UI 기능 완주로 오인하지 않는다.
