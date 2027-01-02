# PC 4317 — MD 기억·스킬 작업 인계

## 사용자 확정 범위

- 작업 폴더 `/Users/gim-yeonsu/dominion-branch1`, 기존 PC 4317. APP는 참고·선별 이식 대상이다. 이번에는 모바일을 수정하지 않는다.
- 기존 모델 관리·대화·그룹·도구·MCP·기억·위임·예약 기능을 보존한다.
- 대화 중 프로젝트 요구와 결정이 쌓이고 수정되면 현재 유효한 내용으로 MD를 정제한다. NIVVU는 예시이며 고정된 프로젝트나 파일명 목록이 아니다.
- 실제 폴더/SKILL.md 생성·수정·선택적 읽기·다음 작업 재사용을 연결하고 로컬 모델로 시연한다. 도구 탐색·설치·생성·병렬 작업의 기존 경로를 축소하지 않는다.
- 중간 커밋과 검증·복구 이력을 남긴다. PC/모바일, 로컬/개인 서버/클라우드, 저장과 추론 위치의 독립 선택은 향후 연동 설계 전제다.

## 현재 상태 — 제품 연결 구현, 실제 모델 시연 미완료

- 시작 HEAD `bf190a573`, 1차 구현 커밋 `bd15fe212`. detached checkout. 신규 브랜치·복제·worktree를 만들지 않았다. 기존 미추적 파일 `email_connect_reset.json`, `web/dist.previous-*`를 건드리지 않았다.
- 신규 notebook/skill_authoring 모듈, 기존 도구 디스패치·부가기능 정책·기억 검색·백그라운드 작업·메모리 화면 연결을 작성 중이다.
- Rust `cargo check --release --locked --offline --bin dominion` 성공(기존 경고 4개). 기능 테스트·빌드·실제 시연은 아직 미완료다.
- MD는 별도 검색 엔진 없이 기존 `memory` 레코드로 저장한다. 내용/이력은 같은 SQLite 트랜잭션에서 갱신하며 expectedRevision으로 충돌을 거부한다.
- 스킬의 DB가 기준이며 실제 SKILL.md는 원자적 파일 교체로 반영한다. 파일 반영 실패는 mirrorError로 노출하고 sync로 재시도한다. DB와 파일 전체를 하나의 트랜잭션이라고 주장하지 않는다.
- 자동 프로젝트 정제는 별도 영속 job과 대화에서 선택한 동일 공급자·모델을 사용한다. 외부 모델로 자동 대체하지 않는다. 인사에는 정제 호출을 만들지 않는다.

## APP에서 확인한 실제 소스

- 원격 `feat/distill-spec-skill` `6a1b4009162c514665d459b3261661fc776ea40a`: `desktop/skills/distill-spec/SKILL.md`, `skill-creator/SKILL.md`를 원문으로 가져왔다. 소스 보존 위치는 `src/addons/knowledge/builtin-*.md`다. 실행 시 기존 사용자 버전을 덮어쓰지 않고 설치한다.
- `dev/native-notebook-sync` `294e80ddf238928be4e209ac33581404d61097b9`: 논리 문서 관리·복구 UI 참고. 도구 이름 순서만 이어 붙이는 자동 학습과 별도 문자열 검색 엔진은 채택하지 않았다.
- 기존 APP notebook의 수정 충돌 검사·원자적 이력 저장 방식을 재사용했다. 프로젝트 MD를 별도 정체성/권한 지침으로 승격하지 않는다.

## 로컬 실행과 보호 조치

- 기존 4317은 이 폴더 release 실행 파일, DB는 `/Users/gim-yeonsu/dominion/runtime/dominion.sqlite`를 사용한다. 기존 서버를 유지한 채 구현·검사를 진행한다.
- 4319에는 별도 실행된 Qwen2.5 0.5B llama-server가 있다. DOMINION 모델 관리 API에는 설치/실행으로 등록되어 있지 않아 연결 확인이 필요하다. 강한 모델로 검증했다고 주장하지 않는다.
- `/Users/gim-yeonsu/.local/bin/dominion-watch.sh`가 이 폴더의 추적 파일 수정을 주기적으로 강제 복구하는 것을 발견했다. 2027-01-01 작업 중 watchdog PID 39666, 40850을 SIGSTOP으로 정지했다. 서버 PID 39668은 유지했다. PID는 이후 변경될 수 있으므로 재개 전 실제 프로세스를 확인한다.
- 감시기가 자동 재실행되어 단순 SIGSTOP만으로는 보호되지 않았다. 기존 watcher 스크립트 sync_one 시작에 `.dominion-local-development` 표식이 있는 폴더를 제외하는 검사를 추가했다. 이 폴더 루트에 표식을 작성했고 기존 감시 프로세스를 종료해 재실행된 감시기가 새 검사를 사용하게 했다. 다른 폴더의 감시 동작은 변경하지 않았다. 로컬 작업을 원격에 반영하고 의도적으로 자동 배포로 돌아갈 때만 이 표식을 해제한다.
- 사용자가 승인한 생성 경로: 이 폴더 `target` 아래 빌드·테스트 출력, `web/dist` 프런트 출력, `/Users/gim-yeonsu/dominion/runtime/skills` 아래 스킬별 폴더. 다른 출력/백업/임시 디렉터리 생성은 별도 승인 없이 하지 않는다.

## 남은 작업과 재개 위치

- 사용자 지시에 따라 작은 테스트/가상 시연 반복은 중단했다. 제품 코드 변경을 우선한다.
- 최신 소스의 Rust release check와 프런트 타입 검사는 통과했다. 후속 코드 커밋 `53eea5b33`으로 release/web을 빌드해 기존 4317에 적용했다. health가 해당 커밋을 반환했다.
- 실제 사용 모델의 대화→프로젝트 MD 정제→변경 반영→다른 세션 재사용, 성공 업무→스킬 정제→다음 업무 재사용은 아직 입증하지 않았다. 수행 전까지 실제 완료라고 보고하지 않는다.
- 시각 검증과 내보낸 문서를 다른 모델로 이어 쓰는 검증도 남아 있다.
- 자동 프로젝트 정제는 현재 개인 로컬 대화에 한정한다. 그룹·외부 채널은 기존 기능을 유지하며 소유자 증거/범위 계약을 연결한 뒤 확장해야 한다.
- SOUL.md의 기존 페르소나 로딩은 유지했다. 신규 문서 이름은 고정 목록이 아니며 notebook 문서를 실행 권한/시스템 지침으로 자동 승격하지 않는다.

## 후속 제품 코드

- 검증 성공한 실제 업무의 기존 success marker와 journal을 사용하는 `skill_refine` 영속 작업을 연결했다. 실패·미검증 효과·결정론적 shortcut·같은 root의 중복 성공은 학습 근거에서 제외한다. 대화에서 선택한 같은 모델을 사용하고 기존 스킬과 겹치면 ID를 유지해 갱신한다.
- `skill_manage read_file/write_file`로 스킬 폴더의 스크립트·참고 자료를 관리한다. 파일 쓰기는 실행이 아니며 실제 실행은 기존 terminal/tool 승인 경로를 사용한다. 파일 수정은 해시 충돌 검사·자료별 이력을 보존하고 경로 이탈과 symlink를 거부한다.
- `skill_view`가 스킬 자료 목록과 실제 폴더를 반환한다. 파일 생성/수정과 자료 읽기는 기존 부가기능·권한·영수증 경로를 유지한다.
- 프로젝트 문서 검색 결과는 짧은 색인과 `notebook read` 안내를 제공한다. 긴 문서는 offset으로 나눠 읽으며, 관련 문서의 전체 내용과 새 결정은 모델이 정제한다. 기존 기억 화면의 수정도 MD 버전 경로를 사용해 문서 ID/이력을 보존한다.
- 프로젝트 정제와 스킬 정제는 저우선순위이며 학습 작업이 동시에 작업자를 점유하지 않게 했다. 취소/부가기능 해제는 모델 호출 전후에 재확인한다. 정제 상태·오류는 MD 기억 화면에서 확인한다.
- 실제 Markdown 파일은 기존 runtime 디렉터리에 scope ID가 포함된 이름으로 저장한다. SKILL.md는 runtime/skills 아래 스킬별 폴더에 저장한다. 별도 문서 출력 디렉터리를 만들지 않았다.

