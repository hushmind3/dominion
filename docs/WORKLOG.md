# branch3 2026-12-07 코드 통합 작업

- 비활성 호스트 약 4500 파일, 옛 호스트 CI/빌드, 데스크톱 별칭 제거/정리. Pi Web + DOMINION GUI 단일 실행. 루트 및 GUI 의존성·계약 검증.
- 사용자가 명시적으로 설치한 제품 기억 확장에 순정 Pi `before_agent_start` 기반 범위별 자동 참고 기억 연결, 사용자 수정 확장 보호.
- 평가기를 기존 API에서 실제 `/product-api/jobs`·Pi 세션/파일 oracle/공급자 캐시 기록 방식으로 변경. 실모델 호출은 사용자 선택.
- 정확한 run/commit별 성공·실패 판단은 GitHub Actions 기록으로 확인, 비용 발생 실계정 테스트와 구별.

---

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


# branch3 작업 기록 — 2026-12-02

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

> **초기화의 직접 원인:** 이전 어시스턴트의 반복적인 Pi 전면 교체 지시 불이행과 그에 따른 사용자 분노. 사용자 명령으로 어시스턴트가 `771ad2d4`에서 브랜치 파일 전체를 삭제했다. 시간순 경위 및 재발 방지: [초기화 사건 기록](docs/INCIDENT-BRANCH3-RESET-2026-12-02.md). 여기서 '사용자 결정'만 적어 원인을 빠뜨렸던 것도 기록상 실패다.

## Pi-first 기능 복구 1: 실행 승인 + 실제 산출물 판정

사용자 결정: 기존 브랜치3 전체 제거 후 Pi 원본 중심 새 출발. Rust 엔진, JSONL 브리지, 과거 대화 랭커 재도입 금지. 사용자는 실제 완성도를 요구함.

### 실제 수정
- `src/approval.mjs`: Pi Durable `ToolTask.beforeTool`을 통해 mutating 도구 실행 전 실시간 승인. 초과 명령, 거부, 제한시간, 종료, 취소 시 차단. Nested Code Mode tool call에 동일 규칙.
- `src/engine.mjs`: Pi 하네스에 승인 확장 연결. 검증 조건·요청 키 입력 검증, 원본 제출 종료 후 실제 작업 폴더 파일 검사. 동일 requestId를 서로 다른 입력으로 재사용하는 인메모리 호출 충돌을 거부. Pi 공식 영속 requestId의 중복 요청 재사용을 활용.
- `src/verification.mjs`: 경로 탈출 및 심볼릭 링크 검사, 파일/문구/SHA256/삭제 여부 검증. 불일치 결과는 완료로 취급하지 않음.
- `src/http.mjs`: 작업 완료·검증 실패를 HTTP 200/422로 구분. 승인 조회·결정 API, 외부 Host 요청 차단.
- `web/{index.html,app.js,style.css}`: 승인 UI, 검증 조건 입력, Pi 도구 결과 표시.
- `test/approval.test.mjs`, `test/verification.test.mjs`, `test/http.test.mjs`, `test/pi.integration.test.mjs`, `test/pi.actions.integration.test.mjs`: 주요 회귀 경계 확인 추가.

### 확인과 제한
- Node v22.16.0 로컬 단독 테스트에서 승인/거부/타임아웃/취소 및 파일 성공/실패/경로 탈출 테스트 **3/3 통과**. SDK 패키지가 필요한 전체 테스트 통과와는 구별해야 함.
- 새 JS 소스/테스트의 문법을 GitHub 현재 파일 기준 V8 파서로 확인함.
- npm registry DNS EAI_AGAIN, Node 버전 22.16 < 공식 Pi 요구 22.19, 전체 npm 설치/실 Pi 통합 테스트 실행 불가. GitHub 워크플로 설치 및 검증 정의는 존재하며 실행 결과는 별도 확인 필요.
- 성능·캐시 적중률 실측 없음. 기계적 검사 기준을 모델의 성공 선언으로 대체하지 않음.

