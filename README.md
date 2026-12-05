# DOMINION branch2 — 순정 Codex

기존 DOMINION 자체 백엔드 및 하네스를 제거하고 OpenAI Codex 공식 소스 전체를 `codex/`에 변경 없이 복사했습니다.
프론트는 기존 `web/`을 그대로 유지합니다. 별도의 하네스 또는 GUI를 재구현하지 않습니다.

- 공식 버전: rust-v0.174.0
- 공식 원본: https://github.com/openai/codex/tree/2d42293d1d32079068f1e4ed8aa70fdbf146ec01
- 원본 Git tree: 25c918aec4c07494352446837944b7463692fb71
- 라이선스 및 NOTICE: codex/LICENSE, codex/NOTICE
- 공식 App Server: codex/codex-rs/app-server/

이번 작업은 원본 소스 교체입니다. 기존 web HTTP API와 순정 App Server JSON-RPC는 아직 연결되지 않았습니다.
기존 web 패키지의 Rust 실행·패키징 명령 및 과거 CI는 더 이상 현행 실행 경로가 아닙니다.
Windows에서는 공식 Codex를 설치한 후 별도 CODEX_HOME으로 `codex app-server`를 실행할 수 있습니다.
GUI 연동 및 Windows 빌드·실행은 미검증입니다. 기존 백엔드 소스는 Git 이력에서 조회할 수 있습니다.


## 2026-12-05 공식 App Server 연결
- 기존 web/ 및 codex/ 원본 Git tree를 변경하지 않음. bridge/는 공식 JSON-RPC stdio와 기존 GUI HTTP/SSE를 연결하는 전송 계층만 담당한다. 자체 모델 실행 루프 없음.
- Windows: Node 24.12+ 설치 후 저장소 루트에서 `powershell -ExecutionPolicy Bypass -File .\\start-windows.ps1`. 공식 npm `@openai/codex@0.174.0` 설치, 기존 UI 빌드, 공식 `codex app-server` 실행, localhost:4321 제공. 기존 Codex 설정과 분리된 `.runtime/codex-home` 사용. `.\\codex-windows.ps1 login` 또는 `.\\codex-windows.ps1 --help`로 공식 CLI 실행. 로컬/외부 공급자 설정은 해당 CODEX_HOME의 공식 config.toml 사용. 자동 로그인·키 복사 없음.
- 연결된 범위: 공식 모델 공급자/모델 목록, 스레드 목록·생성·재개·기록·이름·분기·보관, turn/start 및 스트리밍, turn/interrupt, command/file 승인, 실시간 usage, 공식 ChatGPT 로그인. 공급자 변경은 Codex의 스레드 고정 규칙을 따름. 미연결 API는 501을 반환. 그룹 대화, 파일 첨부, 기억·MCP 설정 UI 등 미연결. 일반 대화는 readOnly + never approval, 작업 모드는 workspaceWrite + on-request. GUI 전체 완성 및 실모델 실행은 미검증. Windows CI는 공식 바이너리 initialize와 기존 GUI 빌드를 검사한다.


## 2026-12-05 사용자 확정 — Codex 기준 확장 관리
- 이전 Windows CI 47529515556: 공식 Codex 설치·App Server initialize 성공, GUI typecheck에서 삭제된 SDK 경로 때문에 TS2307 및 연쇄 오류 6건 발생. 기존 SDK는 복원하지 않는다.
- `ExtensionPackagesPanel.tsx`에서 자체 manifest/registry/SDK 의존을 제거하고 `codex/codex-rs/app-server-protocol/schema/typescript/v2/`의 순정 생성 타입을 직접 사용한다. 기존 GUI의 버튼, 패널, 레이아웃 스타일은 재사용한다. `Extensions.tsx`의 플러그인·Skills·MCP 탭을 공식 `plugin/list`, `plugin/install`, `plugin/uninstall`, `skills/list`, `skills/config/write`, `mcpServerStatus/list`, `config/mcpServer/reload`, `mcpServer/oauth/login`으로 연결한다. 오래된 다른 미연결 UI까지 완료했다고 주장하지 않는다.
- 이번 변경은 branch2만 해당. Codex 원본 트리는 변경하지 않았다. web/는 필요한 화면 연결을 위해 최초 복사본과 달라졌다. branch3 UI는 이번에 수정하지 않는다. 빌드 재검증은 새 CI에서 수행하며 실제 플러그인 설치 및 외부 인증은 미검증.
