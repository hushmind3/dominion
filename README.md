# DOMINION · branch3

**PC용 모델 비종속 AI 에이전트 플랫폼.** 현재 공식 **Pi Coding Agent 1.8.0 + Pi Web 0.21.0**을 그대로 사용하며, 기존 DOMINION React/TypeScript GUI와 Node.js 제품 API로 구성됩니다. 별도의 호스트 런타임이나 다른 하네스는 사용하지 않습니다.

## 실행

Node.js 24 이상 권장. 모델 공급자 자격증명은 Pi 원본 프로필에서 설정합니다. Node와 npm이 설치된 환경에서:

```sh
npm install
npm start
```

- DOMINION GUI: http://127.0.0.1:4322
- 공식 Pi Web 서버: http://127.0.0.1:30141
- `npm run start:desktop`: 동일 PC 실행 경로 (Node, 기존 GUI)
- `npm run start:native-ui`: 공식 Pi Web 자체 UI
- `npm run check`, `npm test`, `npm --prefix web test`: 코드/제품 검사
- `npm run test:browser`: 실제 Chromium + 공식 Pi Web 브라우저 E2E (로컬 모델 fixture)
- `npm run evaluate:dry-run`: 평가 케이스 미리보기
- `npm run evaluate -- --allow-effects`: 실모델/도구를 이용한 실제 파일 산출물 평가 (명시적으로만 실행)

## PC 포터블 배포

`npm run package:portable`로 `artifacts/DOMINION-branch3-portable.tar.gz`를 생성합니다. 압축을 푼 뒤 Windows에서는 `start-dominion.cmd`, macOS에서는 `start-dominion.command`, Linux에서는 `start-dominion.sh`를 실행합니다. **Node.js 24 이상**과 최초 실행 시 npm/Pi Web 설치를 위한 인터넷 연결이 필요합니다. Pi 세션·사용자 인증·암호키는 배포본에 들어가지 않습니다. 네이티브 독립 설치 프로그램이 아니라 현재 Pi 전용 포터블 배포본입니다.

## 제품 구조

`web/src/pi-web.ts`는 DOMINION 프론트에서 공식 Pi Web API로 통신하는 어댑터입니다. `src/product/`는 기억·그룹·팀·예약·외부 채널·원격 Worker·검증·백업의 제품 데이터와 사용자 승인 관리이며 **모델 호출/도구 실행/세션·캐시 소유권은 순정 Pi**에 있습니다.

### 상태와 제한

기본 Pi 서버, React GUI, 로컬 fixture 모델의 호출/파일·도구, 일부 Subagent/MCP/그룹/예약/기억 테스트는 통과했습니다. 실 유료 모델·원격 PC 2대·실제 메신저 계정·운영 중 장애 복구·OS별 설치 프로그램은 검증/제품화가 남아 있습니다. 현재 **Node.js PC 앱 실행 환경**이지 Windows/macOS 네이티브 설치 패키지 완성 상태는 아닙니다.

작업별 27개 검증 항목: [제품 요구사항](docs/PRODUCT-REQUIREMENTS.md). 최신 진행과 검증 근거: [인수인계](docs/HANDOFF.md). 본 저장소의 세션·프로필·설정 삭제 또는 자동 이관은 하지 않습니다.
