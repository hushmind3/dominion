# branch3 인수인계 — 2026-12-02

## 사용자가 확정한 구조
**하네스 자체가 공식 Pi Coding Agent 1.7.0**. Node.js는 Pi 실행 환경이고 React 19·TypeScript 7·Vite 8·Tailwind 4는 DOMINION UI다. **Rust 백엔드 복원이나 별도 에이전트 하네스 생성 금지**. 담당 수정은 `branch3` 한정. 이전 지시 불이행으로 초기화된 사건과 책임: [INCIDENT-BRANCH3-RESET-2026-12-02.md](INCIDENT-BRANCH3-RESET-2026-12-02.md).

## 현재 소스 (2026-12-02)
- `src/pi/session-factory.mjs`: 순정 Pi SDK `createAgentSession` / `ModelRuntime` / `SessionManager` / `DefaultResourceLoader` / Code Mode / Tool Search / MCP 사용.
- `src/pi/package-features.mjs`: 설치된 Pi npm 패키지의 **원본** Subagent / Plan Mode / permission-gate / protected-paths 예제를 직접 로딩. 별도 구현 아님. 실행 허용 모드에서만 활성화.
- `.pi/agents/` 4개, `.pi/prompts/` 3개: 공식 예제 기반 작업 프로필·체인 템플릿. 하드코딩된 Claude 모델 제거, Pi에서 사용자가 고른 모델 계승.
- `src/pi/session-store.mjs`: 실제 Pi JSONL 대화의 세션 핸들 보관·이벤트 구독. `src/pi/presentation.mjs`: Pi 이벤트→화면 투영.
- `src/pi/ui-bridge.mjs`: Pi 원본 `ExtensionUIContext`의 확인/선택/입력/편집 요청을 React 대화창에 연결. 1회 응답, 타임아웃 거절, 세션 종료 취소. Pi Plan Mode의 `ctx.ui.select`와 프로젝트 에이전트 신뢰 확인 지원.
- `src/pi/session-controls.mjs`: 공식 Pi 사고 수준/문맥 압축/재로딩/세션 분기 탐색·이동 위임. 자체 알고리즘 없음.
- `src/engine.mjs`, `src/http.mjs`, `src/main.mjs`: Pi→로컬 HTTP/SSE 교환, 모델 변경, 중지, 실제 리소스 표시, 확장 확인창 답변.
- `src/workspace/files.mjs`: 경로·심볼릭 링크 격리, 숨김 비밀 파일 제한, 디렉터리 탐색/텍스트 미리보기.
- `src/workspace/verify.mjs`: Pi 응답 문구가 아닌 진짜 파일 존재/부재/내용/해시/JSON 값 기준 검증. `POST /api/sessions/:id/messages`의 선택적 `checks`로 실패 시 HTTP 422.
- `frontend/src/`: 모듈형 React UI — 세션·대화·실시간 도구 기록·모델 관리·Pi 원본 Ext/Skills/Prompts/Context 조회·원본 사고/압축/트리 설정·확장 승인 선택·파일 탐색/미리보기·실제 결과 수락 조건.