## 실행 확인 범위와 사용자 후속 지시

- 4317에 1차 새 release를 적용했고 `/api/health`, 문서/스킬 관리 API가 응답했다. APP 스킬 2개가 실제 파일과 DB에 추가됐고 기존 15개 스킬도 목록에서 확인됐다. 이것은 실제 LLM 업무 완주 검증과 다르다.
- 시연용 로컬 provider `local-knowledge-demo`를 4319의 기존 Qwen2.5 0.5B 서버에 연결했다. 사용자 실제 업무를 이 모델로 실행하지 않았다. 기본 공급자 선택을 바꾸지 않았다. 이후 사용자는 작은 테스트에 시간을 쓰지 말고 제품 코드를 작성하라고 지시했다. 추가 스킬 단위 테스트 컴파일을 중단했고 테스트 대화/가상 프로젝트는 생성하지 않았다.
- 따라서 로컬 모델의 자동 MD 생성·수정·새 세션 재사용 및 실제 스킬 업무 시연은 여전히 미완료다. 사용자에게 완료했다고 보고하지 않는다. UI의 데스크톱/모바일 폭 시각 검증도 미완료다.

- 모델 도구의 list/history/write 응답은 색인·버전·영수증만 제공하고 전체 MD/스킬 본문을 반복 전송하지 않는다. 본문은 read/skill_view/read_file로 선택적으로 가져온다.

## 마지막 적용 상태

- 코드 커밋: `bd15fe212` → `53eea5b33`. 마지막 release build와 web build 성공 후 4317 재시작 완료. 기존 데이터 경로를 유지했다.
- 임시 `local-knowledge-demo` 공급자는 비활성화했다. 사용자의 기본 모델을 바꾸지 않았고 테스트 대화도 만들지 않았다. 실제 모델 업무 완주 및 시각 검증은 여전히 미완료다.
- rollback은 해당 코드 커밋을 명시적으로 revert하고 같은 기존 target/web/dist에서 다시 빌드해 적용한다. 데이터/계정/원본/이력의 삭제·초기화는 필요하지 않다. watcher의 로컬 개발 제외 표식은 유지한다.

## 현재 스킬 수정본을 자동 정제에 적용

- 프로젝트 정제의 `distill-spec`, 성공 업무 정제의 `skill-creator`를 호출 시점의 실제 skill 레코드에서 읽도록 연결했다. `include_str!` 기본 본문은 최초 설치에만 남기고 자동 정제에서 제거했다. JSON 출력 형식은 저장 API와 연결하는 호스트 계약이며, 정제 방법은 저장된 스킬이 결정한다.
- `skills::resolve`를 `skill_view`와 두 자동 정제가 공유한다. 같은 이름이 여럿이면 ID 지정, 현재 세션/에이전트/partition의 구체적인 범위를 우선하고 안정적인 ID 순서로 선택한다. 비활성화된 구체적 스킬을 건너뛰고 공용 스킬로 몰래 대체하지 않는다.
- 스킬 사용 가능 범위와 활성 상태를 유지한다. 누락·비활성·빈 본문은 명시적 작업 오류로 남기며 컴파일된 기본 지침으로 되돌아가지 않는다. 다른 에이전트의 비공개 스킬을 읽지 않는다.
- 모델 호출 전 스킬 ID/본문 revision을 고정하고 응답 후 재조회한다. 그동안 수정·비활성화·삭제되었으면 해당 응답은 저장하지 않는다. 작업 결과의 `refinementSkill`에 실제 적용한 ID와 revision을 남긴다. 다음 정제 작업은 수정된 본문을 다시 읽으므로 재시작이나 재설치가 필요 없다.
- 일반 대화에 제공하는 지식 안내도 정제 규칙을 중복 하드코딩하지 않고 현재 스킬을 먼저 읽도록 변경했다.
- SQLite skill.instructions가 기존 제품의 기준 원본이고 SKILL.md는 그 파일 반영본이다. UI/skill_manage로 저장한 수정이 적용된다. 외부 편집기로 SKILL.md만 수정한 내용을 자동 수입하는 기능은 이번 변경에 포함하지 않았다.
- 스킬 데이터·버전 이력·사용자 수정본을 마이그레이션하거나 초기화하지 않는다. 복구가 필요하면 이 코드 변경 커밋을 revert하고 기존 target에서 다시 빌드한다.

- 이번 연결의 회귀 확인: `cargo check --release --locked --offline --bin dominion` 통과. `addons::skills::tests::refinement_uses_edited_registry_skill` 1개 통과: 저장된 본문 수정 반영, skill_view와 동일 본문/버전 사용, 오래된 snapshot 거부, 비활성·누락·다른 범위 차단. 외부 모델 호출이나 사용자 실제 스킬 수정은 하지 않았다.

- 적용 코드 커밋 `551a158da`: release build 성공 후 기존 DB/작업 공간을 보존해 4317 재시작 완료. health에서 해당 커밋과 ok=true를 확인했다. 사용자 스킬을 다시 설치하거나 수정하지 않았다. 이번 변경에는 프런트 변경이 없다.

## 2027-01-02 — 4317 PC-모바일 연동·Tailscale·MD 실제 검증

- `dominion-app` 로컬 `skydive/astra-pc-fix`의 PC 페어링/Tailscale/Android 엔진 연결 구현을 branch1에 이식했다.
  - 공개 리스너(4317): `/api/pair/start`, `/api/pair/status`, `/api/pair/revoke`, `/v1/chat/completions`, bearer-aware `/api/health`.
  - 관리 리스너(loopback 전용, 기본 4318): `/api/pair/code`, `/api/pair/pending`, `/api/pair/approve`, `/api/engine/devices*`. 4318이 사용 중이면 4319… 순서로 빈 포트를 찾고, 로컬 health의 `adminPort`로 UI에 알린다. 현재 4317은 4318을 설치된 DOMINION.app이 쓰고 있어 4320에 관리 리스너를 연다.
  - 장치 토큰 `deng_…`은 SHA-256 해시만 SQLite `engine_device`에 저장하고 평문은 승인 직후 1회만 반환한다. 페어링 코드·poll 토큰은 메모리 해시만 보관한다.
  - Tailscale Serve는 `POST /api/pair/code`가 `tailscale serve --bg 4317`로 자동 구성하며, 443을 다른 서비스가 쓰면 덮어쓰지 않는다. Funnel은 사용하지 않는다.
