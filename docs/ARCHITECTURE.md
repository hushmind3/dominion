# branch3 현재 아키텍처 · 순정 Pi

```
React 19 + TypeScript + Vite 8 + Tailwind 4
           │ local HTTP / SSE
           ▼
DOMINION transport (src/http.mjs, src/engine.mjs)
           │ Official SDK API ONLY
           ▼
@earendil-works/pi-coding-agent 1.7.0
  ├─ createAgentSession / ModelRuntime
  ├─ SessionManager (official Pi JSONL)
  ├─ official tools: read / bash / edit / write / ls / find / grep
  ├─ official resource loader: Skills / instructions / extension discovery
  └─ official extensions: Code Mode / Tool Search / MCP
```

## 경계
- `src/engine.mjs`는 세션 이름→공식 `AgentSession` 객체, UI 이벤트 구독, 모델 전환 및 중단을 연결하는 **얇은 전송 어댑터**다. 에이전트의 도구 실행, 계획, 재시도, 문맥 압축, 기억, 스케줄러는 별도로 구현하지 않는다.
- 영속 기록: `.data/pi-sessions/<id>.jsonl`. Pi `SessionManager.open`으로 직접 연다.
- 로컬 API: `GET /api/health`, `GET /api/sessions`, `GET /api/models`, `GET|POST /api/sessions/:id/messages`, `GET|POST /api/sessions/:id/model`, `POST /api/sessions/:id/abort`, `GET /api/sessions/:id/events`.
- 이벤트: 공식 Pi SDK `session.subscribe`를 SSE로 전달. 텍스트 델타, 도구 시작/종료, 에이전트 종료. 별도 LLM 완료 루프는 없다.
- 보안: 서버 로컬 루프백 바인딩, Host/Origin 검사, 세션 이름 화이트리스트. 기본 도구 read-only, 전체 도구는 환경변수로 명시적 선택.
- 개발: Vite :5173 → API :4322. 배포 빌드 결과 `frontend/dist`를 Node에서 제공.
- Rust 프로세스, Tauri 의존, 자체 메모리/승인/툴 런타임은 없다.

## 검증 범위
SDK 원본 문서·코드 API 확인, Node 구문 및 최소 설정 테스트만 확인. 실빌드/통합실행은 미검증. 조작한 README나 자체 테스트를 공식 Pi 통합 통과로 취급하지 않는다.
