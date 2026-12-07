# DOMINION branch3 — 현재 기준 (2026-12-07)

**제품:** PC용 모델 비종속 AI 에이전트 플랫폼. **엔진:** 공식 Pi Coding Agent 1.8.0 / Pi Web 0.21.0. **UI:** 기존 DOMINION React·TypeScript·Vite. **제품 API:** Node.js + SQLite. 모델 루프·도구·세션·캐시는 공식 Pi에만 존재한다.

## 유효 실행 경로

- `npm start`와 `npm run start:desktop`: 동일한 Node Pi Web 서버(기본 127.0.0.1:30141) + DOMINION GUI(127.0.0.1:4322)
- `npm run start:native-ui`: 공식 Pi Web 자체 화면
- `npm run check`, `npm test`, `npm --prefix web test`, `npm run test:browser`: 코드/fixture/browser 회귀
- `npm run evaluate:dry-run`: 비용 없는 평가 계획 확인; `npm run evaluate -- --allow-effects`: 명시적 실모델·도구 실행, 케이스별 작업 공간과 실제 파일 oracle, Pi 공급자 사용량 기록. 예제 코드와 평가 대상 파일은 원본 저장소 작업 폴더에 섞지 않는다.

## 이번 세션에 반영한 구체적인 내용

1. Pi 이외 비활성 호스트/벤더/빌드 소스 전체를 현재 브랜치 트리에서 제외. 사용자 데이터와 Git 이력은 유지.
2. 공식 Pi 이벤트 `before_agent_start`에 연결되는 옵트인 범위별 기억 검색/참고 메시지. 매 턴 시스템 프롬프트 전체를 재작성하지 않으며, 기밀/타 세션/이미 노출한 기억 제한.
3. 제품 작업 API를 직접 실행하는 평가기. 실제 산출물·상태·Pi 세션·캐시 사용량으로만 판정. 이전 전용 서버의 가상 세션 API를 더 이상 사용하지 않는다.
4. 현재 DOMINION GUI 및 순정 Pi Web을 유지. 외부 모델 자격증명, 외부 메신저, 원격 실장치, 사용자 파일은 테스트를 위해 임의 사용하지 않는다.

## 완료 판정 경계

CI의 로컬 fixture 모델 성공은 실제 유료 API 모델의 작업 품질·캐시 효율·실제 두 PC 연결·외부 계정 발송의 검증이 아니다. 27개 평가 영역에서 API/단위/브라우저/실사용 단계는 별도로 기록한다. 검증 없는 성공 상태를 사용자에게 표시하지 않는다. 과거 구조·지시 내용은 Git 이전 커밋에 보존되며 현재 개발 기준이 아니다.