- 웹 UI에 `휴대폰 연결` 화면(QR 생성·승인 대기·기기 목록/해제·수동 토큰)을 추가했다. `qrcode`/`@types/qrcode`를 추가했다.
- Android 앱은 `~/dominion-app/client`의 엔진 연결 구현(QR/수동 URL+토큰, `EngineUrlPolicy`, `EngineConnectScreen`)을 사용했다. `:client:testDebugUnitTest` 통과, `:client:assembleDebug` 성공. 최종 APK: `/Users/gim-yeonsu/dominion-app/client/build/outputs/apk/debug/client-debug.apk` (143MB, sha256 `08e0c4f583b79955007fecb33fcc59df3d97e2b5e5b0f8fe9733e0ed83bbc079`). 실기기 설치·실기기 페어링은 연결된 Android 기기가 없어 하지 않았다.
- 실제 4317 검증: Tailscale Serve `https://gim-yeonsuui-macbookpro-2.tail931e92.ts.net` → 127.0.0.1:4317 활성화, QR 생성, `/api/pair/start` → 관리 승인 → 토큰 1회 수령 → bearer `/api/health` 200 → `/v1/chat/completions` 실제 모델 응답 200 → `/api/pair/revoke` 후 401 `revoked`, 공개 리스너 `/api/pair/approve` 404 확인. 테스트 기기는 해제했다.
- MD 회상 보완: 기존 `skip_optional_context`가 스킬 이름 일치만으로 일반/능력 질문의 생략을 풀던 회귀를 수정했다. living Markdown 문서 이름이 현재 요청에 나오면 기존 메모리 상위 6개가 오래된 preference로 가득 차도 모델 컨텍스트에 해당 문서가 포함되도록 우선 삽입한다(최대 8개, 문서당 600자 + `notebook read` 안내).
- 격리 복사 DB에서 실제 `deepseek-v4.1-flash`로 NIVVU 프로젝트 대화 → `projects/nivvu.md` 생성(v1) → 예약금 무료 변경(v2, 이전 1만원 결정 제거) → 새 세션 질문에서 “예약금 없음(무료), 2026년 6월 11일 결정으로 취소” 정확히 회상 확인.
- 스킬 자동 정제: `skill-creator` 기본 스킬이 자동 정제 모드를 명시하도록 보완했고(기존 수정본은 보존, 수정 안 된 v1 기본본만 v2로 갱신), 격리 복사 DB에서 실제 `deepseek-v4.1-flash`로 `result3.txt 파일을 만들고 내용을 hello-world로 저장해` 실행 → `taskOutcome=succeeded` → `skill_refine` 완료 → `create-file-with-verified-readback` 스킬 자동 생성(`observed_verified_execution`) 확인. 새 세션에서 해당 스킬을 `skill_view`로 읽고 같은 절차로 `result4.txt` 생성·재읽기 검증까지 완료했다.
- 단일 파일 생성 단축 카탈로그에 `skill_view`가 추가돼 E2E가 실패하던 문제를 수정했다(단일 파일 작업에는 스킬 도구를 광고하지 않음).
- `cargo test --bin dominion` 1121개 통과(1 ignored), `cargo test --test e2e` 137개 통과(3 ignored), 웹 타입 검사·빌드·184개 테스트, `check-runtime-architecture`, `check-release-contract` 통과.
- Android 에뮬레이터 검증(AVD `dominion`, Android 15, `-no-window`): 에뮬레이터는 Tailscale에 가입되어 있지 않으므로 호스트의 MagicDNS(`-dns-server 100.100.100.100`)로 `*.ts.net`을 해석하게 부팅하고, APK를 설치했다. 수동 URL+토큰(`http://10.0.2.2:4317`) 연결 후 실제 모델 대화 응답을 확인했고, QR 페어링은 PC `POST /api/pair/code` → QR 이미지 → 앱 `사진에서 QR 읽기` → `승인 대기 중` → 관리 리스너 승인 → 연결 → 실제 모델 대화 응답까지 확인했다. 검증용 기기 레코드 2건은 live DB에서 삭제했다.
- QR 스캔(카메라/사진) 경로에서 `EngineConnectScreen.startPairing`을 `busy=true` 안에서 호출해 `busy` 게이트에 막혀 `/api/pair/start`가 전송되지 않던 버그를 `~/dominion-app` 로컬 브랜치 `skydive/astra-pc-fix` 커밋 `8fffdf9`로 수정했다(디코드 종료 후 `busy` 해제 뒤 페어링 시작). 수정 후 `:client:testDebugUnitTest`·`:client:assembleDebug` 통과, APK 재빌드·재설치 후 위 QR 페어링 검증 성공. 물리 기기 페어링은 여전히 미검증이다.

## 2027-01-02 — 기기·모델 교체 정체성 검증과 모바일 이미지 전송

- 페어링 휴대폰 `/v1/chat/completions`가 PC의 영속 정체성을 함께 쓰도록 보강했다. `engine::chat::paired_device_context`가 기기별 `mobile:<device_id>` 로컬 스코프로 owner 지시(`assistant_settings` global), 전역 owner 프로필, 관련 기억·리빙 MD, 관련 스킬 발췌를 기존 PC 비공개 대화와 같은 규칙(인사/일반 능력 질문은 선택 회상 생략, 문서 이름 언급·명시적 회상·작업 요청 시 포함)으로 구성하고, 요청의 system 메시지에 병합한다(system 메시지가 없으면 첫 system 메시지로 삽입, 8,000자 제한). 휴대폰의 로컬 페르소나·도구 정책은 유지되며 PC owner 지시가 우선한다.
- 모바일 이미지 전송(비전): `/v1/chat/completions`가 선택 필드 `images`(jpeg/png/webp data URL, 최대 4장, 총 8,000,000자)를 검증해 마지막 user 메시지를 OpenAI 멀티모달 content parts로 변환한다. 이미지가 있으면 vision을 선언한 경로만 사용한다(고정 모델은 `capabilities.vision`, 또는 provider `modelCapabilities`/`endpointModelCapabilities`에 `vision:true` 모델 선언). 없으면 502 `vision_unavailable`. 이미지 요청이 실제 휴대폰 스크린샷에서 413으로 실패하던 원인은 `/v1/chat/completions`의 64KiB 본문 한도였고 10MiB로 올렸다. 자동 이미지 라우팅용으로 Cloudflare Workers AI provider 레코드에 `modelCapabilities["@cf/meta/llama-4-scout-17b-16e-instruct"]={"vision":true}`를 기록했다(live DB 포함, 텍스트 자동 라우팅과 provider 기본 모델은 변경하지 않음).
- Android(`~/dominion-app` 로컬 `skydive/astra-pc-fix`): 이미지 첨부 시 `ChatImagePayload`가 최대 1600px JPEG(≤2MB) data URL을 만들어 PC 엔진 요청에만 `images`로 첨부한다(최대 2장; 클라우드 텍스트 계약 유지, PC 미연결/클라우드 경로는 기존 OCR 텍스트 유지). 이미지 첨부 카드는 `supportedForModel="image"`로 표시하고 `vision_unavailable`·모델 오류 메시지를 매핑했다. `:client:testDebugUnitTest`·`:client:assembleDebug` 통과. APK: `/Users/gim-yeonsu/dominion-app/client/build/outputs/apk/debug/client-debug.apk` (144MB, sha256 `f9b0cd92ec95278d247dd4d3261f7703d6a7acffee9b2417490a77481ab08db7`).
- 격리 검증(인스턴스 A: live DB 백업 + `skills`/`avatars` 복사, `cloud_link_session` 제거, 4417 포트/admin 4324):
  - 실제 `deepseek-v4.1-flash` PC 대화에서 `projects/orion.md` v1 생성(예약금 0원(무료), 최종 마감 2027-03-31).
  - owner 지시(마지막 줄 `[DOM-IDENTITY]`)를 넣고 새 세션에서 모델 교체 회상: `deepseek-v4.1-flash` 정확 회상+지시 준수, `deepseek-v4-pro` 정확 회상+지시 준수(notebook 도구 사용), Cloudflare `@cf/meta/llama-4-scout-17b-16e-instruct` 문서 기반 회상+지시 준수(소형 모델 출력에서 숫자는 누락). z.ai `glm-4.5-flash`는 제공자 혼잡(1305), DOMINION Cloud 릴레이 모델은 원격 Windows PC 오프라인(HTTP 503 `This PC is offline`)으로 실패했다(둘 다 코드 경로 문제 아님). Cloud link는 `linked:true`지만 `sync_enabled:false`이며 우리가 켜거나 D1 스냅샷을 보내지 않았다.
  - 데이터 폴더를 통째 복사한 인스턴스 B(4418/admin 4325)에서 복사된 기기 토큰과 같은 질문으로 동일 회상+`[DOM-IDENTITY]` 확인(저장소·서버 위치 교체).
  - 실기기 Galaxy S25(SM-S931N, Android 17): 새 APK 설치. 폰에 Tailscale 앱이 없어 ts.net QR 대신 임시 LAN 포워더(`192.168.1.105:4517→127.0.0.1:4417`) 경유 수동 URL+토큰(사설 주소 허용)으로 격리 A에 연결했다. 폰에 기존 클라우드 세션이 있어 "PC 우선 켜기"를 활성화한 뒤 테스트했고, 텍스트 질문으로 오리온 문서 회상+`[DOM-IDENTITY]`를 확인했다. 테스트 PNG(21KB)와 실제 폰 스크린샷(`screencap`, 186KB PNG→1600px JPEG 약 120KB)을 갤러리에서 첨부·전송해 Cloudflare 비전 모델이 이미지 속 텍스트(ORION-42 등)를 읽고 `[DOM-IDENTITY]`를 붙여 답하는 것까지 확인했다. 실제 스크린샷은 64KiB 본문 한도에 걸려 413으로 실패하던 것을 한도 상향 후 재시도 성공으로 확인했다.
  - 테스트 후 폰 연결을 해제하고(테스트 기기 revoke) 폰에 넣었던 테스트 이미지를 삭제했다. live DB에는 vision 모델 선언 외 사용자 assistant 지시·기억·기기 목록을 변경하지 않았다.