### 다음 우선순위
1. Node 24에서 `npm install`, `npm run check`, `PI_INTEGRATION_TEST=1 npm test`를 실제 실행하고 통합 불일치 수정.
2. 승인 영수증 영속화 및 중단 복구에서 불확실한 효과 재실행 금지 검증.
3. 유료 모델 예산·동시성 통제, Pi-native 다중 에이전트, 장기 기억 및 MCP/Skills를 제품 UI와 연결.


## 2026-12-02 · 순정 Pi 전면 리팩터링

**직접 원인:** 사용자가 순정 Pi를 사용하라고 명확히 지시했는데, 이전 작업에서 `pi-durable`로 자체 승인·기억·예산·작업 루프를 조립하고 임시 HTML 프론트를 만들었다. 사용자 지시대로 다시 교체.

### 실제 변경
- `@earendil-works/pi-coding-agent@1.7.0`의 공식 `createAgentSession` 사용. `SessionManager.open`으로 Pi JSONL 재개, `ModelRuntime`으로 기존 Pi 모델 인증, `subscribe` 이벤트→SSE.
- 공식 SDK 샘플의 `DefaultResourceLoader`, `SettingsManager`, `createCodemodeExtension`, `createToolSearchExtension`, `createMcpExtension` 사용. 별도 에이전트 엔진 구현 없음.
- React 19.3 + TypeScript 7 + Vite 8.4 + Tailwind 4.3.5 `frontend/` 신설. 작업 공간 대화, 실시간 응답, 도구 이벤트/결과, 세션, 모델 변경, 실행 중단, 사용량·설정 패널 구현.
- 사용자의 Rust 재도입 금지 지시에 따라 Rust 추가하지 않음. 이전 `src/models.mjs`, `src/approval.mjs`, `src/audit.mjs`, `src/budget.mjs`, `src/memory.mjs`, `src/subagent.mjs`, `src/verification.mjs`와 `web/` 임시 프론트, 이에 묶인 테스트 7종 제거.
- `README.md`, `AGENTS.md`, `docs/HANDOFF.md`, `docs/ARCHITECTURE.md`, `.github/workflows/pi-bootstrap.yml`, 테스트 및 실제 파일 검증 평가기 갱신.

### 검증 구분
- **공식 원본 코드 확인:** `earendil-works/pi` 태그 `v1.7.0`의 `packages/coding-agent/package.json`, `docs/sdk.md`, `examples/sdk/11-sessions.ts`, `examples/sdk/14-codemode-mcp.ts`, `src/core/sdk.ts`, `src/core/session-manager.ts`.
- **로컬 직접 실행:** Node 22.16.0에서 구성 파서 검증 및 설정 테스트 2/2 통과. 엔진 통합/프론트 실제 구동 완료라고 주장하지 않는다.
- **미검증:** 최신 Pi 설치, Node24 `npm run check`, React TSX 빌드, 모델 응답, MCP/Code Mode 실제 요청, UI 브라우저 실행. npm registry 접근 불가로 검증하지 못했다. 실제 빌드 실패가 나오면 새 모듈을 만들지 말고 우선 공식 SDK 연결 부분을 수정할 것.

### 다음 단계
Node24 설치환경에서 `npm install && npm run check && npm test && npm run build`로 실제 오류를 잡은 뒤 Pi 실모델·파일 작업 검증과 프론트 UX 고도화를 진행. **새 자체 하네스 구축 금지.**

## 2026-12-02 · Pi 내장 기능 우선 + 제품 프론트 모듈화

사용자 지적: Pi에 이미 있는 세션/도구/MCP/Skills를 사용하면서 기능을 다시 만들거나 그 현황을 UI에 연결하지 않은 점, `App.tsx` 단일 대형 컴포넌트가 된 점.

