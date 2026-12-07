# DOMINION · 브랜치3

**기본 실행은 순정 Pi Web 로컬 에이전트 서버입니다.** Node.js 22.19+에서 `npm start` (Electron/Tauri 빌드 불필요). `npm run start:desktop`도 같은 순정 Pi/Node 백엔드와 DOMINION GUI를 실행합니다. Rust/Electron/Tauri 호스트는 사용하지 않습니다. 기존 사용자 세션과 설정은 보존합니다. 새 웹 실행의 기능 및 이관 경계는 [로컬 웹 실행 안내](docs/PI-WEB-LOCAL.md)를 참고하세요.

---

# DOMINION · Pi Native Workspace

**현재 기본 에이전트 실행기는 순정 Pi 1.8.0 (Pi Web 0.21.0)입니다.**
기존 Rust/자체 Durable 하네스/중복 기억 DB를 제거하고 순정 Pi SDK를 직접 연결합니다.

## 실행

기본 실행은 Node.js 24 이상 및 사용자 모델 설정을 권장합니다. 기존 `~/.pi/agent` 설정을 그대로 사용합니다.

```sh
npm install
npm run dev:server
# 별도 터미널에서
npm run dev:ui
```

기본 DOMINION GUI: http://127.0.0.1:4322 / 순정 Pi Web 백엔드: http://127.0.0.1:30141

```sh
npm run check
npm test
npm run build
npm start
```

빌드 후 http://127.0.0.1:4322 에서 React 화면을 제공합니다.

## 핵심 구조

- 엔진: 순정 Pi의 `createAgentSession()` / `SessionManager` / `ModelRuntime`
- 공식 확장: Pi Code Mode, Tool Search, MCP, Skills·컨텍스트 탐색
- 영속 상태: 순정 Pi JSONL 세션 파일 (`.data/pi-sessions`)
- 프론트: React 19.3 + TypeScript 7 + Vite 8 + Tailwind CSS 4
- DOMINION 자체 코드: HTTP/SSE 전송, 모델 변경, 세션 UI만 담당

기본은 **읽기 전용**입니다. 쓰기·편집·셸은 `DOMINION_ENABLE_ACTIONS=1`로 공식 Pi 도구를 활성화했을 때만 가능합니다. Pi 도구는 실제 파일과 프로세스를 조작하므로 신뢰하는 로컬 작업 폴더에서 실행합니다.

현재 상태와 검증 자료는 [docs/HANDOFF.md](docs/HANDOFF.md)에 기록합니다.

## 실제 코드 모듈

`src/pi/session-factory.mjs`는 순정 Pi SDK 팩토리, `src/pi/session-store.mjs`는 세션 보관·정리, `src/pi/presentation.mjs`는 Pi 이벤트의 UI 변환 전용입니다. `src/engine.mjs`은 공식 메서드를 외부 API에 연결합니다.

프론트는 `frontend/src/hooks/usePiWorkspace.ts`에 상태/이벤트를, `frontend/src/components/`에 각각 세션 메뉴·대화·메시지 카드·모델 선택·상태 패널을 분리했습니다. `App.tsx`는 조립만 담당합니다.

`GET /api/sessions/:id/resources`는 순정 Pi SDK가 **실제로 발견한** Tools, Skills, Extensions, 템플릿, 컨텍스트 파일을 돌려줍니다. 설치하지 않은 Pi 예제(Subagent/Plan Mode)를 기본 내장처럼 표시하지 않습니다.

순수 Pi 어댑터 회귀는 `test/pi.presentation.test.mjs`, `test/pi.session-store.test.mjs`로 검사합니다. 전체 SDK 빌드·MCP 연결·실모델 작업은 별도 검증이 필요합니다.

## Pi에 이미 있는 기능 직접 사용

DOMINION은 에이전트를 재구현하지 않습니다. `@earendil-works/pi-coding-agent@1.7.0` 원본의 세션·컨텍스트 압축·분기·모델/사고 수준·Code Mode·Tool Search·MCP·Skills·프롬프트 템플릿·확장 생명주기를 그대로 호출합니다.