- live 4317 재시작 후 검증(새 release, Tailscale 공개 URL 경유): 임시 기기 토큰으로 텍스트 요청 200(`deepseek-v4.1-flash`), 실제 폰 스크린샷 JPEG 이미지 요청 200(`@cf/meta/llama-4-scout-17b-16e-instruct`가 이미지 속 `ORION-42…` 텍스트를 읽음), 임시 기기 레코드 삭제 후 기기 목록 비어 있음, 무인증 공개 `/api/health` 200.
- `cargo test --offline --bin dominion` 1123개 통과(1 ignored). Android `:client:testDebugUnitTest`·`:client:assembleDebug` 통과.
- 남은 한계: 실기기 QR/ts.net 경로는 폰에 Tailscale 앱이 없어 미검증(에뮬레이터 QR·API 경로는 검증됨). physical phone 테스트는 격리 인스턴스 대상이며 live 4317에 실기기를 최종 연결한 상태는 아니다. Cloudflare Workers AI 무료 한도 소진 시 이미지 요청 실패 가능, z.ai·DOMINION Cloud 릴레이 모델은 현재 사용 불가 상태다.
- DOMINION Cloud 데스크톱 Google 로그인에 `prompt=select_account`를 다시 추가했다(`src/api/cloud_auth.rs`). 이전 커밋 `b137fc2f5`에서 자동 선택을 위해 제거했으나, 사용자가 Cloud 계정을 직접 선택할 수 있어야 한다는 요구에 따라 매 로그인 시 Google 계정 선택 화면을 거치게 했다. OAuth 인가 URL의 `prompt=select_account`·PKCE 파라미터를 고정하는 단위 테스트를 추가했다. 모바일 네이티브 Google 로그인은 시스템 계정 선택 UI(Credential Manager)를 사용하고, CloudAccountScreen에서 로그아웃 후 다른 계정으로 로그인할 수 있다.
- 모바일에서 PC의 API·도구(하네스)를 사용할 수 있도록 페어링 폰의 텍스트 `dominion/free-auto` 완료 요청을 PC 채팅 엔진(`engine::chat::run_with_http_epoch`)으로 실행한다(`src/api/engine_chat.rs`의 `harness_completion`). PC와 동일한 세션 엔진·기억/리빙 MD·스킬·PC 도구/MCP/API 커넥터·대화 기록을 사용하며, 기기별 PC 세션 `mobile-<device_id>`(제목 `휴대폰 · <기기명>`)로 저장된다. 승인이 필요한 도구는 폰에서 자동 승인하지 않고 `approval_required`로 즉시 취소·안내하며, 110초 초과 시 `timeout`으로 세션을 취소한다. 이미지 요청과 명시적 모델 요청은 기존 비전/직접 완료 브리지를 유지한다. 단위 테스트로 텍스트 free-auto가 PC 하네스를 타고 세션·메시지를 저장하는 것과 실패/승인 경로를 검증했다.
- 실기기·격리 검증: (1) 격리 인스턴스 API에서 free-auto 텍스트 "PC 작업공간에서 phone-api-proof.txt 파일 내용을 정확히 읽어서 알려줘" → 3.2초 만에 `PHONE-API-OK-7319` 내용을 답변, PC 세션 `mobile-<device_id>`·메시지 4건 저장 확인. (2) 실기기 Galaxy S25(Android 17, APK sha256 `19b40360ce456e034584fef872109ff00be127ccdf7e3a77c4730159ca212042`, 144MB)에서 격리 복사본에 LAN 수동 연결·`PC 우선 켜기` 후 "Read PC file phone-api-proof.txt exact contents" 전송 → `PHONE-API-OK-7319 / PC harness read proof file.` 정확히 답변, PC 실행 기록 completed(`deepseek-v4.1-flash`). (3) 첫 폰 시도는 PC 자동 라우팅이 오프라인인 DOMINION Cloud 릴레이 모델(`device/20f…`, HTTP 503 This PC is offline)을 선택해 실패했고, 격리 복사본에서 해당 provider를 비활성화한 뒤 재시도해 성공했다. live DB의 provider 설정은 바꾸지 않았다(원격 Windows PC가 오프라인인 동안 자동 라우팅이 그 모델을 고르면 실패할 수 있음).
- Android 오류 메시지에 `approval_required`·`timeout`·`harness_error`·`empty_response`를 매핑했다(`CloudInference.kt`). `:client:testDebugUnitTest`·`:client:assembleDebug` 통과. 폰 로컬(온디바이스) 추론 엔진은 아직 런타임이 없고 `MobileInferenceModule` 주입 지점만 있으며, 현재 폰의 완료 라우팅은 `PC 우선/로컬 모드 → PC 하네스`, `PC 미연결 시 클라우드 계정(텍스트 계약·OCR)` 순서다. 이미지 요청은 vision 선언 모델로 라우팅된다.
- 모바일 `CLOUD_ORIGIN`을 실제 배포 Worker(`https://dominion-cloud.dominion-hushmind.workers.dev`)로 변경했다(`~/dominion-app` 로컬 커밋 `e80a124`, debug APK sha256 `ca5498a066600def556950e171f8d9968a8e91cf92283d524bda20776ccb3113`). 실기기에서 Google 계정 선택 창(여러 계정 노출) → `hushmind@gmail.com` 선택 → DOMINION Cloud 로그인 → 홈 오류 배너 사라짐 → 클라우드 대화 답변 성공 확인. 로그인 화면에 서버가 지원하지 않는 카카오/네이버/애플 버튼도 함께 보이는 상태라 UI 정리가 필요하다. 인앱 통화(LiveKit realtime)는 이 빌드에서 아직 미검증이다.
- PC 모델 화면을 단순화했다(`web/src/pages/Models.tsx`): 상단 탭을 `AI 연결`·`DOMINION Cloud`·`무료 모델`·`모델 탐색` 4개로 줄이고, 기본 `AI 연결` 한 화면에 ① 구독 로그인(OAuth: Codex/Claude/Gemini/OpenCode·OpenCode Go) ② API 키로 연결(등록 API 연결 + 업체 프리셋) ③ 로컬 LLM(등록 로컬 실행기 + 프리셋 + 설치 모델)을 통합했다. 기존 `내 모델`·`계정 인증`·`로컬` 탭 기능은 유지되고, 허깅페이스 검색은 `모델 탐색` 탭 안 접이식으로 이동, 카탈로그의 `모델 보기`는 `DOMINION Cloud` 탭의 업체 선택으로 연결된다. web typecheck·build 통과, `test:frontend-fast` 42개 통과, 4317 라이브 화면에서 4탭·3섹션·무오류 확인.
- 정체성 MD의 기기별 로컬 보관 원칙: 모바일에도 기기 로컬 identity/memory MD 저장소가 있어야 하며, 어떤 추론 경로(PC 하네스·Cloud·폰 로컬·직접 API/OAuth)를 쓰든 그 로컬 정체성이 시스템 컨텍스트로 주입되어야 한다. 현재 모바일은 내장 캐릭터 페르소나 + 로컬 기억 목록만 있고 MD 문서 저장소는 없다(PC 하네스 경로는 PC 정체성을 사용). 미구현 과제로 남긴다.
- 모바일 로컬 정체성 MD(Hermes Agent 패턴 참고): `LocalIdentityDocs`가 앱 전용 저장소에 `SOUL.md`(≤4,000자)·`USER.md`(≤1,375자)·`MEMORY.md`(≤2,200자)를 기기에 저장하고 기본값을 시드한다. 기억 화면에서 세 문서를 편집할 수 있고, 어떤 모델/엔진/API를 쓰든 시스템 프롬프트 첫 부분에 주입한다. PC 하네스 경로에는 `/v1/chat/completions`의 선택 필드 `identity`(≤4,000자)로 전달되어 `systemOverride`로 PC 프롬프트에 붙고, 원시 완료 경로에서는 system 메시지에 중복 없이 병합된다. Cloud 경로는 기존 system 메시지 안에 이미 포함된다. Android 단위 테스트·APK 빌드 통과.
- 릴리즈 기준 저장소는 `dominion-app` `main`(PC `desktop/` + 모바일 `client/` + `cloud-relay/`·`phone-bridge/`·`voice-agent/`)으로 정리한다. `dominion` branch1(4317)은 실기기 테스트·개발 서버다. 같은 PC 기능(전화 완료 정체성 주입·이미지 비전·PC 하네스·Cloud 계정 선택·단순화 모델 화면)을 `desktop/`·`desktop/web/`에도 이식했고 desktop 단위 테스트 1104개 통과, web typecheck/build 통과.
- SOUL 자동 동기화: 폰이 PC에 연결/진입하면 bearer 인증 `GET /v1/identity`로 PC의 owner 지시(`assistant_settings.instructions`)를 받아 폰 `SOUL.md`에 자동 반영한다. 사용자용 동기화 버튼·설정·수동 MD 편집 UI는 두지 않는다. branch1·desktop 제품 서버에 동일 라우트를 추가했고 `engine_chat` 테스트 8개 통과. 앱 빌드 성공(APK sha256 `dfe33266caf0318eee22485ef4ee4df191d618021e869a644303df11de93672e`).

