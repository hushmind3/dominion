# DOMINION branch3 — Pi 실행 구조 (2026-12-02)

## 단일 에이전트 루프

**Pi Durable 1.7.0**이 모델 호출·문맥 관리·도구 호출 반복·세션 압축·오류 처리를 수행합니다. 기존 Rust ReActLoop/Kernel은 삭제했습니다.

```text
UI /api/chat · /api/rooms/:id/run · /api/jobs · /api/sdk/runs
        ↓
Rust 작업 상태 / 인증 / 모델 라우팅 / SQLite
        ↓
src/conversation/chat/runtime/pi_chat.rs
      또는 src/host/execution/native_agent.rs
        ↓
src/host/execution/pi_agent.rs
        ↓
pi-bridge/runner.mjs → @earendil-works/pi-durable 1.7.0 (SQLite)
        ↕ JSONL 도구 요청·결과
Rust 도구 권한·사용자 승인·실제 실행·영속 영수증·검증
```

Rust `crates/dominion-agent-runtime`은 허가·액션·영수증·예산·검증 **계약**만 제공합니다. `crates/dominion-agent-sdk`는 호스트 계약과 역사적 실행 기록의 읽기 전용 재생을 제공합니다. 대체 에이전트 루프를 실행하지 않습니다.

## 지속 기능

기존 React/Tauri UI, SQLite 대화와 파일, 기억, Skills, MCP, OAuth, 그룹방, 팀 DAG, 승인형 작업공간 승격, 외부 CLI 읽기 Worker, 실행 재개 검토 기능은 DOMINION 제품 기능으로 유지합니다. Pi는 호스트의 권한 없이 운영체제 도구를 실행하지 않으며 모든 모델 도구 호출은 Rust의 동결 스키마·현재 연결 권한·승인·영속 작업 의도 기록을 거칩니다.

## 설치 및 운영

```sh
npm ci --prefix web
npm install --prefix pi-bridge --ignore-scripts --no-audit --no-fund
npm run build --prefix web
cargo run -- --open
```

Node >=22.19 필요. Tauri 데스크톱 빌드는 별도 Node 인터프리터와 Pi SDK JS 의존성을 리소스로 묶도록 변경했습니다. macOS/Windows 설치 프로그램 실빌드와 서명은 아직 확인하지 않았습니다.

`DOMINION_PI_NODE`, `DOMINION_PI_BRIDGE`로 명시적인 Pi 바이너리/스크립트 경로를 지정할 수 있습니다. API 키는 Rust 호스트 환경에서 자식 프로세스에 전달하며 Pi 모델 설정 JSON에는 변수 참조만 기록합니다.

## 검증 상태

Pi 전환 후 GitHub Actions의 Rust SDK 테스트와 실제 브라우저→Pi→모델→SQLite 통합 테스트를 통과한 커밋이 있습니다. 최신 수정의 모든 제품 회귀 검증은 개별 결과로 확인해야 합니다. 과거의 18% 캐시 적중률이 개선되었다는 실측은 아직 없습니다.

세부 경계는 [Pi 이식 현황](docs/PI-MIGRATION.md), [SDK 사용법](sdk/rust/README.md), [데스크톱](docs/DESKTOP.md)을 참고하십시오.

Pi Coding Agent의 ModelRuntime은 모델 구성·공급자 인증 전용으로 남으며 AgentSession은 실행하지 않는다. 새 SQLite 저장소와 기존 호스트의 영수증 projection은 통합 검증 중이다.
