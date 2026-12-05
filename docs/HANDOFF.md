# branch2 인수인계 — 2026-12-05

사용자 확정: 자체 백엔드 전부 제거, 공식 Codex 원본 전체 복사, 기존 branch2 GUI 유지. 하네스와 GUI를 임의 재구현하지 않는다.
원본: openai/codex rust-v0.174.0, commit 2d42293d1d32079068f1e4ed8aa70fdbf146ec01.
codex/ 전체는 공식 원본 Git tree 25c918aec4c07494352446837944b7463692fb71과 일치해야 한다.
web/는 기존 Git tree c72497fd5c1f3680a3599ce84317c810cb6d5a8f 그대로 유지한다.
과거 백엔드 소스, SDK, 클라우드, 자체 엔진 및 해당 Tauri 런처/빌드 스크립트를 제거한다. 사용자 실행 데이터는 삭제하지 않는다.
기존 ENGINE.md 및 과거 docs는 역사 기록이며 현재 구조로 해석하지 않는다.
다음 경계: 공식 App Server 프로토콜에 기존 GUI를 연결하는 일. 임의 하네스 구현 금지.
확인 상태: 원본 Git tree 일치와 기존 GUI tree 일치를 커밋 전에 검사한다. 실제 실행/Windows 빌드/GUI 연결은 검증하지 않았다.