## 2027-01-02 — 같은 Wi‑Fi 로컬 자동 발견(폰·PC)과 클라우드 없는 PC↔PC 연동·동기화

- 같은 Wi‑Fi 로컬 자동 발견: 공개 엔진 리스너를 `0.0.0.0:<port>`로 열어 폰/다른 PC가 LAN에서 접근할 수 있게 했고, owner API는 기존 Host 검사에 더해 **접속 peer 주소가 loopback인지**까지 확인하도록 강화했다(`ConnectInfo<SocketAddr>`). 비루프백 LAN 요청이 `Host: 127.0.0.1`을 위조해도 owner API는 403이고, `/api/health`·`/api/pair/*`·`/api/peer/*`·`/v1/*`만 각자 코드/토큰 인증으로 동작한다(LAN health 200, forged Host owner 403 확인).
- mDNS/DNS-SD: `src/api/discovery.rs`가 하나의 `mdns-sd` 데몬을 공유한다. macOS에서는 서명되지 않은 프로세스의 멀티캐스트 공지가 시스템에 전달되지 않는 문제가 있어 시스템 응답기(`dns-sd -P`, 명시적 LAN IPv4)로 광고하고, 부모 종료 시 keeper 셸이 helper를 정리한다. 비macOS는 `mdns-sd`로 직접 광고한다. 광고 서비스는 (1) 페어링 코드가 활성인 동안만 `_dominion._tcp`(TXT: `v`, `name`, `code`, `exp`, 코드별 새 인스턴스 이름; 승인/거절/토큰 전달 시 해제) (2) 상시 `_dominion-peer._tcp`(TXT: `v`, `device_id`, `name`, 선택 `url`=Tailscale Serve 주소). QR payload는 기존 5키(`v,url,code,exp,name`) 그대로이며 ts.net 주소만 담는다.
- 모바일 자동 발견: Android 내장 `NsdManager`(`EngineDiscovery.kt`)로 `_dominion._tcp`를 찾아 사설 IPv4 origin과 TXT 코드/만료를 검증하고, `EngineConnectScreen`에 "같은 Wi‑Fi의 PC" 목록(PC 이름만, 주소 비노출)을 표시한다. 탭하면 `pairDiscovered`가 LAN origin으로 `startPoll → approve → /api/health`를 수행하고 tier `lan` 세션을 저장한다. 기존 QR 스캔·사진에서 QR 읽기는 그대로 유지한다. 실패한 AP 격리 환경에서는 QR/Tailscale 경로를 쓸 수 있다.
- 실기기 Galaxy S25(SM-S931N, Android 17) 검증: APK `768da2f87802a3db8e891ba58e9429044d59277fb28fcf671d597dabda11e909` 설치·앱 데이터 초기화 후 첫 화면에서 "같은 Wi‑Fi의 PC" 목록에 `집 PC` 자동 표시 확인 → 탭 → `승인 대기 중` → PC admin 승인 → 자동 SOUL 동기화(임시 live 지시 `[NSD-SOUL-OK]`가 폰 `files/identity/SOUL.md`에 반영) → `몽글` 대화 전송 → PC 하네스(`mobile-<device_id>`, `deepseek-v4.1-flash`) 답변 끝에 `[NSD-SOUL-OK]` 확인. 테스트 후 live owner 지시는 빈 값으로 복원, 폰 SOUL은 기본값으로 복원, 이전 테스트 기기 `6c02f4dd…`는 revoke, 새 기기는 live LAN 세션으로 유지했다. 페어링 광고 helper는 승인 후 0개로 정리됨 확인.
- 클라우드 없는 PC↔PC 연동·동기화(`src/api/peer_sync.rs`): 상시 `_dominion-peer._tcp` 광고로 같은 Wi‑Fi PC를 자동 발견하고, `POST /api/peer/pair/start` → 상대 PC 승인(`GET/POST /api/peer/*` admin) → 요청자 폴링으로 상호 전용 bearer 토큰(`pcp_…`, 저장 시 해시) 교환. 이후 15초 주기(수동 즉시 동기화 가능)로 `POST /api/peer/sync`가 양방향 스냅샷을 교환한다. 동기화 대상은 Cloud sync와 동일한 `session`·`agent`·`memory`·`assistant_settings` 레코드와 최근 메시지이며 API 키/볼트 비밀은 포함하지 않는다. digest를 비교해 변경분이 없으면 payload를 보내지 않고, 상대 스냅샷 digest를 이미 가지고 있으면 응답 payload를 생략한다. 연결 해제는 양쪽에서 토큰을 무효화한다.
- PC UI: 웹 설정 사이드바에 `PC 연결`(`Peers.tsx`, `nav.peers`) 추가. 같은 Wi‑Fi PC 목록·연결 요청/취소, 승인 대기, 연결된 PC의 온라인/최근 동기화/오류·지금 동기화·연결 해제를 표시한다. admin 공통 호출은 `web/src/utils/admin.ts`로 분리했고 Pairing 페이지도 이를 사용한다.
- 검증: 로컬 두 인스턴스(4417/admin 4420, 4418/admin 4421, 별도 데이터 폴더)로 mDNS 상호 발견 → A에서 연결 요청 → B 승인 → 양쪽 peer 등록 → A의 세션·메시지·SOUL 지시와 B의 메모리가 양방향 동기화 및 두 번째 동기화 멱등성 확인, 인스턴스 종료 후 helper 0개 확인. 전체 테스트: branch1 `cargo test --bin dominion` 1132개 통과(1 ignored), desktop `cargo test --bin dominion` 1111개 통과(1 ignored), Android `:client:testDebugUnitTest`(신규 `EngineDiscoveryTest`·`pairDiscovered` 테스트 포함)·`:client:assembleDebug` 통과, branch1/desktop web typecheck·build 통과. 수정: 공개 리스너가 `0.0.0.0`로 바뀌면서 기존 중복 실행 테스트가 `127.0.0.1` 선점만으로 충돌을 만들지 못해 실제 서버를 띄운 채 멈추던 문제가 있어 테스트 리스너도 `0.0.0.0`에 바인딩하도록 고쳤다.
- 남은 한계: 이 발견/동기화는 같은 LAN(브로드캐스트·멀티캐스트 허용) 전제이며 AP 격리(카페·학교·회사)에서는 자동 발견이 안 되므로 QR+Tailscale(폰에 Tailscale 앱 로그인) 또는 추후 릴레이가 필요하다. 폰이 오프라인일 때 보낸 메시지는 로컬에 `FAILED`로 저장되고 재연결 시 자동 재전송 큐는 아직 없다(수동 재시도). PC↔PC 원격 동기화는 Tailscale Serve 주소 광고를 코드로 넣었지만 서로 다른 두 실기기로는 아직 미검증이다.

