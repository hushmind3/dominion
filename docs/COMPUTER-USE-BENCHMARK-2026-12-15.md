# 컴퓨터 조작 벤치마크 — DeepSeek V4.1 Flash Computer Use vs DOMINION 4319

날짜: 2026-12-15 · 근거: DeepSeek 공식 가이드(api-docs.deepseek.com/guides/computer_use, 2026-12-15 확인) + 이 VM 실측(scripts/computer-use-demo.mjs)

## DeepSeek 쪽 사실 (공식 가이드)

- DeepSeek-V4.1-Flash-1214 이후 모델이 컴퓨터 사용 훈련됨. 모델 ID `deepseek-flash`.
- DeepSeek Harness 내장, 기본 꺼짐. 앱별 승인, 승인한 앱만 조작, 결정 저장 체크박스.
- PTC 모드 권장. 정밀 타이밍·빠른 입력이면 애니메이션 끄기 권고.
- 방해 최소화를 위해 백그라운드 키·클릭 시뮬레이션 우선. 일부 앱은 전경·시스템 마우스/키보드 직접 제어가 필요해 별도 허용 설정.
- macOS 14+, Windows 11 x64만. WSL 미지원. 잠금 화면·UAC 차단.
- Codex·Cua Driver 같은 앱에서 바로 동작. Claude Code·Cursor는 MCP 서버(`dsh --profile cua-mcp`, stdio, `DSH_CUA_CONSENT=elicit/allow`)로 연결.
- 시연 기준: 쇼핑·구직·Blender·PPT 같은 실제 앱 과제.

## 정면 비교

| 항목 | DeepSeek V4.1 Flash | DOMINION 4319 | 판정 |
|---|---|---|---|
| OS | macOS 14+, Windows 11 x64. WSL·리눅스 없음 | 리눅스(X11/XTest+AT-SPI), Windows(SendInput/GDI+UIA), macOS AX 코드(실기 미검증) | **DOMINION 우세** (리눅스 실측 완료) |
| 조작 경로 | 백그라운드 키·클릭 시뮬레이션 우선, 필요 시 전경 직접 제어 | 접근성 우선 사다리: API→브라우저 DOM→OS 접근성(ref 재해결)→SoM→좌표. 접근성 실패 시 좌표 강등을 결과에 명시 | **DOMINION 우세** (의미 단위 조작, 좌표 추측 최소화) |
| 접근성 없는 앱 | (가이드에 폴백 명시 없음) | AT-SPI 부재 시 X11 창 트리 폴백(창 이름/클래스/경계, 중심 클릭·포커스·타이핑) | **DOMINION 우세** |
| 앱별 승인 | 기본 꺼짐, 앱별 승인, 결정 저장 체크박스 | 2026-12-15 구현: 승인한 앱만 조작, 미승인·익명 대상 거부(`CONSENT_REQUIRED`), 결정 저장 시 파일 영속/미체크 시 세션 한정, 거부·철회 지원 | 동급 (아래 실측) |
| MCP 서버 노출 | `dsh --profile cua-mcp` stdio, `DSH_CUA_CONSENT=elicit/allow` | 2026-12-15 구현: `dominion --computer-mcp` stdio, `DOMINION_CUA_CONSENT=elicit/allow/deny`(기본 deny), elicitation에 결정 저장 체크박스 | 동급+ (deny 기본값이 더 보수적) |
| 모델 | deepseek-flash 전용 훈련 모델(유료 API) | 모델 무관: 무료·로컬 모델 포함 아무 모델이나 스냅샷 ref로 조작. 그라운딩을 모델 비전이 아니라 접근성 트리가 담당 | **DOMINION 우세** (비용·교체 자유) |
| 백그라운드 조작 | 백그라운드 시뮬레이션 우선 — 사용자 작업 방해 최소 | 접근성 Press/SetValue는 포커스 탈취 없이 동작하나, 좌표 클릭·키 입력은 전경 직접 제어(XTest/SendInput) | **DeepSeek 우세** (좌표 경로 방해) |
| 모델 그라운딩 검증 | 전용 훈련 모델의 시연(쇼핑·구직·Blender·PPT) | 무료 모델 루프 실측은 아래 1개 과제뿐. OSWorld류 표준 벤치 미실행, 비전 좌표 그라운딩 정확도 미측정 | **DeepSeek 우세** (검증 폭) |
| 잠금 화면·UAC | 차단 명시 | 별도 차단 없음. 자격증명 입력은 takeover(사람 인계)로 분류되나 잠금/UAC 화면 자체 감지는 없음 | **DeepSeek 우세** |
| 스크린샷 범위 | 승인 앱 중심(가이드 취지) | 전체 화면 캡처. 앱 단위 캡처 제한 없음 | **DeepSeek 우세** |
| 좌표 대상 검증 | 승인 앱 경계 안에서 시뮬레이션 | 좌표 행동은 선언한 app으로 승인 검사 — 실제 클릭 지점의 창이 그 앱인지는 미검증(ref 경로는 요소 소속 앱으로 검증, 선언과 다르면 거부) | **DeepSeek 우세** |
| 애니메이션/타이밍 | PTC 모드, 애니메이션 끄기 권고 | 해당 설정 없음. 접근성 경로는 타이밍 의존이 적으나 좌표 경로는 동일 문제 존재 | **DeepSeek 우세** (문서화된 운용 지침) |
| 승인 UI | 하네스 내장 승인 창 | 전용 승인 창 없음. 내장 도구 경로는 하네스 승인 카드, MCP 경로는 클라이언트 elicitation 창에 의존 | **DeepSeek 우세** (소비자 화면) |