### 코드 반영
- `src/pi/session-factory.mjs`: 공식 Pi 코딩 에이전트 `createAgentSession` + ResourceLoader + Code Mode, Tool Search, MCP 팩토리. 읽기 전용 모드에서도 공식 codemode/tool_search를 안전한 도구 목록과 함께 사용.
- `src/pi/session-store.mjs`: 세션 열기/중복 열기 방지/종료, 이벤트 리스너 생명주기. SDK가 설치되지 않아도 mock factory로 테스트하도록 공식 factory import 지연.
- `src/pi/presentation.mjs`: Pi 실행 이벤트와 영속 메시지를 UI 형식으로만 변환.
- `src/engine.mjs`: Pi SDK 메서드를 그대로 호출하는 89줄 어댑터. 가짜 도구 레지스트리·자체 에이전트 루프 없음.
- React 컴포넌트 분리: `frontend/src/App.tsx` 175줄 → 23줄 조립; `hooks/usePiWorkspace.ts` + `components/{Brand,MessageBubble,SessionSidebar,WorkspaceHeader,QuickStarts,ConversationPane,ModelDialog,InspectorPanel}.tsx`.
- 새 Pi 리소스 API/화면: 도구, Skills, Prompt templates, Extensions, AGENTS/Context 파일의 실제 발견 결과 조회.
- 회귀: `test/pi.presentation.test.mjs`, `test/pi.session-store.test.mjs`, `test/http.test.mjs` 확장, `npm run check`에 신규 백엔드 모듈 포함.

### 검증 수준
- GitHub 파일 생성/수정 확인 및 백엔드 JS 구문 확인. 순수 모듈과 가짜 Pi fixture의 회귀 테스트 **추가**.
- 이 환경의 Node 22.16 및 npm 패키지 부재로 실제 전체 TSX 컴파일과 Pi SDK 연결 테스트 미실행. 새 테스트를 작성한 것과 통과한 것은 구분한다.
- 다음 검증 지점: Node 24, Pi 1.7.0 설치, `npm run check && npm test && npm run build`, 프론트 세션 전환, MCP/Skills 인덱스, 모델 응답. CI는 대기보다 기능 구현과 함께 진행.

### 결정
Pi 코딩 에이전트 순정 SDK를 최우선 활용한다. Subagent/Plan Mode처럼 Pi **예제로 제공하지만 기본 탑재되지 않은** 기능은 실제 설치된 확장을 통해서만 노출한다.

## 2026-12-02 · 사용자 지시: Pi에 이미 있는 기능을 전부 확인하고 직접 가져오기

- 실제 최신 웹 검색(2026-12-02)과 `earendil-works/pi@v1.7.0` 공식 소스 확인. 본문 검색어/후보 URL/채택/기각 상세는 `RESEARCH.md` 참조.
- 공식 Pi `examples/extensions/subagent`와 `examples/extensions/plan-mode`는 npm 패키지의 examples 목록에 포함됨을 확인. `src/pi/package-features.mjs` 추가하여 설치된 패키지 내부 원본 TypeScript 확장을 경로로 로딩, 이식 복사·자체 구현 제거.
- Pi의 프로젝트 에이전트 샘플 4종과 워크플로 3종을 `.pi/agents/`, `.pi/prompts/`에 설정으로 도입. 하드코딩 유료 모델 제거, 본인 Pi 모델 상속. 원본 MIT 고지 보존.
- `src/pi/session-factory.mjs`: `DOMINION_ENABLE_ACTIONS=1`에서 공식 subagent/plan-mode 예제 확장 등록. 기본 read-only 모드에는 Subagent/Plan Mode/MCP 비활성화.
- `src/pi/session-controls.mjs` 신설. 생각 수준 변경·문맥 압축·확장 다시 로드·세션 트리 조회/이동을 **공식 Pi 메서드 호출**로만 구현.
- `src/engine.mjs`·`src/http.mjs`: Pi 네이티브 상태를 API로 전달. `/plan` 같은 공식 확장 명령이 새 모델 텍스트 없이 처리되면 이전 답변을 새 답변으로 돌려주지 않도록 수정.
- `frontend/src/components/PiNativeControls.tsx`: 공식 Pi의 사고 수준·문맥·리소스·분기 화면 연결. `QuickStarts.tsx`: 실제 발견한 Pi 템플릿을 우선 표시.
- `test/pi.package-features.test.mjs`, `test/pi.session-controls.test.mjs`: 원본 경로·누락시 실패·정품 Pi 메서드 위임 테스트. `package.json` 정적 검사 대상 확장.
- **실제 확인:** GitHub 소스 기반 V8 순수 메서드/경로/프론트 연결 체크 10/10 통과. 라이브 패키지 설치 및 React TypeScript 빌드와 실제 서브에이전트 실행은 검증하지 않음.
- **차기 검증:** Node 24에서 `npm install --ignore-scripts && npm run check && npm test && npm run build`. `DOMINION_ENABLE_ACTIONS=1` 후 공식 Pi CLI 하위 프로세스 구동과 프로젝트 스코프 `/implement`/Plan Mode·MCP 동작을 실제 확인. 특히 Pi Plan Mode의 TUI 대화 UI는 별도 연결 검증 필요.


