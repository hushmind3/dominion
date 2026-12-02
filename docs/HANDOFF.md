# branch3 최신 인수인계 · 2026-12-02

## 사용자 확정 결정
**순정 Pi Coding Agent 1.7.0 + Node.js 백엔드 + React·TypeScript·Vite·Tailwind CSS 4 프론트.** Rust를 복원하지 않는다. Pi 엔진을 재작성하거나 Durable 레이어 위에 자체 하네스를 다시 만들지 않는다. Pi 순정 기능을 사용한다.

이 결정에 도달한 이유와 이전 어시스턴트의 반복적 지시 불이행은 [초기화 사건](INCIDENT-BRANCH3-RESET-2026-12-02.md)에 기록되어 있다.

## 실제 반영한 코드
- `package.json`: `@earendil-works/pi-coding-agent@1.7.0`, React 19.3, TypeScript 7, Vite 8.4, Tailwind 4.3.5.
- `src/engine.mjs`: 공식 `createAgentSession`, `SessionManager.open`, `ModelRuntime`. 대화·툴·압축·문맥·세션은 Pi 소유. DOMINION 코드 역할은 HTTP 이벤트 전송뿐이다.
- 공식 `DefaultResourceLoader`로 Pi Code Mode, Tool Search, MCP 확장 등록. Pi 설정 및 프로젝트 Skills·컨텍스트 탐색은 SDK를 통해 제공.
- `src/http.mjs`: 로컬 전용 API, 세션, 모델 전환, 실행 중단, SSE. 빌드된 React 정적 배포.
- `frontend/`: React·TSX 기반 반응형 UI. 대화·세션·모델 선택·Pi 도구 실행 이벤트·토큰/캐시 사용량·중단·상태패널.
- `scripts/evaluate.mjs`: 실제 Pi 작업을 호출한 다음 모델의 완료 선언이 아닌 로컬 파일을 독립 검사.
- 순정 Pi와 중복되는 `src/models.mjs`, `src/approval.mjs`, `src/audit.mjs`, `src/budget.mjs`, `src/memory.mjs`, `src/subagent.mjs`, `src/verification.mjs`, 이전 `web/`, 관련 테스트 파일 삭제. 삭제한 구현의 기존 Git 기록은 남겨둠.

## 실행 및 검증 상태
- 직접 확인: Pi 1.7.0 SDK 소스, 공식 예제(세션, 모델, 확장, MCP) 및 패키지 내보내기. GitHub 최신 Node JS 백엔드/테스트 7개 파일 V8 구문 확인. 로컬에 작성한 동일 전송 경계의 설정 2개 + HTTP 목 객체 1개 테스트 **3/3 통과**. 이는 순정 Pi 라이브러리 통합 테스트가 아니다.
- 아직 실행 미확인: 전체 npm 설치, React TypeScript 컴파일, Pi 실모델 추론, Skills/MCP 실제 연결, Windows/macOS 통합 실행. 현재 환경에서 npm 오프라인 설치는 `ENOTCACHED`(Pi 1.7.0 패키지 캐시 없음)로 실패했고, 온라인 registry 접근도 제한되어 있다. CI 스크립트는 존재하나 통과 사실을 주장하지 않는다.
- 순정 Pi 세션은 JSONL이므로 이전 자체 `pi-durable` SQLite 대화와 자동 호환되지 않는다. 기존 내용은 삭제 브랜치의 Git 기록에 있으며, 사용자가 승인하지 않은 데이터 복구를 진행하지 않는다.
- 공식 Pi 기본 도구는 로컬 실제 파일 조작이 가능하다. 현재 기본은 read-only, `DOMINION_ENABLE_ACTIONS=1`에서 공식 쓰기 도구 활성화. 사용자 승인을 위한 별도 자체 하네스는 부활시키지 않는다.

## 2026-12-02 최신 작업: 순정 Pi 기능 재사용·모듈화
- 백엔드 `src/engine.mjs`의 SDK 세션 생성·동시 열기 관리·이벤트 투영을 각각 `src/pi/{session-factory,session-store,presentation}.mjs`로 분리. `engine.mjs`은 UI 전송만 담당(89줄). Pi의 자체 에이전트 로직을 추가하지 않았다.
- 프론트 `frontend/src/App.tsx` 175줄 단일 컴포넌트 → 23줄 조립 파일. 상태 관리는 `hooks/usePiWorkspace.ts`, 8개 독립 컴포넌트로 분리.
- 공식 Pi `getAllTools()`, `DefaultResourceLoader.getSkills()/getPrompts()/getExtensions()/getAgentsFiles()`를 `GET /api/sessions/:id/resources`로 연결. UI에 실제 발견한 리소스를 표시한다. 단순한 '지원 예정' 더미 목록이 아니다.
- `test/pi.presentation.test.mjs`, `test/pi.session-store.test.mjs` 및 HTTP API 회귀 테스트 추가. `npm run check`에 새 백엔드 파일 전체 포함.
- 개발 기술·모듈 의존과 SDK 재사용 기준은 [ARCHITECTURE.md](ARCHITECTURE.md)에 구분. 순정 Pi의 **내장 기능**과 예제로만 제공하는 Subagent/Plan mode를 구별한다.
- **추가 직접 검사:** 최신 GitHub 소스를 V8에 로드하고 Pi를 모의한 단위 검사를 실행했다. 순수 메시지/이벤트 투영 4개, 세션 동시 열기·이벤트·정리·종료 4개, 얇은 SDK 전송·Skills·Extensions·Context·모델 변경 6개 — 총 **14/14 통과**. 실제 Pi 1.7.0 패키지나 모델을 실행한 검사는 아니다.
- **실행 상태:** 모듈별 소스 반영, 백엔드 V8 구문 확인, 위 14개 단위 검증까지 완료. 프론트 TSX 전체 컴파일·Pi 실모델·MCP 연결 실동작을 통과했다고 기록하지 않는다. 설치 환경 제약은 이전 섹션과 동일하다.