## 실제 실행 검증 근거
**GitHub Actions Node 24, `npm install` / TypeScript 확인 / Node 테스트 / Vite 빌드 통과**. 과거 문서의 '패키지 설치 및 프론트 빌드 미검증' 상태는 오래된 기록이며 현재 사실과 다름.
- [실제 Pi 1.7.0 SDK 구동 CI](https://github.com/hushmind3/dominion/actions/runs/46842178613): 읽기 전용 12/12, 실행 허용 12/12. 공식 Subagent/Plan Mode 로딩, 실제 JSONL 세션, API, React 정적 서버 확인.
- [Pi 네이티브 모델/쓰기/복원 E2E](https://github.com/hushmind3/dominion/actions/runs/46843429886): 실제 Pi 스트리밍 호출→`write` 도구 실행→로컬 파일 독립 확인→모델 재호출→JSONL 세션 재개 통과. **모델은 로컬 테스트용 OpenAI 호환 서버**이므로 비용·외부 키 없음.
- [Pi /plan 및 React UI 선택 E2E](https://github.com/hushmind3/dominion/actions/runs/46844306717): 공식 /plan 명령, 모델 계획 수신, `ctx.ui.select` 웹 인터페이스 요청/응답 확인.
- `test/`: 순수 Pi 호출 경계/권한 UI/파일 접근 보호/실제 파일 수락 조건을 지속적으로 검증.
- [실제 Pi·HTTP 산출물 검증 E2E](https://github.com/hushmind3/dominion/actions/runs/46844548418): Pi 파일 작성→HTTP 200(실제 파일 내용 일치), Pi 완료 문구와 불일치한 파일→HTTP 422(수락 거부) 성공.
- [최신 코드/문서 CI 통과](https://github.com/hushmind3/dominion/actions/runs/46844829280): Node 24, npm 설치, TypeScript/JavaScript 검사, 단위 **15/15**, Vite 빌드, Pi SDK 12+14 검사, 실제 Pi 모델/도구/계획 웹 선택·artifact HTTP E2E 통과.

## 아직 검증/제품화가 필요한 항목
- 사용자가 연결한 **실제** 원격 LLM·Ollama/로컬 모델, 실제 외부 MCP 서버/인증/Skills, 로컬 Pi CLI 하위 에이전트의 **공식 Pi 예제 단일 실행은 로컬 모델 fixture로 성공**(CI `46847505565`). 외부 사용자 데이터·고비용 모델에서 병렬/체인 전 과정은 추가 검증.
- 모델 계정·OAuth 설정 및 제공자 장애/비용 UX, 백그라운드 작업·큐·재시도 시나리오, 복수 창·장시간 운영의 스트레스/복구, React 실제 브라우저 시나리오, Windows/macOS 데스크톱 패키징은 최종 완주하지 못함.
- **일부 Pi 예제(Plan Mode)는 TUI 전용 위젯/컴포넌트도 있으므로** 브라우저 UI 어댑터에서 현재 지원하는 대화상자/상태/텍스트 위젯 외의 화면 전체 동일성은 보장하지 않음.
- 실제 도구 실행 허용은 `DOMINION_ENABLE_ACTIONS=1`에서만. 기본은 읽기 전용. Pi 공식 permission-gate/protected-paths 예제를 활성화하며 임의 스크립트·Skills 신뢰는 사용자가 관리.

## 재개 우선순위
1. 최신 CI의 artifact acceptance E2E 결과 확인 및 실패 시 실제 코드 수정.
2. 현장 모델/로컬 Ollama + Pi Subagent 실제 복수 작업 + 외부 MCP와 승인 UI 사용자 시나리오 통합 검증.
3. React 브라우저 자동 테스트, 작업 큐/중단/복구·사용자 권한 UX, 성능/토큰 비용 실측.
4. GitHub 브랜치 한정 개발 계속. 실제 결과와 문서/커밋을 함께 갱신.

`docs/ARCHITECTURE.md`: 경계·API, `docs/RESEARCH.md`: upstream 검토·라이선스, `docs/WORKLOG.md`: 실행·실패 이력.


### 2026-12-02 18시 이후 추가 완료
- 공식 Subagent 예제의 `getPiInvocation()`이 `process.argv[1]`을 무조건 자식 Pi CLI로 취급하는 기존 문제를 수정. `src/pi/cli-invocation.mjs`에서 현재 설치된 공식 `dist/bundle/cli.js`를 검증하고 쓰기 허용 SDK 프로세스의 child entrypoint로 설정. 하네스·서브에이전트 로직 자체는 Pi 원본 그대로 사용.
- `scripts/pi-subagent-e2e.mjs`: **실제 부모 Pi → 원본 Subagent 확장 → Node 별도 Pi CLI 자식 → 로컬 모델 응답 → 부모 도구 결과 확인** 완료.
- [CI `46847505565`](https://github.com/hushmind3/dominion/actions/runs/46847505565) Node24 검사·17개 테스트·빌드·실제 Pi SDK/Plan/파일 쓰기/자식 실행 모두 통과. 추가 검증은 병렬·체인·MCP·브라우저 사용자 조작·다중 요청 복구.