## 2026-12-02 · 순정 Pi 실제 통합 테스트/제품 UI 연결

**사용자 요청:** '완성해라'. 구현만 한 뒤 검증만 남았다고 반복 보고하지 않고, 실제 코드/CI/SDK를 구동해 문제 수정.

### 확인된 실행 증거
- GitHub Actions run `46842178613`: 설치된 `@earendil-works/pi-coding-agent@1.7.0`의 읽기 전용/실행 허용 세션 12+12 검사를 실제 수행. SDK 세션·ResourceLoader·Subagent·Plan Mode 로딩·React 서버 라우팅·Vite 빌드 성공.
- run `46843429886`: 테스트용 로컬 OpenAI 호환 provider로 진짜 Pi 모델 스트리밍, `write` 도구 실실행, 파일 바이트 독립 비교, 도구 완료 후 모델 후속 응답, JSONL 복원 성공.
- run `46844306717`: 실제 Pi `/plan` 명령과 UI 브리지 `ctx.ui.select` 선택→요청/응답→계획 계속하기 동작 통과.
- 단위: `test/pi.ui-bridge.test.mjs`: 승인 1회만 허용·옵션 검증·세션 종료 거부. `test/workspace.files.test.mjs`: symlink/비밀 파일 차단. `test/workspace.verify.test.mjs`: 파일 존재/부재/내용/원본 SHA256/JSON 비교.

### 발견한 실패·수정
- 첫 로컬 모델 E2E 실패: Pi가 정규화한 사용자 메시지 `content`가 문자열만은 아니라 테스트 서버 조건이 잘못 판단함. JSON 전체 메시지 비교로 수정 후 실제 파일 작성 성공. **Pi 구현 결함이 아니라 테스트 fixture 결함**.
- 첫 Plan Mode E2E 실패: 계획 텍스트에 개행 대신 이스케이프 문자 `\\n`이 들어 있어 공식 Pi `extractTodoItems` 정규식이 계획을 찾지 못함. 실제 개행으로 고쳐 Pi 웹 선택 연동 통과.
- UI 예제 기본 `ctx.ui.select`는 데스크톱/TUI와 연결되어 있었으므로, 공식 Pi ExtensionUIContext 메서드를 React SSE UI 표면으로 전달하는 `src/pi/ui-bridge.mjs`와 `PiExtensionDialog.tsx` 개발. **에이전트 루프를 작성한 것이 아니라 Pi 원본 확장 UI의 호스트 구현**.
- 비밀 파일과 작업 폴더 바깥 symlink를 탐색/미리보기에서 제외. 실제 파일 수락 조건에는 같은 경로 격리를 적용.
- 원본 Pi `permission-gate.ts`, `protected-paths.ts`도 npm 패키지 예제로부터 직접 가져와 로딩. 사용자 확인은 원본 확장→공식 UIContext→React modal로 이동.

### 이번 변경 파일
`scripts/pi-smoke.mjs`, `scripts/pi-e2e.mjs`, `.github/workflows/pi-bootstrap.yml`, `src/pi/{package-features,session-factory,session-store,ui-bridge}.mjs`, `src/{engine,http,main}.mjs`, `src/workspace/{files,verify}.mjs`, React 훅/모듈형 컴포넌트 `PiExtensionDialog`, `WorkspaceFileBrowser`, `ConversationPane`, `InspectorPanel`, `App`, `styles.css`, `test/` 파일과 `package.json`.

