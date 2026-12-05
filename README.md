# DOMINION branch2 — 순정 Codex

기존 DOMINION 자체 백엔드 및 하네스를 제거하고 OpenAI Codex 공식 소스 전체를 `codex/`에 변경 없이 복사했습니다.
프론트는 기존 `web/`을 그대로 유지합니다. 별도의 하네스 또는 GUI를 재구현하지 않습니다.

- 공식 버전: rust-v0.174.0
- 공식 원본: https://github.com/openai/codex/tree/2d42293d1d32079068f1e4ed8aa70fdbf146ec01
- 원본 Git tree: 25c918aec4c07494352446837944b7463692fb71
- 라이선스 및 NOTICE: codex/LICENSE, codex/NOTICE
- 공식 App Server: codex/codex-rs/app-server/

이번 작업은 원본 소스 교체입니다. 기존 web HTTP API와 순정 App Server JSON-RPC는 아직 연결되지 않았습니다.
기존 web 패키지의 Rust 실행·패키징 명령 및 과거 CI는 더 이상 현행 실행 경로가 아닙니다.
Windows에서는 공식 Codex를 설치한 후 별도 CODEX_HOME으로 `codex app-server`를 실행할 수 있습니다.
GUI 연동 및 Windows 빌드·실행은 미검증입니다. 기존 백엔드 소스는 Git 이력에서 조회할 수 있습니다.
