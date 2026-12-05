# PI-Desktop 기반 오케스트레이션 — branch3

사용자 확정: 기존 한국어 DOMINION GUI 유지, PI-Desktop의 병렬·세션 실행 구현 재사용. 영문 GUI 교체·재번역 및 별도 오케스트레이션 엔진 창작 금지.

## 고정 원본

- [PI-Desktop v0.25.0-beta.2](https://github.com/vastsa/PI-Desktop/tree/c4ab8458c67f22fafe2cae35866bf892c4243585) (LGPL-3.0), Git tree `4a7d5321faa581dff259d6299f84aa9c4597459b`.
- [Session Orchestrator v0.9.0](https://github.com/vastsa/pi-plugin-session-orchestrator/tree/388d7a721d80430b133d568f05b41bd4bae2fd30), Git tree `bb72a0503163c4a5acb8f652ea5a414832e8b095`, 원본 LICENSE 보존.
- 두 소스는 각각 `vendor/pi-desktop`, `vendor/pi-session-orchestrator`에 정확한 Git tree로 반입한다. upstream monorepo의 빌드 의존성 및 라이선스 보존을 위해 원본 전체를 별도 경로에 보관한다. upstream Electron renderer는 DOMINION 화면으로 선택하지 않는다.
- 현재 `web/` 원본은 변경하지 않는다. 기존 Pi 1.7.0 실행 경로 및 사용자의 JSONL 데이터는 통합 성공 전까지 보존한다.

## 실제 구현 경계

- `packages/agent-runtime/src/subagent.ts`: PI-Desktop의 Task/TaskWait/TaskList/TaskStop/TaskSend. 순정 pi-agent-core 1.8.0 기반 병렬 delegate. 자체 tool, provider, context, event, 권한 처리와 결합돼 있다. 해당 파일만 기존 SDK에 복사하지 않는다.
- `packages/agent-host`, `packages/host-runtime`, `crates/host-core`: 실제 세션/작업 상태, 실행, 권한 및 영속화 구현. `apps/pi-host`는 순정 headless 조립 경로다.
- `vendor/pi-session-orchestrator/main.js`의 원본 SessionTask 등록, `runtime.js`, `actions.js`, `state.js`와 Skills 3개. 공식 manifest 기준 기본 worker 동시 실행 8, 설정 1–32. 자연어 위임을 지원한다.
- SessionTask는 Desktop plugin gateway의 `session/collaboration/{spawn,send,list,status,result,cancel}` 기능에 의존한다. 현재 headless resolver는 plugin agent/tools를 지원하지 않는다. 기존 Pi native JSONL adapter 역시 해당 협업 계약을 구현하지 않는다. 따라서 플러그인을 기존 Pi extension으로 복사하거나 가짜 host API를 만들지 않는다.
- 작업 순서: upstream runtime build → 실제 host 경계 연결 → 공식 SessionTask 권한 및 capability 확인 → 기존 한국어 GUI의 세션/이벤트 연동 → 실제 병렬 실행과 결과 회수 검증. 기존 native Pi 예제의 parallel/chain 테스트는 별도이며 SessionTask 검증으로 간주하지 않는다.

## 검증 범위

이 변경은 원본 반입 및 통합 경계를 고정한다. 아직 PI-Desktop runtime으로 기본 실행 경로를 전환하거나 SessionTask가 실제 동작한다고 주장하지 않는다. 새로운 GUI나 오케스트레이션 구현을 추가하지 않는다.

Source import completed. Exact upstream Git trees verified by this workflow. Runtime integration remains pending.
