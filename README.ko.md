# DOMINION

**Rust와 Tauri로 만든 로컬 우선 AI 데스크톱 워크스페이스입니다.**  
코딩 잡동사니에 끌려가지 않고 자연스럽게 대화하고, 9개 이상의 모델로 다중 페르소나 방을 돌리거나, 명시적 승인 관문 뒤에서 실제 파일·셸 작업을 맡기세요—내 클라우드 API 키나 로컬 모델을 쓰면 됩니다.

[웹사이트](https://dominionai.kr) · [릴리스](https://github.com/hushmind3/dominion/releases) · [English README](./README.md)

<p align="center"><img src="docs/images/dominion-architecture.png" alt="DOMINION 아키텍처 — 내 AI, 내 선택" width="760" /></p>

<p align="center">
  <img src="docs/01-multi-agent-room.webp" alt="다중 에이전트 방" width="48%" />
  <img src="docs/02-chat-workspace.webp" alt="채팅 작업 공간" width="48%" />
</p>

---

## 왜 DOMINION인가?

대부분의 AI 인터페이스는 얕은 웹 채팅 탭과 지나치게 공격적인 코딩 어시스턴트 사이에 사용자를 가둡니다. DOMINION은 **대화와 실행이 확실히 분리된** 하나의 로컬 워크스페이스를 줍니다:

- **깔끔한 채팅 vs. 에이전트 모드**  
  일상 대화는 빠르고 집중된 채로 유지됩니다—수십 개의 도구 스키마를 쏟아붓거나 간단한 인사에 예전 코딩 작업을 끌어오지 않습니다. 모델이 실제로 파일을 살피고, 명령을 실행하고, 도구를 쓰길 원할 때만 에이전트 모드로 전환하세요.

- **다중 에이전트 방 (9명 이상)**  
  서로 다른 모델과 페르소나를 같은 방에 넣습니다. 참가자마다 자기 페르소나, 읽기 커서, 턴 추적을 로컬 SQLite에 유지하므로 늦게 온 답변이 더 새 메시지 위에서 흐트러지거나 지어내지 않습니다.

- **로컬과 클라우드의 자유**  
  내 **OpenAI / Anthropic / OpenAI 호환** API 키를 가져오거나, **Ollama, llama.cpp, LM Studio, Apple MLX**로 완전히 오프라인으로 돌립니다.

- **기본값이 안전**  
  파일 편집과 셸 명령은 승인 관문 뒤에 있습니다. 도구 호출, 작업 상태, 복구 체크포인트는 모델이 "끝냈다"고 주장하는 말을 믿는 대신 로컬 SQLite에 저장됩니다.

- **MCP 도구와 기억**  
  Model Context Protocol(MCP) 서버를 연결하고, 외부 데이터베이스 서버 없이도 오래 남고 검색되는 로컬 기억을 유지합니다.

---

## 빠른 시작

### 데스크톱 앱 (권장)
[**GitHub Releases**](https://github.com/hushmind3/dominion/releases)에서 최신 설치 파일을 받으세요:
- **macOS (Apple Silicon):** `.dmg`
- **Windows (x64):** `.exe` (NSIS 설치 프로그램)

*(참고: 지금 배포되는 설치 파일은 서명이 없어서, 첫 실행 때 운영체제가 표준 보안 경고를 띄울 수 있습니다.)*

### 소스에서 실행
**Rust**와 **Node.js**가 설치되어 있는지 확인한 다음 실행하세요:

```bash
git clone https://github.com/hushmind3/dominion.git
cd dominion
./start-dominion.command
```

설치와 설정 자세한 내용은 [`docs/GETTING-STARTED.md`](./docs/GETTING-STARTED.md)에 있습니다.

---

## 내부 구조

DOMINION은 **Rust** 실행 코어(`crates/`)와 **TypeScript / React** 데스크톱 인터페이스(`web/`)를 짝지으며, SQLite 상태 저장과 경계가 정해진 문맥 엔지니어링(`packages/sdk-typescript`)을 뒷받침으로 씁니다.

- 경계가 정해진 작업 뷰와 안정된 접두사로 긴 세션을 견디도록 설계되었습니다 (무제한 재전송과 비교해 100턴 모의 실행에서 전송 트래픽이 최대 약 83% 적게 측정됨).
- 크래시에 안전한 턴 멱등성, 명시적 권한 관문, 정직한 텔레메트리 (공급자가 보고하지 않은 지표는 지어내지 않고 `unknown`으로 남김).

더 깊은 기술 세부와 아키텍처 노트는 [`docs/`](./docs)와 [Releases](https://github.com/hushmind3/dominion/releases)를 보세요.

---

## 라이선스

[MIT](./LICENSE)
