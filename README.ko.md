# DOMINION (도미니언)

<p align="center"><img src="src-tauri/icons/icon.png" alt="DOMINION" width="90" /></p>
<p align="center"><strong>내 모델, 내 작업 공간, 로컬 우선 AI 에이전트 실행기.</strong></p>
<p align="center"><strong>한국어</strong> · <a href="README.md">English</a> · <a href="LICENSE">MIT</a> · <a href="PRIVACY.md">개인정보처리방침</a> · <a href="https://github.com/hushmind3/dominion/releases">설치 파일</a> · <a href="https://dominionai.kr">dominionai.kr</a></p>

[![M8ven Score](https://m8ven.ai/badge/mcp/hushmind3-dominion-rust-ve8sm6?v=4687b6e0540eccec6d66a301c2688614)](https://m8ven.ai/mcp/hushmind3-dominion-rust-ve8sm6?s=readme)

DOMINION은 **Rust 실행 엔진 + React/Vite 인터페이스 + Tauri 2 데스크톱 앱**으로
묶인 로컬 우선 AI 에이전트 워크스페이스입니다. **macOS(Apple Silicon)와 Windows**
설치 파일을 같은 코드로 만듭니다. OpenAI·Anthropic 키든 내 PC의 로컬 모델이든
연결해서 쓰고, 모든 도구 실행은 승인 관문과 실행 영수증을 남깁니다. 대화·에이전트·
기억은 내 컴퓨터에 남고, 원하면 **DOMINION Cloud** 계정으로 내 기기끼리 이어집니다.

<p align="center">
  <img src="docs/01-multi-agent-room.webp" alt="다중 에이전트 방" width="48%" />
  <img src="docs/02-chat-workspace.webp" alt="채팅 작업 공간" width="48%" />
</p>

## 주요 기능

### 로컬 우선, 필요할 때는 DOMINION Cloud

- **엔진 하나, 껍데기 둘.** Rust 엔진이 세션·모델 호출·승인·실행·효과 저널을
  맡고, 같은 코드가 macOS **`.dmg`(Apple Silicon)** 와 Windows **`.exe`** 설치
  파일로 나갑니다. 로컬 HTTP/SSE 서버로 헤드리스 실행도 됩니다.
- **구글 로그인, 계정별 동기화.** 시스템 브라우저에서 한 번 로그인하면(루프백
  콜백 + S256 PKCE, 앱이 비밀번호를 받지 않음) 대화·에이전트·기억·어시스턴트
  설정을 내 계정의 Cloudflare D1에 충돌 안전 스냅샷으로 올리고, 다른 기기에서
  같은 계정으로 로그인해 이어받습니다.
- **다른 PC의 모델을 이 PC에서.** 같은 계정에 등록된 기기는 그 PC의 로컬 모델
  (Ollama, LM Studio, llama.cpp, OpenAI 호환 루프백 엔드포인트)을
  `device/<id>/<model>` 선택지로 공개합니다. 고르면 요청이 그 기기로 중계됩니다.
  공개되는 것은 모델 ID·이름·컨텍스트 크기뿐이고, 공급자 API 키는 로컬 금고를
  벗어나지 않습니다. 중계는 그 기기를 등록한 계정에만 응답합니다.
- **모델 선택의 정직함.** OpenAI·Anthropic API, Codex, Cloudflare, 로컬
  엔드포인트가 같은 승인 경로를 씁니다. 엔드포인트별로 선언한 기능 제한(도구 또는
  일반 텍스트)은 대체 모델로 넘어갈 때도 그대로 적용됩니다.
- **일반 채팅과 에이전트 실행을 구분.** 새 1:1 대화는 일반 채팅으로 시작하고,
  입력창에서 에이전트를 고르면 도구 실행·승인·검증이 붙습니다. 일반 채팅도 대화와
  사용량을 같은 Rust 저널에 남기지만, 에이전트 지침·도구 호출·자동 학습은
  끄고 모델에 직접 묻습니다.

### 다중 에이전트 방 (9명 이상)

- **사슬이 아니라 방.** 한 방에 에이전트를 9명, 최대 32명까지 넣습니다.
  참가자마다 페르소나, 공급자·모델, 추론 설정을 따로 가집니다.
- **남는 대화록, 남는 읽기 위치.** 방의 모든 메시지는 SQLite에 단조 증가 순번을
  가진 `RoomEvent`로 커밋됩니다. 참가자별 읽기 커서는 실제로 받은 메시지 ID만
  기록하므로, 늦게 도착한 답변이 새 주인 요청의 근거를 읽었다고 주장할 수 없습니다.
- **모델마다 제한된 문맥.** 각 참가자는 방 전체가 아니라 역할·현재 질문·확정 상태로
  만든 제한된 작업 문맥을 받습니다. 검색된 과거 주인 요청은 같은 예산 안에서 그때
  커밋된 답변과 함께 들어옵니다.
- **협업 작업.** 방 구성원에게 팀 작업을 맡기면 작업이 나뉘어 돌고, 참가자별 사용량
  근거가 같은 기록에 남습니다.

### 문맥과 토큰 관리

- **자동 압축.** 아직 요약되지 않은 대화가 **그 경로 자체 예산의 80%**(모델이
  선언한 컨텍스트에서 출력 예약분과 고정 지시문을 뺀 값)에 닿으면 이전 대화를
  요약합니다. 256K 경로는 그만큼 여유를 유지하고, 작은 창을 보고한 경로만 더
  일찍 압축합니다. 저장된 원문은 지우지 않으며, 보호된 사용자 지시문은 요약에
  들어가지 않습니다.
- **실측 기록, 추정치를 사실로 포장하지 않음.** 호출마다 프롬프트·출력 토큰,
  공급자가 보고한 캐시 읽기·쓰기, 값이 추정치인지 여부를 기록합니다. 보고되지 않은
  캐시 수치는 **0이 아니라 '알 수 없음'**으로 남습니다. 세션 합계에는 보조 호출도
  포함되고, 설정한 캐시 단가로 비용 정산까지 할 수 있습니다.
- **측정한 전송량 절감.** 실제 Rust HTTP/SSE 런타임과 모의 공급자로 재보니 요청
  JSON 본문이 무제한 과거 재전송 기준보다 **10턴 4.9%**, **100턴 83.2%**
  적었습니다. 전송 바이트 수치이며 과금 토큰·가격 인하 주장이 아닙니다.

### 표준 마켓과 확장

- **공식 MCP 레지스트리를 실시간 조회.** MCP 마켓은 공개 레지스트리
  (`registry.modelcontextprotocol.io`)에서 최신 게시 버전을 검색합니다. 서버 이름이
  바뀌거나 새로 올라와도 앱 업데이트 없이 나타납니다.
- **Claude Code / Codex 마켓플레이스.** `owner/repo`, GitHub 트리·raw URL,
  `marketplace.json` URL 중 아무거나 넣으면 `.claude-plugin/marketplace.json`,
  `.agents/plugins/marketplace.json`, `marketplace.json`,
  `.claude-plugin/plugin.json`, `.codex-plugin/plugin.json`, `plugin.json`을 읽고,
  상대 경로·`github`/`git`/`git-subdir`·HTTPS 플러그인 소스를 해석합니다. 설치 전에
  플러그인의 스킬·명령·에이전트·MCP 선언을 보여 주고, 설치하면 묶인 `SKILL.md`를
  전부 스킬로 가져옵니다. 스킬 번들이 없는 항목은 설치했다고 꾸미지 않고 그렇다고
  말합니다.
- **AI 트렌드 피드.** 설정 → 연결의 **AI 트렌드** 탭이
  [dominionai.kr/ai-trends.html](https://dominionai.kr/ai-trends.html)
  (`/data/ai-trends.json`) 피드를 10분 캐시로 중계합니다. 원본이 느리면 탭을 비우는
  대신 이전 사본을 오래된 표시와 함께 보여 줍니다.
- **승인 관문이 붙은 네이티브 도구.** 파일 읽기·쓰기, 셸, 브라우저 제어, HTTP
  페치, 그리고 **API 키가 필요 없는** 웹 검색(DuckDuckGo HTML/Lite + Bing RSS
  대체)이 MCP 도구와 같은 권한·스키마·예산·취소·효과 저널 경로를 지납니다.
- **코어를 뜯지 않는 확장.** MCP 서버·장기기억·스킬·메신저 채널은 백엔드 확장
  호스트로 붙고, 도구 허용 여부는 실행 시점에 다시 확인합니다. 기억 기능을 꺼도
  대화 원문은 지워지지 않고, 채널을 꺼도 일반 채팅은 그대로 됩니다.

## 설치

[GitHub Releases](https://github.com/hushmind3/dominion/releases)에
**Apple Silicon용 DMG**와 **Windows x64 NSIS EXE**를 올립니다. 코드 서명이 없는
빌드이므로, 신뢰하는 빌드만 운영체제의 보안 확인 절차를 거쳐 설치하십시오.

설치 파일과 체크섬은 **같은 태그의 소스 커밋**에서 나오고, macOS·Windows 네이티브
작업이 모두 통과한 뒤에만 배포됩니다. 프런트 타입 검사가 통과했다고 데스크톱 빌드가
된 것은 아닙니다.

## 개발

**Rust stable, Node.js 24.12 이상, npm**과 운영체제별
[Tauri 2 사전 준비](https://v2.tauri.app/start/prerequisites/)(Windows는 MSVC 빌드
도구·WebView2, macOS는 Xcode 도구)가 필요합니다.

```bash
git clone https://github.com/hushmind3/dominion.git
cd dominion
npm ci --prefix web
npm run typecheck --prefix web
npm run build --prefix web
cargo test --locked --workspace
```

개발 서버는 터미널 두 개에서 실행합니다.

```bash
npm run dev:server --prefix web
npm run dev --prefix web
```

지원 운영체제에서 데스크톱 패키징:

```bash
node scripts/check-release-contract.mjs
node scripts/build-desktop.mjs
```

먼저 [코어/알고리즘 분리 계약](docs/CORE-ALGORITHM-BOUNDARY-2026.md)을 읽으십시오.
코어는 실행 인터페이스만 노출하고, 계획·도구 선택·작업 분해 정책은 교체 가능한
부가기능에 둡니다.

문서: [시작 안내](docs/GETTING-STARTED.md), [데스크톱](docs/DESKTOP.md),
[엔진 구조](ENGINE.md), [하네스](docs/HARNESS.md),
[확장 호스트](docs/EXTENSION-HOST-2026-11-20.md),
[계정 연결](docs/ACCOUNT-CONNECTIONS.md),
[TypeScript SDK](packages/sdk-typescript/README.md),
[내장 Rust SDK](crates/dominion-agent-sdk/README.md).

### 코드 구조

| 계층 | 실제 코드 |
| --- | --- |
| 실행 커널·효과 영수증 | [dominion-core 계약](crates/dominion-core/src/runtime_port.rs), [저널](crates/dominion-core/src/journal.rs) |
| 에이전트 실행 루프·오케스트레이션 | [dominion-algorithms](crates/dominion-algorithms/src/engine.rs), [채팅 실행 회귀 테스트](src/engine/chat/tests.rs) |
| 코어/알고리즘 인터페이스 | [TurnStrategyPort](crates/dominion-core/src/strategy.rs), [호스트 조립](src/addons/runtime_hooks.rs), [교체형 알고리즘](src/addons/strategies/turn_policy.rs) |
| 실행·도구 승인 | [채팅 실행기](src/engine/chat/runtime.rs), [도구 게이트웨이](src/engine/chat/runtime/tool_dispatch.rs) |
| 개인 대화 문맥 | [Context Engine](src/engine/chat/context_engine.rs), [문맥 연속성](src/engine/chat/continuity.rs) |
| 압축·토큰 예산 | [압축](src/addons/knowledge/compact.rs), [문맥 예산](src/engine/chat/provider/context_budget.rs) |
| 방·기억·연속성 | [그룹 방](src/addons/integrations/rooms.rs), [문맥 구성](src/addons/integrations/chat_room_context.rs), [연속성](src/engine/chat/continuity.rs) |
| RoomEvent·참가자 읽기 커서 | [RoomEvent 저널](src/db/room_events.rs), [참가자 커서](src/db/room_cursor.rs), [방 재생 API](src/api/rooms/mod.rs) |
| DOMINION Cloud 로그인·동기화·기기 중계 | [구글 로그인](src/api/cloud_auth.rs), [계정 링크](src/api/cloud_link.rs), [게이트웨이](cloud/README.md) |
| 표준 마켓·AI 트렌드 | [마켓 API](src/api/market.rs), [마켓 화면](web/src/pages/extensions/StandardMarket.tsx), [MCP 레지스트리](src/api/extensions.rs) |
| 엔드포인트·모델 기능 제한 | [기능 계약](src/addons/integrations/model_capabilities.rs), [게이트웨이](src/addons/integrations/gateway.rs) |
| 파일·셸·브라우저·웹 도구 | [도구 스키마](src/engine/tools.rs), [웹 구현](src/addons/integrations/native_web.rs) |
| HTTP·영속 저장 | [API 라우터](src/api/mod.rs), [SQLite](src/db.rs) |
| 화면 | [React 앱](web/src/App.tsx), [메뉴](web/src/components/WorkspaceShell.tsx) |
| 설치 프로그램 | [Tauri 설정](src-tauri/tauri.conf.json), [빌드 스크립트](scripts/build-desktop.mjs) |
| TypeScript SDK | [클라이언트](packages/sdk-typescript/src/index.ts) |

### 요청 한 번이 지나는 길

주인 요청 하나가 Rust API에 들어와 범위가 정해진 작업으로 컴파일되고, 공급자 선택과
제한된 모델·도구 루프를 지나 결과·승인·도구 영수증·검증 상태가 SQLite에 남습니다.
선택적인 `clientTurnId` UUID는 논리적 사용자 발화 하나를 가리키며, 저장된 턴에 같은
키로 다시 보내면 거부하므로 SSE 응답이 끊겨도 도구 작업이 중복되지 않습니다.

에이전트 모드에서는 **모델이 성공했다고 답한 것만으로 완료를 판정하지 않습니다.**
일반 채팅은 외부 작업을 실행하지 않고 결과를 검증 완료로 표시하지 않습니다. 파일을
바꾸는 도구와 검색 후 발견된 MCP 도구는 같은 권한·스키마·취소·효과 저널 관문을
지납니다.

### 문맥 선택 세부

일반 1:1 채팅은 별도 Context Engine을 씁니다. SQLite는 원문과 근거를 그대로
보관하고, 모델이 보는 기록·검색 결과·도구 계약만 골라 담습니다.

- **고정 접두사:** 바뀌지 않은 문맥 스냅샷은 대화록 앞에 한 번만 놓고, 내용 수정이나
  철회가 있으면 명시적으로 다시 세웁니다. Codex WebSocket의
  `previous_response_id`는 호환되는 사슬일 때만 재사용합니다.
- **짧은 인사:** 분명한 인사에는 이전 코딩 작업·MCP 서버 전체 목록·무관한 스킬
  정보를 붙이지 않고, 날짜 정보도 날짜가 필요한 질문에만 넣습니다.
- **용량 인식 입력:** 기록 상한은 모델 컨텍스트, 출력 예약분, 고정 지시문, 선택된
  검색 결과, 도구 스키마 비용을 반영하고, 1:1 채팅은 별도로 이전 기록 32KB·작업
  문맥 12,000토큰 상한을 둡니다. 최신 사용자 입력은 커도 잘리지 않습니다.

### 네이티브 실행 계약

Codex WebSocket 사슬은 도구 목록·추론 설정 등 공급자 요청 계약이 바뀌면
`previous_response_id`를 버려서 낡은 정책이나 페르소나가 다음 턴으로 새지 않게
합니다. 실제 파일·도구 작업이 완료 조건을 스스로 충족했다면 모델을 한 번 더 부르지
않고 검증된 답을 저장합니다. `parallel`로 표시된 프로그램 노드는 독립적인 읽기 전용
호출만 동시에 실행하고, 셸 명령·변경·의존 분기는 순차 실행하며 그 실행 모드를
체크포인트에 처음부터 기록합니다. GitHub CI가 이 경로들을 실제 API와 Rust 엔진으로
검사합니다.

방은 모든 과거 메시지를 디스크에 두되 모델마다 제한된 작업 문맥만 보냅니다. 공급자가
지원하면 캐시 라우팅과 캐시 힌트로 접두사 재사용을 돕지만, 독립된 모델 요청 여러 개가
하나의 지속적 사고 과정이 되지는 않습니다. 캐시 적중 토큰은 공급자가 실제로 준 경우에만
기록합니다.

## 검증·배포

- [개발 Rust 회귀](.github/workflows/ci.yml): `branch1` 푸시에서 Rust 테스트와
  프런트 계약·빌드 검사
- [Windows·Mac 클린 소스 실행](.github/workflows/source-install.yml): 두 운영체제에서
  새 체크아웃 빌드·테스트
- [네이티브 릴리즈](.github/workflows/release.yml): macOS ARM64·Windows x64
  테스트·빌드 매트릭스, 필수 작업 성공 시에만 배포
- [구조 검사](scripts/check-runtime-architecture.mjs),
  [버전·사이드카 검사](scripts/check-release-contract.mjs)

## 문의

- 웹사이트·AI 트렌드: <https://dominionai.kr>
- 질문·버그·사업 문의: <support@dominionai.kr>
- 릴리스·변경 내역: <https://github.com/hushmind3/dominion/releases>

[기본 브랜치](https://github.com/hushmind3/dominion/tree/branch1)가 정식 개발
기준입니다.

**라이선스:** MIT.

**개인정보:** 웹사이트와 앱이 개인정보를 어떻게 다루고 무엇이 내 컴퓨터를 벗어나지
않는지는 [개인정보처리방침](PRIVACY.md)에 있습니다. 한국어 정본은
[dominionai.kr/privacy.html](https://dominionai.kr/privacy.html)입니다.
