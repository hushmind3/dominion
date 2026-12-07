# 순정 Pi 및 React 기술 자료 · 2026-12-02

## 사용자 확정 채택
- 에이전트 런타임: **순정 Pi Coding Agent** 1.7.0 (MIT), Node.js SDK.
- 프론트엔드: React 19.3, TypeScript 7, Vite 8, Tailwind CSS 4.
- Rust 실행기 및 자체 Pi Durable 래퍼는 채택하지 않음.

## 확인한 공식 소스 (원문·코드 확인)
- https://github.com/earendil-works/pi/tree/v1.7.0/packages/coding-agent — 실제 Pi Coding Agent 1.7.0.
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/package.json — `@earendil-works/pi-coding-agent` 버전/패키지/Node 요구사항.
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/docs/sdk.md — SDK의 `createAgentSession()`, `SessionManager`, 이벤트, 모델/도구/확장, 관리 방법.
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/core/sdk.ts — 팩토리 옵션/공식 실행 API.
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/core/session-manager.ts — Pi JSONL 세션 고정 경로 재개.
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/sdk/11-sessions.ts — 세션 생성·재개·열기.
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/sdk/14-codemode-mcp.ts — 공식 Code Mode / Tool Search / MCP 확장.
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/sdk/02-custom-model.ts — 모델·인증 선택 API.
- https://pi.dev/changelog/2026/5/7/pi-has-a-new-home — 이전 `@mariozechner`에서 Earendil 소유로 전환됨.

## 현재 웹 프론트 기술 근거 (외부 공개 릴리스)
- https://react.dev/blog/2026/09/09/react-19-3 — React 19.3 공식 릴리스.
- https://www.npmjs.com/package/vite — Vite 8.4.0, 2026-11-26.
- https://www.npmjs.com/package/@tailwindcss/vite — Tailwind Vite 연동 4.3.5.
- https://www.npmjs.com/package/typescript — TypeScript 7.0.2.
- https://www.npmjs.com/package/@vitejs/plugin-react — Vite 공식 React 플러그인 6.3.0.

## 기각 및 이유
- **`@earendil-works/pi-durable` 기반 별도 Harness 구축:** 공식 Pi Coding Agent를 직접 쓰라는 사용자의 결정과 충돌하고 도구/세션/압축/기억 작업을 중복 구현하게 되어 기각. 과거 소스는 Git 기록으로만 보존.
- Rust 재도입 및 이전 JSONL↔SQLite 변환 파이프라인: 사용자의 명시적 지시와 충돌하므로 기각.
- 모델 완료 선언을 검증 점수로 사용: 금지. 별도 평가 스크립트가 실제 파일 검사.

## 검증 수준
SDK **원문 및 구현 확인**, DOMINION **소스 반영** 완료. 실제 npm 설치·Pi 실모델 연결·브라우저 통합 실행 성공은 확인하지 못했으므로 별도 검증 필요. 이 목록은 실행된 성능 벤치마크가 아니다.

## 2026-12-02 · Pi 재사용/확장 경계 추가 검토

원본 코드에서 실제 호출 확인 (2026-12-02):
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/core/resource-loader.ts — `getSkills()`, `getPrompts()`, `getExtensions()`, `getAgentsFiles()`; **코드 확인·채택**, `src/engine.mjs`.
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/core/agent-session.ts — `getAllTools()`, `getActiveToolNames()`, `getSessionStats()`, `setModel()`, `abort()`; **코드 확인·채택**, SDK adapter/UI.
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/core/skills.ts — Skill name/description/filePath와 발견 구조; **코드 확인·채택**, Pi 데이터 직접 출력.
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/core/extensions/types.ts — `LoadExtensionsResult` 및 `ToolExposure`; **코드 확인·채택**, 확장/도구 목록.
- https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/sdk/14-codemode-mcp.ts — SDK에서는 Code Mode/Tool Search/MCP를 factory로 연결해야 함; **코드 확인·채택**.

후보/기각:
- https://www.thoughtworks.com/content/dam/thoughtworks/documents/radar/2026/11/tr_technology_radar_vol_35_en.pdf — Pi의 최소 하네스·확장 철학에 대한 2026년 11월 업계 평가; **자료 발견**, 제품 코드 증거는 공식 GitHub에서 별도 확인.
- 별도 자체 MCP 서버/Skills 파서·모델 이벤트 루프 생성: **기각**, 위 공식 APIs 중복.
- Pi Subagent/Plan Mode example을 이미 내장된 것처럼 표시: **기각**, 외부 확장 또는 예제 설치 여부를 통해 확인해야 함.

