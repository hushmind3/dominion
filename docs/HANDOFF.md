# branch2 인수인계 — 2026-12-05

사용자 확정: 자체 백엔드 전부 제거, 공식 Codex 원본 전체 복사, 기존 branch2 GUI 유지. 하네스와 GUI를 임의 재구현하지 않는다.
원본: openai/codex rust-v0.174.0, commit 2d42293d1d32079068f1e4ed8aa70fdbf146ec01.
codex/ 전체는 공식 원본 Git tree 25c918aec4c07494352446837944b7463692fb71과 일치해야 한다.
web/는 기존 Git tree c72497fd5c1f3680a3599ce84317c810cb6d5a8f 그대로 유지한다.
과거 백엔드 소스, SDK, 클라우드, 자체 엔진 및 해당 Tauri 런처/빌드 스크립트를 제거한다. 사용자 실행 데이터는 삭제하지 않는다.
기존 ENGINE.md 및 과거 docs는 역사 기록이며 현재 구조로 해석하지 않는다.
다음 경계: 공식 App Server 프로토콜에 기존 GUI를 연결하는 일. 임의 하네스 구현 금지.
확인 상태: 원본 Git tree 일치와 기존 GUI tree 일치를 커밋 전에 검사한다. 실제 실행/Windows 빌드/GUI 연결은 검증하지 않았다.


## 2026-12-05 공식 App Server 연결
- 기존 web/ 및 codex/ 원본 Git tree를 변경하지 않음. bridge/는 공식 JSON-RPC stdio와 기존 GUI HTTP/SSE를 연결하는 전송 계층만 담당한다. 자체 모델 실행 루프 없음.
- Windows: Node 24.12+ 설치 후 저장소 루트에서 `powershell -ExecutionPolicy Bypass -File .\\start-windows.ps1`. 공식 npm `@openai/codex@0.174.0` 설치, 기존 UI 빌드, 공식 `codex app-server` 실행, localhost:4321 제공. 기존 Codex 설정과 분리된 `.runtime/codex-home` 사용. `.\\codex-windows.ps1 login` 또는 `.\\codex-windows.ps1 --help`로 공식 CLI 실행. 로컬/외부 공급자 설정은 해당 CODEX_HOME의 공식 config.toml 사용. 자동 로그인·키 복사 없음.
- 연결된 범위: 공식 모델 공급자/모델 목록, 스레드 목록·생성·재개·기록·이름·분기·보관, turn/start 및 스트리밍, turn/interrupt, command/file 승인, 실시간 usage, 공식 ChatGPT 로그인. 공급자 변경은 Codex의 스레드 고정 규칙을 따름. 미연결 API는 501을 반환. 그룹 대화, 파일 첨부, 기억·MCP 설정 UI 등 미연결. 일반 대화는 readOnly + never approval, 작업 모드는 workspaceWrite + on-request. GUI 전체 완성 및 실모델 실행은 미검증. Windows CI는 공식 바이너리 initialize와 기존 GUI 빌드를 검사한다.


## 2026-12-05 사용자 확정 — Codex 기준 확장 관리
- 이전 Windows CI 47529515556: 공식 Codex 설치·App Server initialize 성공, GUI typecheck에서 삭제된 SDK 경로 때문에 TS2307 및 연쇄 오류 6건 발생. 기존 SDK는 복원하지 않는다.
- `ExtensionPackagesPanel.tsx`에서 자체 manifest/registry/SDK 의존을 제거하고 `codex/codex-rs/app-server-protocol/schema/typescript/v2/`의 순정 생성 타입을 직접 사용한다. 기존 GUI의 버튼, 패널, 레이아웃 스타일은 재사용한다. `Extensions.tsx`의 플러그인·Skills·MCP 탭을 공식 `plugin/list`, `plugin/install`, `plugin/uninstall`, `skills/list`, `skills/config/write`, `mcpServerStatus/list`, `config/mcpServer/reload`, `mcpServer/oauth/login`으로 연결한다. 오래된 다른 미연결 UI까지 완료했다고 주장하지 않는다.
- 이번 변경은 branch2만 해당. Codex 원본 트리는 변경하지 않았다. web/는 필요한 화면 연결을 위해 최초 복사본과 달라졌다. branch3 UI는 이번에 수정하지 않는다. 빌드 재검증은 새 CI에서 수행하며 실제 플러그인 설치 및 외부 인증은 미검증.