## 2026-12-02 최신 추가: Pi 공식 기능 원본 연결

**검색 및 공식 코드 확인 후 사용자 지시로 반영:**
- `src/pi/package-features.mjs`: 설치한 `@earendil-works/pi-coding-agent@1.7.0` npm 패키지의 `examples/extensions/subagent/index.ts` / `plan-mode/index.ts`를 직접 찾는다. 두 확장의 구현 자체를 복제·개조하지 않는다. npm `package.json.files`에 examples 포함된 것을 원본으로 확인했고, 없을 경우 명시적 오류로 중단한다.
- `src/pi/session-factory.mjs`: Pi의 `DefaultResourceLoader.additionalExtensionPaths`로 공식 Subagent·Plan Mode 예제를 로딩. 기본 읽기 전용 모드에서는 외부 자식 프로세스 및 계획 도구의 권한 우회 위험 때문에 두 확장을 로딩하지 않으며, `DOMINION_ENABLE_ACTIONS=1`이면 사용한다. Code Mode, Tool Search, MCP는 Pi 제공 팩토리를 그대로 사용한다. 읽기 전용에서는 MCP 연결을 자동 활성화하지 않는다.
- `.pi/agents/{scout,planner,worker,reviewer}.md`: 공식 Pi 1.7.0 예제 기반, 하드코딩된 유료 Claude 모델만 제거해 현재 선택한 Pi 모델 계승. `.pi/prompts/{implement,implement-and-review,scout-and-plan}.md`: 공식 예제에서 `agentScope:"project"` 명시. 프로젝트 작업 공간에서 발견되는 구조이며 다른 외부 workspace에서는 해당 폴더의 배치·Trust 설정이 필요하다.
- `src/pi/session-controls.mjs` / API / `frontend/src/components/PiNativeControls.tsx`: Pi 원본 `setThinkingLevel`, `getAvailableThinkingLevels`, `compact`, `reload`, `SessionManager.getTree`, `navigateTree` 호출. 자체 압축/계획 루프·분기 저장소는 도입하지 않음.
- 프론트 `QuickStarts`는 실제 `ResourceLoader.getPrompts()`에서 조회한 템플릿을 우선 표시하고, SDK 확장 명령이 모델 응답 없이 처리될 때 이전 답변을 반복 출력하지 않게 수정.
- 공식 MIT 라이선스·검색 후보·원본 파일별 채택/기각을 [RESEARCH.md](RESEARCH.md)에 기록.

**검증:** GitHub 실제 소스 기반 V8 평가로 공식 npm 예제 경로·원본 파일 누락 실패·Pi 네이티브 호출·읽기 전용 로딩 분기·React 연결 **10/10 확인**. 공식 패키지를 실제 설치하여 실행한 결과가 아니며, npm 1.7.0/Node24·React 전체 빌드·Subagent 별도 Pi CLI 호출·Plan Mode 웹 UI 상호작용·MCP 인증은 여전히 검증 전이다. Plan Mode 예제는 TUI 상호작용에 의존하므로 SDK 웹 UI에서 전체 대화 상호작용이 작동한다고 아직 주장하지 않는다.

## 다음 작업(우선)
1. **실제 빌드**: Node 24에서 `npm install`, `npm run check`, `npm test`, `npm run build` 실행, 실패 수정.
2. **Pi 실동작**: 공식 모델 인증, 세션 저장/다시 열기, SSE, 도구 호출, Code Mode/MCP·Skills 실제 동작 확인. UI 화면 기능과 도구 결과 비교.
3. **제품 확장**: Pi 확장 기반 권한·작업 큐·다중 에이전트, 파일 탐색·미리보기·결과물 검증·세부 모델 설정. Pi에 없는 제품 계층으로만 구현.
4. **평가**: `npm run evaluate -- --allow-effects` 실제 산출물, 토큰, 시간 비교.

## 주의
과거 HANDOFF에는 삭제한 Durable 구현의 기능 설명이 남아 있었다. 현재 소스가 기준이며, 본 문서가 최신이다. 기능 구현만 보고 성공·완성이라고 선언하지 말 것.
