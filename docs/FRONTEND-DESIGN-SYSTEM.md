# DOMINION 프런트 디자인 시스템 — branch1

기준: `DOMINION-INSTRUCTIONS-v24`. 프런트는 **React + TypeScript 컴포넌트**로 구성하며, 스타일의 기본 경계는 **Tailwind CSS 4**이다.

## 단일 디자인 출처

- `web/src/design-system/tokens.css`의 `@theme`가 브랜드 색상, 배경·문자·구분선 색상, 상태 색상, 그림자, 반경, 글꼴 크기(`--text-ui-*`)의 단일 출처다.
- `web/src/theme.css`는 Tailwind 진입점과 공통 컴포넌트 규칙이다. `@layer theme, base, components, utilities` 순서로 제품 컴포넌트와 Tailwind 유틸리티가 우선 적용된다.
- 각 React 컴포넌트는 `bg-surface`, `text-ink`, `border-divider`, `text-muted`, `shadow-panel` 같은 **정적인 의미 기반 클래스**를 조합한다.
- `Primitives.tsx`의 Button, TextInput, TextArea, SelectInput, Card, DataTable과 `Dialog.tsx` 등의 공유 컴포넌트를 우선 재사용한다.
- 생 CSS 파일은 Tailwind 진입점(`theme.css`)과 토큰 정의(`tokens.css`)만 허용한다. 화면별 스타일은 React 컴포넌트의 Tailwind 유틸리티와 공유 컴포넌트로 표현한다.
- OpenClaw 같은 외부 서비스는 코드를 베껴 넣지 않고 API로 불러온다. `vendor/` 복사본은 두지 않는다.
- 이 규칙은 지침이 아니라 기계적 게이트로 강제한다: `npm run gate:frontend` (`scripts/check-frontend-consistency.mjs`)가 허용 목록 밖 CSS, vendor 복사본, 하드코딩 HEX/RGB 색상을 실패시킨다.

## 변경 규칙

1. 화면별로 HEX/RGB 색이나 전역 폰트 크기를 직접 써넣거나 기존 규칙을 복사하지 않는다. 필요한 역할이 있다면 `tokens.css`에 추가하고 이름으로 참조한다.
2. 상태·변형·크기는 React의 컴포넌트 props와 명시적인 Tailwind utility variant로 나타낸다. 런타임 동적 클래스 조립으로 Tailwind가 탐지할 수 없는 클래스는 만들지 않는다.
3. 정상 크기 본문·액션·입력 안내문은 WCAG AA 대비(최소 4.5:1)를 기준으로 한다. 장식·상태 원형은 별도 역할을 사용한다.
4. 메뉴·설정 변경은 브라우저에서 검증한다. CSS 클래스가 존재하는지만 확인하는 단위 테스트는 실제 UI 검증을 대체하지 않는다.
5. 기존 기능과 API·SDK·Run/Event 연결은 스타일 리팩터링에서 유지한다. 다른 브랜치와 A-4는 수정하지 않는다.

## 검사

- `node --test web/tests/design-system-contract.test.mjs`
- `node --test web/tests/frontend-standards.test.mjs`
- `npm run typecheck --prefix web` · `npm run build --prefix web`
- `node web/tests/native-ux.browser.mjs` (CI의 실제 Rust 서버와 Chromium 환경)

공식 참조:
- https://tailwindcss.com/docs/theme
- https://tailwindcss.com/docs/adding-custom-styles
- https://tailwindcss.com/docs/styling-with-utility-classes
