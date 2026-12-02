# branch3 handoff — Pi-only migration, 2026-12-02

The user chose to replace the custom Rust agent harness entirely with the Pi SDK and delete legacy executable code.

- Active Chat/Room/native job loops route to Pi only.
- Old Rust chat, ReActLoop and native embedding implementation deleted.
- Read-only trace replay preserved under `crates/dominion-agent-sdk/src/replay.rs`.
- Old legacy algorithmId values are aliases accepted by API admission; execution is Pi.
- Rust still owns authority, tool permissions, effect journals, memory and verification.
- Browser integration succeeded prior to legacy-code removal; latest deletion needs compilation and regression checks.

Next: fix any post-deletion compiler and stale test contracts, exercise real browser approvals and cancellation, bundle Pi/Node for releases, and measure provider-side prompt-cache hits and token costs.

## 2026-12-02 additional Pi work
- Replaced the obsolete planner test filter in the product CI workflow.
- Updated the OpenAI-completions SSE explanation fixture and added tool-free explanation catalog selection.
- Bundle Node + Pi SDK dependencies with Tauri resources and pass explicit sidecar paths to the Rust host (platform installer builds not yet observed).
- Plain-chat Pi model-call limit, thinking/reasoning metadata, per-turn usage, paid cancellation review fence and explicit new-turn Pi session rotation.
- Restore owner/agent/room system and dynamic context, scoped memory IDs, room usage breakdown and input image capabilities.
- Owner-authorized progressive tool search/invocation added for large catalogs with original Rust host schema/approval checks; targeted regression tests still required.
- Historical README/SDK/ENGINE/HARNESS references updated to declare Pi's active ownership and removed Rust loop API.

- Disabled Pi automatic paid model retries; unknown provider outcomes must be manually reconciled rather than silently retried.

## 2026-12-02 Pi child settlement fix

- Bounded the Pi child wait and the stderr diagnostics reader in `src/host/execution/pi_agent.rs`. If the bridge refuses to exit after the JSONL stream settles, Rust sends a kill request and reaps with a second bounded wait; a stuck stderr reader is aborted instead of blocking the job indefinitely.
- Commits: `c4aa8d59`, `481262a6`.
- Source-level change committed; Rust compilation, cancellation integration and platform release packaging remain unverified this session.

