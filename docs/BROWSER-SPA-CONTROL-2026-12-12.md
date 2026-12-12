# 브라우저 조작 안정화 — SPA(Angular/React/Lit) 폼 대응

날짜: 2026-12-12 · 브랜치: branch1 · 대상: `src/addons/integrations/browser.rs`, `browser_control` 스키마

## 1. 문제

`browser_control`은 `el.click()` 한 번과 `el.value = text` 한 번으로 동작했다.
Google Cloud 콘솔처럼 Angular/Material 기반 콘솔에서는

- 쿠키 배너·모달이 덮은 요소를 "클릭했다"고 반환하고 아무 일도 일어나지 않음,
- `<input>`에 값만 대입하면 프레임워크의 변경 감지가 돌지 않아 **저장 버튼이 활성화되지 않음**,
- 화면이 다시 그려진 뒤에는 이전 `index`가 조용히 다른 요소를 가리킴,
- Lit/web component의 shadow DOM 내부 컨트롤이 관찰되지 않음.

## 2. 바꾼 것

| 영역 | 이전 | 지금 |
|---|---|---|
| 클릭 | `el.click()` | 가시성·disabled 검사 → `scrollIntoViewIfNeeded` + 2프레임 대기 → `getBoundingClientRect`로 뷰포트 내 후보점 계산 → `elementFromPoint`(shadow 관통)로 가림 검사 → CDP `Input.dispatchMouseEvent` 3연속(moved→pressed→released)을 **한 연결**로 전송 → 캡처 단계 click 프로브로 실제 도달 확인. 도달 못 했으면 DOM `.click()` 폴백, 그래도 안 되면 사유 반환 |
| 클릭 실패 사유 | 문자열 한 줄 | `code`(`disabled`/`occluded`/`offscreen`/`stale`) + `occluder`(가린 요소 설명) 또는 `stale` 플래그 |
| 숨은 입력 | 실패 | 0×0 input은 감싸는 `<label>`(또는 `label[for]`)을 클릭 대상으로 승격하고 `proxy`에 기록 — Material 체크박스 패턴 |
| 입력 | `value` 대입 + input/change | 포커스도 포인터 클릭으로 → (기본) `Ctrl+A`+`Backspace`로 기존 값 삭제 또는 `clear:false`면 캐럿 끝으로 → CDP `Input.insertText` → 캡처 단계 input 프로브로 이벤트 수신 확인. 0건이면 프로토타입 setter + `InputEvent(input)`/`change`로 폴백, 둘 다 안 되면 경고 |
| 입력 옵션 | 없음 | `clear`(기본 true), `submit`(Enter), `blur`, `press`에 `modifiers`(ctrl/alt/shift/meta)와 `Delete/Home/End/PageUp/PageDown/Space` |
| 관찰 | 보이는 상호작용 요소 150개 | open shadow root까지 수집(깊이 6), 최대 250개 + `truncated`, `role`/`aria`/`checked`/`expanded`/`selected`/`readonly`/`editable`/`focused`/`inDialog`, 열린 `dialogs`, 현재 `focused`, `shadowRoots`·`iframes` 수. 비밀번호 값은 `*` 마스킹 |
| 요소 참조 | `data-dominion-idx` 속성을 `querySelector`로 재조회 | DOM에 등록한 인덱스 레지스트리(`window.__dominion`, WeakRef)로 해석. 문서가 바뀌거나 요소가 분리되면 **stale 오류**로 알리고 다른 요소로 대신 클릭하지 않음 |
| 접근성 이름 | `aria-label||name||placeholder` | `aria-labelledby` → `aria-label` → `<label for>`/감싼 label → placeholder → name/title (보이는 라벨이 `name`에 가려지지 않음) |
| CDP | 명령마다 websocket 새로 연결 | `cdp_batch`로 한 연결에 여러 명령(클릭 3개, 키 2개) |

## 3. 검증

- `cargo check --bins --tests` — 통과(타입 검사). 로컬 샌드박스는 Linux라 `enigo`의 `x11rb` 피처를 **임시로** 켜서 확인했고 커밋에는 넣지 않았다(macOS CI는 해당 없음).
- `cargo test` (browser 모듈 15건) — 통과. 단위 테스트는 클릭 이벤트 순서/필드, Enter·Space의 `text`, Ctrl+A 삭제 시퀀스, modifier 비트, 인덱스 stale 처리, 스냅샷의 다이얼로그·포커스·truncatd 필드 존재를 확인한다.
- 페이지 헬퍼는 실제 문자열을 뽑아 Node `--check`로 문법 검사하고, jsdom에서 레지스트리 해석/stale 판정/라벨 이름/disabled/마스킹/히트테스트(가림·자식 클릭·label 프록시)/setValue의 input 이벤트 전달/클릭 프로브를 실행해 통과했다(jsdom은 레이아웃이 없어 `getBoundingClientRect`·`elementFromPoint`를 스텁).
- 실제 Chromium이 필요한 종단 테스트(`controls_a_local_page_end_to_end`)는 데이터 URL 페이지에 "input 이벤트가 와야 Save가 켜지는" 폼과 가림막 버튼을 두고, 포인터 클릭 `via=pointer`·`received≥1`, 입력 `via=insertText`·`events≥1`·Save 활성화, 가림 버튼은 `code=occluded`를 검사한다. 이 샌드박스에는 Chrome이 없어 skip되고 macOS CI에서 돈다.

## 4. 남은 한계

- 교차 출처 iframe 내부는 조작하지 않는다. `observe`가 `iframes` 수를 알려주므로 필요하면 사용자 프로필 모드로 직접 열어야 한다.
- shadow DOM은 **open** root만 들어간다(closed root는 DOM으로 접근 불가).
- 클릭 후 SPA 라우팅이 끝나기까지 기다리지 않는다(120ms 정착 대기만). 화면 전환이 느린 콘솔은 `observe` 재실행으로 확인한다.
- `type`은 `select`를 지원하지 않는다 — `click` 후 `press(ArrowDown/Enter)` 안내를 반환한다.

## 5. 되돌리기

`browser.rs`, `engine/tools.rs` 두 파일의 커밋만 revert하면 이전 동작으로 돌아간다. 페이지에 남는 상태는 `window.__dominion`(휘발)과 요소의 `data-dominion-idx` 속성뿐이고, 문서가 바뀌면 사라진다.
