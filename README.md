# DOMINION · Pi Native Workspace

**에이전트 실행기는 공식 `@earendil-works/pi-coding-agent@1.7.0`입니다.**
기존 Rust/자체 Durable 하네스/중복 기억 DB를 제거하고 순정 Pi SDK를 직접 연결합니다.

## 실행

Node.js 22.19 이상, Pi 모델 인증 설정이 필요합니다. 기존 `~/.pi/agent` 설정을 그대로 사용합니다.

```sh
npm install
npm run dev:server
# 별도 터미널에서
npm run dev:ui
```

개발 UI: http://127.0.0.1:5173 / API: http://127.0.0.1:4322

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