Pi 원본 **예제 확장**도 설치된 Pi npm 패키지의 다음 파일을 바로 읽어 활성화합니다.
- `examples/extensions/subagent/index.ts`: 단일/병렬/체인 자식 에이전트
- `examples/extensions/plan-mode/index.ts`: 계획 모드/Todo
- 내부 의존 파일은 Pi npm 패키지 안의 원본 그대로 사용하며 DOMINION이 복제하지 않습니다.

프로젝트에는 원본 예제 기반 `.pi/agents/{scout,planner,worker,reviewer}.md`와 `.pi/prompts/{implement,implement-and-review,scout-and-plan}.md`를 포함합니다. 이 설정에서 유료 모델 하드코딩을 제거했으며 **사용자가 Pi에서 선택한 모델을 자식에게 상속**하도록 했습니다. 프로젝트 에이전트를 지정하는 워크플로는 `agentScope: "project"`를 사용합니다.

`DOMINION_ENABLE_ACTIONS=0` 기본 모드에서는 읽기 전용 코드 도구를 사용하고 Subagent·Plan Mode·MCP 도구의 실행 확장은 활성화하지 않습니다. 도구 실행을 허용하려면 `DOMINION_ENABLE_ACTIONS=1`로 실행하세요. 설치된 Pi 패키지에서 예제 파일을 찾지 못하면 구동 오류를 표시합니다.

프론트의 **Pi 도구** 탭은 실제 발견한 Extension·Skills·프롬프트·프로젝트 Context를 보여주고, **설정** 탭은 순정 Pi의 사고 수준 변경·문맥 압축·확장 재로딩·세션 분기 조회/이동을 실행합니다. 압축은 모델 비용이 발생할 수 있습니다.

공식 Plan Mode 예제는 원래 터미널 상호작용을 사용하므로 **웹 UI에서 실제 선택 창과 Todo 위젯이 정상 작동하는지는 별도 통합 테스트가 필요합니다.** 기능을 연결했다는 사실과 실제 완주 상태를 구별합니다.

## 실제 통합 검증 (GitHub Actions)