# 과거 인수인계 이력 — 참고용
## 2026-12-07 16시(KST) 브라우저·Pi SDK 회귀 실검증 결과
- 수정 후 `branch3` HEAD `9e1d303a`의 [Stock Pi SDK + React run 47775397030](https://github.com/hushmind3/dominion/actions/runs/47775397030): **성공**. 실제 실행 단계 npm check/test/build, SDK HTTP, 원본 Subagent/Plan Mode, 모델·파일 도구·세션·기억, Pi followUp/steer, MCP stdio, 현재 DOMINION GUI + Pi Web Chromium E2E 전부 성공. 로컬 fixture 모델을 사용한 재현 검증이며 실제 유료 API 사용자 업무 검증은 아님. 브라우저 로그: 실제 그룹 발언/원본 세션 저장, 예약 작업, 사이드 대화, 검색, Pi 설정, 기억 저장/재조회 및 스크린샷까지 성공. 해당 브라우저 테스트가 생성한 종료 SIGTERM 메시지는 cleanup 후 출력됐으며 workflow 최종 결과는 성공.
- 수정 후 [Pi Web local smoke run 47775321535](https://github.com/hushmind3/dominion/actions/runs/47775321535) 및 47775359341: **성공**. 사용자 한국어 화면의 기억 저장 선택자 수정과 SQLite 재조회 검증 통과.
- [branch3 shared GUI preview run 47775359427](https://github.com/hushmind3/dominion/actions/runs/47775359427): **성공**. 기존 구형 브라우저 테스트 문제를 현행 배포 GUI 검사로 전환. 사용자가 지정한 Pi 1.8.0 / Pi Web 0.21.0 원본 실행을 유지하고 전체 UI 디자인·데이터 보존.
- 미확인 범위: 비용 발생 실모델 응답 품질, 원격 PC 2대 실통신, 실서비스 메신저 자격증명·발송, 유료 모델 캐시 적중률 비교, 모든 기존 Rust 기능의 동등성. 위 E2E 성공을 이 항목들의 완료로 확대하지 않는다.


## 2026-12-07 실제 Pi Web 브라우저 회귀 수리 · 현재 GUI 기준 검사
- 확인한 branch3 출발 HEAD: `eadadd38`. GitHub Actions 47742680187의 마지막 단계는 기억 저장 UI에서 `저장` 버튼을 찾지 못해 실패. 현재 한국어 UI의 실제 레이블은 `기억 저장` (`web/src/i18n/ko.ts`); 이 문제는 모델/기억 API 실패가 아니라 Playwright 선택자 불일치였다. 이전 단계 실제 Pi Web 서버·기본 세션 API는 통과.
- `scripts/pi-web-browser-e2e.mjs`를 UI 실제 레이블로 수정하고 HTTP 201, 생성 ID, 전체 페이지 재로드 및 `GET /product-api/memories`를 통한 원본 SQLite 기억 영속성 검사를 추가했다. 작업 범위는 테스트이며 실제 사용자 DB는 수정하지 않음.
- GitHub Actions 47742680159의 `scripts/browser-e2e.mjs`는 제거된 2026-12-02 구형 Pi SDK 전용 React UI의 제목 `무엇을 만들어 볼까요?`와 전용 컴포넌트를 기다려 종료. 현재 배포 GUI의 E2E와 대상이 다름. `npm run test:browser`를 실제 `test:stock:browser`로 연결하고 pi-bootstrap CI에서 `web/` Playwright 의존성을 설치한 뒤 현행 Pi Web GUI 실사용 테스트를 실행하도록 변경. 과거 브라우저 소스는 삭제하지 않고 보존.
- 재검증 상태: 기존 run의 원인과 수정한 소스는 확인. 신규 수정 커밋 이후 CI·로컬 Chromium 테스트 결과는 아직 별도로 확인해야 하며, 이 항목을 통과로 표시하지 않는다. Pi Web 0.21.0 / Pi 1.8.0 원본, branch2 기반 UI 디자인, 사용자 데이터는 그대로 유지한다.



## 2026-12-07 DOMINION 프론트 → 순정 Pi 제품 작업 API 연결
- 홈 NativeAgentPanel의 미구현 `/api/sdk/runs`를 제거하고 실제 제품 `POST/GET /api/jobs`, `GET /api/jobs/:id`, `POST /api/jobs/:id/cancel`에 연결. Pi workspace 검증 후 순정 Pi 실행기가 처리하는 기존 Node 제품 작업만 등록하며, 제공자·모델을 짝으로 지정. 실측 사용량·작업 결과·원본 세션만 표시하고 검증되지 않은 성공을 생성하지 않음.
- 실행 모니터·운영 실행 기록의 구형 `/api/executions` 조회를 제품 작업 영속 기록으로 변경. 결과·상태·Pi 세션 ID 및 독립 검증 여부를 실제 데이터에서 표시. 별도 SDK 엔진·Rust 실행기는 만들지 않음. 원래 UI 구조·컴포넌트 재사용 유지.
- 홈 대시보드의 미연결 `/api/model-library/runtime` 조회를 제거하고 순정 Pi에 등록한 로컬 provider 수만 표시. 운영 화면에서 미구현 legacy audit/browser 조회를 비활성화하고 실제 작업 상태 및 MCP·Skills 설정으로 연결. 미제공 기능의 성공/준비 상태는 합성하지 않음.
- 회귀 테스트: `web/tests/pi-product-frontend.test.mts`로 제품 작업 상태/세션 선택 및 사용 화면의 올바른 API 경로 확인. 실제 Pi Web UI 상호작용·API 기능 동등성은 CI와 브라우저 E2E에서 별도 검증 필요.
- 추가 과제: 기존 모델 탐색·SDK 확장·데스크톱 호스트 및 기타 legacy endpoints의 실제 Pi 계약 매핑, 그룹 답변 기록 실패 E2E 원인 조사. 기존 사용자 데이터 변경·삭제 없음.


## 2026-12-07 Rust H9 planning 제품 정책·평가 이식
- policy.rs register/propose/outline_decision 및 plan_quality.rs의 단어·구조 평가/독립 bigram 평가를 Node로 변환. 3건 이상 명시 검증 실패에서 원본 3개 planning 후보 생성, 고정 revision/search ID, 실제 파일 fixture paired Pi 실험 기존 executor 재사용. 모델과 파일 oracle, 두 평가의 0.05 delta, canaryEligible 통과 시 validated; 명시 승인 후 동일 workspace/agent/model/profile/thinking off/file_equals 범위의 실제 제품 prompt에 적용. 실패/미확인 시 rollback. 실험의 최종 응답 구조는 실제 내부 계획 추적이 아니므로 원본 H9과 완전 동등하지 않음. 순정 Pi 계획/도구/실행 루프는 변경하지 않음. recovery/execution/mutation.preflight 및 외부 runner/정책 patch API 미이식. 자동학습 UI 비활성 해제. 테스트 실행 및 CI 대기 생략.

## 2026-12-07 제품 DB 암호화 백업 및 개인 학습 작업 큐 변환
- system.rs create_backup/list/restore/rotate API 대조. backup.mjs: node:sqlite backup online snapshot, SQLite quick_check, AES-256-GCM+AAD 헤더, SHA-256, 버전별 독립 백업 키(0600), 제품 첨부 BLOB 포함, 512MiB 한도. 복원은 유지보수+confirm에서 암호/해시/SQLite integrity_check 후 별도 복원 폴더에 저장(라이브 WAL 교체 금지). 기존 키와 백업 모두 보존, 회전 시 재암호화 미실행. 원본 Rust의 live restore, remote backup, 전체 Pi native sessions/auth 및 채널 vault key 회전/백업은 미이식. 기존 Backup UI에서 범위와 복원 경로 명시.
- private_learning job을 기존 제품 dispatcher에 연결, native source watermark 고정, 중복 ID, 재시작 시 needs_review, 취소 signal 전달. Chat autoLearn은 정상 prompt_done 이후 deterministic job을 등록. 사용자 선택형이며 추가 모델 호출 없음. 학습 작업 결과 polling은 기존 UI 사용. 테스트 실행 생략.

## 2026-12-07 실행 가능한 기억 알고리즘 레지스트리 변환
- Rust algorithms.rs/algorithm_controls.rs의 실제 kernel 제한/force 활성화 및 기본 파라미터를 변환. memory.importance(fixed/recency-uses/evidence-weighted), forgetting(never), compaction(exact/never), compression(extractive/none)만 등록·활성화 허용. 순위 및 정리 코드가 선택된 실제 파라미터를 읽는다. 평가 근거 없는 후보는 force:true 필요, kind당 활성 1개. 도구 반환의 기억 사용 영수증 기반 importance 사용 건수, 성공률은 근거 없으므로 null. /api/algorithms 및 기존 Memory 화면에 선택/정리 미리보기 연결. 기존 Pi 도구 선택/모델 실행 하네스는 변경하지 않음. Rust 전체 25개 종류 중 나머지 제품 및 실행 정책은 이 커밋에서 완료하지 않음. 테스트/CI 대기 생략.

## 2026-12-07 추가 Rust 제품 변환: 개인 학습·원문·복원·프로필
- distill.rs 및 learning.rs, sessions.rs learn, memory.rs source_message/압축 원본 복원, settings.rs owner_profile 대조. private-learning.mjs: 순정 Pi 저장 context/entryIds에 근거한 명시적 사용자 선호 추출, 첨부 합성 prompt/비밀/질문 제외, SHA-256 원문 보존, 중복 방지, 독립 deterministic/semantic checkpoint. 선택적 semantic:true는 새 도구 비활성 Pi 세션에서 정확한 사용자 인용만 수용, 학습 세션 partition 분리. 원본 대화 watermark 재검사. 현재 UI 수동 학습은 비용 없는 deterministic 모드, semantic 모드는 API 명시 선택. 원본 Rust의 백그라운드 학습 job/실행 근거 기반 skill·strategy 생성은 미이식.
- memory 원문 조회와 압축 원문 lexical 재검색 및 owner restore API. 압축 원문은 현재 summary보다 관련성이 높은 경우에만 동일 scope로 복원 검색. 사용자 프로필 로컬 SQLite 영속화와 기존 UI 연결(기존 브라우저 localStorage 원본은 삭제하지 않음, 자동 migration 미구현). 순정 Pi 실행 경로는 그대로. 신규 소스 변환 우선, 테스트/CI 실행 생략.

## 2026-12-07 Rust 하이브리드 기억 검색·유지보수 변환
- 2a3ce003 hybrid_retrieval.rs 및 memory.rs retrieve_ranked/record_context_use/forget/compact/compression 원본 대조. hybrid-retrieval.mjs: 한국어 단어·bigram/공백무시 trigram, 코사인, 0.7 dense+0.3 lexical, 짧은 질문 lexical, 3초 local Ollama /api/embed, 모델별 SHA-256 in-memory 캐시, 32개 배치, 전체 벡터 검증, ambiguity 0.12/top32 local cross-encoder score slot 재배치. 외부 endpoint/redirect 거부. 환경변수 DOMINION_EMBEDDING_MODEL 명시 시에만 호출(원본 기본 자동 호출과 다름), DOMINION_RERANK_URL 선택. 의존성 없음.
- memory.mjs scope 검증 후 최대128 사실/문서 후보, relevance/importance/uses/recency 순위, 응답 전 현재 데이터 재검증, 실제 도구 결과 반환 직전 세션+tool call ID로 멱등 사용 이력. 별도 Pi agent loop 없음. 기존 기억 확장 설치 manifest에 새 모듈 추가, 기존 설치 자동 덮어쓰기 금지. Rust 원본 native evidence lineage 및 historical chain ranking 완전 동등 아님.
- 원본 forget never 유지(후보만), 동일 scope/author/type의 unkeyed fact/lesson exact compact 및 30일/importance<=.35 lexical average-link extractive compression, 원본 archive 보존. POST /api/memory/maintenance 기본 preview, confirm:true 시 적용. 사용자 기억 삭제 없음. 압축 원본 재검색/복원 및 UI 연결, semantic cluster는 후속 대상. 현재 owner keyed facts는 유지보수 대상 제외. 신규 테스트 소스 2개 추가, 실행하지 않음. CI 완주 후순위.

## 2026-12-07 Rust PDF document chunk 기억 및 방 PDF 처리 변환
- 2a3ce003 engine/services/tools/attachments.rs index_pdf_text 및 conversation/memory.rs all_recall_records/원본 검증 대조. memory.mjs의 별도 product_document_chunk에 1600 Unicode 문자/120 overlap, 원본 ID+SHA-256+chunk index 기반 멱등 키, 출처 파일명/문자 위치/파서 기록. 추출 캐시와 색인은 한 트랜잭션. 조회 전 실제 원본 bytes 크기·SHA-256 검증 및 scope 검사. 기존 사용자 사실 레코드와 분리. 기존 검색의 Unicode 단어/한글 bigram 재사용; Rust hybrid embedding 및 cross-private-session shared 범위까지 동일하지 않음. 개인은 현재 세션, 방은 현재 room transcript만 검색하며 reset 후 노출 금지. 개인 삭제시 chunk도 정리.
- 방 PDF 첨부 및 512KiB 모델 입력 제한, 추출 후 방 세션 재검증, 기존 Pi native prompt로 전달. 후속 그룹 발언에 관련 문서 최대 4개만 참고 자료로 제공, 외부 채널 발언에는 자동 문서 발췌 금지. 개인 native 기억 확장은 문서 출처와 발췌를 반환하도록 변경. 기존 설치된 확장은 자동 덮어쓰지 않아 수동 검토/갱신이 필요하다. 신규 파서 설치 없음. unpdf 2.2.3 공식 README Node 24+ 요구를 확인하여 PDF 경로에 명시 guard 추가. 스캔/OCR, 임베딩, 문서 목록 전용 UI는 미완료.
- test/product.document.test.mjs 방 PDF fixture/실제 SQLite 검색/후속 Pi prompt/초기화 격리 및 기존 private test에 출처와 범위 검증 추가. 실제 PDF parser/실모델/GUI 검증은 아직 확인 전. 기존 방 원본 데이터 삭제하지 않음.

## 2026-12-07 Rust 개인 첨부 원본 저장 및 PDF 텍스트 처리 이식
- 2a3ce003 src/engine/services/tools/attachments.rs와 attachments.rs API 원본, Pi Web v0.21.0 app/api/sessions/[id]/route.ts 실제 응답 대조. private-attachments.mjs: native 세션 확인, 방/실험 scope 제외, BLOB과 SHA-256/크기 저장, 재조회/모델 전달 무결성 검증, 8MiB/파일 및 24MiB/전송 한도. 기존 브라우저 임시 Map 제거. 기존 채팅 전송은 순정 Pi prompt/images 그대로 사용. 저장된 사용자 turn 끝에 첨부 참조 ID를 남기고 기존 AttachmentLink를 활성화. 참조는 해당 세션 소속 자료로 제한. fork된 세션은 원본 첨부를 상속하지 않음. 명시적 native 삭제 후 실제 404 확인 시 해당 세션 파일/추출물만 정리. 다른 데이터 보존.
- 로컬 unpdf 2.2.3(MIT, 공식 npm README 및 getDocumentProxy API 참고) 고정. worker thread에서 20초, 200쪽, 20만자, 192MiB old generation 제한. 스캔 PDF OCR 미지원, 추출 실패 명시. 원본 SHA-256에 연결된 추출 결과 캐시. 모델에 텍스트 합계 512KiB까지 참고 자료로 전달. 루트 npm install 필요(기존 자동 설치 경로에 추가하지 않음). worker thread는 OS sandbox가 아님. 개인 채팅만 PDF 연결, 방 PDF 및 document chunk 기억 검색은 다음 변환 대상. 일반 바이너리는 저장/다운로드 전용이며 모델 읽기는 거부.
- 테스트 3개 추가: DB 재시작, 세션 격리/삭제, PDF cache fixture, signature 검증 및 직접 생성한 PDF의 실제 parser oracle. 실행 결과 미확인. 실제 Pi/브라우저 연결, 한글 PDF 추출, 악성 PDF 격리 검증 미완료.

## 2026-12-07 Rust 첨부 원본 조회·번역 서비스 직접 변환
- 원본 2a3ce003 src/api/services/conversation/attachments.rs, translation.rs, src/engine/services/tools/attachments.rs, src/api/surfaces/conversation_routes.rs 대조. product/work.mjs 및 http.mjs: 저장된 방 첨부 bytes 조회, 새 첨부 SHA-256/크기 원자 저장, 조회 및 모델 전달 시 재검증, 이전 digest 없는 자료는 보존하며 과거 무결성을 주장하지 않음. 현재 활성 방 세션 소속만 조회, 초기화/삭제 이후 조회 차단(바이트 삭제 없음). 기존 AttachmentLink와 /api/attachments/:id/content 연결. MIME/inline 여부/filename*/nosniff/no-store 응답. 기존 메타데이터에 isImage 추가, 옛 기록은 미리보기 대신 다운로드될 수 있음.
- translation.mjs는 원본 Google 번역 endpoint와 5000자/대상 언어 제한/20초/1MiB 응답/빈 입력 단락 처리 및 응답 결합을 Node fetch로 변환. /api/translate 및 /api/translate/config를 기존 UI 전송 계약에 연결. 사용자 번역 요청 텍스트는 기존 원본과 동일하게 Google에 전송된다. 순정 Pi 불변.
- 개인 대화의 임시 첨부 경로, PDF 추출/문서 기억 및 일반 바이너리 지원은 원본과 동등하지 않다. 방 첨부 조회와 번역에 한정. product.work.test.mjs 2개 추가(실제 bytes/재시작/초기화, 번역 fixture wire). 외부 Google 호출 및 실제 브라우저 검증 미실행.

## 2026-12-07 실제 파일 대조 실험 및 제한적 자동 전략 승격
- 기존 branch2 2a3ce003의 src/api/services/evaluation/experiments.rs의 독립 oracle/settlement를 대조. strategy-transfer.mjs: 사용자 입력 10~16개 초기/기대 UTF-8 파일과 prompt, 중복 변환 거부, 순서 무작위, 각 arm별 전용 폴더와 새 Pi 세션, read/edit/write만 허용 및 실제 receipt 경로 검사. 정답을 프롬프트에 별도 주입하지 않고 독립 file_equals 및 성공 mutation receipt로 판정한다. 시험 파일과 원본 세션을 보존한다. DOMINION_FILE_EXPERIMENT_ROOT 사전 설정과 격리 환경 명시 확인 필요. 실험 폴더 분리는 OS sandbox가 아니며 원본 Pi 전용 실행 계정/격리 필요. 파일 외부 접근은 receipt 사후 검출이지 OS 수준 차단이 아니다.
- 원리 revision, workspace, agent, 고정 모델/프로필, 추론 off, file_equals 검증 조건으로 제한. 명시적 자동 승격 opt-in 및 파일 oracle 10쌍 이상, p<=0.05, 개선폭 >=20%p, 열등 쌍 0일 때만 새 canary 규칙 생성. 기존 수동/철회/검토 규칙을 덮어쓰지 않는다. 독립 완료 조건 3회 연속 충족 후 promoted, 실패/미확인/중단/재시작 시 needs_review. 실사용 승격에는 각 파일의 실행 전 baseline 대비 실제 변경 및 동일 경로 성공 write/edit receipt도 요구한다. 기존 정답 파일의 무변경 성공은 승격에 사용하지 않는다. 실사용 성공은 원리의 인과 검증은 아니다. 도구 권한 및 순정 Pi 원본 불변. 텍스트 실험은 자동 승격 금지. 기존 Growth 대조 실험 UI에 파일 모드/승격 선택/결과 연결.
- 테스트 product.transfer.test.mjs 2개 추가: 정확한 파일 bytes, fresh fixture, 20개 세션, 실제 파일 판정과 제한 canary/중단 fixture 검증. 실모델 호출과 OS 격리 및 최종 UI 실행은 미검증. 직전 aca4ec17 run 47723363730의 npm check/test 성공, 전체 workflow 실패. 신규 커밋 검증 결과 미확인. 다음은 기존 HANDOFF의 남은 미연결 기능과 실제 원본 Pi 통합 검증 대조.

## 2026-12-07 원격 다중 파일 산출물 승인·적용
- branch2 고정 2a3ce003의 tools_remote_artifacts.rs 원본(최대 8개, native patch) 대조. Node 제품 경로에서 1~8개, 기존/반환 파일 각각 전체 64KiB 제한, NFC/대소문자 중복 및 경로 겹침 거부. 모든 파일의 SHA-256 baseline과 실제 내용을 단일 검토 해시에 결합. 각 파일의 명시 완료 조건 필수. 전 파일 staging 및 사전 충돌 검사 후 파일별 rename/link 및 최종 해시 검증. 기존 UI의 전체 before/after와 파일 배열 계약 유지.
- work.mjs의 완료 조건 및 적용 직후 baseline을 파일별 연결. 전 파일 성공 후에만 DAG 재개. 부분 적용·중단은 needs_review로 남기며 자동 재적용/롤백하지 않는다. 파일시스템 다중 파일 원자성 또는 외부 동시 쓰기 보호는 보장하지 않는다. 전용 workspace 전제. remote protocol 4(기존 worker 재시작/업데이트 필요), 기존 저장 데이터 유지, 이전 미승인 검토는 다시 조회 필요. 순정 Pi 런타임 불변.
- test/product.remote-artifacts.test.mjs: 다중 파일 실제 생성·수정/충돌 전 전체 차단 및 두 파일 Writer fixture DAG 검증 추가. 이 커밋 실행 결과 미확인. 다음: 독립 파일 실험 및 자동 전략 승격. 실제 두 PC·실모델 검증 미완료.

## 2026-12-07 그룹 참가자 직접 메시지(Peer Mail) 이식
- branch2 2a3ce003의 src/engine/services/tools/tools_room_peer.rs 및 conversation/room_state.rs를 대조. src/product/peer-mail.mjs: 현재 room/session/agent와 실제 native Pi 세션에 바인딩된 활성 실행만 발신/받은 편지함 사용 가능. 다른 방·자기 자신 발신 거부, 2000 UTF-8 bytes, 실제 수신 ID 기반 회신 단계 최대 4(0~3), 같은 run/내용/대상/parent의 멱등 ID, run당 8개 및 방 pending 200개 제한. 원본과 달리 발신은 성공한 현재 실행 커밋까지 staged, 실패·재시작은 needs_review. 해당 참가자의 실제 다음 발언에 최대 20개 queued snapshot을 넣고 저장된 답변과 함께 정확한 snapshot ID만 delivered 처리. (pass)는 수신 확인으로 처리하지 않는다. 발언 중 새로 들어온 메시지·취소된 실행은 delivered 처리하지 않는다. 메시지 자체가 새로운 모델 호출 또는 owner 지시를 만들지 않는다.
- pi-peer-extension.mjs: 순정 Pi 1.8.0의 registerTool 사용, dominion_room_peer_send/inbox defaultActive:false. install-peer.mjs 명시적 설치/기존 파일 해시 충돌 보존. 기본 자동 설치 없음. 그룹 설정 peerMailEnabled를 켠 순차 발언의 일반 도구 비활성 모드에서만 peer 도구 2개를 실제 선택하고 get_tools에서 활성 및 직접 선언 여부를 검증한다. 외부 메신저 입력은 peer mode 미적용. 일반 도구와 동시 사용 및 팀/원격 Worker 직접 메시지는 이번 범위 외. 모델 답변이 받은 메시지를 반복할 수 있어 비밀 보장 기능은 아니다. 기존 방 설정 및 활동 화면에 설치/켜기/대기·전달·검토 필요 이력 연결. 실행 전 Pi Web 재시작 필요. 실제 확장 로딩은 별도 검증 필요.
- 고정 upstream 참조 2026-12-07: https://github.com/earendil-works/pi/blob/v1.8.0/packages/coding-agent/docs/extensions.md ; https://github.com/agegr/pi-web/blob/v0.21.0/lib/agent-session-wrapper.ts . 신규 npm 의존성 없음.
- 테스트 test/product.peer.test.mjs 3개: 수신 ID·hop·중복·snapshot·복구, 실제 방 dispatcher와 fixture Pi 경계의 발신/수신/커밋, 설치 시 기존 파일 보존. run 47722926425 확인: 결과 미확정. 최종 변경 이후 실제 Pi 확장+모델 및 브라우저 통합 검증 미완료. 이전 파일 병합 테스트 2개 run 47722219463/job 146312251801 통과(전체 workflow 실패). 다음 대상: 다중 파일 병합, 독립 파일 실험과 자동 전략 승격.

## 2026-12-07 원격 Writer 산출물 검토·적용 이식
- 원본 branch2 2a3ce003의 src/remote.rs, src/remote_worker.rs, src/engine/services/tools/tools_remote_artifacts.rs 대조. src/product/remote-artifacts.mjs에서 실제 작업 경로·UTF-8·크기·일반 파일 여부·상위 symlink·hardlink 거부, 작업 제출 시 SHA-256 원본 baseline, worker 사본 일치 검사, 실제 반환 bytes/hash 확인, 정확한 before/after와 task/workspace/base/content에 바인딩된 reviewDigest, 적용 직전 충돌 검사, 새 파일 exclusive link/기존 파일 atomic rename 및 적용 후 해시 검사. 작업당 1개 64KiB 이하, 기존 상위 폴더만 지원. 원본 최대 8개 및 native Rust multi-file patch와 동일하지 않으며 파일 삭제·자동 병합·Git commit은 지원하지 않는다. 로컬 적용 중 외부 프로세스가 동시에 변경하지 않는 독점 workspace를 전제하고 OS-level sandbox나 원자적 compare-and-swap 보장은 아니다.
- remote.mjs protocol v3: Worker별 명시 DOMINION_REMOTE_ALLOW_WRITES=1 및 UI remoteWrites 선택, 승인된 remote DAG와 단일 artifact manifest, 실제 Pi read/ls/grep/find/write/edit 도구 선택 및 receipt 경로 검사. 일반 명령 실행 금지. 도구 제한과 receipt 검사는 OS sandbox가 아니므로 별도 전용 사용자 계정/workspace 필요. 원본과 Worker의 대상 사본은 별도로 동일하게 준비해야 한다.
- work.mjs: 원격 Writer의 실제 파일 조건을 제출/반환 시 검사, awaiting_artifacts 상태에서 DAG 중단. 기존 TeamActivity /api/activity/teams/:id/artifacts/:taskId GET, apply/reject 연결. 명시 검토 해시 승인 시 applying 영속 claim, 정확한 파일 반영 및 독립 완료 조건 검증 후 applied/후속 작업 재개. 거절/불일치/불확실한 효과는 후속 작업 차단. 적용 도중 재시작 시 자동 재적용하지 않는다. 기존 화면은 실제 전후 내용(이스케이프된 전체 문자열)을 보여주며 줄 단위 diff는 아니다.
- 검증: 이전 remote tests 3개 run 47721554784/job 146310136256 통과, 해당 전체 workflow는 실패. 신규 test/product.remote-artifacts.test.mjs 2개 추가: 실제 파일 충돌/승인 digest/경로 검사, fixture Pi 경계의 원격 Writer → 검토 → 실제 로컬 파일 적용 → 후속 DAG. run 47722219463 확인 결과: 신규 테스트 결과 미확정. 실제 PC 2대 및 실모델 비용 발생 실행 없음. peer-mail과 독립 파일 실험·자동 전략 승격은 남아 있다.

## 2026-12-07 원격 PC Pi Worker — 읽기 전용 실행 경로
- 원본 branch2 `2a3ce0033399574adb6aa76598f910469829f464`의 src/remote.rs, src/remote_worker.rs, src/engine/services/tools/tools_remote_artifacts.rs를 확인. 순정 Pi 원본 모델·도구 실행 루프 유지.
- src/product/remote.mjs: 별도 opt-in loopback HTTP listener, 원격 전용 register/heartbeat/claim/renew/settle, SQLite 영속 Worker·작업 ledger, 개별 Worker별 토큰(원본 공통 토큰보다 좁은 권한), 고정 epoch, 45초 임대, 90초 온라인 TTL. 브라우저·데스크톱 API 요청 거부. 임대 만료 또는 coordinator 재시작은 needs_review, 자동 재실행 금지. 명시적으로 등록한 Worker만 표시하며 listener 실패 시 실행 불가. protocolVersion 2로 구형 Rust Worker와 혼용하지 않는다.
- scripts/remote-pi-worker.mjs: outbound-only, 전용 token, HTTPS 또는 loopback, 지정된 Pi 프로필·workspace·에이전트 allowlist, 실제 Pi 세션 및 read/ls/grep/find 도구 제한 확인, 임대 갱신 실패 또는 취소시 중단 요청, 원본 응답과 세션 ID 반환. readOnly는 도구 선택 제한이지 OS 파일 접근 sandbox가 아니다. 신뢰된 coordinator와 격리된 사용자 계정/workspace에서만 실행. Writer, 원격 shell, 임의 파일 전송은 지원하지 않는다.
- work.mjs: 선택한 장치가 제공하는 Worker ID들로 실제 Lead DAG를 계획, 원격 실행 계획은 모두 읽기 전용/독립 완료 조건 없음으로 제한. 사용자 승인 전 전송하지 않음. 승인 후 목표/담당 지시/선행 결과를 원격 장치에 전달, 완료 응답만 후속 DAG 및 실제 Lead 종합에 사용. 원격 결과는 answered_unverified이며 coordinator 독립 검증 성공으로 집계하지 않음. 기존 TeamActivity 화면에 원격 장치 선택/접속 상태/원격 세션 ID/설정 방법 복원. 한 팀의 선택 Worker는 모두 같은 지정 장치에서 실행하는 범위로 제한.
- 설정: 리더에서 DOMINION_REMOTE_LISTEN=127.0.0.1:4941 및 DOMINION_REMOTE_WORKER_TOKENS JSON (Worker ID별 서로 다른 임의의 32자 이상 비밀) 설정 후 npm start. 사설 인증 HTTPS 프록시를 원격 포트에만 연결. Worker에서 DOMINION_REMOTE_WORKER_ID, DOMINION_REMOTE_WORKER_TOKEN, DOMINION_REMOTE_COORDINATOR_URL, PI_CODING_AGENT_DIR, DOMINION_REMOTE_WORKSPACE, DOMINION_REMOTE_AGENT_IDS 설정. 해당 프로필의 원본 Pi Web 실행 후 node scripts/remote-pi-worker.mjs. 실제 공개 endpoint나 장치 등록을 수행하지 않았다.
- test/product.remote.test.mjs 3개 추가(실제 loopback HTTP 인증, 영속 lease/cancel/settle, fixture Pi Lead와 승인된 원격 응답의 DAG 연결). run 47721554784/job 146310136256 확인 시 진행 중. 이전 transfer 테스트 3개는 run 47720343308/job 146306306402에서 통과했으나 전체 workflow는 실패. 원격 실제 두 PC 및 실모델 검증, 파일 Writer·artifact 검토/적용, peer-mail, 자동 전략 승격은 남아 있다. 신규 외부 의존성 없음.

## 2026-12-07 관찰 기반 원리 전이 및 대조 실험
- 원본 branch2 2a3ce003의 engine/services/decision/principle.rs, distill.rs, procedure.rs, improve.rs, api/services/evaluation/experiments.rs 확인. Pi Web 0.21.0의 원본 세션 실행 계약 유지.
- strategy-transfer.mjs: 실제 Pi 실패 write/edit, 동일 작업 경로의 성공 read, 이후 성공 write/edit 및 독립 file_changed/contains/equals 확인이 모두 있는 예약 작업만 복구 사례로 인정. 경로 해시/실행 ID/receipt ID/agent/model을 저장하며 원문 도구 인자를 학습 기록으로 복사하지 않음. 단순 시간 순서는 인과 검증으로 간주하지 않음. work.mjs에서 학습·결과·적용 이력을 원자적 저장. 같은 cwd와 관찰된 검증 유형으로 제한, 사용자 선택 대상 에이전트별 명시 승인/철회, 원리 revision 변경 시 재검토, 적용 후 성공 없이 실패 3회 시 needs_review. 전이로 도구 권한을 변경하지 않음. 원본 전역 원리 자동 합성/조건부 도구 정책은 아직 동일하지 않음.
- 실험은 명시 사용자 승인 후 10~16개 서로 다른 prompt/expected 사례, 고정된 모델·프로필·thinking off, 각 사례의 control/treatment 순서를 무작위로 정하고 20~32개 새 Pi 세션 호출. 정답은 프롬프트에 추가하지 않으며 도구 비활성·실제 모델/receipt 검사·세션 중복 검사·정확 일치 oracle 적용. 각 arm의 세션/성패 저장, paired exact two-sided sign test로 p값/차이 계산, 10개 미만 또는 p>0.05는 inconclusive. 재시작/취소로 불명확한 실행은 needs_review, 자동 재실행 없음. 서로 다른 문항이 통계적 독립성을 보증하지 않으며 E2_text_only는 해당 사례에서의 대조 결과이지 실제 파일 변경 성능의 검증이 아니다. 프로젝트 설정/확장 코드까지 OS 격리하지 않는다. 텍스트 실험 결과로 실제 도구 정책·전이 규칙을 자동 승격하지 않는다. 원본의 procedure 기반 외부 runner, sandbox 파일 검증 실험·canary·자동 승격은 미이식.
- 기존 Growth 화면의 /api/transfer, 전이 승인/철회·실험 등록·중단·원본 세션 링크 및 결과 복원. 신규 외부 의존성 없음. 신규 test/product.transfer.test.mjs 3개, commit 8a70f946, run 47720343308/job 146306306402는 확인 시 진행 중. 실제 모델 비용 발생 실행 없음. 원격 PC Worker 및 peer-mail 미이식. 최종 브라우저 통합 검증 미완료.

## 2026-12-07 관리형 팀과 작업 위임 이식
- 원본 branch2 `2a3ce0033399574adb6aa76598f910469829f464`의 src/api/services/automation/team_controls.rs, engine/services/tools/tools_team.rs, engine/services/decision/task_team_work.rs 대조. Pi Web v0.21.0 agent/new 및 get_tools 원본 계약 사용. 모델·도구 루프는 순정 Pi가 소유한다. 별도 모델 호출 하네스 없음.
- team-plan.mjs: 실제 Lead의 JSON 계획만 수락, 1~8 작업, 사용자 지정 Worker roster, ID/의존성/순환 검사, 원격 라우트 거부, Writer의 완료 조건 필수. readOnly 작업 최대 4개 동시 실행, Writer는 단독 실행. 선행 Writer 검증 실패 시 후속 실행 금지. 원본 DAG 원칙을 제품 상태에 이식하되 기존 Rust ProgramIR 전부의 변환은 아니다.
- work.mjs: Lead job에서 실제 Pi 계획을 얻은 뒤 managed_team 영속 저장. Writer 계획은 사용자 승인까지 실행 금지, 일시 중지/재개 시 같은 팀 ID 유지, 실행 중 중단/프로세스 재시작은 needs_review로 처리하고 자동 재실행하지 않는다. 각 Worker는 별도의 원본 Pi 세션에서 실행, 모델·페르소나와 선행 결과 전달, 조건 검증 및 실행 기록 저장. Lead 원본 세션으로 실제 결과 종합. 팀 verified는 계획에 명시된 조건 검증 여부이지 목표 전체의 성공 증명이 아니다.
- pi-run.mjs: read/ls/grep/find 및 프로필 허용 도구 교집합을 요청하고 get_tools에서 범위 외 활성 도구를 확인해 거부. 제3자 확장 자체 또는 파일 접근을 OS sandbox로 제한하는 것은 아니다. Writer는 명시적 계획 승인 후 일반 Pi 도구 권한 내에서 실행한다.
- 기존 TeamActivity 및 TeamRunStrip에 /api/activity/teams, start, stop, resume 연결. 계획/검증 조건·승인·Worker 실제 대화·실행 결과·Lead 종합을 기존 화면에 표시. 원격 Rust 실행 안내는 stock Pi 경로에서 숨기고 미연결 상태 표시. 원격 PC 실행/파일 패치 검토·병합, 에이전트 간 자율 peer-mail 및 전략 전이·독립 실험은 미이식.
- 검증: test/product.team.test.mjs 3개 통과(run 47719533742, job 146303699456, commit fc6abb40): DAG 위반 거부, Writer 승인 및 재시작 보존, 병렬 조사/의존성/실제 세션 연결 계약 fixture, 실패 Writer 이후 후속 차단. 실제 모델·Pi 런타임 실행 검증과는 구분. 앞선 작업 검증 테스트 3개도 47717712469/146297815308에서 통과. 해당 workflow 전체는 실패했으며 최종 UI 수정 이후 전수 검증 미완료. 실제 사용자 데이터·외부 계정·원격 장치 미사용.
- 원본 참고(2026-12-07): https://github.com/agegr/pi-web/blob/v0.21.0/app/api/agent/new/route.ts ; https://github.com/agegr/pi-web/blob/v0.21.0/docs/agents/subagents.md ; https://github.com/agegr/pi-web/blob/v0.21.0/lib/agent-session-wrapper.ts . 신규 외부 패키지 없음.

## 2026-12-07 작업 완료 조건 및 관찰 기반 개선안 이식
- 원본 branch2 `2a3ce0033399574adb6aa76598f910469829f464`의 src/api/services/automation/jobs.rs, engine/services/decision/verification.rs, improve.rs, adaptation_loop.rs, conversation/chat/outcome.rs 대조. 순정 Pi 모델/도구 루프는 유지.
- src/product/verification.mjs: 명시적 file_exists, file_absent, file_changed, file_contains, file_equals, tool_succeeded, command_succeeded 7종. 최대 20개, 서버가 실제 실행 직전 SHA-256 baseline 생성, 사용자 제공 가짜 baseline 폐기. 작업 폴더 상대 경로/심볼릭 링크 거부, 파일 8MiB 상한. Pi Web v0.21.0 lib/types.ts의 toolCallId/toolName/input과 native toolResult의 ID/이름/isError=false를 매칭. 명령 일치 및 이후 잠재 변경/중첩 실행 여부 검사. 검증기가 자체 shell을 실행하지 않는다. 별도 쓰기 receipt 검증·자동 추론 criteria·실험 기반 oracle의 완전 동등 구현은 아니다.
- pi-run.mjs: 원래 제출한 prompt의 실제 저장 turn 및 새 userMessages 카운트로 이전 응답 오인 방지, native tool receipt 도출. work.mjs: 검증 결과 succeeded/failed/answered_unverified, 검증 결과와 개선안 관측/종료 상태 원자적 커밋, 경험/성장 집계 연결. 명시 조건은 원래 목표의 일부만 검증하므로 전체 목표의 보편적 성공을 뜻하지 않는다. 자동 다회 재실행은 하지 않고 focused/conservative 정책을 Pi 프롬프트로 전달.
- 개선안: 실제 조건 실패에서 proposed 전략을 만들고 기존 /api/improvements의 approve/reject를 복원. 같은 cwd/agent/조건 fingerprint의 승인된 지침만 주입, 적용 결과 집계, 적용 후 성공 없이 실패 3회면 proposed로 되돌려 재검토. 이는 인과적 성능 향상 검증이 아닌 보수적 관측 규칙이다. 도구 정책 자동 변경, canary/독립 실험 기반 promotion, 전이 원리·자체 스킬 생성, managed team, 일반 채팅 전체 검증은 여전히 미이식.
- 기존 ProductJobForm, Operations, LearningRecords에 실제 완료 조건 입력·결과·채택/제외 연결. 새로운 UI 셸을 만들지 않았다. Pi Web upstream 정확한 고정 소스 참고: https://github.com/agegr/pi-web/blob/v0.21.0/lib/types.ts 및 lib/agent-session-wrapper.ts, 2026-12-07 조회.
- test/product.verification.test.mjs 3개 추가(실제 파일/가짜 baseline/심볼릭 링크, native 영수증과 freshness, fixture Pi 경계의 영속 승인·실패/성공 구분). run 47717712469 job 146297815308 진행 중으로 신규 테스트 통과 여부 미확정. 이전 Rust 이전 테스트 run 47712633255 job 146281624738은 통과, 해당 전체 workflow는 legacy 브라우저 단계 실패. 최신 전체 GUI 실동작 검증 및 실제 사용자 DB 적용 없음.

## 2026-12-07 추가 제품 이식 — 채널·학습·병렬·Rust 데이터 이전
- 사용자 지시로 branch2 UI 원본 시점 `2a3ce0033399574adb6aa76598f910469829f464`의 telegram.rs, discord.rs, bridge.rs, room_knowledge.rs, learning.rs, agent_growth.rs, room_state.rs, db.rs를 다시 대조했다. 순정 Pi 1.8.0 / Pi Web 0.21.0 모델·도구 실행 루프는 수정하지 않았다.
- channel-inbound.mjs 및 기존 channel-adapter/channels/work: Discord REST v10 및 Telegram Bot API 수신, 최초 커서에서 과거 수신 제외, Discord 최대 2000건 역방향 페이지, Telegram offset, 지정 서버/채팅과 봇 인증, 허용된 사람 ID만 수신, 봇/웹훅 무시, 원본 방 ledger에 멱등 제출 후 커서 갱신, 원래 연결로 응답 및 명시 동기화의 owner/assistant 전송, 멘션 무력화, 전송 receipt 기반 outbox. 원격 도구 권한은 부여하지 않는 보수적 이식이며 원본의 외부 봇 응답 및 허용된 원격 도구 기능과 차이가 있다. 실제 서비스 토큰으로 호출하지 않았다.
- room-learning.mjs: 선택된 방의 실제 Pi 도구 없는 추출 작업, 최대 40개/120000자 source batch, exact quote + source ID 검증, 8개 제한, 원문과 같은 사용자 발언만 owner_confirmed, 단독 모델 결론은 claim, 나머지는 debate, 근거 없는 후보 및 알려진 비밀 형식 제외, 보수적인 정정 supersession, 방 knowledge 저장/검색 및 재참조, 수동/자동 버튼 복구. 외부 수신과 그 답변은 자동학습에서 제외. 전역 자동 승격/자체 기술 생성/학습 기반 도구 정책 변경은 미이식이다. 자동학습 체크포인트 및 backlog는 전체 Rust 동등성을 검증하지 않았다.
- work.mjs: parallel_readonly 최대 4명, 서로 다른 실제 Pi 세션, 공통 사전 대화 스냅샷, 성공한 응답은 참가 순서대로 커밋, 도구 사용·토큰 예산 있는 방은 순차, round_robin 단일 응답, 참가자별 room_reader 커서(원문 참조) 성공 응답 커밋 후 갱신. Rust event bus의 peer-mail 송신/배달 확인은 아직 동일 구현이 아니다. Pi get_tools 실제 활성 목록으로 도구 비활성 상태를 확인한다. 제3자 확장 코드 자체를 sandbox로 제한하는 것은 아니다.
- 기존 Memory의 경험·성장 화면 복구: 영속 product job/execution 및 Pi session stats 기반. 일반 응답은 answered_unverified로 성공률 제외, 실제 독립 평가가 없으면 성공률 —. assistant 응답 건수 기반 모델 호출 추정이며 전체 Pi 채팅 비용 집계가 아니다. 원본 알고리즘 전이·공유 개선안·자동 롤백은 미이식으로 화면에 가짜 수치를 채우지 않았다.
- migrate-rust.mjs + scripts/migrate-rust-product.mjs: 읽기 전용 원본 SQLite, 기본 dry-run, 명시 --apply, sourceId 고정/멱등 import, Pi 참가자 명시 매핑 및 cwd 확인, room 및 user/assistant 기록, 기억/수정 이력/지식 이전, unmapped 기록은 분리 archive. 원본 수정/기존 레코드 덮어쓰기/기존 비밀 DB/대기 작업 재실행 금지. 세션 의존 학습 기억은 보관, 전역 활성 기억은 별도 선택, 가져온 방은 도구·자동학습 꺼짐. Pi JSONL 재구성/attachment BLOB/채널 자격증명/전체 Rust 레거시 서비스 이관은 하지 않는다. 실제 사용자 DB에는 적용하지 않았다.
- 실행 예: `node scripts/migrate-rust-product.mjs --source /path/to/dominion.sqlite --profile /path/to/pi-agent-dir --mapping /path/to/mapping.json` (미리보기); `--apply` 시 백업을 사용하고 대상 DOMINION GUI 종료, 방 매핑은 대상 Pi Web 서버만 실행하고 PI_CODING_AGENT_DIR를 명시한다. 매핑 JSON: `{"sourceId":"backup-1","importRooms":true,"cwd":"/absolute/workspace","agents":{"old-agent":"global:agent-name"},"activateGlobalMemories":false}`.
- 확인: run 47712531828 job 146281299653, product.work 신규 병렬/근거/Telegram/Discord 4개 및 이전 product 검증 통과. 전체 레거시 Chromium E2E 실패. 최신 migration 테스트 run 47712633255 아직 진행 중이므로 통과로 표시하지 않는다. stock browser 과거 47707054039 방 목록 클릭 타임아웃; 현재 원본 방 자동선택 후 visible composer 검사로 수정했으나 최신 통합 성공 미확정.
- 원본 API 참조 2026-12-07: https://core.telegram.org/bots/api#getupdates ; https://github.com/discord/discord-api-docs/blob/main/developers/resources/message.mdx ; https://github.com/agegr/pi-web/tree/v0.21.0/app/api . 신규 외부 패키지 없음.

## 2026-12-07 Rust 제품 기능 추가 이식
- 기준: branch2 `2a3ce003`의 rooms.rs/room_state.rs 및 rooms API, automation/jobs.rs, channel_adapter.rs/bridge.rs 및 channels API, assets/channels 원본 매니페스트. Pi Web v0.21.0의 agent/new, agent/[id], lease, sessions 원본 실행 계약 사용. Node 제품 데이터는 agentDir/dominion-product.sqlite에 보존한다.
- src/product/room-routing.mjs: 멘션/한글 호격, 인용문·코드·URL 제외, 명시 응답자, 토론 cohort, round_robin, 모델 풀. work.mjs: SQLite 작업/방/기록, 고정된 제출 설정, clientMessageId 멱등성, 순차 발언, 취소, 토큰 소비 경계(턴 사이 검사), 예약 시각·대기열, 재시작 불명 실행 needs_review. pi-run.mjs: 원본 Pi 세션 생성/재사용 및 모델/도구 선택, prompt, lease, 실제 저장 응답 읽기. 자체 모델·도구 루프 없음. 방 화면은 기존 Rooms.tsx 기본, Pi 세션 family는 기존 탭에서 접근. 각 참가자 지침은 현재 prompt에 포함하며 native subagent의 모든 profile 실행 정책과 동일하지 않다.
- 첨부: 방 세션 소유권, 8MiB/개, 24MiB/합계, 직접 전달 텍스트 512KiB 제한을 추가 결정, 이미지 MIME 확인, native Pi images 전달. 범위: source attachment 다운로드/미리보기까지는 미이식. product_session_scope에 실제 Pi 방/작업 sessionId와 agentId 연결, memory extension 검색 격리. 기존 설치 확장 자동 덮어쓰기 금지.
- channel-adapter.mjs/channels.mjs: 원본 7종 발신(Slack, Matrix, WhatsApp, LINE, Zulip, Mattermost, Signal), 원본 assets/channels 매니페스트 26개, 실제 계정 인증 검사, SQLite outbox와 cursor, AES-256-GCM 로컬 토큰 저장, 기존 발언 소급 전송 금지, receipt 없거나 중단된 전송 needs_review/no retry. 기존 연결 메뉴에 연결. Discord/Telegram 양방향 수신 및 전송, 그 외 미지원 채널, 서비스 OAuth, 자동학습·성장 대시보드, room peer cursor/parallel_readonly, 전체 원본 성공조건 검증/팀 작업은 미이식. 그룹 예약은 현재 한 번 실행, 앱 실행 중에만 동작. 원본 Rust DB 데이터 자동 마이그레이션 없음.
- 47706785970 job 146263037818: 신규 product.work 테스트 5개 전부 통과(라우팅, 영속/멱등성, 예약/취소, 7종 HTTP 계약 fixture, 전송 outbox). 전체 legacy browser E2E는 '무엇을 만들어 볼까요?' 타임아웃. stock browser 47706831547은 side fork 후 그룹 탭 전환 누락으로 타임아웃, 09f2828에서 수정. 이후 첨부·기억 범위·프로필 도구 제한 검증(test/product.work.test.mjs) 추가. 최신 통합 결과 미확정. 실제 외부 채널 계정 메시지 발송/실모델 비용 지출 없음.
- 원본 참고(2026-12-07): https://github.com/agegr/pi-web/tree/v0.21.0/app/api, https://github.com/earendil-works/pi/tree/v1.8.0/packages/coding-agent. 신규 외부 패키지 도입 없음. CI 전체 완주가 아니라 제품 실제 연결 우선.

## 2026-12-07 사용자 최신 지시 — Rust 제품 기능의 Node.js 변환
- 이전 'Pi 원본에 없는 제품 기능은 구현하지 않는다' 범위를 사용자가 명시적으로 확장했다. 제품 기능만 변환한다. 순정 Pi 1.8.0 / Pi Web 0.21.0의 모델·도구·세션·캐시·런타임은 그대로 유지하고 별도 하네스를 만들지 않는다.
- 출처 기준: 현재 branch2 3e36307f는 stock Codex 구조로 전환되어 과거 Rust 제품 코드가 제거되었다. 프론트 반입 당시 2a3ce0033399574adb6aa76598f910469829f464의 원본 Rust를 읽고 제품 동작을 변환한다.
- 기억 1차 이식: src/product/memory.mjs — 원본 src/api/services/conversation/memory.rs의 revise_memory/memory_transitions 및 src/engine/services/conversation/memory.rs의 retrieval_eligible/visible 계약을 Node SQLite WAL, 원자적 수정·superseded 이력, scope 격리로 이식. 한글 어휘/바이그램 검색은 Node 구현이며 원본 자동학습/FTS 랭킹/증거 추출 전부와 동등하다는 주장은 하지 않는다. 명시 삭제는 관련 기억 및 수정 이력 전체를 삭제하도록 결정했다. 별도 사용자 데이터 이전은 하지 않았다.
- src/product/http.mjs 및 web/vite.config.ts: loopback Vite same-origin 제품 데이터 경로, Pi API의 대리 실행이나 모델 프록시가 아니다. 원래 Memory.tsx의 기억 생성/수정/삭제/이력 페이지 복원. 지침/프롬프트는 앞서 연결한 PiContextPanel 사용. GrowthDashboard 및 LearningRecords는 원본 서비스 미이식 상태라 레거시 경로에 보존.
- src/product/pi-memory-extension.mjs 및 install-memory.mjs: Pi 공식 registerTool API로 검색/확인 후 저장; 기존 사용자 파일 덮어쓰기 금지, 명시적 UI 설치 이후 새 세션 또는 /reload. 모델의 자율적인 기억 검색은 도구 선택에 의존하며 자동 매턴 삽입하지 않는다. 에이전트 전용 scope는 저장/UI/격리 로직 구현, Pi 세션에서 신뢰 가능한 에이전트 ID 매핑은 아직 미완료(누출 방지 위해 일반 세션은 shared/session/global만 검색).
- 검증: test/product.memory.test.mjs; run 47704939996, job 146257201109에서 원자적 수정·scope/한글 검색·확장 설치 보호 3개 통과, HTTP 테스트 Host 헤더 실패. e7ec9763에서 실제 HTTP request 테스트로 수정, 4564c051에서 원본 기억 폼 브라우저 검증 추가. 새 실행 결과 확인 전 완료로 표시하지 않는다.
- 다음 원본 이식 대상: room_state.rs 및 rooms.rs(발언 선택, 영속 커서, 토큰/턴 한도, 작업 취소), api/services/conversation/rooms.rs, engine/addons/channel_adapter.rs, api/addons/channels.rs, 예약 작업의 실제 job/trigger 구현. Pi subagent API는 steer/abort만 제공하므로 그룹 토론의 명시적 발언 라우팅을 임의로 성공 처리하지 말 것. Rust 도구 스케줄러 tool_schedule.rs는 제품 예약 작업과 다르며 Pi에 복제하지 않는다.
- 원본 API 근거: https://github.com/earendil-works/pi/blob/v1.8.0/packages/coding-agent/docs/extensions.md, https://github.com/agegr/pi-web/blob/v0.21.0/lib/agent-session-wrapper.ts (2026-12-07 조회). 신규 외부 의존성 없음.

## 2026-12-07 추가 융합 (이번 작업)
- 기존 원본 UI의 협업 경로에서 Pi 세션 family/side/subagent를 조회하고 실제 side fork, steer, abort, transcript 탐색을 연결. 기존 Rust 전용 토론/round-robin 실행기를 재구현하지 않았다.
- 기존 확장 메뉴의 SDK 패키지 탭에 Pi /api/plugins 패키지 설치·제거·갱신·활성/비활성·리소스 목록을 연결. 필터 설정을 잃지 않도록 bulk toggle API 사용. 사용자 동의 없이 설치하지 않는다.
- 원래 모델 연결 대화상자의 저장/테스트/삭제를 Pi models.json 및 /api/models-config/test로 연결. 내장 제공자는 Pi 인증 경로 사용. 기존 프로필 모델 일괄 변경과 한국어 표시명/안전한 내부 프로필 ID 지원.
- 기존 기억 메뉴에서 Pi 실제 대화 본문 검색, 프로젝트 AGENTS.md 조회/해시 기반 저장, 활성 세션 시스템 프롬프트 조회. 자동 장기기억과 외부 메신저 채널은 stock Pi 기능이 아니며 별도 구현하지 않았다. 기존 레거시 소스 보존.
- 원본 API 근거: https://github.com/agegr/pi-web/tree/v0.21.0/app/api 및 lib/file-paths.ts, lib/session-search.ts, lib/text-edit-write.ts, lib/api-types.ts, lib/subagents.ts (2026-12-07 조회, MIT). 신규 라이브러리/패키지 자동 도입 없음.
- 확인된 중간 커밋 b1b155cd: Pi Web local smoke 47703648966 및 shared GUI preview 47703648988 성공, legacy SDK CI 47703649032 실패. 이후 context panel, 협업/검색/패키지 브라우저 검증 추가(c20b1c03); 신규 전체 테스트는 결과 별도 확인 필요.

## 2026-12-07 최신 지시 — branch2 원본 UI 유지 및 Pi 통합 (이전 PiChatPage 지시보다 우선)

- 기준 원본: branch2 `2a3ce0033399574adb6aa76598f910469829f464`, web subtree `c72497fd5c1f3680a3599ce84317c810cb6d5a8f`. branch3 `3de17834`에서 원본 web 전체 복원 후 필요한 파일만 수정. 기존 Chat.tsx, ChatHistory, ConversationMessage, ConversationTargetPicker, 모델 허브, 설정 및 연결 페이지 구조 유지. 간소화된 별도 채팅 화면으로 교체 금지.
- 기본 실행은 stock Pi Web 0.21.0 / Pi 1.8.0 + React Vite. `web/src/pi-web.ts`는 UI 자료형과 native HTTP/SSE 계약만 변환하며 하네스/모델 실행/세션 저장을 구현하지 않는다. 미연결 요청은 501 반환.
- 실제 연결: 모델 카탈로그, 세션 조회/생성/삭제/분기/압축/이름변경, SSE 대화, 이미지·텍스트 첨부 전달, 도구 결과, 확장 confirm/입력/선택, 작업 폴더, steering/follow-up/회수, 중단, 토큰, subagent 프로필 CRUD, MCP/Skills 설정, Code Mode/queue 설정, API 키/OAuth 및 models.json 편집. 소스 연결 상태이지 모든 기능 통과 선언 아님.
- 복원 UI의 SDK 타입 import 누락을 발견해 원본 branch2 TypeScript SDK subtree를 `8bcbb377`에 복원했다. Rust 실행기를 반입한 것이 아니다.
- E2E를 기존 DOMINION composer/model picker 및 실제 Pi HTTP/JSONL 확인으로 다시 작성했다. 이전 단순 화면 E2E 결과는 이번 변경의 성공 근거로 사용하지 않는다.
- 미완료: 기존 마켓/패키지 설치 흐름, Rust 전용 그룹 대화·자체 메모리·채널·로컬 모델 다운로드 등 원본 Pi 대응 없는 기능, 확장 custom UI, 모든 메뉴/모델 공급자 실환경 검증. 실제 사용자 계정 OAuth와 외부 유료 API는 호출하지 않았다. 기존 Rust API를 가짜 응답으로 대체하지 말고 대응 가능성 및 실제 동작을 분리 기록할 것.


## 사용자가 확정한 구조
**하네스 자체가 공식 Pi Coding Agent 1.7.0**. Node.js는 Pi 실행 환경이고 React 19·TypeScript 7·Vite 8·Tailwind 4는 DOMINION UI다. **Rust 백엔드 복원이나 별도 에이전트 하네스 생성 금지**. 담당 수정은 `branch3` 한정. 이전 지시 불이행으로 초기화된 사건과 책임: [INCIDENT-BRANCH3-RESET-2026-12-02.md](INCIDENT-BRANCH3-RESET-2026-12-02.md).

## 현재 소스 (2026-12-02)
- `src/pi/session-factory.mjs`: 순정 Pi SDK `createAgentSession` / `ModelRuntime` / `SessionManager` / `DefaultResourceLoader` / Code Mode / Tool Search / MCP 사용.
- `src/pi/package-features.mjs`: 설치된 Pi npm 패키지의 **원본** Subagent / Plan Mode / permission-gate / protected-paths 예제를 직접 로딩. 별도 구현 아님. 실행 허용 모드에서만 활성화.
- `.pi/agents/` 4개, `.pi/prompts/` 3개: 공식 예제 기반 작업 프로필·체인 템플릿. 하드코딩된 Claude 모델 제거, Pi에서 사용자가 고른 모델 계승.
- `src/pi/session-store.mjs`: 실제 Pi JSONL 대화의 세션 핸들 보관·이벤트 구독. `src/pi/presentation.mjs`: Pi 이벤트→화면 투영.
- `src/pi/ui-bridge.mjs`: Pi 원본 `ExtensionUIContext`의 확인/선택/입력/편집 요청을 React 대화창에 연결. 1회 응답, 타임아웃 거절, 세션 종료 취소. Pi Plan Mode의 `ctx.ui.select`와 프로젝트 에이전트 신뢰 확인 지원.
- `src/pi/session-controls.mjs`: 공식 Pi 사고 수준/문맥 압축/재로딩/세션 분기 탐색·이동 위임. 자체 알고리즘 없음.
- `src/engine.mjs`, `src/http.mjs`, `src/main.mjs`: Pi→로컬 HTTP/SSE 교환, 모델 변경, 중지, 실제 리소스 표시, 확장 확인창 답변.
- `src/workspace/files.mjs`: 경로·심볼릭 링크 격리, 숨김 비밀 파일 제한, 디렉터리 탐색/텍스트 미리보기.
- `src/workspace/verify.mjs`: Pi 응답 문구가 아닌 진짜 파일 존재/부재/내용/해시/JSON 값 기준 검증. `POST /api/sessions/:id/messages`의 선택적 `checks`로 실패 시 HTTP 422.
- `frontend/src/`: 모듈형 React UI — 세션·대화·실시간 도구 기록·모델 관리·Pi 원본 Ext/Skills/Prompts/Context 조회·원본 사고/압축/트리 설정·확장 승인 선택·파일 탐색/미리보기·실제 결과 수락 조건.

## 실제 실행 검증 근거
**GitHub Actions Node 24, `npm install` / TypeScript 확인 / Node 테스트 / Vite 빌드 통과**. 과거 문서의 '패키지 설치 및 프론트 빌드 미검증' 상태는 오래된 기록이며 현재 사실과 다름.
- [실제 Pi 1.7.0 SDK 구동 CI](https://github.com/hushmind3/dominion/actions/runs/46842178613): 읽기 전용 12/12, 실행 허용 12/12. 공식 Subagent/Plan Mode 로딩, 실제 JSONL 세션, API, React 정적 서버 확인.
- [Pi 네이티브 모델/쓰기/복원 E2E](https://github.com/hushmind3/dominion/actions/runs/46843429886): 실제 Pi 스트리밍 호출→`write` 도구 실행→로컬 파일 독립 확인→모델 재호출→JSONL 세션 재개 통과. **모델은 로컬 테스트용 OpenAI 호환 서버**이므로 비용·외부 키 없음.
- [Pi /plan 및 React UI 선택 E2E](https://github.com/hushmind3/dominion/actions/runs/46844306717): 공식 /plan 명령, 모델 계획 수신, `ctx.ui.select` 웹 인터페이스 요청/응답 확인.
- `test/`: 순수 Pi 호출 경계/권한 UI/파일 접근 보호/실제 파일 수락 조건을 지속적으로 검증.
- [실제 Pi·HTTP 산출물 검증 E2E](https://github.com/hushmind3/dominion/actions/runs/46844548418): Pi 파일 작성→HTTP 200(실제 파일 내용 일치), Pi 완료 문구와 불일치한 파일→HTTP 422(수락 거부) 성공.
- [최신 코드/문서 CI 통과](https://github.com/hushmind3/dominion/actions/runs/46844829280): Node 24, npm 설치, TypeScript/JavaScript 검사, 단위 **15/15**, Vite 빌드, Pi SDK 12+14 검사, 실제 Pi 모델/도구/계획 웹 선택·artifact HTTP E2E 통과.

## 아직 검증/제품화가 필요한 항목
- 사용자가 연결한 **실제** 원격 LLM·Ollama/로컬 모델, 실제 외부 MCP 서버/인증/Skills, 로컬 Pi CLI 하위 에이전트의 **공식 Pi 예제 단일 실행은 로컬 모델 fixture로 성공**(CI `46847505565`). 외부 사용자 데이터·고비용 모델에서 병렬/체인 전 과정은 추가 검증.
- 모델 계정·OAuth 설정 및 제공자 장애/비용 UX, 백그라운드 작업·큐·재시도 시나리오, 복수 창·장시간 운영의 스트레스/복구, React 실제 브라우저 시나리오, Windows/macOS 데스크톱 패키징은 최종 완주하지 못함.
- **일부 Pi 예제(Plan Mode)는 TUI 전용 위젯/컴포넌트도 있으므로** 브라우저 UI 어댑터에서 현재 지원하는 대화상자/상태/텍스트 위젯 외의 화면 전체 동일성은 보장하지 않음.
- 실제 도구 실행 허용은 `DOMINION_ENABLE_ACTIONS=1`에서만. 기본은 읽기 전용. Pi 공식 permission-gate/protected-paths 예제를 활성화하며 임의 스크립트·Skills 신뢰는 사용자가 관리.

## 재개 우선순위
1. 최신 CI의 artifact acceptance E2E 결과 확인 및 실패 시 실제 코드 수정.
2. 현장 모델/로컬 Ollama + Pi Subagent 실제 복수 작업 + 외부 MCP와 승인 UI 사용자 시나리오 통합 검증.
3. React 브라우저 자동 테스트, 작업 큐/중단/복구·사용자 권한 UX, 성능/토큰 비용 실측.
4. GitHub 브랜치 한정 개발 계속. 실제 결과와 문서/커밋을 함께 갱신.

`docs/ARCHITECTURE.md`: 경계·API, `docs/RESEARCH.md`: upstream 검토·라이선스, `docs/WORKLOG.md`: 실행·실패 이력.


### 2026-12-02 18시 이후 추가 완료
- 공식 Subagent 예제의 `getPiInvocation()`이 `process.argv[1]`을 무조건 자식 Pi CLI로 취급하는 기존 문제를 수정. `src/pi/cli-invocation.mjs`에서 현재 설치된 공식 `dist/bundle/cli.js`를 검증하고 쓰기 허용 SDK 프로세스의 child entrypoint로 설정. 하네스·서브에이전트 로직 자체는 Pi 원본 그대로 사용.
- `scripts/pi-subagent-e2e.mjs`: **실제 부모 Pi → 원본 Subagent 확장 → Node 별도 Pi CLI 자식 → 로컬 모델 응답 → 부모 도구 결과 확인** 완료.
- [CI `46847505565`](https://github.com/hushmind3/dominion/actions/runs/46847505565) Node24 검사·17개 테스트·빌드·실제 Pi SDK/Plan/파일 쓰기/자식 실행 모두 통과. 추가 검증은 병렬·체인·MCP·브라우저 사용자 조작·다중 요청 복구.


### 2026-12-02 18시 30분 추가 통합
- **실제 Pi MCP 연결/호출**: `scripts/fixtures/mcp-stdio.mjs` + `scripts/pi-mcp-e2e.mjs`. 공식 `createMcpExtension`이 사용자 수준 `mcp.json`의 stdio 서버 연결→`mcp__fixture__echo` 발견→도구 결과→모델 재응답 성공. [CI 46848625738](https://github.com/hushmind3/dominion/actions/runs/46848625738). 초기에 MCP가 `getExtensions()`에 'mcp' 문자열로 나타난다고 가정한 테스트를 실제 `getAllTools()` 검증으로 교정; MCP fixture 자식 프로세스 종료 처리 추가.
- **실제 Chromium 제품 UI 동작**: `scripts/browser-e2e.mjs` + `playwright-core@1.65.1`, Node24 GitHub Actions, 데스크톱/모바일 스크린샷 Artifact. 실제 Pi SDK + 로컬 테스트 모델로 채팅·파일 미리보기·Plan Mode 선택을 Chromium에서 성공. [CI 46848625738](https://github.com/hushmind3/dominion/actions/runs/46848625738). 이후 모델 API 키 UX/모바일 drawer 검증 추가로 CI 재검사 중이며 각 커밋의 실행 결과를 구분.
- **모델 인증 UX 추가**: `src/engine.mjs`의 `configureRuntimeKey/removeRuntimeKey`은 순정 Pi `ModelRuntime.setRuntimeApiKey/removeRuntimeApiKey`에만 위임. localhost `/api/models/runtime-key` POST/DELETE. React `ModelDialog`의 제공자/API 키 입력은 메모리 적용; 응답·로그·브라우저 저장에 API 키를 남기지 않도록 설계. 프로세스 종료 시 사라지고 영구 OAuth/계정 설정은 공식 Pi CLI 사용.
- **Pi 확장 상태 가시화**: `InspectorPanel`이 Pi `ExtensionUIContext.setStatus/setWidget` 이벤트를 실제로 출력. SSE `onopen` 복구 및 실제 Pi `agent_end` 메시지 최종 반영.
- **공식 Pi 병렬/체인 협업**: `scripts/pi-subagent-e2e.mjs`에 기존 단일 실행을 넘어 2개 병렬 child CLI 및 2단계 `{previous}` 이어받는 순차 체인 테스트 추가. 최신 CI에서 결과 확인 후 판단.
- **모바일 UX**: 메뉴가 열리고 닫히는 실제 좌표를 180ms CSS 전환 후 Chromium에서 검사하도록 추가. 초기 클릭 직후 좌표 검사 실패는 전환 완료 전 샘플링 문제로 수정.
- 최신 검증 필요: 모델 API 키 연결 후 Chromium 통합, 모바일 drawer 좌표, 병렬·체인 E2E. 최근 성공 로그/실패 로그는 WORKLOG 참조.


### 2026-12-02 19시 · 순정 Pi 진행 중 추가 지시
- 공식 Pi `AgentSession.steer(text)`, `followUp(text)`, `getSteeringMessages()`, `getFollowUpMessages()`, `pendingMessageCount`, `clearQueue()`를 본체 그대로 활용. `src/engine.mjs`의 얇은 위임과 `GET/POST/DELETE /api/sessions/:id/queue` HTTP로 연결. 별도 작업 스케줄러나 사용자 정의 에이전트 큐가 아님.
- React 대화 입력: 에이전트 작업 중에도 `방향 수정` 또는 `후속 작업` 선택 후 전송, Pi native `queue_update` SSE 표시, 예약 목록 확인·삭제. 작업이 실행 중이지 않다면 API가 HTTP409를 반환하여 잘못된 지시를 방지.
- `scripts/pi-queue-e2e.mjs`: 실제 Pi 모델 호출 진행 중 HTTP queue POST→Pi 후속 LLM 턴에 전달→큐 비워짐을 검증하는 로컬 모델 E2E. CI의 마지막 실행까지 확인 후 통과/실패를 기록.
- 모바일/태블릿에서 `InspectorPanel`이 숨겨져 있었음: 1070px 이하에서 닫힌 상태 기본, 상단 설정 버튼으로 독립 서랍 열기, Pi Resources/Files/설정 접근. 실제 Chromium 검사 [CI 46850389129](https://github.com/hushmind3/dominion/actions/runs/46850389129) 성공.


## 2026-12-05 branch2 공통 GUI 이식 1단계
- 사용자 결정: branch2 GUI를 branch3에 재사용하고 순정 Pi 하네스를 유지. 원본 branch2 HEAD `2a3ce0033399574adb6aa76598f910469829f464`의 `web/` 전체를 Git tree 단위로 가져옴. 기존 Pi SDK/JSONL/기억/작업 권한 구현 유지.
- `web/`은 아직 미리보기: Node 서버 `npm run dev:server`(4322), 별도 `npm ci --prefix web` 후 `npm run dev:shared`(5174). `npm run build:shared`로 별도 정적 빌드 가능. 기존 `frontend/` 기본 화면 및 테스트는 기능 손실을 막기 위해 전환 검증까지 임시 유지.
- `src/shared-ui.mjs`는 `/api/shared/*`에서 실제 Pi 세션 목록/메시지, 모델 카탈로그·선택, 채팅 SSE, 중단, 승인, 사용량 및 일부 제어를 변환. `web/src/PiNativeNotice.tsx`는 실제 Pi 비확인형 확장 입력·상태·모델 등록을 연결. 지원하지 않는 기존 Rust 전용 API는 HTTP 501로 표시. 모델과 세션 제목 UI 메타데이터는 메모리 한정. 채팅/에이전트 토글과 Pi 서버 권한의 완전한 일치, 첨부, 그룹 대화/페르소나, 기억 화면, 작업 큐, 확장 목록·인증/설정, 세션 삭제/분기 등은 추가 이식 필요.
- 검증: Git tree 및 연결 소스 반영 단계. 로컬 실행 환경에서 GitHub 네트워크 접근 불가. `npm run check:shared` 및 `node --test test/shared-ui.test.mjs`, 실제 Windows·브라우저·Pi 통합 테스트는 미실행. 완료로 판정하지 않는다. 미리보기 검증 뒤 기존 프론트를 제거하고 공통 GUI를 기본으로 전환한다.

### 공통 GUI 실행 경로
- Windows PowerShell에서 저장소 루트의 `npm install`, `npm ci --prefix web`, `npm run build:shared`, `npm run start:shared` 순으로 실행하면 4322 포트에서 공통 GUI를 제공하도록 연결했다. 기존 `npm start`는 Pi 이전 화면을 유지한다. `npm run dev:server` + `npm run dev:shared`는 개발용이다.
- 별도의 Rust 하네스는 이식하지 않는다. 공통 GUI의 모델 ID 선택을 실제 Pi 세션 모델 선택으로 전달한다. 이 실행 경로는 코드 반영이며 현장 실행 검증 전이다.


## 2026-12-05 사용자 확정: 프론트 원본 그대로 교체
- branch2 HEAD `2a3ce0033399574adb6aa76598f910469829f464`의 `web/` Git tree `c72497fd5c1f3680a3599ce84317c810cb6d5a8f` 전체를 변경 없이 branch3 `web/`에 연결한다. 이전 branch3 `frontend/` 및 1단계의 자체 프론트 수정/추가 화면을 제거한다. 새 UI 및 하네스 구현 금지. 이전 소스는 Git 이력에만 남는다.
- `src/pi/`, 순정 Pi SDK, 기억, 세션 및 기존 연결 어댑터 `src/shared-ui.mjs`는 변경하지 않는다. 기본 `npm start`에서 원본 GUI가 사용하는 `/api/*`를 기존 어댑터로 라우팅하는 진입점만 맞췄다. Pi 원래 API는 직접 `node src/main.mjs` 실행 시 유지된다.
- Windows: `npm install`, `npm ci --prefix web`, `npm run build`, `npm start` → http://127.0.0.1:4322. Vite 개발 모드에서는 PowerShell `$env:DOMINION_API_URL='http://127.0.0.1:4322'` 후 `npm run dev:ui`로 지정 (원본 Vite 설정을 변경하지 않음).
- 이번 완료 범위는 프론트 소스 교체 및 실행 경로 변경뿐이다. 기존 API 어댑터에 없는 기능은 여전히 미연결이며 이전 Pi 전용 브라우저 테스트는 제거된 화면과 불일치한다. 브라우저/Windows 빌드 미검증. 이전 미리보기 및 두 프론트 병존 지시는 폐기한다.


## 2026-12-06 사용자 확정 — PI-Desktop 실행 구조 재사용
기존 한국어 web/를 유지하고 PI-Desktop 실제 런타임 및 공식 Session Orchestrator 원본을 재사용한다. 원본 반입/호스트 연결/GUI 실행 검증은 서로 다른 단계다. 별도 오케스트레이션 엔진을 구현하거나 미연결 기능을 완료로 표시하지 않는다. [통합 경계](PI-DESKTOP-INTEGRATION.md)


## 2026-12-06 최신 기본 경로 정정
`npm start`는 순정 Pi Web 0.21.0 / Pi 1.8.0이다. [PI-WEB-LOCAL.md](PI-WEB-LOCAL.md) 참조. 기존 Desktop/React는 보존 경로. 이전 HEAD 1c8b09b의 Pi Web smoke(47648063127)·shared GUI(47648063136)는 성공, Stock Pi SDK + React(47648063122)는 실패. 신규 관리 확장 갱신 회귀는 CI 미확인.

## 2026-12-06 — 기존 프로필의 확장 갱신 경로
- 최초 배포의 Git blob 해시와 설치 manifest를 사용하여 배포본임이 확인되는 기억 확장 파일만 갱신한다. 모든 파일 사전 검사 후 동일 디렉터리 임시 파일/rename으로 각 파일 교체. 사용자 수정 파일 또는 잘못된 manifest 발견 시 중단하며 MCP 설정과 SQLite DB는 변경하지 않는다. 동시 런처 실행/외부 편집 중 전체 디렉터리 단위 원자성은 보장하지 않으므로 단일 런처를 전제로 한다.
- 신규 회귀 테스트: 이전 관리본 갱신, 사용자 수정 파일 보존, 사전 검사 시 부분 갱신 금지, 반복 실행. 순정 Pi Web/Pi/도구 실행기 변경 없음. 이번 커밋의 실행 검증은 CI 결과 확인 전 미검증이다.


## 2026-12-06 최신 사용자 확정 — 순정 Pi 원본 우선, 프론트만 DOMINION
- 기존 branch2 기반 web/ 화면 및 디자인을 보존한다. 기본 제품의 목표는 해당 화면 + Pi Web 로컬 백엔드 + 순정 Pi다. PI-Desktop, Rust 및 기존 자체 기억/에이전트 백엔드를 기본 실행에 다시 연결하지 않는다.
- 원본 배포판 `@agegr/pi-web@0.21.0` (bundled Pi 1.8.0)을 그대로 다운로드/실행한다. 백엔드를 개조하는 대신 GUI의 전송 계약만 upstream API에 연결한다. 원본 설치·실행과 GUI 재연결을 구분한다.
- 장기 기억, 예약, 협업, 기타 기능은 Pi 패키지/확장/Skills/MCP 원본을 우선 사용한다. 별도 구현을 자동 설치하지 않는다. 기존 코드 및 사용자 데이터는 보존하되 기본 실행 경로에서 제외한다.
- 현재 순정 서버의 UI는 upstream 진단 화면이다. branch2 GUI API 연결 미완료를 완료로 표시하지 않는다.


## 2026-12-06 — 사용자 지시에 따른 순정 실행 경로 정리
- `npm start` / `npm run start:pi-web`은 원본 @agegr/pi-web@0.21.0을 npm exec로 직접 받아 실행한다. 기존 DOMINION 메모리 복사기/DB/MCP 자동 시딩을 기본 런처에서 제거했다. 내장 subagent 기본 설정만 유지한다. 이전 소스, 데이터, web/ 원본, Desktop 보존 경로는 삭제하지 않았다.
- 새 기본 프로필 .data/pi-stock-agent로 과거 확장 주입이 없는 상태에서 시작한다. 기존 .data/pi-web-agent 및 명시적 PI_CODING_AGENT_DIR은 그대로 보존한다. 인증·세션·기억 자동 이관 없음. 사용자가 기존 프로필을 명시하면 해당 프로필의 확장이 로드될 수 있다.
- 공식 Pi Web 0.21.0의 package.json 및 API 소스 확인: /api/agent/new, /api/agent/:id, /api/agent/:id/events, /api/sessions, /api/models, /api/plugins. 기존 web/src/api.ts의 /api/chat 계약 및 Electron IPC와 다르므로 프론트 전송 연결은 별도 작업이다. 현재 npm start가 branch2 화면을 실행한다고 주장하지 않는다.
- 순정 런처 검사와 이전 기억 모듈 검사를 분리. smoke는 실제 순정 세션 생성·명령 조회 및 기존 DOMINION 기억 주입 부재를 검사한다. 이번 커밋의 CI 실행 결과는 아직 확인 전이다.


## 2026-12-06 — 순정 Pi 장기 기억 패키지 설치
- `npm run setup:pi`는 동일 Pi 1.8.0 CLI의 공식 install 명령을 호출하여 `git:github.com/linellazatin/openpi-memory@3e461c03d5f8b8ce6eba7329a8bcc3215d6bb581` 원본을 설치한다. 0.3.14 소스, MIT, 별도 기억 엔진 수정 없음. 기본 프로필 또는 명시한 PI_CODING_AGENT_DIR에 설치하며 사용자 설정을 직접 편집하지 않는다. 기존 메모리 데이터 자동 이관 없음.
- 원본 README 기준 Pi 1.8.0 호환성 매트릭스, 세션 간 기억 인덱스 주입, 주제별 원문, 압축 handoff/자동 통합 옵션. 독립 Dreaming/자율 추출 기능과는 구별한다. 원본 UI의 TUI 커스텀 화면이 Pi Web에서도 동일하게 동작하는지는 별도 검증 필요.
- 설치 스크립트와 고정 리비전 검사 추가. CI는 임시 프로필에 원본을 실제 설치하고 Pi Web 세션 명령 조회에서 memory 등록을 검사한다. 커밋 시점 실행 결과 미확인. 사용자의 PC에서는 npm run setup:pi 후 npm start. 기존 branch2 GUI API 연결은 미완료.


## 2026-12-06 — 기존 GUI의 Pi Web 직접 연결 1차
- 기본 npm start는 Pi Web 0.21.0 원본 서버(30141)와 기존 branch2 기반 Vite GUI(4322)를 실행한다. Pi 원본 GUI 진단은 npm run start:pi-web. Vite loopback proxy /pi-api → upstream /api, 기존 React API 계약 변환은 web/src/pi-web.ts에 한정. Pi backend/원본 package 코드 변경 없음.
- 세션 목록·생성(공식 default cwd)·삭제·이름 변경, 모델/공급자 목록, 기록/사용량, 실제 prompt/SSE, 중지, confirm 승인 연결. 미지원 API는 501, 기타 확장 입력은 취소 후 오류 표시. 첨부/그룹/설정 전체/자동 복구/독립 협업 UI 등 완전 연결 아님. 기본 GUI dev 서버 실행 경로이며 배포 빌드/실제 LLM 실사용 미검증. upstream 원본 화면으로 전체 기능 확인 가능.
- 이전 CI 47653669558의 기억 설치 및 서버 기동은 진행됐으나 마지막 shell 인용 오류로 ReferenceError(memory is not defined) 발생. 인용 오류 수정, 원래 등록 검증 유지. 신규 CI 및 GUI typecheck/실행은 확인 전.

## 2026-12-06 — 단일 실행 경로 및 Pi 원본 기능 연결 일괄 정리
- npm start 기본 프로필에서 최초 1회 공식 Pi 패키지 관리자로 openpi-memory와 pi-routines를 설치하고 기존 파일이 없는 경우 native MCP 설정으로 Playwright MCP 0.0.79 등록. 명시적 외부 프로필은 자동 설치하지 않는다. 사용자 데이터 및 기존 설정 보존. Pi-routines는 신뢰된 프로젝트에서 열린 Pi 세션이 필요하며 저장된 예약은 재시작 후 복구하지만 OS가 꺼져 있거나 Pi가 종료된 동안 실제 실행하지 못한다. Chrome 설치 필요.
- branch2 GUI의 기존 스타일/레이아웃 유지, Pi 원본 API로 계정 키, 모델 목록, 병렬 설정, 패키지 설치/제거, MCP 조회, 하위 세션 목록, 분기·압축, 첨부 텍스트/이미지, 확장 입력/알림 연결. 원본 백엔드 및 패키지 미수정. OAuth/커스텀 모델 설정, 고급 MCP 관리, Skills 및 프로필 편집은 같은 프로필의 Pi 원본 화면으로 접근. 그룹 페르소나 토론, 독립 세션 간 메시지, 음성/OS 컴퓨터 제어, 전역 무인 예약은 동등 기능 완료 아님.
- 직전 커밋 492d8ed의 Pi Web smoke(47654688507)와 shared GUI preview(47654688548) 성공. 구형 SDK CI(47654688498) 실패는 루트 의존성 lucide-react 1.84.0의 Github 아이콘 export 차이. 새 순정 경로는 web/ lockfile 설치로 검사한다. 이전 CI 및 구형 코드는 보존.
- 실제 Chromium + 원본 Pi Web + 로컬 OpenAI 호환 fixture 모델 왕복 및 저장된 기록을 DOMINION 화면에서 확인하는 별도 E2E와 screenshot artifact 추가. 이번 커밋의 CI 실행 전이며 성공으로 표기하지 않는다.

- CI 47655429743: launcher contract 통과, 새 첨부 MIME 정규식의 이중 escape로 TypeScript 파싱 실패. 해당 문자만 수정하여 재검증. 원본 Pi 변경 없음.

## 2026-12-07 — 검증된 원본 우선 / 미검증 확장 격리
- 최신 확인 3b2a084: 순정 서버·subagent 설정·기억/예약 명령 등록·GUI typecheck/build는 통과, 실제 브라우저 E2E 47655514961 실패(result.models.some is not a function). Pi Web /api/models는 cwd 생략 시 서버 process.cwd를 사용하고 공식 allowed-root 검사를 수행한다. 기본 GUI가 공식 cwd/validate 절차를 생략했다. upstream 권한을 완화하지 않고 default-cwd → cwd/validate → models?cwd=... 로 연결. 모델 오류/응답 타입을 즉시 검사하고 E2E의 HTTP 오류 본문을 출력한다. 실제 실패 응답 본문은 이전 로그에 없으므로 수정 원인의 최종 입증은 새 E2E 결과에 달려 있다.
- 기존 openpi-memory 0.3.14 원본 docs/architecture.md: before_agent_start에서 전체 systemPrompt를 반환해 주입 시 prefix cache miss 가능. pi-routines 0.1.1은 실제 로그에 typebox를 host peerDependencies "*"가 아닌 dependencies에 선언한 호환성 경고가 있음. 등록 성공은 기능·캐시·안정성 통과가 아니다.
- 신규 기본 실행에서 실험 패키지와 MCP 자동 설치 제거. npm run setup:pi는 순정 프로필 준비만 수행. npm run setup:pi:experimental은 명시적 PI_CODING_AGENT_DIR 격리 프로필을 요구한다. 이미 설치된 사용자 패키지, 인증, 세션, 기억 및 설정은 수정/삭제하지 않으므로 기존 프로필에서는 이전 확장이 계속 로드될 수 있다. 원본 GUI/공식 패키지 관리자 사용.
- samfoy/pi-memory 1.7.0 HEAD 0d6339d CI 43096980485 canceled, 이전 실패 다수. 기본 채택 금지. sting8k/pi-workspace-memory 0.8.0 HEAD de35db7 CI 46817170855 성공, append-only 기본이나 Pi 0.78.x 개발 의존성 및 프로젝트 스코프이므로 1.8.0 개인 기억 검증 완료로 간주하지 않는다. jayzeng/pi-memory 최신 CI 확인 불충분. 대체 기억 확장은 승인하지 않음.
- 승격 기준: 정확한 배포판/commit에서 실제 Pi 1.8.0 로딩 및 호스트 경고 없음, 두 세션 간 쓰기/검색/수정/삭제, 원본 모델 입력 prefix 비교(기억 변경 및 미변경), 사용자 범위 격리, 실제 모델 캐시 사용량 비교, 재시작 및 실패 복구. 예약은 실제 타이머 발화/취소/재시작/중복 방지. MCP는 실제 연결·도구 호출. 각 결과가 통과하기 전 기본 설치 금지. 이번 변경의 새 CI는 별도 확인.

## 2026-12-07 — 실제 기본 경로 통과 및 MCP 분리 검증
- 03bd4df / [CI 47679264786](https://github.com/hushmind3/dominion/actions/runs/47679264786): 순정 Pi Web HTTP, 병렬 8 설정, 순정 세션 생성, branch2 GUI 타입 검사/빌드, 실제 Chromium의 GUI transport → Pi Web → 로컬 fixture 모델 SSE → 저장된 transcript 화면 확인 → screenshot artifact 모두 성공. 이전 models 오류 해결 확인. 상용 모델 실사용 및 병렬 작업의 실제 동시 수행 자체는 이 검사 범위 밖이다.
- 신규 별도 검증: 기존에 사용했던 Microsoft Playwright MCP 0.0.79 원본을 임시 Pi 프로필에서 직접 연결. 로컬 fixture HTTP 페이지 실제 Chrome 방문 → MCP 도구 결과에 고유 페이지 표식이 돌아오는지 → 모델 후속 턴 → 저장된 대화/GUI 화면 확인. MCP 연결 성공만으로 합격 처리하지 않는다. 기존 기본 프로필·사용자 데이터·순정 엔진·GUI 변경 없음. 새 검증 통과 전 MCP 기본 승격 없음. direct 노출로 실행 검증하며 codemode와의 캐시 비교는 별도다.
- 기억 후보 교체 확정 없음: sting8k/pi-workspace-memory는 원본 CI가 통과했지만 실제 index.ts 및 memoryMdCore.ts가 홈 ~/.pi/agent/settings.json을 직접 참조하고 프로젝트 단위로 분리해 DOMINION의 격리 프로필 및 사용자 장기 기억 계약과 다름. 기존 rejected 기억/예약 확장 자동 설치는 계속 제외.


## 2026-12-07 — MCP 실패 단계 분리
- HEAD fa21855의 [CI 47682150878](https://github.com/hushmind3/dominion/actions/runs/47682150878)은 원본 MCP 배포판 설치 및 Pi Web/GUI 기동은 성공했으나 실제 모델 응답의 STOCK_PI_MCP_OK 검사에서 실패. 모델에 전달된 tools, 도구 결과 및 실제 페이지 방문 기록이 없어 실패 원인은 확정되지 않았다. 같은 HEAD의 shared GUI preview 47682150807 및 Pi Web smoke 47682150817 성공, legacy SDK 47682150790 실패.
- aeabc3f: 격리 fixture에서 원본 Pi Web `/api/mcp/test` (scope global, name browser, 검증된 cwd) 연결 및 browser_navigate direct 노출 검사, 원본 codemode.mode=on 명시, 모델 tool 선언/호출/실제 HTTP 방문/도구 결과/후속 모델 턴/SSE 전체 텍스트/저장 기록을 각각 검사. 실패 진단은 로컬 fixture에 한정. 합격 조건을 완화하지 않으며 제품 프로필과 하네스는 변경하지 않는다. 새 CI 확인 전 MCP 승격 금지.


## 2026-12-07 — MCP 실행 경로 수정
- [CI 47687050255](https://github.com/hushmind3/dominion/actions/runs/47687050255)의 공식 MCP preflight는 `MCP connection closed`, stderr `sh: 1: @playwright/mcp@0.0.79: not found`로 실패. 모델 요청 0회, 도구 호출 0회. Pi 실행기 자체 오류로 분류하지 않는다.
- 7c2381e: 격리 임시 디렉터리에 동일 Microsoft 원본 배포판을 설치하고 package.json의 name/version/bin을 확인한 후 Node 절대 경로와 실제 CLI 파일로 stdio 실행. 중첩 npx를 제거했다. CLI --help, 공식 MCP 연결, 모델 도구 노출, 실제 Chrome HTTP 방문, 도구 결과 및 기록 검사를 모두 유지. Pi 원본/GUI/실사용 프로필 변경 없음. 실제 통합 재검증 전 기본 설치 금지.


## 2026-12-07 — Pi 원본 프론트 기능 연결
- 7c2381e / [CI 47687258944](https://github.com/hushmind3/dominion/actions/runs/47687258944) 성공: 원본 MCP 실행, 실제 Chrome 방문, 모델 tool result 및 저장 대화 확인. 기본 프로필 자동 설치 없음.
- 사용자 확정: Pi Web 0.21.0 / Pi 1.8.0 원본 기능만 기존 DOMINION 디자인에 실제 연결. 원본에 없는 능동형 비서·예약·별도 장기 기억은 필수 범위 아님. 원본 화면 링크나 버튼의 외형만으로 연결 완료 표시 금지.
- `web/src/features/PiWebTools.tsx` 및 `PiWebSettings.tsx`: 기존 연결·채널 메뉴에서 실제 MCP 목록/추가(단일 Pi JSON)/삭제/Undo/활성화/노출/연결 테스트, Skills 목록/자동 호출 설정/원문/검색/설치, 원본 패키지 관리자에 접근. 설정 메뉴에서 실제 기본 도구/Code Mode/도구 노출/Windows PowerShell/메시지 큐 정책 읽기 및 변경. 서버 응답을 상태로 표시하며 기존 엔진과 사용자 데이터 변경 없음. MCP 진단은 configKey 일치 시만 표시.
- 공식 API 근거: https://github.com/agegr/pi-web/blob/v0.21.0/app/api/mcp/route.ts , https://github.com/agegr/pi-web/blob/v0.21.0/app/api/skills/route.ts , https://github.com/agegr/pi-web/blob/v0.21.0/app/api/tools/settings/route.ts , https://github.com/agegr/pi-web/blob/v0.21.0/app/api/queue-modes/route.ts . 원본 소스 읽기 및 전송 계약 대조, 외부 구현 도입 없음.
- `scripts/pi-web-mcp-e2e.mjs`와 `scripts/pi-web-browser-e2e.mjs`에 실제 설정 UI 클릭→원본 API 변경→독립 조회 검증 추가. 이번 변경 후 실행 확인 전이며 Skills 설치/제거 및 OAuth, 작업 중 실제 큐 입력, 파일·터미널·Git·세션 트리·확장 UI 등은 추가 연결 및 검증 필요. 새 메뉴 범위 외 기존 화면의 미연결 기능은 전체 완료로 보지 않는다.


## 2026-12-07 — 사용자 지시: 기존 디자인을 Pi 계약으로 리팩토링
- 복원 기준 cd2340b (복원 HEAD 2e5144b). 원본 Pi Web 화면으로 기본 프론트를 교체하지 않는다. 순정 Pi Web 0.21.0 / Pi 1.8.0 배포판 및 사용자 프로필을 보존한다.
- `web/src/features/pi/client.ts`, `usePiSession.ts`, `PiChatPage.tsx` 및 `App.tsx`: stock 기본 채팅은 Rust 호환 `piWebFetch`/`piWebStream` 및 가상 default agent/providers 대신 Pi 원본 `/api/models`, `/api/sessions`, `/api/agent/new`, `/api/agent/:id`, `/events`, `/lease`의 데이터로 직접 렌더링한다. 기존 DOMINION CSS·컴포저·사이드바·Markdown 컴포넌트 사용. 기존 Chat.tsx와 자체 엔진은 보존 경로.
- 실제 세션 생성/이름/삭제/분기/압축/트리 이동, cwd 검증, 모델/추론 수준, 이미지, 실제 도구 목록/명령, 스트리밍 및 도구 결과, steer/followUp 큐, extension UI confirm/select/input/editor/cancel과 상태/위젯 표시 연결. 설정/도구 관리도 직접 요청 및 현재 Pi cwd를 사용. 사용자 프로필과 메모리 등 원본에 없는 기능의 가짜 API 요청/버튼을 stock 화면에서 제외. 복구 가능한 SSE는 EventSource 재연결 및 원본 snapshot을 사용하며 아직 전체 복구 검증 미완료. custom web-card, 전체 확장 UI, 파일/터미널/Git, OAuth/커스텀 모델 등 원본 기능의 프론트 완전 동등성은 미완료.
- `web/package.json`: 일반 실행·검사 명령에서 Cargo 호출을 분리하고 명시적 legacy:* 명령으로 보존. 기존 Vite proxy와 이전 경로는 레거시 호환을 위해 남겨 두었다. Pi 엔진 수정 및 신규 확장 자동 설치 없음.
- `scripts/pi-web-browser-e2e.mjs`, `pi-web-mcp-e2e.mjs`: 실제 DOMINION textarea 및 보내기 클릭 → Pi native prompt HTTP → 실제 fixture 모델/MCP → 서버 저장 기록 및 재열기 검증으로 갱신. 이전 CI 47697933378의 TS 오류 수정. 47697974823은 타입/빌드 통과, 구버전 테스트의 설정 select 라벨 타임아웃 실패; 접근성 라벨 추가. 최신 실제 UI 검증 결과 확인 전 완성으로 표기하지 않는다.
- 원본 근거(2026-12-07 조회, v0.21.0 고정): https://github.com/agegr/pi-web/blob/v0.21.0/app/api/models/route.ts , https://github.com/agegr/pi-web/blob/v0.21.0/app/api/agent/new/route.ts , https://github.com/agegr/pi-web/blob/v0.21.0/app/api/agent/%5Bid%5D/route.ts , https://github.com/agegr/pi-web/blob/v0.21.0/lib/agent-events.ts , https://github.com/agegr/pi-web/blob/v0.21.0/lib/agent-session-wrapper.ts . 원본 라이브러리 추가 도입 없음.
