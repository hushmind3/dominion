# 데스크톱 제어 계층 설계 — computer 도구 + 사용자 프로필 브라우저 연결

날짜: 2026-12-12 · 브랜치: branch1 · 상태: 실장 중

## 1. 의도

사용자 비전: "메타에이전트" — DOMINION이 최상위에서 컴퓨터 자체를 조정한다.
키보드/마우스로 사람이 하는 일을 대신 하고, 로그인된 Chrome로 가입·연동·API키
발급을 처리하고, 다른 하네스(코덱스/클로드 등)에게 작업 지시를 내린다.

이번 범위(세그먼트): **제어 평면의 실제 구현** — 데스크톱 입출력 + 사용자
프로필 브라우저 연결. 위임 오케스트레이션(메타 루프)은 이후 세그먼트.

## 2. 목표 / 비목표

**목표:**
- `computer` 도구: 스크린샷, 클릭/더블클릭, 마우스 이동, 타이핑, 키 입력, 스크롤
- 사용자가 로그인한 Chrome 프로필로 브라우저 기동 (로그인 상태 승계)
- 기존 승인·감사·격리 파이프라인 그대로 재사용 (새 승인 경로 없음)

**비목표 (이번 세션):**
- 전체 데스크톱 자동화 정책 (해당 앱별 허용 목록, 화이트리스트)
- 자동 학습 파이프라인 (GitHub→모델→학습)
- 메타 루프 (모니터링→자율 지시 반복)

**안티 목표:**
- 모의 실행/가짜 성공 반환 금지 (AGENTS.md v30)
- 승인 우회 경로 추가 금지
- 사용자 프로필 자동 연결 금지 — 명시적 호출(`profile:"user"`)만

## 3. 접근법 비교 (채택: A)

| 접근 | 내용 | 판단 |
|---|---|---|
| **A. enigo + GDI FFI** | 입력: enigo 0.6 (검증된 공개 구현, SendInput 기반, UTF-8/한국어 지원). 캡처: Win32 GDI BitBlt (FFI 직접, 의존성 0) + png 인코딩 | **채택** |
| B. windows 크레이트 전체 | COM/Graphics.Capture 등 | 버거짐. BitBlt로 충분한데 COM 루프 불필요 |
| C. xcap 크레이트 | 크로스플랫폼 캡처 | Windows 백엔드 Graphics.Capture 의존 — 환경 조건 불확실 |
| D. enigo 전체 | 입력만 enigo | 캡처는 GDI가 심플하고 결정적 |

**근거**: AGENTS.md "검증된 공개 구현 선별 활용" + "불필요한 추상화 금지".
enigo는 교체가 가능한 입력 백엔드이고, GDI는 Windows 내장이라 추가 의존성이 없다.

## 4. 계약 (교체 가능 모듈 원칙 v30)

```
src/addons/desktop/
  mod.rs      — DesktopPort trait(계약) + backend() 조립 지점 + execute() 진입점
  capture.rs  — GDI BitBlt → RGBA → PNG base64
  windows.rs  — WindowsDesktop 어댑터 (enigo 입력 + capture)
```

- **계약** `DesktopPort`: screenshot/click/double_click/move_mouse/type_text/
  press_key/scroll + capabilities. 반환값은 구조화된 Result.
- **어댑터** `WindowsDesktop`: 현재 유일한 구현. `backend()`가 명시적으로 선택.
  Linux/macOS 어댑터는 trait만 그대로 구현하면 교체 가능 — 남은 결합은 조립
  지점 한 곳.
- **오류 계약**: 모든 실패는 한국어 `String` 오류 (기존 도구 관례). 좌표는
  화면 경계 밖이면 거부 (무한 루프 방지, 오타 방지).

## 5. 도구 등록 지점

기존 게이트 재사용 (`src/engine/tools.rs`, `native_tools.rs`):
- `requires_approval`: `computer` 포함 (browser_control과 동일) — 기본값은
  승인 필요. 자동화는 기존 `policy/default`의 `autoApprove` 목록으로 사용자가
  재량 설정 (새 코드 없음).
- `parent_isolated` 차단 목록에 추가 — 격리 위임 작업에서 데스크톱 금지.
- `Extension::Connectors` 매핑 — 부가기능 정책으로 global/session 스코프 차단 가능.
- 스크린샷은 원본을 모델에 전달하지 않고 base64 data URL로 전달 (기존
  attachments/이미지 관례).

## 6. 안전 경계 (사용자 지시 반영)

- "모니터 밖으로 안 나옴": 좌표는 항상 현재 화면 가상 데스크톱 내로 클램프
  거부/보정 — 도구가 화면 밖 좌표를 만들 수 없음.
- "리셋 버튼이면 되는데": OS 재부팅은 도구 범위 밖. 대신 도구 자체가 세션
  단위 — DOMINION 재시작이면 모든 자동 조작 종료.
- "백도어 점검": 별도 감사 세그먼트로 연기 (이번 범위 밖, WORKLOG 기록).
- 키 로깅 없음 — 입력内容是 모델 지시대로만 전송.

## 7. 사용자 프로필 브라우저 연결

`browser_control`에 `profile:"user"` 옵션 추가:
- `ensure_session`이 `DOMINION_CHROME_USER_PROFILE` 환경 변수 또는 설정으로
  지정된 실제 Chrome 프로필 디렉터리를 사용하고 `--remote-debugging-port`를
  연다 → 기존 로그인 상태 승계.
- **차단 조건**: 그 프로필로 실행 중인 Chrome이 있으면(프로필 락) 기동 실패 →
  "Chrome을 닫거나 기존 인스턴스를 사용하세요" 오류. 자동 강종 없음.
- **보안 메모**: 디버거 포트가 열리면 로컬 모든 프로세스가 그 브라우저를
  제어할 수 있음 — 명시적 opt-in이며 사용자 프로필 경로만 허용.

## 8. 검증 계획

1. 유닛: 키 매핑, 좌표 클램프/거부, 인자 검증, capabilities
2. 라이브: 스크린샷 1회 → PNG magic bytes + 크기 확인 (세션 내 실행 가능)
3. 라이브: 입력은 승인 게이트가 막으므로 dry-run 검증 — enigo 호출 전
  인자 검증 로그로 대체 (실제 클릭은 사용자 승인 하에서만)
4. 전체 유닛 회귀 + e2e 기준선 유지 확인

## 9. 남은 결합 (롤백 대상)

- `backend()`의 `cfg(windows)` 분기 — Windows 전용. Linux 어댑터 전까지
  `status`가 "unsupported"를 반환.
- GDI 캡처는 세션 0(서비스)에서 불가 — 현재 서버는 사용자 세션에서 실행되므로
  문제없음. 서비스 설치 시별 결정.

## 10. 후속 세그먼트 (기록)

- 메타 루프: monitors(감시) → 지시 → 위임 반복 루프
- OpenCode externalRuntime 추가 (CLI 확인 필요)
- 백도어/비정상 프로세스 감사 스캔
- 앱별 데스크톱 허용 목록 정책
