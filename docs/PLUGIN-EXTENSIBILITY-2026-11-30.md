# branch3 — 독립형 확장·플러그인·모델 실행 UI 아키텍처

2026-11-30. 구현 기준: `branch3`. 이 문서는 브랜치 4 코드를 병합한 게 아니라, 검토 후 선택적으로 branch3에 이식·연결한 기능과 역할을 기록한다.

## 공통 계약 / 화면 어댑터
- `web/src/pages/extensions/catalog/types.ts`: 카드의 통합 표시 계약. `sourceAdapters.ts`: OpenClaw 플러그인, MCP, SDK 앱, 채널, 패키지 및 네이티브 기능을 서로 독립적으로 정규화.
- `catalog/installAdapters.ts`: MCP 등록 + 실제 도구 검색, OpenClaw 설치 영수증, 네이티브 서비스 동선을 연결. 패키지 고유 설치 UI는 아래 독립 스토어에서 담당한다.
- `catalog/PluginSurfaces.tsx`: 연결 종류별 설정 UI 레지스트리. `PluginCatalog.tsx`: 선택/필터/다이얼로그 컨트롤러. 카드·상세·관리·진행 UI는 독립 파일.
- `sdk-apps/`: 인증키, 실행 기록/승인, 제한형 테스트 호출, 실행파일 프로세스, 검토를 거친 작업요청이 별개 모듈. 외부 SDK 앱의 `schemaVersion` 계약과 패키지 `sdkVersion` 계약은 별개다.

## branch4에서 옮긴 실체 있는 패키지 확장 런타임
- `crates/dominion-extensions/src/package_protocol.rs`: `dominion.extension.v1` 버전드 매니페스트 및 도구/아티팩트 검증.
- `package_manager.rs`와 `github_catalog.rs`: 공개 패키지 검색, HTTPS 검증, SHA-256 아티팩트 일치 확인, 파일 기반 설치 및 실행 형식.
- `src/extension_manager.rs`: 패키지별 수정·실행 락, 설치·활성화·버전 관리, 실제 도구 수행.
- `src/api/extension_packages.rs` + `src/api/routes/integrations/extension_packages.rs`: 레지스트리·카탈로그·설치·로컬 가져오기·상태·활성화·버전 API. 기존 통합 라우트 컴포저에 새 어댑터로 연결함.
- `src/integrations/registry.rs`: 패키지 도구를 기존 외부 도구 인터페이스에 연결. 매니페스트의 도구 이름/JSON 스키마/리비전을 고정하고 실행 전 승인을 요구하며, 전역 확장 정책으로 차단 가능.
- `web/src/pages/extensions/packages/`: 타입 계약, 비동기 라이프사이클 훅, 레지스트리 관리 다이얼로그, 리비전별 설치/승인 다이얼로그. `ExtensionPackagesPanel.tsx`은 이들을 조합한다. Connected Services의 확장 패키지 탭과 통합 카탈로그의 설치 패키지 카드에서 진입 가능.

실행 안전 경계는 매니페스트 리비전·도구 승인·아티팩트 해시 검사·호스트 실행 규칙이다. **제3자 코드에 대해 OS 수준 샌드박스, 서명된 배포자 신원 검증 또는 임의 Claude 전용 플러그인 형식 자동 변환까지 구현했다고 주장하지 않는다.** 패키지 프로토콜을 준수하는 확장만 해당 경로를 사용한다.

## 역할별 분할 (기존 기능 유지)
- Rust 제공자 API: `src/api/providers/{local_identity,catalog,cli_accounts,provider_management}.rs`.
- 모델 HTTP: `src/conversation/chat/provider/{routing,context_budget,openai_http,wire_formats,codex_http,anthropic_http}.rs`.
- 로컬 모델: `src/features/providers/models/{inventory,runtime_setup,local_files,runtime_lifecycle,hf_catalog,downloads}.rs`.
- 장기 기억: `src/features/cognition/memory/{scope,normalization,retrieval,maintenance,repair,context,grounding,write}.rs`.
- 저장소: `src/storage/sqlite/{schema,indexed_views,records,transactions,messages,leases,events,usage,secrets}.rs`.
- 웹 대화: `web/src/pages/chat/{contracts,useChatPageController,ChatPageView}`; 그룹 대화: `web/src/pages/rooms/`; 로컬 모델 탐색: `web/src/components/model-explorer/`.
- API 라우트 구성: SDK, 기본 서비스, OpenClaw, 관리형 플러그인, 통신 연결, 확장 패키지 6개 모듈.

각 서비스의 권한 및 검증은 Rust 실행 경계에 보존하고, 화면은 제어·표시·설치를 별도 경로로 관리한다. React 모듈 분리는 로딩/인증/도구 승인을 생략하는 지름길이 아니다.

## 회귀 검증
`web/tests/api-route-contract.test.mjs`, `web/tests/plugin-source-adapters.test.mjs`, `web/tests/runtime-ux-contract.test.mjs`, `scripts/check-runtime-architecture.mjs`, GitHub Actions의 TypeScript/Vite, SDK, Rust, Chromium 런타임 검사로 확인한다. 정적 소스 검사나 에뮬레이터 테스트 결과를 실제 외부 계정/회선과의 E2E로 혼동하지 않는다.

## Claude Code 호환 스킬 이식 (2026-11-30)
- `src/integrations/skills/catalog/claude.rs`는 로컬 작업공간의 `.claude/skills/`, 개인 `~/.claude/skills/`, 설치된 `~/.claude/plugins/cache/`, 마켓플레이스 체크아웃을 별도 읽기 전용 카탈로그 출처로 추가한다.
- GitHub에 있는 Claude Code 플러그인 저장소도 기존 `/api/skills/import-repo`에서 `SKILL.md`를 찾아 가져올 수 있다. 사용자 승인 후 해당 스킬 파일을 **비활성 draft**로만 등록한다. Claude의 hooks, commands, subagents, MCP 설정은 호스트에서 자동 실행되지 않는다.
- 같은 이름의 2개 스킬은 독립 디렉터리로 설치되고, 같은 출처를 반복 가져올 때 이전 레코드 ID를 보존한다. 임시 스테이지를 통해 파일 제한 실패로 기존 스킬이 부분 덮어써지는 문제를 막는다.
- `tests/e2e/package_extensions.rs`는 실제 DOMINION HTTP 서버의 패키지 업로드·활성화 승인·버전 고정·전역 중지 정책·삭제 경로를 테스트한다. 실제 외부 Claude 플러그인의 실행이나 Claude CLI 계정 인증을 대신하는 검사는 아니다.