버전 기준: 공식 GitHub 태그 `v1.7.0`. MCP 연결 성공 여부는 실구동을 통해 검증할 것. 조사한 사실과 실제 실행 결과는 구분한다.

## 2026-12-02 14시 이후 추가 검색: Pi가 이미 제공하는 기능 전수 활용

검색어: `earendil-works pi coding agent 1.7.0 latest features 2026 extensions skills subagents plan mode rpc sdk`, `site:github.com/earendil-works/pi packages coding-agent examples extensions subagent plan mode`, `site:pi.dev coding agent built-in MCP settings packages`. 공개 검색 결과와 공식 태그 원문을 교차 확인했다. 검색 결과만으로 실행 성공을 주장하지 않는다.

### 원본 코드 확인·채택

| 원문 | 확인 내용 | 적용 |
|---|---|---|
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/package.json | npm 패키지 `1.7.0`; `files`에 `examples` 포함; Node 22.19+; MIT | `src/pi/package-features.mjs`은 **설치된 정확한 Pi 패키지**의 examples 경로를 계산 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/extensions/subagent/index.ts | 원본 Pi 자식 에이전트 실행: single / parallel / chain, 독립 Pi CLI 프로세스, 실시간 사용량·실패·취소 | 예제 파일 **복제 없이 직접 경로 로드**, 쓰기 허용 세션에서만 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/extensions/subagent/agents.ts | 프로젝트·사용자 agent 정의 탐색 / `agentScope` | `.pi/agents/`에서 프로젝트 profile 선택 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/extensions/subagent/agents/worker.md | 공식 worker 프로필, 기본 예제에는 Claude 모델 고정 | 프로젝트 파일로 복사하되 고정 모델만 제거, 현재 사용자가 Pi에서 선택한 모델 계승 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/extensions/subagent/agents/scout.md | 프로젝트 구조 탐색 | 같은 방식으로 복사 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/extensions/subagent/agents/planner.md | 계획 수립 전문 | 같은 방식으로 복사 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/extensions/subagent/agents/reviewer.md | 코드 리뷰 전문 | 같은 방식으로 복사 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/extensions/subagent/prompts/implement.md | Scout→Planner→Worker | `.pi/prompts/implement.md`: 공식 템플릿의 project scope를 명시 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/extensions/subagent/prompts/implement-and-review.md | Worker→Reviewer→Worker | `.pi/prompts/implement-and-review.md` |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/extensions/subagent/prompts/scout-and-plan.md | Scout→Planner | `.pi/prompts/scout-and-plan.md` |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/extensions/plan-mode/index.ts | Pi 공식 계획 모드 예제. 기본 패키지의 **내장 활성 기능이 아니라 예제 확장** | 별도 코드 작성 없이 패키지 예제 직접 로드; 웹 UI 상호작용은 실제 검증 필요 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/extensions/plan-mode/utils.ts | 읽기 전용 명령 분류·Todo 단계 추출/완료 | 공식 Plan Mode 원본 의존 파일을 그대로 사용 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/core/agent-session.ts | Pi 원본 `compact`, `reload`, `setThinkingLevel`, `navigateTree`, `getAvailableThinkingLevels`, `getSessionStats` | `src/pi/session-controls.mjs`에서 원본 메서드만 호출 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/core/session-manager.ts | `getTree`, `getLeafId`, JSONL 분기·복원 | React 원본 세션 트리/이동 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/core/resource-loader.ts | extensions/skills/prompts/context 리소스 원본 조회 | 기존 Pi `resources` 조회 사용 |

### 발견·비교 후 이번 범위에서 미채택

- https://pi.dev/packages/pi-agent-suite?name=pi-coding-agent — 광범위한 외부 에이전트/도구 패키지. **검색 발견**; Pi 공식 내장과 겹치는 자체 기능을 재도입하지 않기 위해 이번에는 미채택. 제품 도구 평가 이후 후보.
- https://pi.dev/packages/pi-ui-extension?name=pi+codi — 외부 터미널 UI 확장. **검색 발견**; React 네이티브 제품 UI와 대상이 달라 미채택.
- https://pi.dev/packages/pi-mcp-extension?name=pi-coding+-agent — 외부 MCP 확장. **검색 발견**; 공식 1.7.0 Code Mode+MCP를 우선 재사용하므로 미채택.
- https://pi.dev/packages?name=pi-coding-agent — 패키지 카탈로그. **검색 발견**; 개별 외부 패키지의 설치·라이선스·호환성을 자동으로 가정하지 않는다.
- https://github.com/earendil-works/pi/issues/7919 — 계획 모드 예제의 Todo 체크 문제 제보. **검색 발견**; UI 단계 완료는 실제 테스트 전까지 보장하지 않는다.
- https://since.dev/packages/npm/%40earendil-works/pi-coding-agent — `1.7.0` 최신 표기 확인(2026-12-02), 비공식 2차 출처. 공식 GitHub 태그를 코드 기준으로 사용.