## 2026-12-15 구현한 것

1. **앱별 승인** (`src/addons/desktop/consent.rs`): 조작 행동(click/double_click/move/type/key/scroll)은 대상 앱이 승인돼 있어야 실행. 대상은 ref가 속한 앱(스냅샷이 기록) 또는 선언한 `app` 인자로 확정하고, 둘이 다르면 거부. 미승인·거부·익명 대상은 실행 없이 오류. `consent_decide(app, decision, remember)` — remember=true면 데이터 폴더 `computer-consent.json`에 영속(원자 교체), false면 세션 한정. `consent_revoke`, `consent_status`. 저장 파일이 깨지면 닫힌 쪽으로 실패(승인 없음으로 취급). `DOMINION_COMPUTER_CONSENT=off`는 운영자 탈출구.
   - 한계: 결정 기록은 `computer` 도구 자체의 하네스 승인에 기대므로, 운영자가 computer를 autoApprove에 넣으면 이 게이트는 사실상 꺼진다. MCP 경로에는 결정 기록 도구를 노출하지 않아 모델이 스스로 승인할 수 없다.
2. **MCP 서버** (`src/addons/desktop/mcp_server.rs`, `dominion --computer-mcp`): stdio JSON-RPC, 도구 10개(status/snapshot/screenshot/click/double_click/move/type/key/scroll/consent_status). 스크린샷은 MCP image 콘텐츠로 반환. `DOMINION_CUA_CONSENT=elicit`이면 미승인 앱에서 elicitation/create로 사용자에게 묻고 결정 저장 체크박스를 받는다. 기본값 deny(사전 승인된 앱만).
3. **실측 하네스** (`scripts/computer-use-demo.mjs` + GTK 데모 앱): Xvfb+AT-SPI+실제 GTK 앱을 MCP 경로만으로 조작. 쇼핑 검색(결정론 스크립트)과 문서 작성(무료 모델 루프) 검증.

## 실측 숫자 (이 VM, 2026-12-15)

<!-- DEMO-NUMBERS -->

## 안 되는 것 / 안 한 것

- Blender·PPT·구직 사이트 시연: 이 VM에 해당 앱이 없고, 브라우저 쇼핑은 DOM 경로(브라우저 도구)가 정석이라 컴퓨터 조작으로 흉내 내지 않았다. 대신 실제 GTK 앱에서 쇼핑 검색·문서 작성 과제를 같은 경로로 실측했다. macOS 실기(AX·TCC)와 Windows 실기는 이 VM에서 검증 불가 — 코드 존재와 실측을 구분한다.
- 백그라운드 좌표 조작, 앱 단위 스크린샷, 잠금/UAC 감지, 전용 승인 창: 위 표의 부족 항목 그대로 미구현. 다음 순서 제안: ① 클릭 지점 창-앱 검증(X11 QueryPointer+_NET_WM_PID / Windows WindowFromPoint / macOS AX) ② 승인 창 UI ③ 잠금 화면 감지.