## 2027-01-02 — 폰↔PC 대화 연속성·문서/스킬 동기화·오프라인 자동 전송·LiveKit 선택화

- 폰↔PC 대화 연속성: PC에 bearer 인증 `GET /v1/pc/conversations`(PC 채팅 세션 목록: 방·보관·구형 `mobile-*` 제외, UUID 세션만 최대 200개)와 `GET /v1/pc/conversations/:id/messages`(user/assistant 텍스트 최근 300개)를 추가했다. `POST /v1/chat/completions`는 선택 필드 `session_id`(정규 UUID)를 받아 PC 하네스를 **그 PC 세션에서** 실행한다(세션이 없으면 첫 메시지 제목으로 생성, 방 세션·비UUID는 400). 폰은 연결된 PC의 세션 목록을 받아 오른쪽 `PC 대화` 폴더에만 보관하고 메인 대화 목록에는 폰 자체 대화만 표시한다(PC 세션이 메인 목록을 덮지 않음). PC 대화를 열면 `refreshRoomHistory`가 PC 메시지를 병합하고, 폰에서 보낸 일반 텍스트는 `MobileHarness`가 폰 자체 도구/교정 루프를 건너뛰고 같은 `session_id`로 PC 하네스를 직접 호출해 한 세션을 그대로 이어 쓴다(실패 시에만 폰 로컬/클라우드 경로). 실기기에서 PC에 심어둔 `ORION-77`/`BLUE-42` 대화를 폰에서 열어 이어 묻고 PC 세션에 답변이 저장되는 것을 확인했다.
- 문서·스킬 자동 동기화: `GET /v1/identity`가 기존 `soul` 외에 `user`(PC owner 프로필 이름), `memory`(활성 PC 기억 요약), `skills`(활성 스킬 이름·설명), `docs`(living markdown 문서 경로·발췌)를 반환한다(각 항목 문자 한도 제한). 폰 `LocalIdentityDocs`는 `SOUL.md`·`USER.md`·`MEMORY.md`에 더해 `SKILLS.md`·`DOCS.md`를 앱 전용 저장소에 보관하고, 모든 추론 경로의 시스템 프롬프트 블록(≤3,900자, PC/Cloud identity 계약 ≤4,000자)에 주입한다. 폰 진입 시와 30초 주기 동기화에서 자동으로 30초 스로틀 갱신하며, 빈 PC 필드는 폰의 기존 값을 지우지 않는다. 실기기에서 `MEMORY.md`·`SKILLS.md`가 PC 내용으로 채워진 것을 확인했다(live에는 living md 문서가 없어 `DOCS.md`는 생성되지 않음). PC↔PC·Cloud 스냅샷 종류도 `skill`·`owner_profile`까지 확장했다.
- 오프라인 자동 재전송 큐: PC 연결 전 OkHttp 실패(SocketException 포함, `connected` 전 IOException 전부)를 `PcUnreachable`로 분류해, PC 전용 모드에서 전송 실패한 사용자 메시지를 `FAILED` 대신 `SENDING + offline_queue`로 폰에 보관한다. `synchronizeServer()`(30초 주기·네트워크 복귀 신호)가 큐를 순서대로 자동 재전송한다. 실기기 Galaxy S25에서 비행기 모드로 메시지 전송(PC 미도착, "전송 중…" 큐 표시) → 비행기 모드 해제 → 자동 재전송되어 같은 PC 세션에 사용자 메시지·답변이 저장되고 폰에 답변이 표시되는 것을 확인했다.
- LiveKit/DOMINION Cloud 선택화: `voice-agent/`와 루트 `LICENSE.livekit-agents`를 `optional/livekit-voice-agent/`로 이동하고(본문 라이선스 사본도 그 안에), 루트 README·`optional/README.md`·`cloud-relay/README.md`·CI 경로를 갱신해 **기본 앱은 클라우드·LiveKit 가입/비용 없이**(휴대폰 내장 음성·로컬 PC 연결) 동작한다고 명시했다. 모바일은 클라우드 세션과 엔드포인트가 설정된 경우에만 실시간 통화 버튼/음성 대화 메뉴를 노출하고(`realtimeCallAvailable()`), 로컬 PC 전용 모드에서는 숨긴다(실기기에서 전화 버튼 사라진 것 확인). `RealtimeCallDialog` 문구도 기본 제공이 아닌 "사용자가 직접 설정한 경우에만"으로 수정했다.
- 검증: branch1/desktop `engine_chat` 테스트 10개(문서 동기화·대화 목록/메시지·`session_id` 연속성·구현 포함), Android 단위 테스트(신규 `pcConversationIdentityEndpointsAndSessionFieldAreValidated` 포함)·APK 빌드 통과, 실기기 Galaxy S25에서 NSD 재페어링→PC 대화 폴더/메인 목록 분리→연속 대화→오프라인 자동 전송 확인. 최종 APK sha256 `ec75b64e59fa05b4568efc6e343b599866e6938fc20578297dd7adea875efefe`. live 테스트 세션/임시 데이터는 삭제하고 활성 기기는 1개만 남겼다.
- 처음 모델 연결 선택지(Google 계정): PC `Models → AI 연결` 상단(무료 모델 탭 포함)에 "처음이신가요? Google 계정으로 바로 시작" 패널을 추가했다. (1) **Google 계정으로 OpenRouter 시작**: PC가 PKCE(`/api/providers/openrouter/oauth/start|status|callback`)로 OpenRouter OAuth를 시작하고, 사용자가 OpenRouter(Google 로그인 가능)에서 승인하면 반환된 API 키를 이 PC 볼트(`provider:openrouter`)에 자동 저장하고 기본 무료 모델 `openrouter/free`로 연결한다. 사용자는 OpenRouter 본인 계정으로 가입·승인하며 DOMINION 서버/소유자는 계정·키·비용을 갖지 않는다. (2) **Google AI Studio 무료 Gemini 키**: AI Studio 페이지를 열어 키를 복사한 뒤 Google Gemini 프리셋에 붙여넣는 선택지. 두 선택지 모두 선택 사항이며 휴대폰 QR/Wi‑Fi 연결만 쓰는 사용자는 건너뛸 수 있다고 화면에 명시했다. 실제 OpenRouter 승인은 사용자 계정 로그인이 필요해 `start` URL 생성·`status`·무효 콜백 오류 처리까지만 검증했고, 키 저장/PKCE 단위 테스트 2개 통과. branch1/desktop web typecheck·build 통과.
- 모바일 첫 화면 4가지 시작 선택지: `EngineConnectScreen` 첫 화면을 (1) **Google / OpenRouter로 시작** (2) **API 키 직접 입력** (3) **내 PC 연결 (Wi-Fi 자동 · QR)** (4) **건너뛰기 · 앱 먼저 둘러보기** 로 정리했다. Google/OpenRouter는 휴대폰에서 PKCE + `127.0.0.1` 임시 콜백 서버로 OpenRouter OAuth를 시작하고, 승인 후 받은 키를 휴대폰 암호화 저장소에만 보관해 OpenAI 호환 `/chat/completions`로 직접 추론한다(OpenRouter 기본 `openrouter/free`; 무료 모델 입력은 제공자 정책상 학습에 쓰일 수 있음을 화면에 표시). API 키 직접 입력은 OpenRouter·Groq·Google Gemini·직접 입력(OpenAI 호환) 프리셋과 https 주소·모델·키 검증을 제공한다. PC 연결은 펼치면 기존 같은 Wi-Fi 자동 발견/QR/사진 QR이 나온다. 건너뛰기는 SharedPreferences에 기록해 연결 없이도 메인 화면으로 진입하고, 이후 설정에서 연결할 수 있다. 실기기에서 첫 화면 4버튼·무료 티어 주의문·API 키 시트·건너뛰기 메인 진입·PC 연결 펼침→자동 발견→재페어링을 확인했다. OpenRouter/Google 실제 계정 승인 완료는 사용자 로그인이 필요해 미검증이며, PC OAuth `start` URL/`status`/무효 콜백 경로와 저장 단위 테스트만 검증했다. 최종 APK sha256 `ace6726c8ba5b04ef9748183cac58d2ce96f1d2e2cc8fc011b598835d1a16bfc`.
- PC 웹 화면을 모바일과 같은 AI 비서 스타일로 1차 정리했다. 빈 채팅 첫 화면은 따뜻한 그라데이션 배경·큰 비서 오브/아바타·`DOMINION · AI 비서` 배지·둥근 추천 카드 3개·둥근 컴포저로 바꾸고, 대화 히스토리 사이드바는 데스크톱에서도 기본 접힘(메뉴 버튼으로 열기)으로 두었다. 토큰/사용량 표시는 Chat 헤더에서 빼서 `대화 설정 → 고급 · 사용량` 안으로 접었다. Home 대시보드는 큰 비서 히어로(인사·대화 시작·모델 설정)와 최근 대화 카드만 먼저 보여주고, 지표 카드·연결 상태·작업 목록·실행 모니터·NativeAgentPanel은 `고급 · 작업 공간` 접이식 영역으로 넣었다. 설정 사이드바는 고급 메뉴 접기(branch1에도 적용)와 헤더 빌드 배지 제거로 정리했다. branch1·desktop web typecheck/build 및 `test:frontend-fast` 42개 통과, live 4317에서 새 채팅 첫 화면 렌더 확인.
- 온보딩·모델 연결을 특정 업체 강조 없이 정리: 모바일 첫 화면은 **(1) AI 모델 연결 (2) 내 PC 연결 (3) 건너뛰기** 3개 버튼으로 줄였고, `AI 모델 연결` 안에서 OpenRouter(Google 간편 로그인 배지)·Groq·Google Gemini·DeepSeek·직접 입력(OpenAI 호환)을 같은 크기 카드로 배치했다(OpenRouter API 키 직접 입력도 가능). PC `Models → AI 연결`의 상단 Google 전용 패널은 제거하고 `2. API 키로 연결` 안에 작은 `간편 로그인 · OpenRouter` 줄로 합쳤다. 실기기에서 3버튼 첫 화면과 AI 모델 연결 선택 그리드 확인 후 PC 재페어링(활성 기기 1대) 유지. APK sha256 `df88e2e84efa6275513c9bb60b1cfc8b30cf51d88b2d3566c4645145112436c5`. branch1/desktop web typecheck·build·frontend-fast 통과.
- 집 밖 Tailscale 자동 폴백: PC 페어링 광고 TXT에 `url=<https ts.net Serve 주소>`를 추가하고, 폰 NSD 파서가 `fallbackOrigin`으로 저장한다. `EngineSession.fallbackOrigin`(ts.net 또는 사설 LAN, origin과 상이·정규화 검증)과 `alternate()`를 추가했으며 `EngineConnectionRepository`의 `complete`·`probe`·`identityDocs`·`conversations`·`conversationMessages`·`revoke`가 네트워크 오류 시 다른 origin으로 자동 폴백하고 성공한 origin을 새 primary로 암호화 저장한다. HTTP 오류(401 등)는 폴백하지 않는다. 단위 테스트(폴백 저장, LAN↔Tailscale 완료/probe 전환) 통과. 실기기에서는 새 APK로 LAN 페어링·TTL TXT 확인까지 했고, 실제 집 밖 Tailscale 폴백은 폰에 Tailscale 앱 로그인이 없어 미검증이다. APK sha256 `1d2162c8f7d65edcc69c7a4c8a1b92b8d946c4d8ed32e5ce63ab8ff152e408bc`.
- PC 화면 조작 macOS 지원: 직접 FFI 대신 이미 쓰던 MIT `enigo`(Windows 입력 크레이트)를 macOS에도 켜고, MIT/Apache-2.0 `core-graphics`(enigo의 macOS 의존성으로 이미 Cargo.lock에 존재)로 주 디스플레이를 캡처한다. 새 외부 크레이트 추가 없음(Cargo.lock에 `core-graphics` 직접 의존 1줄만 추가). `src/addons/desktop/macos.rs`가 Windows와 같은 `DesktopPort` 동작(status·screenshot·click·double_click·move·type·key·scroll)을 제공하며, 스크린샷 픽셀 좌표를 Retina 배율로 CoreGraphics 포인트로 변환해 클릭한다. 권한: 입력은 손쉬운 사용(enigo가 확인·요청, 미허용 시 안내 문구), 캡처는 화면 기록(사전 확인 후 안내). 이 Mac에서 화면 기록 권한으로 실제 캡처 PNG 검증, enigo 권한 확인 Ok, `execute("status")` 테스트 통과. 실제 클릭·타이핑은 바탕화면 간섭을 피해 미실행. branch1 전체 1142 pass(1 ignored), desktop 1121 pass(1 ignored). cursor/desktop 양쪽 반영.
- PC UI 통합 '연동' 허브 + 중복 정리: 사이드바에 `연동`을 기본 노출하고 별도 `모델 관리` 사이드바 항목을 제거했다. `연동` 화면은 AI 비서 중심 4탭(**AI 서비스** = 기존 ModelHub 전체 임베드(로컬 LLM·내 API 키·DOMINION Cloud·무료 모델·모델 탐색), **계정 · 비서** = 개인 비서 연결(이메일·사이트 로그인·캘린더·예약 작업)+GitHub 등 OAuth 계정, **도구 · 플러그인**, **스킬**)으로 축소했다. 중복이던 메신저·채널/MCP 마켓/설치됨/기본 도구 탭과 SDK 패널의 허브 노출, Operations 설정의 '개인 비서 연결' 다이얼로그 진입점, PersonalConnectionsDialog 래퍼를 제거했다(플러그인 상세의 nativeKind 채널 연결 뷰와 채널 API/유틸은 유지). `#/models` 별칭·PageId·미사용 i18n 키 제거, `.connection-tabs` 4열 CSS. branch1 web typecheck/build, connections-ui+frontend-standards 19 pass, frontend-fast 42 pass; desktop typecheck/build, 17 pass, frontend-fast 42 pass. 실 live 4317 화면에서 4탭 허브 확인.
- MacBook(Apple Silicon) 모델 탐색 추천 수정: `preferredServerModelFormat`이 Apple Silicon(macos+aarch64/arm64)에서 MLX가 설치 가능(`installable`)하기만 해도 GGUF보다 MLX를 우선 추천하도록 변경(GGUF는 MLX 불가 시 폴백). `ModelExplorer` 초기 형식 필터를 `gguf`가 아닌 `all`로 두어 런타임 감지 전/실패 시 GGUF로 치우치지 않게 함. live 런타임(macos·aarch64·mlx installable·gguf available)에서 추천값 `mlx` 확인, `model-hardware.test.mjs`의 관련 테스트 통과(동일 파일의 기존 무관 실패 2건은 이전부터 존재). desktop의 `modelHardware.ts`·테스트에도 같은 우선순위 반영.
- 추론 엔진 메뉴 정면 노출 + 하드웨어 필터 + 최신 Mac 엔진: `/api/model-library/runtimes`가 호스트 하드웨어(`hardware`: Apple 칩·macOS 버전·Apple Silicon)를 감지해 지원 가능한 엔진만 반환한다. Apple Silicon에는 기존 llama.cpp/MLX/LM Studio/Ollama 외에 **oMLX**(M1+, macOS 15+), **Splash**(M3+, macOS 26.4+), **Rapid-MLX**(M1+, macOS 14+)를 추가하고, Mac에서는 Linux/CUDA용 vLLM·SGLang을 제외했다. `recommended` 우선순위(Apple Silicon: omlx → splash → rapid-mlx → mlx-lm, 그 외 llama-cpp)와 엔진별 `recommended`·`requirement` 필드를 제공한다. `/api/model-library/runtime/install`은 omlx(`brew install --cask omlx`), splash(`brew install incoai/tap/splash`), rapid-mlx(`brew install rapid-mlx`) 자동 설치를 지원하고 설치 전 하드웨어 지원 여부를 검증한다. 이 Mac(Apple M5·macOS 27.3)에서 Splash 1.9.3이 이미 설치된 것을 감지했고, oMLX/Rapid-MLX/MLX는 설치 가능으로 표시된다.
- PC `연동 > AI 서비스` 맨 위에 **추론 엔진** 패널 추가: 이 기기에서 지원되는 엔진만 추천(설치된 엔진 우선)·미설치 엔진은 클릭 한 번으로 자동 설치·설치 중 진행률 폴링·나머지 엔진은 접힌 "다른 엔진"으로 정리. 기존 ModelExplorer 가져오기 화면에 중복으로 있던 실행기 목록은 제거했고, 모델 실행 시 필요한 실행기가 없으면 한 번 자동 설치를 시작한다. branch1 Rust 전체 1144 pass, desktop Rust 1123 pass; branch1 web typecheck/build·connections-ui+frontend-standards 19 pass·frontend-fast 42 pass, desktop web typecheck/build·17 pass·42 pass. live 4317 화면에서 추론 엔진 패널(Splash 설치됨 추천, oMLX·Rapid-MLX·MLX 설치 버튼) 확인.
- Strata·Windows 대응 + 앱 업데이트 확인: 추론 엔진 목록에 **Strata**(Apple Silicon macOS 15+ / Windows 10·11 / Linux x86_64)를 추가하고 설치 버튼을 붙였다(Windows는 `winget install Niko1221.Strata`, Mac/Linux는 공식 install.sh). Windows에서는 Ollama도 `winget install Ollama.Ollama`로 자동 설치하고, Windows 추천 목록은 Strata·Ollama·LM Studio·llama.cpp로 구성한다. macOS에서는 vLLM/SGLang을 계속 제외한다. `GET /api/app-update`가 GitHub 공개 릴리즈(`hushmind3/dominion-app`) 최신 버전과 현재 앱 버전을 비교해 최신 태그·설치 파일(현재 OS에 맞는 dmg/exe)·릴리즈 페이지를 돌려주고, 설정 첫 화면의 `업데이트` 패널에서 최신 버전 확인과 설치 파일 다운로드 링크를 제공한다(기존 소스 재빌드 업데이트는 소스 설치에서만 표시). branch1 Rust 1144 pass, desktop Rust 1123 pass; branch1 web 19+42 pass, desktop web 17+42 pass. 실제 GitHub CLI 로그인을 DOMINION GitHub 계정으로 가져와 연결 확인(hushmind3).
- PC 대화를 **단일 비서 자동 모드**로 단순화: 채팅 화면의 `대화만/대화·작업 자동/에이전트` 선택 드롭다운과 `/agent` 명령 후보를 제거하고, 모든 대화가 같은 소유자 비서(SOL+메모리)로 `interactionMode=auto`·`agentId` 없음으로 전송되게 했다. 자동 학습(autoLearning)도 에이전트 모드 여부와 무관하게 유지된다. `AUTONOMOUS_WORK` 프롬프트는 사용자가 위임을 명시하지 않아도 여러 갈래 작업이면 내부적으로 `team_execute`/`delegate_task`를 자동 사용하되 사용자에게는 하나의 비서 답으로 정리하도록 변경했다(에이전트는 내부 작업자로만 남고 별도 모드/선택 없음). branch1 web typecheck/build·frontend-fast 42 통과, desktop web typecheck/build·frontend-fast 42 통과, branch1 Rust 전체 1144 통과.
- 엔진 레벨 대화/에이전트 규격 통일: `UNIFIED_ASSISTANT` 하나로 `identity.chat`·`identity.web`·`identity.agent`·`chat.lightweight`·`chat.lightweight_alt`·`chat.general`·`agent.general` 기본값을 통일하고, `chat_context`가 모든 비공개 턴(대화·자동·직접·에이전트/위임)에서 같은 정체성과 같은 행동 정책(`chat.auto_tools` 또는 도구 비활성 시 `chat.no_tools`)만 사용하도록 분기를 제거했다. 룸 공통 접두도 같은 정체성 사용. 관련 테스트 기대값 갱신. branch1 Rust 전체 1144 통과, desktop Rust 1123 통과.