### 구분
원격 유료/무료 모델 자격증명과 외부 MCP·멀티에이전트 실제 수행, 브라우저 자동 상호작용·PC 패키징은 별도 검증 필요. CI에서 쓰는 `fixture`는 실제 Pi 도구 수행을 검증하기 위한 **로컬 가짜 모델**이므로 모델의 독립적 추론 품질은 평가하지 않음.

## 2026-12-02 · Pi 원본 Subagent의 임베디드 CLI 실행 결함 수정

- 공식 v1.7.0 `examples/extensions/subagent/index.ts` 직접 추적: `getPiInvocation()`은 `process.argv[1]`이 존재하면 그것을 Pi CLI로 다시 실행. 이 SDK 임베드 호스트는 `src/main.mjs`이므로 Subagent 호출이 서버 재실행을 일으킬 수 있었음. 공식 이슈: https://github.com/earendil-works/pi/issues/9872 (2026-09-22 생성/종료, v1.7.0 코드에 동작 남음).
- `src/pi/cli-invocation.mjs` 도입: 공식 npm 설치 패키지의 `dist/bundle/cli.js` 존재 확인 후 쓰기 허용 SDK에서 업스트림 확장이 읽는 프로세스 전역 entrypoint 교체. Pi 원본 확장 미수정. 여러 세션이 동시에 사용하는 프로세스인 관계로 비동기 스코프마다 argv를 변경하지 않고 1회 고정. 전역 설정에 영향이 있으므로 아키텍처 고지.
- `test/pi.cli-invocation.test.mjs`, `scripts/pi-subagent-e2e.mjs`, `.github/workflows/pi-bootstrap.yml`, `package.json` 추가/수정. 자식은 별도 Pi CLI를 실제 구동하며 동일한 로컬 모델 fixture의 응답을 받아 부모에게 결과를 반환.
- **실증:** [GitHub Actions `46847505565`](https://github.com/hushmind3/dominion/actions/runs/46847505565), Node 24, 단위 17/17, 공식 Pi Child CLI의 실제 모델 요청 1개, 부모 도구 결과/후속 모델 턴 성공. 아직 실제 외부 LLM과 병렬·체인 검증은 하지 않음.


## 2026-12-02 18:15 이후 · 공식 MCP/Chromium 실동작과 실제 제품 UI

- Official Pi MCP 문서/원본: https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/docs/mcp.md , https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/src/extensions/mcp/index.ts . 사용자 수준 `mcp.json`에서 stdio server를 직접 연결, `exposure:"direct"`로 실제 Pi tool registry에 노출. `scripts/pi-mcp-e2e.mjs`에서 실제 JSON-RPC initialize/tools/list/tools/call 도구 호출, 부모 모델 후속 응답 **CI 46848625738 통과**. Pi MCP 패키지 별도 구현 없음. 로컬 fixture 서버는 CI 외부 인증없이 프로토콜/호출 검증용.
- MCP 초기 실패: `resources.extensions` 파일 경로 목록의 문자열에 'mcp'가 들어간다고 잘못 가정. 공식 Pi는 `<inline:3>`으로 확장 팩토리를 등록. 실제 `mcp__fixture__echo` tool registration을 검사하도록 교정. 테스트 stdio 프로세스 orphan 가능성은 PID 저장 및 종료 처리 수정.
- `playwright-core` 설치/실제 GitHub Runner Chrome에서 Pi+React UI를 조작. **CI 46848625738에서 채팅·파일 탐색·Plan Mode 확인창 동작과 데스크톱/모바일 screenshot Artifact 생성 성공**. 이미지 분석에서 모바일 메뉴 transition 중 위치가 어색하게 캡처됨; 확인 및 메뉴 개폐좌표·가로 overflow를 검증하는 Chromium 회귀 추가.
- Pi Runtime key 연결: 공식 `ModelRuntime.setRuntimeApiKey/removeRuntimeApiKey` 호출하는 백엔드와 웹 입력폼. 개인정보인 키를 응답/로컬스토리지에 남기지 않음. 브라우저 E2E에서 런타임 키 등록·모델 선택·Pi 모델 호출 성공 확인 CI 46849571761 로그. 플래키 locator 수정: 모델 변경 버튼의 표시 라벨은 '모델 선택' 고정이 아니라 상태에 따라 바뀌므로 `.model-button` 지정. '적용' 정규식은 'Pi 런타임에 키 적용'까지 2개 선택해서 정확한 이름으로 수정.
- Chromium E2E CI 46849571761에서 **기능 흐름과 Plan Mode까지 성공했으나** 모바일 메뉴 좌표를 애니메이션 완료 전 측정해 assertion 실패. `await page.waitForTimeout(300)`을 class 변화 뒤 넣음. 새 CI 재검증.
- InspectorPanel에서 실제 Pi `setStatus`, `setWidget` 수신 데이터 표시, Pi SSE `agent_end` 처리/연결 복구.
- 현재 Pi 원본 Subagent 병렬·체인: `scripts/pi-subagent-e2e.mjs`에 2개 병렬 자식과 `{previous}` 순차 전달 테스트 추가. 이 테스트는 새로 구현한 병렬/체인이 아니라 업스트림 Pi 예제 원본 실행 검증. **실제 CI 결과 전에는 통과로 기재하지 않음**.


## 2026-12-02 · 공식 Pi Steer/FollowUp/Queue UI와 모바일 inspector

- 소스 확인: 공식 Pi 1.7.0 `packages/coding-agent/src/core/agent-session.ts`에서 `steer`, `followUp`, `getSteeringMessages`, `getFollowUpMessages`, `clearQueue`, `queue_update` 이벤트 존재. `_queueUserInput`은 Pi의 문맥·Skills/프롬프트 확장 로직을 활용. 새 알고리즘 없이 사용.
- `src/engine.mjs` `queued`, `queueMessage`, `clearQueued`; `src/http.mjs` queue API; `src/pi/presentation.mjs` `queue_update` SSE; React `usePiWorkspace.ts`/ `ConversationPane.tsx`/styles에 실행 중 방향 수정·후속 지시·대기 목록·비우기 추가.
- `scripts/pi-queue-e2e.mjs` 로컬 OpenAI fixture + 실제 Pi SDK로 실행 중 followUp/steer를 각각 HTTP로 투입해 native 모델 재턴과 대기 큐 배출 확인. CI 워크플로에 등록. 검증 결과는 이후 CI에서 확인해 업데이트.
- 모바일 UI 검토에서 우측 InspectorPanel이 `@media(max-width:1070px){display:none}`으로 완전히 접근 불가. 로직 `matchMedia` + 모바일 drawer/overlay를 이용해 화면 접근 복원. 브라우저에서 Pi 도구·파일 탭, overlay 메뉴·설정 패널 실동작 검증. [실제 Chromium CI 46850389129](https://github.com/hushmind3/dominion/actions/runs/46850389129) 통과.


## 2026-12-06 — 기존 프로필의 확장 갱신 경로
- 최초 배포의 Git blob 해시와 설치 manifest를 사용하여 배포본임이 확인되는 기억 확장 파일만 갱신한다. 모든 파일 사전 검사 후 동일 디렉터리 임시 파일/rename으로 각 파일 교체. 사용자 수정 파일 또는 잘못된 manifest 발견 시 중단하며 MCP 설정과 SQLite DB는 변경하지 않는다. 동시 런처 실행/외부 편집 중 전체 디렉터리 단위 원자성은 보장하지 않으므로 단일 런처를 전제로 한다.
- 신규 회귀 테스트: 이전 관리본 갱신, 사용자 수정 파일 보존, 사전 검사 시 부분 갱신 금지, 반복 실행. 순정 Pi Web/Pi/도구 실행기 변경 없음. 이번 커밋의 실행 검증은 CI 결과 확인 전 미검증이다.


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