**검증 단계:** 공식 리비전 소스 확인 → DOMINION 연결 코드 반영 → 원본 경로·네이티브 메서드 연결 모의 객체 10/10 확인. 실제 설치된 Pi 1.7.0 패키지의 확장 로딩·서브에이전트 CLI 실행·React UI 빌드는 아직 테스트되지 않았다. 사용자 선택 모델 계승은 공식 예제 `agent.model ?? dispatchDefaults.model` 경로에서 코드로 확인했고, 하드코딩 모델은 제거했다.

## Pi 공식 예제 재사용 라이선스

`.pi/agents/*.md`와 `.pi/prompts/*.md`는 Earendil Works `v1.7.0` 공식 예제에서 각각 선택 모델/프로젝트 스코프만 조정한 파생본입니다. 원문 소유권·권한 고지를 보존합니다.

```
MIT License

Copyright (c) 2026 Earendil Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## 2026-12-02 추가 확인: 브라우저 대화상자·실제 실행 증거

검색: `earendil-works/pi v1.7.0 SDK ExtensionUIContext bindExtensions mode rpc`, `pi-coding-agent examples/extensions/permission-gate.ts protected-paths.ts`, `ModelRuntime models.json openai-completions provider SDK`. 확인 수준은 공식 파일 **원문/코드**와 GitHub Actions **실행**을 구별한다.

| 소스 | 핵심 확인 | 결정/적용 |
|---|---|---|
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/core/extensions/types.ts | `ExtensionUIContext`에 confirm/select/input/editor, status/widget 정의 | **채택**: `src/pi/ui-bridge.mjs`에서 웹 UI 어댑터 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/core/agent-session.ts | `bindExtensions({mode,uiContext})` 및 `prompt` 확장 명령 실행 | **채택**: 공식 Pi /plan 명령/선택 창 라우팅 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/core/extensions/runner.ts | Pi ExtensionRunner의 UI 래퍼, `setUIContext` | **채택**, 공식 확장에 UI 이벤트 전달 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/extensions/permission-gate.ts | 위험한 bash 명령에 사용자 확인 요청 | **채택**, 원본 npm 예제를 코드 변경 없이 로드 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/extensions/protected-paths.ts | `.env`, `.git/`, `node_modules/`의 일부 쓰기·편집 차단 | **채택**, 원본 npm 예제를 코드 변경 없이 로드 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/extensions/plan-mode/utils.ts | 모델 출력의 `Plan:\n` 후 번호 단계 정규식 | E2E 모델 fixture 텍스트 형식 교정 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/core/model-config.ts | `models.json` Provider의 `baseUrl/api/apiKey/models` 필드 | **채택**: 로컬 OpenAI 호환 fixture 모델 구성 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/sdk/09-api-keys-and-oauth.ts | `ModelRuntime.create({authPath,modelsPath})` 사용 | **채택**: 실제 Pi 추론 실행 확인 |
| https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/config.ts | `PI_CODING_AGENT_DIR`로 Pi 설정 경로 분리 | **채택**: CI에서 사용자 인증 데이터를 사용하지 않음 |

공식 permission-gate/protected-paths는 제한된 **예제 보호 장치**이므로 전체 셸/파일 보안을 보장한다고 평가하지 않는다. Pi ExtensionUIContext 웹 어댑터는 호스트 계층이며 별도 에이전트 추론 엔진이 아니다.

**실행 채택 증거:** GitHub Actions `46842178613`(SDK 부팅), `46843429886`(진짜 Pi 모델/도구/세션), `46844306717`(Pi Plan Mode 웹 선택), `46844548418`(실제 파일 수락 HTTP200/실패 HTTP422). 앞선 실패 `46843283954`(fixture 사용자 메시지 형식 오류), `46843904992`(fixture 계획 개행 오류)도 보존하며 근본 원인 수정 이후 성공한 실행을 따로 기록한다.

## 2026-12-02 · 임베디드 Pi Subagent 실행 버그 역추적

- 검색어: `earendil-works pi-coding-agent v1.7.0 subagent example getPiInvocation process.argv CLI embedded SDK December 2026`, `GitHub earendil-works/pi Subagent extension project agents SDK CLI spawn fix`.
- **공식 원본 코드·채택:** https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/extensions/subagent/index.ts — `getPiInvocation(args)`이 실행 중인 `process.argv[1]`을 자식 프로그램으로 사용. 태그 `v1.7.0` 직접 확인. 원본을 패치하지 않고 Pi CLI path만 호스트에서 정규화. MIT, 기존 라이선스 내용 보존.
- **공식 이슈·근거:** https://github.com/earendil-works/pi/issues/9872 — 2026-09-22 임베디드 호스트에서 동일 재실행 문제 제보. 이슈 상태 종료; v1.7.0 코드에 기존 조건 남음. 적용 위치 `src/pi/cli-invocation.mjs`.
- **후보·미채택:** https://github.com/earendil-works/pi/issues/7808 — 1급 프로세스/에이전트 생성 API 제안. 공개 이슈 수준으로, 검증된 1.7.0 API 대신 사용하지 않음.
- **호환성 검증:** GitHub Actions `46847505565`: 실제 `@earendil-works/pi-coding-agent@1.7.0` 설치, 분리된 `dist/bundle/cli.js` 실행, 부모/자식 각각 모델 이벤트 수신 확인. 로컬 모델 fixture 사용, 유료 API 없음.


## 2026-12-02 · SDK의 MCP·모델 인증·Chromium 자동 검증

- [Pi 공식 MCP 서버 문서](https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/docs/mcp.md): Pi가 stdio/streamable HTTP MCP 서버를 연결·도구를 발견/호출, `mcp.json`은 사용자 및 신뢰 프로젝트에 위치. **채택**, 자체 MCP 프로토콜 제작 대신 Pi factory 사용. 로컬 stdio fixture는 CI 테스트 서버 역할만 수행.
- [Pi 내장 MCP 확장 원본](https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/extensions/mcp/index.ts): 파일 기반 확장 레지스트리 이름이 아니라 inline factory `<inline:...>`, 실제 Pi tool registry에 `mcp__server__tool` 생성. **채택**. `exposure:"direct"`는 모델 호출 가능 여부를 결정하며 `tool_search`/`codemode` 방식도 공식 지원.
- [Pi Models 인증 원본](https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/core/model-runtime.ts): `setRuntimeApiKey`, `removeRuntimeApiKey`, `getAvailable`. **채택**, Node backend에서 Pi 인스턴스가 제공하는 runtime auth만 연결, 별도 credential DB 만들지 않음.
- [Pi 공식 SDK API key 사용 예제](https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/examples/sdk/09-api-keys-and-oauth.ts): 메모리 API key 등록 절차 확인. **채택**, 영구 OAuth/모델 설정은 순정 Pi 설정 경로.
- [Playwright 공식 CI 가이드](https://playwright.dev/docs/ci): 실제 Chromium headless 브라우저에서 E2E. **채택**, `playwright-core` 고정, CI screenshot artifact 수집. 기존 허울뿐인 화면 목 테스트로 완성 판단하지 않음.
- **검증된 실제 결과:** [MCP + Chromium E2E CI 46848625738](https://github.com/hushmind3/dominion/actions/runs/46848625738): Pi MCP stdio client tool call→모델 후속 성공, React Chromium chat/plan/file path 성공. 2026-12-02 검증. 브라우저 모델 키 선택을 추가한 이후 별도 회귀 수행 중.
- **검토 후 미채택:** 외부 MCP 클라이언트를 DOMINION 백엔드에 별도 설치해 관리하는 방법: Pi 자체가 이미 stdio/HTTP 연결·재연결·인증/도구검색을 갖고 있어 중복. 외부 UI 프레임워크 재구현: 현 React E2E 커버리지 우선.


## 2026-12-02 · 공식 Pi 세션 실행 중 Steering/FollowUp

- 원문: https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/core/agent-session.ts . 코드에서 `steer`, `followUp`, `getSteeringMessages`, `getFollowUpMessages`, `clearQueue`, `queue_update` 이벤트 확인. **채택**: 기존 DOMINION의 바쁨 상태 메시지 전송을 별도 스케줄러로 대체하는 대신 native Pi에 위임.
- 동작 차이: Steer는 현재 도구 호출 완료 후 다음 모델 호출에 먼저 삽입, FollowUp은 현재 실행이 완료된 후 후속 모델 턴으로 전달. Slash command는 공식 Pi가 큐에서 제한함. 경계 API는 실행 중에만 큐 투입 허용.
- 모델 비용/실제 실행: Pi가 큐 지시를 처리하면 추가 모델 호출이 발생. UI는 대기 개수를 표시하고 삭제 시 Pi `clearQueue()`를 사용. 임의 메시지 재스케줄링/자체 작업 큐 구현은 **기각**.


## 2026-12-06 Pi Web 원본 및 기억 갱신 검토
- 검색어: `site:github.com agegr pi-web 0.21.0 pi extension memory agent`, `site:sqlite.org isolation BEGIN IMMEDIATE transaction concurrent update SQLite`.
- https://github.com/agegr/pi-web/releases 및 https://github.com/agegr/pi-web : 0.21.0 배포판 및 확장 경계 확인, 현재 버전 유지. https://github.com/agegr/pi-web/blob/main/README.md 는 최신 개발 브랜치 문서이므로 핀된 배포판의 API 계약으로 대체하지 않음. https://github.com/agegr/pi-web/issues/236 , https://github.com/agegr/pi-web/issues/331 , https://github.com/agegr/pi-web/issues/1213 은 별도 신뢰/수명/동시 실행 검토 후보이며 이번 수정에서 미채택. https://www.sqlite.org/isolation.html 및 https://www.sqlite.org/lang_transaction.html : 기억 DB 동시성 검토 참고, 이번 변경에서는 DB 알고리즘을 교체하지 않음.
- 채택: 기존 DOMINION 확장의 설치 경계만 수정. 최초 배포 고정 Git blob 해시 및 관리 파일 manifest로 변경 여부 판단. upstream 소스나 별도 하네스 신규 도입 없음. 라이선스 변경 없음.


## 2026-12-06 — Pi 공개 배포판과 전용 패키지 우선
검색어: GitHub Pi coding agent extension pi-project-memory pi memory automatic extraction dreaming package install Pi 1.8.0; GitHub agegr pi-web 0.21.0 Anbeeld PUI; npm @yandy0725/pi-memory version Pi 1.5.0; pi memory @shanelevs/pi-memory-auto npm version.
- 채택/원본 확인: https://github.com/agegr/pi-web/releases ; https://github.com/agegr/pi-web/tree/0b010e2df52dfedc249a9b573190c46cd7048efb ; https://www.npmjs.com/package/@agegr/pi-web . 0.21.0 MIT, Pi 1.8.0 고정. 공식 package.json/API route 원문 확인. 기존 그대로 실행, 별도 backend 구현 미채택.
- 후보(패키지 설명 확인, 버전/실행 검증 필요): https://github.com/XYenon/pi-project-memory ; https://pi.dev/packages/pi-project-memory ; https://www.pi-memory.com/en/docs/quickstart ; https://pi.dev/packages/pi-memory ; https://github.com/josephkern/pi-memory ; https://github.com/1998x-stack/pi-memory ; https://www.npmjs.com/package/@yandy0725/pi-memory ; https://pi.dev/packages/@yandy0725/pi-memory ; https://github.com/yandy/pi-packages ; https://pi.dev/packages/@shanelevs/pi-memory-auto ; https://www.npmjs.com/package/@shanelevs/pi-memory-auto . 자동 추출/검색/정리 계열 비교. @yandy0725/pi-memory는 Pi >=1.5.0 peer 명시, exact npm release/source 검증 및 실제 설치 전에는 선택 완료로 간주하지 않음. 다른 후보들도 설치하지 않음. 추론 비용·권한·호환성·라이선스 검증 후 upstream package manager로 설치.
- https://github.com/agegr/pi-web/issues/953 ; https://github.com/agegr/pi-web/issues/236 ; https://fossies.org/linux/misc/pi-1.8.0-source.tar.gz/pi-1.8.0/packages/coding-agent/docs/packages.md : Pi 패키지 및 trust 경계 참고. 직접 확인한 /api/plugins route는 공식 DefaultPackageManager 사용. 자체 패키지 관리기 미채택.


## 2026-12-06 — 기억 패키지 구체 비교
검색어: site:github.com pi coding agent pi memory automatic memory Pi extension pi 1.8.0 package; site:pi.dev/packages pi memory automatic dreaming pi coding agent; site:npmjs.com/package/@openlines/openpi-memory 0.3.14.
- 채택: https://github.com/linellazatin/openpi-memory/tree/3e461c03d5f8b8ce6eba7329a8bcc3215d6bb581 (0.3.14, MIT). package.json/README 직접 확인, Pi 1.8.0 호환성 보고, native Pi package manifest, 외부 별도 모델/DB 불필요. npm 검색 색인은 0.3.11이므로 Git 원본 커밋으로 고정. 실제 설치 및 Web 검증은 CI 대상.
- 직접 검토/미채택: https://github.com/XYenon/pi-project-memory/tree/e265512cdc4a367a80c2c8355dfe2f522b66657a (0.1.12 AGPL-3.0-or-later, 자동 추출/선택/Dreaming은 우수하나 native tree-sitter, bash/rg/fd 의존성과 Windows 운영·라이선스 검토 필요).
- 발견 후보(미설치, 라이선스/버전/실행 추가 검토): https://pi.dev/packages/pi-memory-dreaming ; https://pi.dev/packages/pi-active-memory ; https://github.com/josephkern/pi-memory ; https://github.com/tickernelz/pi-memory ; https://pi.dev/packages/pi-memory ; https://github.com/1998x-stack/pi-memory ; https://github.com/tasercake/pi-extensions ; https://pi.dev/packages/pi-sleep-agent ; https://pi.dev/packages/%40amaster.ai/pi-memory ; https://pi.dev/packages/%40shanelevs/pi-memory-auto ; https://github.com/zenspc/pi-extensions ; https://pi.dev/packages/%40yandy0725/pi-memory ; https://github.com/yandy/pi-packages ; https://github.com/netguy204/pi-mem . 중복 기억 인덱스/비용을 막기 위해 다중 기억 확장을 동시에 설치하지 않는다.
- 공식 설치 계약 참고: https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/packages.md ; https://pi.dev/ . 순정 package manager 사용, 하네스 수정 없음.

## 2026-12-06 — 예약 및 실제 Pi Web API
- 검색: Pi coding agent earendil 1.8.0 extension scheduler cron; pi.dev agents-cron; github pi-routines; pi scheduler.
- https://github.com/offbynan/pi-routines/tree/7844025a63016f239eb6d4e0f9b671d8f2d55b74 (MIT, 0.1.1). package.json, README, src/index.ts, cronCreate.ts, loop.ts 직접 확인. 신뢰 프로젝트 세션에서 cron 도구와 /loop, 지속 작업 파일 및 PID 잠금 제공. 원본 pinned 설치 채택. 1.8 실제 로딩 검증은 CI.
- https://github.com/catlain/pi-scheduler (MIT 1.0.2) 메모리 타이머만 제공하므로 미채택. https://github.com/fookhsu/agents-cron (AGPL-3.0 0.18.2) OS cron 요구, https://github.com/ericboehs/pi-scheduler (MIT 0.2.0) 원본 저장소 archived 및 별도 OS timer 필요: 미채택.
- https://github.com/agegr/pi-web/tree/0b010e2df52dfedc249a9b573190c46cd7048efb 의 auth, plugins, subagents, sessions, agent-events, rpc-manager 원문 확인. UI만 연동. /api/agent/:id set_tools는 transient 세션 재생성 가능하므로 무조건 호출하지 않는다.

## 2026-12-07 — 기억 후보 검증 근거
- https://github.com/linellazatin/openpi-memory/blob/3e461c03d5f8b8ce6eba7329a8bcc3215d6bb581/docs/architecture.md : 전체 시스템 프롬프트 교체 방식 명시.
- https://github.com/earendil-works/pi/blob/v1.8.0/packages/coding-agent/docs/extensions.md : forced systemPrompt의 캐시 영향.
- https://github.com/samfoy/pi-memory/actions/runs/43096980485 : 1.7.0 HEAD CI canceled; https://github.com/samfoy/pi-memory/actions/runs/40487211970 : 이전 실패. 원본 README message append가 유망하지만 배포 검증 불충분.
- https://github.com/sting8k/pi-workspace-memory/actions/runs/46817170855 : 최신 소스 CI 성공, 실제 package.json과 index.ts 확인. project memory이므로 범용 개인 기억 대체로 자동 선택하지 않는다.
- https://github.com/agegr/pi-web/blob/0b010e2df52dfedc249a9b573190c46cd7048efb/app/api/models/route.ts 및 app/api/cwd/validate/route.ts, lib/file-access.ts : 모델 목록의 cwd 권한 계약 확인.

## 2026-12-07 추가 원본 조사
검색: Pi coding agent 1.8.0 memory extension cache append only; Pi 1.8 scheduler peerDependencies; Microsoft Playwright MCP 0.0.79.
- https://github.com/sting8k/pi-workspace-memory/tree/de35db758d5902954b66c5963bd2028116e6241d : 실제 index.ts, tools.ts, memoryMdCore.ts 검토. home 설정 직접 접근 및 project-scope. 개인 기억 후보로 기본 채택하지 않음.
- https://github.com/microsoft/playwright-mcp/tree/v0.0.79 및 https://github.com/earendil-works/pi/blob/v1.8.0/packages/coding-agent/docs/mcp.md : 실제 원본 옵션, mcp__server__tool 이름, direct 노출 계약 확인. 정확한 기존 버전 원본을 테스트하며 새 기본 설치 없음.
- 추가 발견(미채택/원본 검증 필요): https://pi.dev/packages/%40amaster.ai/pi-memory ; https://pi.dev/packages/pi-jarvis ; https://pi.dev/packages/thoth-mem ; https://pi.dev/packages/pi-nunc ; https://pi.dev/packages/gentle-engram ; https://pi.dev/packages/%40buyong/pi-codex ; https://github.com/kellykampen/pi-fleet ; https://github.com/eleqtrizit/pi-tasks ; https://github.com/aliou/pi-processes .

## 2026-12-07 원격 다중 파일 적용 조사
- 검색: Node.js fs rename link atomic file operations multiple files transaction limitations documentation; Git apply check atomic entire patch git documentation. https://nodejs.org/api/fs.html (공식 문서 검색), https://git-scm.com/docs/git-apply (공식 문서 검색), https://git-scm.com/docs/git-apply.html , https://git-scm.dev/docs/git-apply . Git apply는 패치 적용 전 검증에 유용하지만 정확한 UTF-8 bytes 및 CRLF 보존, 기존 비Git workspace, 외부 명령 없는 승인 계약을 위해 이번에는 미채택. Node 기존 파일별 primitive 유지. 신규 의존성/외부 소스 복사 없음.

## 2026-12-07 파일 실험 및 자동 승격 조사
- 검색: paired benchmark agent evaluation file task independent oracle canary rollout OpenAI evals 2026 GitHub; Node fs mkdtempSync; NIST McNemar paired binary outcomes. 발견 후보 https://nodejs.org/api/fs.html , https://r2.nodejs.org/dist/latest-v27.x/docs/api/fs.html , https://nodejs.org/download/release/latest-dubnium/docs/api/fs.html , https://nodejs.org/download/nightly/v27.0.0-nightly20261029510d84c330/docs/api/fs.html , https://nodejs.org/download/release/v25.6.0/docs/api/fs.html , https://nodejs.org/download/release/v25.6.0/docs/api/all.html , https://nodejs.org/download/release/v12.16.2/docs/api/fs.html , https://nodejs.org/download/release/v12.17.0/docs/api/fs.html , https://nodejs.org/download/release/v14.24.1/docs/api/fs.html , https://nodejs.org/download/release/v16.30.0/docs/api/fs.html , https://nodejs.org/download/release/v10.21.0/docs/api/fs.html , https://nodejs.org/download/nightly/v27.0.0-nightly202606134383f67279/docs/api/fs.html , https://itl.nist.gov/div898/software/dataplot/refman1/auxillar/mcnemar.htm . Node 고유 임시 폴더 및 기존 paired exact sign test 유지. 후보 https://github.com/AgentEvalHQ/AgentEval/blob/main/samples/AgentEval.Samples/README.md , https://github.com/openai/mle-bench , https://github.com/openai/mle-bench/blob/main/README.md , https://bichengwang.github.io/multi-agents/bench/ , https://github.com/onishimura/awesome-ai-agent-evals , https://github.com/ORAgentBench/ORAgentBench/blob/main/README.md , https://github.com/ORAgentBench/ORAgentBench , https://github.com/SalesforceAIResearch/Beagle/blob/main/README.md (검색 발견 수준, revision/license 미확인, 외부 코드 채택 없음). 독립 oracle 및 원본 Pi 실행 유지. 완전 sandbox benchmark는 별도 구성 필요.

## 2026-12-07 PDF Node 원본 대체 조사
- 검색: pdfjs-dist npm PDF.js Node getDocument getTextContent 2026; unpdf npm Node22. 확인: https://www.npmjs.com/package/unpdf (2.2.3, MIT), https://github.com/unjs/unpdf (getDocumentProxy/텍스트 API), https://www.npmjs.com/package/pdfjs-dist (6.5.438), https://github.com/mozilla/pdf.js/blob/master/examples/node/getinfo.mjs , https://github.com/mozilla/pdf.js/issues/22381 (일부 글꼴 텍스트 누락 사례), https://github.com/johannschopplich/pdfjs-serverless . unpdf 2.2.3 고정 채택, 공식 태그 URL 조회 실패, 소스 revision 및 실제 실행 별도 검증 필요. pdfjs-dist 직접 적용은 Node native canvas/버전 경계 고려로 이번 미채택. 외부 URL 전달 없이 로컬 bytes만 처리. OCR은 범위 밖.

## 2026-12-07 문서 기억 검색 조사
- 실제 검색 확인: https://www.sqlite.org/fts5.html (unicode61/trigram), https://github.com/unjs/unpdf (Node 24+, PDF.js, CJK 매핑), https://www.npmjs.com/package/unpdf (2.2.3). 이번에는 원본 1600/120 chunk를 유지하고 기존 단어/bigram 점수 및 scope DB index를 사용; FTS5 및 임베딩 신규 의존성 미채택. 장기 대용량 corpus의 성능은 미검증. CJK 매핑 외부 네트워크 사용 금지 유지.

## 2026-12-07 upstream 계약 조사
- https://github.com/agegr/pi-web/releases (v0.21.0), https://github.com/ollama/ollama/blob/main/docs/api.md (embed), https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md (reranking). 기존 Pi native session context만 읽고 별도 모델 runtime 없음. 새로운 의존성 없음.

## 2026-12-07 · 순정 Pi/웹 비교 및 27항목 개발용 최신 재확인

검색어: `agegr pi-web 0.21.0 releases rpc sessions`, `pi coding agent 1.8.0 before_agent_start native extensions`, `Pi 2026 independent benchmark contract`.
- https://github.com/agegr/pi-web/releases 및 https://www.npmjs.com/package/@agegr/pi-web — Pi Web 0.21.0 현행 릴리스/세션·모델·브라우저 API 설명. **공식 자료 확인, 기존 고정 버전 유지**. 배포 중 무단 최신 업데이트 금지.
- https://github.com/agegr/pi-web/blob/main/README.md — Pi Web가 자체 세션/모델 설정을 공유하며 Node 22.19+에서 실행되는 원본 구조. **문서 확인, 실행 경로의 Pi 소유권 유지**.
- https://github.com/pi0/pi-mono/blob/main/packages/coding-agent/docs/extensions.md 및 https://fossies.org/linux/misc/pi-1.8.0-source.tar.gz/pi-1.8.0/packages/coding-agent/docs/extensions.md — `before_agent_start` 원본 확장 이벤트. **문서 확인**, 자체 모델 호출이나 시스템 프롬프트 전체 교체는 미채택.
- https://www.thoughtworks.com/content/dam/thoughtworks/documents/radar/2026/11/tr_technology_radar_vol_35_en.pdf — 2026년 11월 Pi SDK/RPC 기반 외부 하네스 확장 사례. **자료 발견/맥락**, 원본 Pi 엔진을 중복 구현할 근거 아님.
- 실모델 유료 API, 물리 네트워크 PC 및 실제 인증 정보는 이 조사에서 연결/검증하지 않음. 외부 스크래핑 문서의 버전·적용 가능성은 실제 GitHub CI 증거와 분리.


## 2026-12-08 Windows 로컬 모델 제품 관리
- 검색: llama.cpp Windows winget package / GGUF server; HF model info blobs and GGUF; Ollama Windows and LM Studio WinGet. 채택: https://github.com/ggml-org/llama.cpp/blob/master/docs/install.md ; https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md ; https://huggingface.co/docs/hub/main/gguf-llamacpp ; https://huggingface.co/docs/huggingface_hub/package_reference/hf_api . WinGet ID 참고 https://winget.tech/app/llama-cpp ; https://github.com/microsoft/winget-pkgs/tree/master/manifests/o/Ollama/Ollama ; https://winget.tech/app/lm-studio . 원문/검색 확인, Windows 실제 설치 미검증. 외부 실행기 배포는 WinGet에 위임, llama.cpp MIT, Ollama MIT, LM Studio 별도 배포 라이선스. 직접 코드 이식 없음.
- 비교 후보 https://github.com/ggml-org/Llama-Windows ; https://huggingface.co/blog/huggingface/llama-windows ; https://github.com/microsoft/WindowsDeveloperConfig : Windows GUI/하드웨어별 패키지 전략 참고, 별도 UI·실행 하네스 추가하지 않고 기존 React 유지. GPU 자동 최적 배포는 미구현.