## 2026-12-06 공식 Codex 사용량 연결
- 조사: 2026-12-06 검색어 `site:github.com/openai/codex app-server thread turn steer user input image localImage protocol`, `site:developers.openai.com/codex/app-server turn start input image thread token usage`. 공식 App Server 설명 https://github.com/openai/codex/blob/main/codex-rs/app-server/README.md 및 https://developers.openai.com/blog/codex-as-a-platform 참고. 다른 SDK·하네스는 도입하지 않음. 실제 계약은 vendored rust-v0.174.0의 ThreadTokenUsageUpdatedNotification / ThreadTokenUsage / TokenUsageBreakdown 생성 타입에서 확인함. 원본 라이선스와 트리 유지.
- 이전 HEAD e6957fd: Windows 공식 Codex handshake CI 47530482508 성공. 기존 Rust 개발 CI 47530482532 실패; frontend-typecheck 로그에서 삭제된 자체 Rust 파일 참조 ENOENT 확인. 기존 검증을 임의 삭제하거나 완화하지 않음.
- bridge/http.mjs: 기존 usage 응답에 공식 스레드 사용량 객체 전체 전달. Chat.tsx: 기존 토큰 팝오버에 누적/최근 캐시 적중률, 입력·출력·추론·캐시 쓰기·컨텍스트 한도 표시. 보고값이 없는 재시작/과거 대화는 미확인으로 표시. ConversationParts.tsx: 미확인 합계는 —로 표시. 기존 GUI 디자인 및 공식 codex/ 원본 미수정. 메모리의 실시간 보고만 연결했으며 재시작 후 영속 사용량 복구는 미구현.
- bridge/usage.test.mjs: 공식 알림 구조의 테스트 fixture로 HTTP 전달, 세션 격리, 미보고 503, 0 캐시 보존을 검증하도록 추가. Windows workflow에 실행 연결. 이 커밋 작성 시 실제 Node/Windows/실모델 실행 검증은 아직 수행하지 않았음. 다음: 결과 확인 후 공식 파일 첨부/승인 등 미연결 경로 연결 및 구형 테스트 계약 재정립.


## 2026-12-06 사용자 재확정 — GUI 호출 전환
- 사용자 지시: 기존 GUI에서 예전 엔진 호출을 떼고 전부 Codex에 맞춘다. GUI 디자인 및 codex/ 원본 보존. 최신 HEAD 5d20795 기준 Windows 공식 CI 47648552280 성공, 구형 개발 CI 47648552328 실패(삭제된 Rust 파일, 기존 API/SDK 및 그룹 UI 계약). 실패 테스트는 삭제하거나 우회하지 않음.
- 채팅 슬래시 명령 /tools와 /mcp list/search를 공식 mcpServerStatus/list 및 plugin/list 결과로 전환. /tools는 MCP 카탈로그만 표시하며 내장 도구를 추정하지 않음. /compact는 공식 thread/compact/start에 위임하고 접수와 완료를 구분. /clear는 이전 대화 삭제 대신 새 스레드 시작(기록 보존)으로 변경. 공식 타입과 계약은 vendored rust-v0.174.0의 ThreadCompactStartParams/Response, ListMcpServerStatusResponse, McpServerStatus, PluginListResponse, PluginSummary 및 app-server README에서 확인. 외부 구현 추가 없음.
- 검증: bridge/compact.test.mjs에서 resume/compact 공식 RPC 전달 및 202 접수 확인 fixture 추가, Windows CI 연결. 현재 커밋 작성 시 실행 미확인. 기존 레거시 호출이 남은 Chat 파일 첨부/자체 학습/로컬 모델 런타임, Rooms, Memory, Agents, Operations, Models, OwnerProfile, Home 등은 전체 전환 미완료. 다음 세션에서 이 경로들을 공식 API와 실제 동작으로 교체. 공식 지원 범위 밖 기능을 허위 구현하지 않는다.