## 2026-12-02 Pi 전환 후 실행 경계 복원
- 그룹방/일반 채팅 Pi 세션 키를 모드·에이전트별로 분리. 기존 공용 복구 포인터는 사용하지 않으며 저장된 사용자/에이전트 대화에서 새 Pi 세션을 구성한다. `df796f65`.
- 준비된 그룹 문맥 보존, 숨겨진 도구 실행 시 실제 도구 이름·인자 및 결과의 UI/검증 이벤트 전달. `7e4993de`.
- Pi 1.7.0의 `ModelRuntime.streamSimple` 경계에서 요청 전 모델/스텝/토큰/시간 예산 검사를 수행한다. 요약/압축도 동일 스트림에서 계수한다. Rust가 호출 제한과 동시성 permit을 승인하고 종료 시 반환한다. 일반 채팅은 1회 모델 요청만 허용하고 자동 압축은 끈다.
- 선택한 추론 강도를 Pi SDK의 실제 모델 지원 목록으로 검사하여 반영한다. Pi 내부 finishTurn 훅을 보존한다. 초과 또는 응답 불명 상태는 재시도하지 않는다.
- 새 `pi-bridge/policy.test.mjs`를 빠른 CI에 연결하고 데스크톱 번들에 policy 모듈을 포함한다.
- 근거: [Pi v1.7.0 고정 리비전](https://github.com/earendil-works/pi/tree/fb0fe823539f6d04850f6e34748c01f01f212e1f) (MIT), `packages/coding-agent/src/core/sdk.ts`, `core/model-runtime.ts`, `core/agent-session.ts`, `packages/agent/src/agent-loop.ts`, `types.ts`, `packages/ai/src/utils/event-stream.ts`. 검색 2026-12-02: Pi SDK 1.7.0 / finishTurn / prepareRequest / streamSimple. 일반 prepareRequest는 대화 모델 요청만 포괄하므로 압축까지 같은 경계에서 제한하는 모델 런타임 스트림 래퍼를 선택했다.
- 현재 환경에는 Cargo 및 저장소 clone 네트워크가 없어 Rust/실제 Pi 통합·설치 검증은 미완료. 원본 Pi 코드 검토 및 원격 커밋과 로컬 단위 검증을 구분한다. 실제 공급자 cache/cost 비교, Codex/CLI 호환 경로, 폐기 provider 코드 참조 감사도 남았다.


### Pi 이식 후속: 실행 원장 및 Room 계약 (2026-12-02)
- Pi 요청 허가 응답 전 execution 레코드에 모델 호출 write-ahead marker를 원자적으로 저장한다. 정상 정산만 marker를 해제하며 취소·불명확 종료는 needs_review 및 재호출 차단 대상으로 유지한다. 이전 kernel marker는 과거 기록 호환 전용이다.
- Room의 현 소유자 발화는 증거 JSON에서 제외하고 마지막 요청으로 한 번만 보낸다. 새 Room Pi 세션은 임의 SQLite 전체 기록 대신 호스트가 선별한 문맥으로 시작하며 현재 발화 첨부 ID와 기존 accounting API 계약을 보존한다.
- 429 탐지 정규식 수정. 취소 E2E는 Pi marker를 검증하도록 이관했으며 기존 needs_review 및 실제 모델 호출 횟수 검증은 유지했다.
- 검증: policy 단위 테스트 5/5 통과(6503c36). 이전 7e4993d SDK/실브라우저 통과, 제품 Room/취소 회귀는 이 패치 검증 대상. 현재 패치 Rust/통합 CI 결과 미확정. Codex/CLI 직접 연동 및 잔재 전수 검증은 남아 있다.

## 2026-12-02 legacy harness physical deletion
- Deleted 13 retired implementation/test files: src/conversation/chat/codex_ws.rs, src/conversation/chat/continuity.rs, src/conversation/chat/provider/anthropic_http.rs, src/conversation/chat/provider/codex_http.rs, src/conversation/chat/provider/context_budget.rs, src/conversation/chat/provider/openai_http.rs, src/conversation/chat/provider/wire_formats.rs, src/conversation/chat/provider/tests.rs, src/features/providers/native_cache.rs, src/features/providers/native_codex_ws.rs, src/features/providers/native_model.rs, src/features/cognition/adaptation_loop.rs, src/host/execution/program.rs.
- Chat provider facade now resolves the selected route only. Removed old completion structs and obsolete protocol-specific tests/CI targets; active Pi chat, SDK, tool authority, memory, recovery, room and browser acceptance remain. Architecture check rejects resurrecting the deleted modules.
- Previous complete non-Pi baseline: 9ee848c770bd6092bb077604afe2347f7c6ac210. No need to keep the retired executable code in branch3 for comparison.
- This is source cleanup, not a claim of a successful live model benchmark. Actual GitHub compile/regression results of this commit must be checked. Codex/CLI provider support is not implemented by the current Pi host; existing account data remains untouched.

- 52e41aa compile revealed two non-executor dependencies of the removed program module. Extracted the pure predicate evaluator and balanced JSON object parser into cognition/evidence_values.rs; the retired program runner stays deleted. Updated source architecture tests and restored the public execution_operation.arguments field so product receipt consumers see the actual inputs. No runtime behavior test removed for this compatibility repair.

## 2026-12-02 Upstream Pi SDK extensions
- Replaced custom discovery/proxy with Pi 1.7.0 native tool_search (BM25, dynamic loadout) and codemode (QuickJS tool composition). External effects still traverse Rust's frozen allowlist, schema and approval journal. Codemode model namespace disabled to prevent unaccounted provider requests.
- DefaultResourceLoader owns resource/extension lifecycle; in-memory settings disable untrusted extension/skill/context auto-discovery. Agent mode uses upstream system prompt plus product identity; plain chat retains its own prompt. Paid cache warming and provider retries explicitly disabled.
- Source: upstream v1.7.0 fb0fe823539f6d04850f6e34748c01f01f212e1f, core/sdk.ts, core/agent-session.ts, core/resource-loader.ts, extensions/tool-search/tool.ts, extensions/codemode/tool.ts, examples/sdk/14-codemode-mcp.ts.
- Existing discovery fixture migrated to native tool_search and direct discovered tool; retains three calls, actual file result and durable receipt. Actual codemode sandbox and SDK integration validation pending. Native Pi MCP auto-connect disabled; approved MCP tools remain mediated through the product host. No real-model benchmark result yet.

## 2026-12-02 사용자 결정: 백엔드를 Pi Durable로 교체
- 사용자 지시: 기존 구현/프론트 API 보존을 목표로 삼지 않고 Pi 공식 기능 우선, 없는 기능만 이후 재구현. 프론트 리팩토링 허용, 백엔드 우선.
- runner.mjs의 Coding Agent 실행 루프를 제거하고 @earendil-works/pi-durable 1.7.0 Harness.open, SQLite 저장, root.submit/settlement, native tool task, compaction, UsageDoc 및 watch를 실제 호출 경로에 배치. Coding Agent 패키지는 공식 ModelRuntime 모델 설정/인증 처리만 사용. Native Durable tool_search/codemode 활성화. requestId는 호스트 실행 ID로 전달.
- Pi Durable 원본 v1.7.0, MIT: fb0fe823539f6d04850f6e34748c01f01f212e1f. 검토: packages/durable/README.md, harness/types.ts, harness/generation.ts, harness/tool.ts, harness/harness.ts, examples/08-context.ts, 25-coding-agent.ts, 33-turn-limit-and-continue.ts, 44-approval-gate.ts, storage/sqlite/node.ts, pi-ai models/identity, coding-agent model-runtime.ts. 기존 Rust 외부 효과/승인 및 비용 원장 안전 펜스는 유지. 충돌한 작업을 재시도하지 않고 검토 대상으로 종료하며 자동 복구 재개는 미연결. 기존 데이터는 삭제하지 않음.
- 이번 변경은 실행 루프와 세션 저장 교체이며 기존 Rust 작업 상태/기억/영수증 projection의 물리 제거, 원본 파일/셸 도구 전환, 프론트 데이터 계약, 실제 Durable 통합 검증 및 성능 비교는 아직 별도 작업. 구형 하네스 fallback 없음.

- 공식 Durable 패키지+SQLite+로컬 HTTP 모델 fixture를 실행하는 직접 검증 추가: 도구 실행, 저장소 재열기, 대화 복원, 동일 requestId 중복 방지 및 토큰 합계. 실행 결과 미확정. 기존 브라우저 실패 원인은 UI 기본 thinking=true와 비추론 모델의 충돌(46720232801 로그)로 확인했으며, 명시적 effort는 엄격히 검증하면서 기본 옵션만 모델 지원 능력에 맞춘다.

- 327be448의 실제 제품 Rust chat 검사 17/19 통과. 실패 2종 중 초기 transcript import의 pending Tx 문제는 dcdc0fef에서 await로 해결. 빠른 응답에서 Pi의 throttled partial watch가 최종 텍스트를 놓치는 문제는 committed assistant entry 이벤트를 함께 표시하도록 수정. UI의 구형 createAgentSession/SessionManager 구조 검증을 Durable 실제 호출 계약으로 이관. 최신 통합 결과 미확정.

## 2026-12-02 Pi Durable 재개 및 호스트 체크포인트 축소
- 신규 독립 prompt job은 동일 SQLite 및 requestId로 재개. 시작 입력/도구 권한/작업 디렉터리/모델 경로 지문이 일치하고 미확정 외부 효과/유료 호출이 없을 때만 복구 worker에 재등록. Pi native resume 및 submission.wait가 작업을 이어간다. interrupted generation retry는 계속 비활성. 동일 Pi tool task ID는 호스트 idempotency key로 사용하며 완료된 외부 결과를 돌려주고 미확정 결과는 재호출하지 않는다.
- Rust per-tool in-flight 및 실행 스냅샷 checkpoint 제거. 최종 nativeState는 API 표시/검증용 projection. 외부 권한 및 실제 효과 receipt, 비용 승인 카운터는 중복 에이전트가 아닌 호스트 경계로 유지한다. 재개 시 이전 호출/토큰/외부 도구 수를 유지한다. chat/room 자동 복구는 이 변경 범위에서 제외. 변경된 입력/권한 또는 알 수 없는 결과는 검토 대상으로 종료.
- 검증: 이전 99a9bcf fast 전체 성공(46724834286), dcdc0fef 실브라우저 성공(46724576256). 이번 수정의 CI와 장애 주입 검증은 미확정. 프론트엔드 변경 없음.

- 수동 압축의 자체 Rust 요약/토큰 추정/체크포인트 생성 코드 제거. 기존 /compact API가 공식 Pi Durable root.compact + waitForTask + summary submission을 호출하며, 원문/구형 session_compaction 레코드는 삭제하지 않는다. scoped memory/reference evidence는 GenerationTask.beforeRequest에서 해당 요청에만 주입하며 Pi 영속 사용자 발화에 매회 중복 저장하지 않는다. 장기 기억 검색 자체는 Pi에 없는 기능으로 별도 제품 경계이며 사용자 데이터 삭제하지 않음. 기존 대화에서 이미 저장된 중복 문맥은 역사적 데이터로 보존. 이번 소스 변경은 아직 통합 검증 미확정.

- Pi native transcript이 비어 있을 때만 legacy history를 host에 요청하도록 변경. 재개 및 기존 대화의 반복 전체 읽기/전송 제거. 기존 저장 레코드는 변경하지 않음. 제품 CI에서 이미 삭제된 room_catalog_cache 및 Rust 압축 token_budget 테스트 필터를 제거하고 실제 native Durable history/compaction 통합 테스트로 교체. a33effe fast 통과(46728171563), product 실패 원인은 실행되지 않는 폐기 테스트 필터(46728171640). 최신 커밋 테스트 결과 별도 확인 필요.

## 2026-12-02 Pi 원본 기본 도구 연결
- workspace_read/write/replace, file_read/write, shell_exec의 기본 실행 경로를 공식 Pi Durable createReadTool/createWriteTool/createEditTool/createBashTool 및 NodeExecutionEnv로 변경. 기존 API 이름은 호환 별칭이며 실제 실행은 upstream.execute에 위임. Rust는 승인, canonical workspace 경계, 효과 영수증만 처리. 동일 native tool task는 interruption 후 무조건 재호출하지 않는다. shell child에 provider API key를 환경변수로 상속하지 않음.
- 버전 검증 range edit, 목록 조회, terminal argv 실행 등 Pi 기본 도구와 다른 계약은 아직 Rust에 남아 있다. 기존 conditional/preflight write를 무조건 덮어쓰기로 약화하지 않도록 native mutation에서는 거절하며 별도 명시적 versioned range edit 사용이 필요하다. 기존 Rust local_tools 구현은 다른 제품 호출/테스트용으로 아직 물리 삭제하지 않았다. 실모델 비교, 전체 잔재 제거 및 최신 통합 검증 미완료. 프론트 미수정.
- 원본 MIT v1.7.0 fb0fe823539f6d04850f6e34748c01f01f212e1f: packages/durable/src/tools/{read,write,edit,bash,path-utils}.ts, env/node.ts, harness/types.ts, define.ts. 실제 파일·편집·셸 결과를 확인하는 deterministic local HTTP integration test 추가. 이전 efde1b3 fast/SDK/live browser 성공. 이번 커밋 결과는 별도 확인.

## 2026-12-02 중복 Rust SDK 실행기 물리 삭제
- 68fdfca fast 전체 성공(46730667068); 공식 Pi read/write/edit/bash 실제 파일/셸 테스트 통과. 32b7dcde 브라우저 및 Rust SDK 성공(46730433963,46730433838). 기존 product 실패는 MCP 승인 timeout(46729053271), 별개 확인 필요.
- Rust runtime scheduler.rs, dispatch.rs, 구형 dispatch_safety 테스트 및 미사용 Host DurableJournal 삭제. 이전 예산/병렬 배치 실행 알고리즘과 model/tool 실행 trait 제거. 공개 request/result schema와 역사적 snapshot/receipt replay만 유지. 기존 SDK 외부 컴파일 계약의 의도된 변경이며 원본 baseline Git 기록 보존. PI 실행 승인/비용/취소 및 actual effects 검증은 기존 실통합 테스트 유지.
- 기본 파일 읽기/쓰기/편집/셸의 Rust dispatch arms와 중복 편집/셸 실행 함수를 삭제; 해당 호출은 Pi 외에는 거부. 명시적 line-range CAS, directory pagination, argv terminal 및 제품 도구는 Pi 기본 도구와 다른 계약으로 유지. 이번 커밋 컴파일 결과 미확정. 프론트 미수정.

## 2026-12-02 실모델 2-way 비교
- scripts/compare-pi-harness.mjs 및 sub3-real-model-benchmark.yml 추가. old SHA 9ee848c770bd6092bb077604afe2347f7c6ac210 vs 실행 시점 branch3 SHA, 두 실제 Rust 바이너리의 embedded SHA/별도 작업 경로 확인. 같은 단일 Ollama qwen3:1.7b 모델 digest, 동일 허용 도구/한도/샘플링, 사례 순서 교대, 작업마다 모델 unload/warmup. 3가지 파일 작업의 정확한 산출물/원본 유지/실제 종료 상태 판정. 실제 공급자 SSE usage와 호출 수/latency 측정. usage 누락은 null로 유지; 실패 포함. no paid API, 기존 사용자 데이터 접근 없음. 오픈 모델 공식 https://ollama.com/library/qwen3:1.7b, 공식 릴리스 https://github.com/ollama/ollama/releases/tag/v0.40.18 (linux-amd64 SHA256 고정). 이 작은 모델은 최초 비교에 선택한 조건이며 사용자 로컬 9B/27B 성능 일반화 불가.
- GitHub Actions push-trigger 실행으로 실제 CPU 비교를 시작한다. 아직 측정 결과는 없으며 테스트 fixture를 실모델 성능으로 계산하지 않는다. 로컬 컨테이너는 GitHub DNS/Cargo/지원 Node 런타임 부족. 프론트 미수정.

## 2026-12-02 Pi native 도구 선택 경계 정리
- Rust의 한국어/영어 키워드 및 물음표 기반 `pure_explanation` 도구 억제 분기를 삭제했다. 사용자 설정에서 도구가 허용되면 Pi가 실제 필요 여부를 판단한다. 일반 채팅의 명시적 도구 차단은 유지한다.
- 승인을 통과한 호스트 도구 이름을 정렬해 Pi 등록 목록 및 모델 입력의 비결정적 순서 변화를 줄였다. 이름 중복은 등록 전에 오류 처리한다.
- 14개 초과 도구 중 Pi deferred tool_search가 맡는 구조를 명시적 `allowedTools` 부분집합에도 적용했다. 허용 목록의 범위와 실행 승인 검사는 Rust 호스트가 계속 강제한다.
- 단순 질문이 Rust 휴리스틱으로 도구를 잃지 않는 Room 실모델 경계 회귀 테스트 추가. 코드 커밋: `87eacaef`, `e5cd1306`, `18bf86cc`.
- 검증: GitHub 소스 변경/커밋은 확인. 현재 컨테이너에 Cargo 및 전체 Pi npm 의존성이 없어 Rust 컴파일·Pi 통합 테스트·캐시 적중률 실측은 **실행하지 않았다**. 실모델 비교와 단발성 Node 브리지의 상주형 전환, 중복 Rust 작업/세션 projection 축소는 남은 작업이다.

## 2026-12-02 Pi Durable versioned handshake
- `pi-bridge/runner.mjs`가 일반 입력뿐 아니라 공식 Pi 압축 경로에서도 `ready`를 정확히 1회 보내며 프로토콜 버전 1과 실행 엔진 `pi-durable-1.7.0`을 선언한다. 준비 신호는 Pi 하네스/세션 초기화와 구형 대화의 1회 import 이후에만 전송한다.
- Rust 호스트는 프로토콜 버전·엔진·대화 ID·중복 ready를 확인하고, 일치하는 준비 신호 전에 모델 호출을 승인하거나 정상 완료를 수락하지 않는다. Pi 공식 앱 실행 루프의 대체 구현은 추가하지 않았다.
- 동일한 공식 Durable 로컬 HTTP 통합 테스트에서 일반 입력과 압축의 준비 이벤트를 검증하도록 수정. 코드 커밋: `93e29e4a`, `7d05dfaf`, `fb95775a`.
- 소스 변경과 원격 커밋 확인. 현재 실행 환경에는 Rust/Cargo와 Pi 패키지가 없어 해당 커밋의 통합 실행 결과는 미확정이다. 기존 히스토리 호환, 유료 공급자 호출 오류의 재실행 방지, host effect receipt는 기존 계약을 유지한다.

## 2026-12-02 Pi Room 자체 문맥 알고리즘 실행 제거
- Room 채팅 활성 경로에서 `room_context::compile`을 호출하지 않도록 전환. Rust의 동적 후보 채점·선택·토큰 예산 편집은 현재 Pi Room 모델 요청 경로에서 실행하지 않는다. 대신 `pi_system_prompt`로 정적 방/에이전트 정체성을 구성하고, 호스트 권한 상태·공유 상태·과거 확정 주인 상태·한정된 동료 인용·장기 기억·검증된 workboard만 요청별 증거로 제공한다.
- 원래 Room 포함 일반 채팅도 Pi Durable가 소유하는 SQLite transcript에 주인 및 해당 에이전트의 과거 발화를 **빈 세션일 때 1회** 가져오도록 변경했다. 매 턴 Rust가 본인 과거 발화와 응답을 다시 주입하지 않는다. 동료 메시지, 외부 참여자, 호스트 확정 증거는 데이터로만 전달한다. 이전 사용자 발언을 Pi assistant로 위장하지 않는다.
- 최신 주인 발화 이후 다른 주인의 발화가 발생한 경우 뒤쪽 사건을 현재 턴으로 끌고 오지 않도록 경계를 추가했다. 기존 Pi chat 세션과 저장 데이터는 삭제하지 않았다.
- 코드 커밋: `89957bb9`, `10ed6ccb`, `8d451c8a`, `1da2fcdf`, `87b16c85`, `44a692e0`, `1c897a17`, `500cc6bb`, `1c1e625f`.
- 검증: 원격 GitHub 커밋 및 소스 경로 정적 재조회. 새 E2E는 추가했으나 실행하지 못했고, 실제 Room 기능·원장/승인·다중 화자 계약 회귀 검증이 필요하다. 과거 `room_context::compile`은 테스트/다른 경로 보존을 위해 소스에 남아 있으므로 물리적 잔재 제거가 완결된 것은 아니다.
- 다음: Rust의 중복 UI execution projection 축소, 프로세스당 1회 Pi 브리지 재실행 제거, Codex CLI 연동, 실제 모델 비교/배포 검증. 복구 불확실 시 중복 유료 호출 불가 원칙 유지.

### Pi-native Room 후속 검토 및 정합성
- Room evidence는 현재 주인 발화 뒤 다음 *주인* 발화 이전의 자료만 현재 턴 workboard로 해석한다. 외부 참가자의 사용자형 발언은 주인과 구별해 peer 증거로 처리한다. 과거 본인 응답은 Pi SQLite transcript에만 있다.
- 실행 스키마 `contextPolicy`를 `pi-durable-native-transcript`로 변경해 더는 폐기된 Rust 컨텍스트 랭커가 실행된 것으로 보고하지 않는다.
- 방 기본 프롬프트 및 2턴 Pi Durable 재사용 검증 테스트 추가. 코드 커밋: `1c897a17`, `500cc6bb`, `1c1e625f`, `70c24a01`, `11e9bf4f`.
- 실제 cargo/Node Pi 의존성 실행 결과는 미확정. 백엔드 상주 서비스/기존 projection 완전 제거/모든 Pi 능력과 제품 UI 재연결은 미완료.
