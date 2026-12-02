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