- [실제 순정 Pi 구동·확장 로딩](https://github.com/hushmind3/dominion/actions/runs/46842178613)
- [순정 Pi 모델 스트리밍→파일 쓰기→JSONL 복원](https://github.com/hushmind3/dominion/actions/runs/46843429886)
- [실제 Pi 계획 모드와 웹 선택창](https://github.com/hushmind3/dominion/actions/runs/46844306717)
- [실제 Pi 결과 파일 수락/거부 E2E](https://github.com/hushmind3/dominion/actions/runs/46844548418)

테스트는 로컬 OpenAI 호환 모델 응답기를 이용하므로 인터넷 API 키·토큰 요금 없이 **순정 Pi 실행 경로**를 확인합니다. 모델 자체의 추론 능력이나 외부 MCP/사용자 인증을 검증한 것은 아닙니다.

## DOMINION UI 기능

React 대화, JSONL 세션·분기, 공식 Pi 도구/Skills/Extensions/템플릿 조회, 모델·사고 수준 관리, 공식 Pi Plan Mode 단계 선택 및 확장 승인·입력 대화상자, 작업 폴더 탐색/텍스트 미리보기, 파일 내용·존재를 실제로 검사하는 작업 수락 조건을 제공합니다.

`POST /api/sessions/:id/messages` 예:

```json
{
  "text": "src/output.txt 파일을 생성하고 hello를 작성하세요.",
  "checks": [
    {"kind": "fileContains", "path": "src/output.txt", "contains": "hello"}
  ]
}
```

실제 파일이 검증을 통과하면 HTTP 200, 완료 문구만 있고 파일 내용이 맞지 않으면 HTTP 422입니다. 사용자 파일은 `DOMINION_WORKSPACE` 설정 경로로 한정해 접근합니다. 프로젝트 내 `.env*`, `.git`, `node_modules`, `.data`는 브라우저 탐색에서 제한합니다.

제품 완료·배포 여부와 남은 외부 연동/브라우저 실사용 검증은 [HANDOFF](docs/HANDOFF.md)에서 확인하세요.


## 2026-12-05 사용자 확정: 프론트 원본 그대로 교체
- branch2 HEAD `2a3ce0033399574adb6aa76598f910469829f464`의 `web/` Git tree `c72497fd5c1f3680a3599ce84317c810cb6d5a8f` 전체를 변경 없이 branch3 `web/`에 연결한다. 이전 branch3 `frontend/` 및 1단계의 자체 프론트 수정/추가 화면을 제거한다. 새 UI 및 하네스 구현 금지. 이전 소스는 Git 이력에만 남는다.
- `src/pi/`, 순정 Pi SDK, 기억, 세션 및 기존 연결 어댑터 `src/shared-ui.mjs`는 변경하지 않는다. 기본 `npm start`에서 원본 GUI가 사용하는 `/api/*`를 기존 어댑터로 라우팅하는 진입점만 맞췄다. Pi 원래 API는 직접 `node src/main.mjs` 실행 시 유지된다.
- Windows: `npm install`, `npm ci --prefix web`, `npm run build`, `npm start` → http://127.0.0.1:4322. Vite 개발 모드에서는 PowerShell `$env:DOMINION_API_URL='http://127.0.0.1:4322'` 후 `npm run dev:ui`로 지정 (원본 Vite 설정을 변경하지 않음).
- 이번 완료 범위는 프론트 소스 교체 및 실행 경로 변경뿐이다. 기존 API 어댑터에 없는 기능은 여전히 미연결이며 이전 Pi 전용 브라우저 테스트는 제거된 화면과 불일치한다. 브라우저/Windows 빌드 미검증. 이전 미리보기 및 두 프론트 병존 지시는 폐기한다.


## 2026-12-06 사용자 확정 — PI-Desktop 실행 구조 재사용
기존 한국어 web/를 유지하고 PI-Desktop 실제 런타임 및 공식 Session Orchestrator 원본을 재사용한다. 원본 반입/호스트 연결/GUI 실행 검증은 서로 다른 단계다. 별도 오케스트레이션 엔진을 구현하거나 미연결 기능을 완료로 표시하지 않는다. [통합 경계](docs/PI-DESKTOP-INTEGRATION.md)


## 2026-12-06 — 실제 호스트 연결

기존 web/ 디자인을 유지한 채 `web/src/pi-desktop.ts`에서 원본 Electron preload의 제한된 IPC 채널을 직접 호출한다. `npm start`는 더 이상 기존 Node Pi HTTP 서버를 기본 실행기로 쓰지 않고, `scripts/start-desktop.mjs`를 통해 공식 PI-Desktop Electron main을 띄운다. 원본 vendor 트리는 수정하지 않는다. 모델/세션/파일 실행/승인/Task/SessionTask는 원본 호스트가 소유한다. 기존 Pi JSONL과 기존 실행 경로는 `npm run start:legacy-pi`로 별도 보존한다.

실행: Node 24, Rust, Corepack 준비 후 `npm run start:desktop:build`. 이후 `npm start`. 원본 GUI 설정이 필요하면 `npm run start:native-ui` (동일 격리 프로필, 동시에 실행하지 않음). 한글 GUI 확장 기능에서 vendor/pi-session-orchestrator 선택 후 실제 권한을 검토하여 설치. 모델 공급자 설정에서 모델 ID 등록, 새 세션의 작업 폴더 선택, 에이전트 모드로 자연어 작업 요청.

지원 연결: 실제 공급자 CRUD 및 목록/연결 검사, 세션 생성·조회·포크·이름 변경·삭제, 실행 스트림·중지·권한 확인, 원본 플러그인 로드·활성화·동시 작업 설정. 기존 GUI의 일반대화(no-tools), 첨부, 별도 검색 토글, 자체 자동 학습, 구독 OAuth 설정 화면 및 나머지 legacy API는 아직 전부 연결되지 않았다. 미지원은 명시 오류로 반환한다. 원본 호스트의 실제 빌드·구동·SessionTask E2E가 검증되기 전에는 완주로 기록하지 않는다.
