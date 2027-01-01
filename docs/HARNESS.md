# DOMINION Rust agent harness — current contract (2026-11-20)

## branch1 대화·작업 경로 정리 (2026-12-10)

- 화면은 `interactionMode`와 사용자가 정한 도구 권한을 전달한다. 작업 의도는 `TurnRequest::from_value`와 `dominion_algorithms::tool_selection::private_tool_request`에서 한 번 판단한다. 별도 분류 모델이나 프런트의 중복 키워드 목록을 사용하지 않는다. 명시적인 `directChat`과 도구 비활성화는 자동 모드보다 우선한다. 기존 SDK 요청의 기본 동작은 유지한다.
- 일반 대화에는 도구 스키마를 보내지 않는다. 명시적 웹 검색은 기존 `run_required_web_search`의 승인·실행 영수증 경계를 거쳐 한 번 실행하고, 결과를 포함한 답변 모델 요청 한 번으로 처리한다. 단순 검색에 공개되는 스키마는 `web_search`, `http_fetch` 두 개다. 코드 작업에는 제한된 파일·터미널·위임 도구와 기능 탐색만 제공하고, 외부 MCP 목록은 필요할 때 조회한다. 방은 기존의 별도 관련 도구 선택기를 유지한다.
- 압축은 `compact::before_turn`에서 오래된 기록을 입력에서 제외하기 전에 수행한다. 요약도 현재 선택한 Codex·Anthropic·CLI·호환 API 어댑터를 사용한다. 원문과 세션 ID는 SQLite에 보존하고, 요약에 실제로 포함된 완전한 턴까지만 체크포인트를 이동한다. 빈 요약·잘린 출력·한도 초과는 오류로 보고하며 원문을 요약된 것으로 처리하지 않는다. 압축 사용량은 원래 세션의 `compact` 비용으로 기록한다.
- 모델의 실제 문맥 한도와 실행의 작업량 상한은 구별한다. 제공자가 보고한 실제 문맥을 저장하며 사용자의 명시적 모델 설정을 우선한다. 개인 대화는 보고·설정된 문맥(256K 등)에서 실제 출력 예약과 시스템·검색·도구 스키마·이전 요약 비용을 뺀 범위를 사용한다. 별도 8K 기록 상한이나 알려진 모델에 대한 32K 강제 상한을 적용하지 않는다. 계산한 기록 예산은 보고에만 쓰지 않고 실제 기록 선택에도 적용한다: 문맥에 맞는 이전 대화는 그대로 보내고, 넘치는 가장 오래된 행만 선택에서 빠지며, 빠진 턴을 요약으로 대신하는 일은 압축이 맡는다. 실제 고정 프롬프트를 조립한 뒤 남은 기록 공간의 80%에서 같은 세션을 압축한다. 임계는 라우트가 보고한 기록 예산에 대한 비율로만 정하며 고정 토큰 상한을 두지 않는다: 256K를 보고하는 모델은 그만큼의 여유를 그대로 쓰고, 더 작은 문맥을 보고하는 라우트만 더 일찍 압축한다. 도구 출력과 스킬이 몰리는 작업이 중간에 끊기지 않도록 최신 턴과 완전한 도구 교환은 보존한다. 체크포인트로 표현되지 않은 원문을 조용히 버리지 않으며 최신 사용자 입력과 완전한 도구 교환을 보존한다. 문맥을 보고하지 않는 어댑터는 기존의 보수적인 32K 운영 추정으로 압축하며 contextCapacitySource=fallback, 실제 providerContextTokens=null로 구별한다. 이 추정값은 모델의 실한도나 256K 지원 주장이 아니다. 요약 입력도 선택 모델 한도를 따르며 과거의 별도 24K 상한을 사용하지 않는다. 압축 시작 임계는 비율로만 정하므로 별도 고정 상한이 없다.
- 기본 운영 guard는 비용 상한이 아닌 중복 입력을 제외한 작업량 상한이다. 실제 첫 입력을 한 번 계산하고 기존 64K의 추가 작업 여유(명시 출력 예약이 더 크면 그 예약)를 둔다. 이후 동일한 프레임 prefix는 작업량에 다시 넣지 않고, 새 assistant·도구 결과·변경 스키마와 모든 모델 출력은 계산한다. 앞부분이 변경되면 그 이후 입력은 보수적으로 다시 계산한다. 따라서 100K 문맥으로 모델→도구→모델→최종 답변을 이어갈 수 있으며, 문맥에 라운드 수를 곱해 예산 숫자를 키우지 않는다. 새 작업량이 소진되면 다음 모델 호출 전 중단하거나 출력 한도를 낮추고 기존 라운드 8회·도구 40회·시간 600초 게이트를 유지한다. 실제 원액 입력·캐시 읽기·비캐시 입력·출력 및 압축 비용은 계속 별도로 전부 기록하며, 명시적 tokenBudget, budgetUsd와 도구·위임 한도는 실제 전체 요청에 대해 기존 게이트로 강제한다. 이미 청구된 정상 답변은 원액 입력이 64K를 넘었다는 이유로 버리지 않는다.
- 네이티브 로딩은 GUI·API에서 16K를 몰래 고정하지 않는다. GGUF는 실행기의 모델 기본 창을 사용하고 `/props`의 로딩된 `n_ctx`를 관측한다. LM Studio는 자동일 때 컨텍스트 CLI 옵션을 생략하고 일치하는 로딩 인스턴스의 설정을 읽는다. 미보고 MLX 한도를 만들어 저장하지 않는다. 명시 요청·기존 선언·실측값을 `runtimeContext`에서 구별하며, 출처 불명인 과거 사용자 설정은 보존한다. 명시적인 `context:0`은 루트 요청을 자동으로 전환하고, 모델별·엔드포인트별 선언은 유지한다. 로딩 검증 실패 시 소유한 프로세스만 정리하고 이전 설정을 보존한다.
- 로컬 Qwen의 추론 제어는 `chat_template_kwargs.enable_thinking`과 `reasoning_effort`로 전달한다. Strata·Splash 같은 외부 실행기는 해당 서버의 호환 API를 통해 연결한다. 이번 변경은 실행기 자체를 내장하거나 특정 GPU의 처리 속도를 입증하는 변경이 아니다.
- Windows 실행 파일 탐색·홈 경로·npm 명령 래퍼·자식 프로세스 PATH는 `platform::process`로 통합했다. MCP·CLI 로그인·CLI 모델·터미널·플러그인이 이 경로를 공유한다. 표준 npm 래퍼는 실제 Node 진입점으로 실행해 한글·공백 경로와 여러 줄 인자를 보존한다.
- 스킬 화면 가져오기와 `skill_manage`는 동일한 저장소 가져오기 구현을 사용한다. 실제 SKILL.md와 필요한 파일을 설치하고 활성화하며, 여러 스킬 저장소에서는 대상을 선택한다. 목록·설치·활성화·비활성화 권한과 실행 영수증은 기존 게이트를 따른다. 프로세스 대기 루프를 별도로 두지 않고 공용 취소·시간 제한 실행기를 사용한다.
- 중복 `task_result`와 초안 전용 `skill_propose`는 모델 공개 목록에서 제거했다. 저장된 작업의 호환 호출은 유지한다. 핵심 도구의 한국어 이름·설명은 `assets/tool-catalog.ko.json`에서 엔진과 React가 공유하며, 승인·실행 중 표시와 완료 후 대화 기록에 사용한다.

검증 위치: [Windows·Mac 새 소스 실행](https://github.com/hushmind3/dominion/actions/runs/48540371977), [실행·복구·대화 회귀](https://github.com/hushmind3/dominion/actions/runs/48540371956), [프런트 계약](https://github.com/hushmind3/dominion/actions/runs/48540371898). 대상 소스 커밋은 `7000a5d2519e33f712cf71fbc72f08b96e68bce9`다. 새 소스 검사는 기존 의존성·빌드·사용자 DB·계정 키를 가져오지 않고 각 OS에서 설치·빌드한 실제 Rust 서버와 React 화면을 사용한다. 키 없는 프로토콜 픽스처로 대화·검색·재시작 복원을 검증하고 1440px·1280px 데스크톱 화면과 요청 기록을 남긴다. 픽스처의 토큰 사용량은 실제 모델 청구나 GPU 속도 측정값이 아니다.

UI 사용성: 개인 대화와 그룹은 같은 `ToolActivity`를 사용한다. 도구 전용 기록은 작은 접힌 줄로 표시하고, 이름·설명·실행 증거는 사용자가 펼칠 때만 보여준다. 그룹 수행자는 요약에 유지하며, 상세를 닫으면 조회 구독도 해제한다. 저장된 추론은 기본 접힘이며 자동 작업 모드에서도 같은 공용 권한 메뉴를 제공한다. 개발 환경에는 승인된 `$CODEX_HOME/skills/ui-ux-pro-max`에 공식 UI UX Pro Max를 설치해 공통 컴포넌트·의미 토큰·필요할 때 상세 공개 원칙을 적용했다. 이 스킬은 DOMINION 실행 의존성이 아니다.

교체·복구 범위: 제공자는 기존 어댑터 조립 지점에서 선택하며, 데이터는 제공자 형식으로 옮기지 않는다. 새 관측 한도와 압축 기록은 부가 레코드다. 원본 대화·승인·실행 기록·계정 키를 삭제하지 않는다. 남은 결합은 자연어 작업 의도 정책과 추정 토큰 계산, 한도 미보고 어댑터의 보수적인 운영 추정이며, 모델별 실제 처리량과 품질은 별도 실측이 필요하다.


## Execution graph

`Chat / Rooms / Tasks / Workflows / SDK → product adapter → dominion-harness::Engine::drive → dominion-core contracts / tool admission → providers + SQLite journal`

- The **single mandatory Rust harness loop** is
  [`dominion-harness::engine::Engine::drive`](../crates/dominion-harness/src/engine.rs).
- The **`dominion-core` crate** owns immutable execution contracts, budgets,
  model-call admission, cancellation and replay-safe receipts. It owns **no
  parallel agent loop**; product-specific approval/verification adapters
  enforce the contract on all effects.
- Optional planning, tool-selection, memory and model strategies belong to
  `src/addons` and do not create new execution engines.
- Product adapters own provider transport, task context, verification evidence and storage.
- Tools are gated by approval, read-only delegation, cancellation and remaining budget.
- Side-effect results that cannot be confirmed after a crash are marked **needs_review**, never silently replayed.
- User-requested source edits follow ordinary `inspect → edit → test → verify → report`; no RSI campaign or auto-adoption loop.
- Explicit user corrections, verified procedures, failures and existing chat/file/task records remain persistent.


## Evidence-conditioned agent execution (2026-11-18)

The Rust product path preserves real task-verification evidence across attempts.

- On failed tool actions, the adaptation planner proposes causal hypotheses and testable predictions. The Rust diagnostic policy in src/engine/adaptation/diagnostics.rs admits only workspace-local reads that classify every surviving hypothesis. A bounded contingent minimax policy (up to three observation steps, 12 probes, 16 hypotheses) minimizes worst-case remaining ambiguity under the actual remaining tool budget, rather than selecting a single balanced Gini split. A fresh real receipt triggers another policy calculation. The prediction partitions come from the model, never from claims of actual results.
- Each read passes through the normal budget, approval, cancellation, journal and tool-dispatch pipeline. A receipt ID, result digest, compact observation, prediction and actual three-valued verdict are retained as execution.adaptationDiagnosticHistory. Missing observations never refute hypotheses. Four diagnostics is the per-failure ceiling, and one tool slot is reserved for remediation.
- Actual read results can remove contradicted explanations and trigger one additional budgeted model call to recompose remediation actions. Diagnostics and repairs remain distinct; merely reading a file cannot satisfy a mutating goal.
- For ordinary tasks, verification records exactly which acceptance postconditions remain or were resolved after each tool round. execution.acceptanceTrajectory stores up to 12 snapshots. Unchanged gaps mark a stalled task even if tools continue returning successful receipts; the subsequent model step receives the concrete missing condition and evidence-based instruction to change its approach. Identical round snapshots do not duplicate progress. The latest acceptanceProgress holds the sole full proof lineage graph; bounded acceptanceTrajectory entries preserve lightweight gap/receipt deltas. A verified state or repeated unchanged receipts avoids another SQLite operation-history scan.
- The original acceptance verifier continues to own completion. Model predictions, tool transport success, and self-reported progress are never sufficient alone.

Current scope: evidence-conditioned adaptation on tool failures, adaptive diagnostic lookahead and progress-based replanning for ordinary action goals. This is not yet isolated counterfactual rollouts or benchmark-driven automatic harness promotion. Model predictions are not calibrated likelihoods; cross-task improvements and token/cost lift have not been independently measured. No front-end UX or SDK protocol change was made. Focused dev-profile regression checks are in .github/workflows/ci.yml.


## Distinct 2026 evidence-attribution adaptation: obligation lineage

The product runtime does not copy a reference agent's controller stages. Instead,
it uses native Dominion execution receipts, frozen postcondition verification and
the existing effect/approval kernel to reconstruct the smallest **attributable
resource-level repair frontier**.

- New `engine/obligation_repair.rs` links each *actually failing* deterministic
  postcondition to the ordered native `execution_operation` receipts on the
  same typed workspace/file resource. The graph contains failed obligations,
  tool receipts, same-resource temporal links and explicit non-discharge edges.
- A completed mutation is **counter-evidence** if the original verifier still
  fails. More nominally successful calls do not imply progress; a later read
  can show an unresolved contradiction and steer a local replan.
- Unresolved external effects are distinguished from failed mutations, unverified
  mutations, read-only observations and missing receipts; unknown side effects
  require inspection rather than an automatic retry.
- The stored `acceptanceProgress.obligationLineage` is generated from real
  verifier gaps and scoped receipts, not proposed causes. A stagnant run
  receives a resource-specific repair directive; the old acceptance gate
  retains final authority. This path does not auto-promote code or add loops.
- Verification fixtures cover conflicting read/write/read trajectories,
  unknown effects, unrelated targets, shared obligations, and prevention of
  model-invented failures. The focused CI exercises the Rust module directly.

The research context is 2026 harness trace attribution and behavior-aware
verification (HarnessFix 2606.06324 and HarnessLens 2608.27311). This is
a Dominion-specific synthesis over the native effect journal and acceptance
contracts, not an implementation of either paper's optimizer or a transplanted
Assess/Propose/Evaluate/Dispatch controller.

## Combined 2026 harness mechanics — one native adaptation path

This does **not** add another campaign, agent loop, language runtime, or independent
optimizer. It combines three 2026 open-source strengths at the existing
`attempt_model_adaptation` call site:

1. **Harness² (Google Research, 2026)** — use the existing alternative
   intervention proposals, actual discriminating probes, and evidence-conditioned
   revision. The hypotheses and diagnostics are explicitly proposals, not proofs.
2. **DeepSeek Harness PTC (2026)** — every intervention and diagnostic remains
   under the **existing** Rust tool-dispatch journal, approval, cancellation,
   budget and uncertain-effect barrier; a model-selected tool cannot bypass it.
3. **PRISM / Agent Harness Optimizer (Airbnb, 2026)** — before intervention,
   preserve the owner's frozen acceptance checks; after the real tool receipt,
   re-evaluate the **same** checks. A candidate is accepted only when at least
   one previously failed condition is resolved, no previously satisfied
   condition regresses, and the matching native receipt is complete and not
   uncertain. Only observed acceptance influences the live repair/retry path; historical
   algorithm success counters cannot overrule the owner.
   For a non-action conversational turn, the decision is `not_applicable`,
   never a fabricated success.

**Cleanup (2026-11-18):** The live adaptation path no longer calls the old
weighted-sum / expression strategy selector, which relied on unverified
`expectedProgress` and model-authored success assumptions. A single
constrained non-dominated proposal selector now compares surviving causal
explanations, observed predicate status and projected tool cost. The existing
native dispatch and frozen postcondition/no-regression acceptance gate remain
the only proof of a successful intervention. The archived `adaptation.selection` registry remains readable, but
registration, generation and activation are disabled for the retired kind.
UCB1 automatic exploration has also been removed from other algorithm
execution slots. Owner-activated kernels take precedence over
benchmark-validated alternatives and executable built-in baselines;
old statistics remain audit data, not a live exploration reward.
Redundant `diagnosticEvidence` and `acceptanceDecision` payloads were
removed from the lightweight adaptation checkpoint; full evidence remains
available through native operation receipts and the bounded adaptation log.

The compact acceptance record is stored once at
`execution.lastAdaptation.acceptanceDecision`. The bounded checkpoint retains
only its selection cursor and revision. It contains the native
operation ID, resolved and regressed obligations, and the decision. The ordinary
verifier remains the authority for *final* completion; in-task acceptance is
not a substitute for held-out benchmark evaluation or isolated counterfactual
rollouts.

Sources inspected:
- DeepSeek `packages/core/tool-executor-ptc/src/ptc.ts` and `ptc-calls.ts`
- Google `harness2/core/recursion.py` and `selection.py`
- Airbnb `agent_harness_optimizer/optimizers/prism/loop.py` and
  `framework/acceptance.py`

## 2026 native-provenance memory reranking

The live `memory.rerank` registry now exposes
`evidence-lineage-2026` rather than the historical BM25 kernels. During
actual memory retrieval, it checks the persisted native owner/tool message
references of each candidate within the same session, flags counterfeit or
missing source IDs as unverified, and deprioritizes contradicted memories.
Its order is a constraint-aware evidence tier, then lexical coverage,
exact-phrase evidence, and the existing relevance/importance tie breaker;
this is NOT a new invented lexical scorer. No paid model or background pass
is required. Existing BM25 functions, archived records and direct evaluation
fixtures remain for historical comparisons; old BM25 kernels cannot be newly
registered or reactivated through the public algorithm API.

This implementation was motivated by the 2026 provenance/trace validation
research but has no externally validated hold-out completion gain yet.

## 2026 frozen-acceptance obligation graph

The production `task.decomposition` selection now chooses the bounded,
`acceptance-lineage-dag-2026` executor. It converts only the pre-tool-call
frozen acceptance criteria into obligation nodes with stable provenance IDs,
recognised native predicate types and explicitly declared dependency edges.
No keyword-only text split can become a success claim, and a missing frozen
criterion stays `unverified_owner_request`.

The graph is persisted to the original execution and forwarded to the model
as **pending** requirements, never as completed actions. The prior
`qualityScore` (token/segment coverage) is deliberately null for this
kernel. The kernel's usage is marked unrated until separate native tool and
acceptance receipts decide task completion. A repaired or migrated database
retains old decomposition records read-only; the old `single-step`,
`clause-split` and `numbered-first` implementations cannot be registered
or reactivated through the algorithm API. Historical fixture evaluation code
remains to compare old records rather than falsifying improvements.

This is a project-specific implementation influenced by the 2026 evidence,
provenance and held-out validation work in HarnessFix and the AHO/PRISM
protocol. It does not claim independent paper-level benchmark results or
measured real-model lift.

## Hot-path and restart cleanup

- The failure observer now reuses the existing learned-method workspace
  observation. A failed shell command is no longer mistaken for a pathname,
  and one diagnostic attempt does not perform duplicate directory walks.
- The diagnosis result no longer calculates or records an obsolete Gini
  information-gain scalar. Its auditable receipt contains contingent
  lookahead horizon and worst surviving cause count.
- Algorithm candidates are indexed by kind: selecting a kernel for one tool
  or model step no longer reads every historical algorithm record. The
  user's active choice remains authoritative.
- One-time improvement migrations query only records missing compatibility
  fields and do not rewrite completed legacy upgrades on every restart.
- `algorithm_usage` is indexed by execution ID and fetched only for that run
  at finalization; all historic ratings remain available in the database.
- Approval cancellation looks up only pending approvals. Durable reuse looks
  up only decisions scoped to the same session, task/revision, operation and
  argument digest, then fetches original runs individually to prove that
  the old invocation was interrupted. The compare-and-swap consume gate stays.
- Startup migration fetches only live executions, tool operations and pending
  approvals using existing indexed queries. Terminal history is untouched.
- The routine Rust CI includes focused tests for obsolete algorithm
  rejection, policy experiment gating, indexed approval, migration and
  shared observation. Structural rules flag full-history scan regressions.

### Removed unreachable optimizer loops

The old code-only policy search proposer and optimizer meta-improvement loop
were not called by production API or the running native engine. They have been
deleted rather than retaining another campaign state machine. The existing
benchmark-only `policy_search` endpoint is gated by `DOMINION_BENCHMARK=1`,
and independent powered experiment review still controls policy activation.
Independent benchmark evidence remains available through the active evaluation
API. The old algorithm kinds are neither listed nor executable. Existing user
data is not destroyed by source cleanup.

## Retired subsystems

Former native media and autonomous RSI services have no API routes, processors or
frontend surfaces in the current runtime. Historical local user files are not
deleted as a side effect of upgrading source. External creation tools remain
available through explicitly connected MCP services.

## 2026 prompt-cost and context residency improvements (2026-11-18)

DOMINION distinguishes provider-reported prompt tokens, provider-reported cache hits and uncached input from estimated WebSocket wire payloads. Wire delta is **not** evidence of lower billed token cost. The Codex WebSocket adapter now emits `incrementalTransport.rebaseReason` for a fresh chain, changed prefix, leading-history eviction, transport recycling and reordered context. **Leading-window eviction is still a full resend:** silently keeping a remote chain after a user or owner context update could revive stale instructions. This instrumentation enables an exact breakdown of why expensive rebuilds occur without weakening owner revisions, context-epoch boundaries or effect safety.

Enabled skills use progressive disclosure: the dynamic context advertises a deterministic brief index of visible skill IDs, names and descriptions. `skill_view(id,startLine,maxLines)` loads exact stored instructions on demand through the native read-only tool gateway; draft/disabled/out-of-scope skills cannot be fetched. Tool-free/model-only turns retain the previous bounded instruction excerpt so they do not lose their only source of skill guidance. Unadvertised skills do not enter the context dependency watermark. Full SKILL.md bodies remain in SQLite/files and are not deleted by prompt selection.

Room peer context selection pins only the newest 1–2 raw contributions according to task complexity and admits additional contributions through relevance, recency and token budget. Each participant's last self response, owner instructions, durable memories and tool-call/result pairs remain protected. The 2026-11-09 100-turn room benchmark (`benchmark/ROOM-100-TURN-LUNA-2026-11-09.json`) had 18.15% provider-reported cache reuse and 0/9 long-range recall at several checkpoints, but it was a different branch/revision. No claim of improved provider cache hit rate, recall, cost or latency is made until matching live-model trials cover the revised main build.

## Provider connection reuse

All ordinary chats, room turns and SDK invocations use pooled reqwest transports on cloned AppState handles, keyed by the existing per-request timeout policy (room and standard). This reuses sockets and TLS negotiation; bearer credentials remain attached to individual model requests and are not cached in shared state. The same provider fallback and request deadlines remain in force.

## Background behavior

Ordinary chat and rooms default to `autoLearning: false`. Owner corrections remain independently recordable. One bounded event-driven dispatcher wakes on queued jobs; a ten-second fallback reads only indexed queued/running records to protect durable work from missed events. Unrelated bus traffic never triggers dispatch scans. The 30-second automation and approval maintenance pass uses indexed SQLite queries for due/enabled automations and pending approvals rather than deserializing all historical records. Due automation claims enqueue their job and advance the next execution time in the same SQLite transaction, preventing duplicate launches across concurrent ticks and process crashes. Restart recovery scans only active jobs and running executions/tool operations; uncertain effects are detected in a single SQL join. Completed history stays untouched and in-flight tools are held for review. Deterministic experience guidance and distillation run only after changed evidence rather than constantly reevaluating untouched history. Free-model catalog refreshes run only via the explicit Models-page action; an idle server does not poll every provider's model endpoint. No RSI autonomous sweeps run.

## Durable job terminal claims

A job's terminal status is committed only while it is queued or running and has
not been cancelled. Terminal audit events are recorded after the durable write,
including any delegated worktree patch receipt; a late completion cannot
overwrite cancellation or an already finalized run. Failed persistence records
`job.finalization_failed` instead of falsely reporting success.

### Explicit isolated CLI continuation

After an external `codex`, `claude` or `qwen` inspection worker finishes
successfully, the owner may submit a new `delegate_task` with the same agent
and `externalRuntime`, `profile: "inspection"`, `isolatedWorktree: true`,
and `resumeFromJobId: <completed-child-job-id>`. DOMINION validates the
prior job, exact CLI terminal session UUID, parent/agent/runtime identity,
frozen base commit and clean original isolated worktree **before dispatch**.
It reuses that same project directory because provider CLI sessions are
project-scoped. A SQLite single-use claim prevents two follow-ups from
resuming one completed CLI transcript. Every resumed process remains in
read-only/plan mode with unchanged time and output limits.

This is a new owner-requested follow-up job, not replay after a crash:
uncertain, cancelled, failed and already-claimed CLI sessions are rejected.
Even after a process exits successfully, a resumed CLI must report the
expected exact thread ID before its answer is accepted. These external
answers remain unverified agent reports, never native mutation receipts.

## 2026-11-20 bounded room, model-route and delegated recovery guards

- Multi-agent context selection can link an old, query-matched owner message
  with its committed agent answer while still enforcing the configured token
  budget. A targeted fixture places 120 unrelated owner turns between the
  original exchange and the recall request. Exact visible message IDs remain
  the source of per-agent read cursors; delayed replies cannot claim content
  from later owner turns.
- Model capabilities remain endpoint/model-scoped. Explicit `text: false`
  prevents routing an ordinary text turn; explicit native-tool denial cannot
  be bypassed through a manually selected compatibility mode unless
  `textToolCalls: true` has been declared. Unknowns retain existing behavior
  elsewhere rather than being presented as observed compatibility.
- Team integration validates the entire frozen implementation-worker set
  before the first mutation. Parent cancellation, permission revocation or
  generation change prevents the next patch or final completion claim.
  A failed compare-and-swap team completion cannot return `integrated`.
- External Codex, Claude and Qwen CLI inspectors remain isolated read-only
  worker processes, not a model provider. Only a final successful CLI
  terminal result may become an answer. On backend restart, in-flight
  `external_agent_run` records become `needs_review`; their parent jobs
  cannot automatically replay, even if the external evidence query fails.
  The new partial index only reads unfinished external runs on recovery.
- Focused regression tests are committed for these boundaries and wired into
  the existing development CI; no claim of successful CI or desktop build is
  made by this document.

## Durable room progress

A room speaker's completed response now records elapsed milliseconds in its durable output and publishes a `speaker_finished` event containing the room/agent IDs, elapsed time and step count. The room still follows its existing sequential participation and shared-owner-message semantics; this instrumentation does not change UI routing or its model choice. It supports diagnosing a slow participant instead of guessing a fixed whole-room timeout.

## Evidence-based SDK completion

SDK startup stores the run and its session (including budget owner, token/price limits and workspace scope) in one SQLite transaction. Neither an unbounded orphaned session nor a queued run without its configured budget can be created by a partial commit.

Manual tool reconciliation is a single claim: the SDK owner must be failed
or interrupted, the latest operation must still be unobserved, and both facts
are verified within the same SQLite transaction that saves the observation
and native journal changes. Concurrent or repeated operator decisions cannot
replace the first recorded effect, and already-completed/cancelled runs cannot
be reopened by a stale reconciliation request.

SDK `in_doubt` status takes precedence over `failed` and `interrupted` whenever the latest native run retains an unknown tool effect. `resume` fails closed until the operator reconciles the effect; terminal completed/cancelled history is not rewritten by the read projection.

SDK tool approvals require a live, uncancelled owner run and propagate resolver failures. Cancellation first atomically claims the SDK run's live status, then signals the shared session epoch; a late cancellation never overwrites completed history or silently stops a finished job.

A single SDK run's poll reads only that session's latest execution, pending
approval and unknown tool effects through dedicated SQLite indexes. Global SDK
listing still batches its projection once; a session-less legacy record stays
read-only without constructing a global index.

The SDK retains the model reply for inspection but exposes the terminal `taskOutcome`, `verified`, and `acceptancePassed` from the canonical native execution. SDK status views query only the latest execution of SDK-owned sessions and unknown associated tool effects, using SQLite partial indexes rather than deserializing full historical execution/tool collections on every UI poll. A requested verification command without independent success evidence cannot return a successful SDK status. Terminal writes use a status compare-and-patch so cancelled runs and owner edits cannot be overwritten by an obsolete completion. On restart, completed SDK runs are settled from their persisted execution verdict, not answer text alone. Legacy conversational clients still receive a `completed` status without an explicit verification request, alongside `verified: false` for unproven outcomes.

## Regression contract

Routine main pushes run focused Rust tests in the development profile on macOS. The release workflow runs full tests and desktop builds on Windows and macOS. Linux is not a product test target. A commit is verified only after its relevant focused tests pass; release packaging is checked separately.

## Git metadata and scoped acceptance evidence

Source builds do not watch `.git/HEAD` or moving refs as Cargo inputs. An
explicit packaged release can embed `DOMINION_RELEASE_COMMIT`,
`DOMINION_RELEASE_BRANCH`, and `DOMINION_RELEASE_DIRTY`. A normal local source
checkout reports its observed Git revision once at runtime with
`identitySource: source-checkout`, rather than claiming to embed that revision.
Ordinary chat acceptance reads `execution_operations(runId)` only for relevant
executions, not the entire historical tool log.

The `dominion-algorithms` crate owns standalone decision kernels; its legacy engine module reexports `dominion-harness` for compatibility. Product knowledge and strategy storage adapters remain in `src/addons`.

## Native layers and host boundary

The Rust SDK reexports the four reusable execution/decision surfaces:

| Layer | Rust entry point | Responsibility |
| --- | --- | --- |
| Core | `dominion_agent_sdk::runtime` | Checkpoint, budget, program IR, predicates, tool admission contracts |
| Harness | `dominion_agent_sdk::harness` | Single native agent execution loop |
| Algorithm | `dominion_agent_sdk::algorithms` | Memory ranking, experience, learning, planning, adaptation, team decisions, tool selection, procedure evaluation |
| SDK | `dominion_agent_sdk::run`, `run_embedded` | Public embedding entry points |

Host is a port implemented by the desktop/server product or an independent
embedding application, not a second engine. SQLite, provider transport, MCP,
actual filesystem observations, remote worker authentication, workspace isolation
and owner approvals stay in the product adapters. Pure algorithm decisions take
authorized data and observations; they do not authenticate a plugin, grant tool
permissions or certify a task without trusted receipts. External HTTP plugins
use the registered SDK API and are managed in Connections / Plugins. Embedded
offline hosts are not automatically visible to that server. Existing native MCP
transport remains a distinct tool-provider path rather than an HTTP SDK client.

This split preserves existing product data and execution semantics; it does not
imply that every product adapter can be removed or every standalone SDK host
automatically inherits the desktop application's learning database.


## branch1 자연어 실행과 연속 대화 (2026-12-11)

자동 모드(`interactionMode: auto`)에서 단어 매칭은 노출할 도구를 줄이는 힌트다. 알아보지 못한 표현을 이유로 실행 권한을 없애지 않는다. 일반 요청에는 기능 검색·실행 스키마 두 개만 제공하며, 모델이 필요한 경우 실제 도구를 찾아 기존 승인·효과 기록·취소 경계를 통해 실행한다. 별도 의도 판별 모델 호출은 없다. 명시적인 대화 전용·도구 비활성 설정과 인사 전용 경로는 유지한다. 일반 지식 설명은 바로 답하도록 지시한다.

자동 개인 비서의 세션 기록·기존 압축 요약·사용자 상시 선호는 핵심 문맥이다. 별도 세션의 기억·실행 교훈은 기억이나 스킬을 요청할 때 불러오고, 명시적으로 선택한 에이전트의 기존 기억 경로는 보존한다. 특정 파일 수정은 읽기·치환·쓰기·명령 실행과 기능 검색으로 시작한다. 다른 기능은 필요할 때 검색할 수 있다. `workspace_read`와 `file_read`는 기본 8000자, 최대 16000자를 반환하고 문자 단위 `offset`/`nextOffset`으로 이어 읽는다. 원문과 전체 파일 해시를 보존하며, 줄 범위 읽기·정확 치환의 내부 원본은 잘라내지 않는다.

세션 압축은 선택한 공급자 어댑터를 사용한다. 출력 한도의 절반을 요약 길이 목표로 삼고 최신 정정·제약·변경 파일·검증 결과·미완료 작업을 보존한다. 요약이 잘리거나 취소 세대가 바뀌면 이전 체크포인트를 전진시키지 않는다. 원본 메시지는 삭제하지 않는다. 수동 압축도 대화와 같은 세션 잠금을 사용한다.

자연어 개발 요청의 추론된 파일 조건은 전체 요청의 일부일 수 있다. 자동 모드에서 파일 변경만 확인한 뒤 명령 실행과 최종 모델 답변을 건너뛰는 조기 종료를 금지한다. 명확한 단일 빈 파일 생성과 기존 정확 치환 경로는 실제 검증 영수증을 유지한다. 반복 한도가 끝났다는 이유로 불완전한 자동 작업을 성공으로 바꾸지 않는다.

회귀 검사는 `automatic_unfamiliar_intent_discovers_and_executes_without_a_routing_model`, `automatic_development_continues_after_file_change_to_execution_and_answer`, `read_page_tests` 및 기존 압축·취소·복원 검사에 있다. 실제 모델 품질은 모의 공급자 검사와 구분하여 확인한다. 모델의 본래 추론 능력이나 처리 속도를 하네스가 보장한다는 의미는 아니다.

설계 참고: [Anthropic 문맥 관리](https://www.anthropic.com/research/effective-context-engineering-for-ai-agents), [OpenAI 장기 실행 도구·스킬·압축](https://developers.openai.com/blog/skills-shell-tips).


### 실제 모델 확인 기록

2026-12-11, 기존 연결의 실제 `deepseek-v4.1-flash`와 `glm-5.3-flash`를 사용했다. 설명 요청은 두 모델 모두 도구 호출 없이 모델 응답 한 번으로 끝났다. 같은 Rust 설명 질문에서 GLM의 불필요한 기능 검색을 제거해 총 사용량이 2723→1083토큰으로 줄었다. 한 사례의 측정이며 전체 모델·질문에 대한 감소율이 아니다.

DeepSeek에 경계 오류가 있는 별도 단일 파일을 자연어로 맡겼다. 실제 파일 읽기→한 줄 치환→`python3 -B` 실행을 수행했고, 기존 빈 목록·단일 원소·정상 검색·양끝 미발견 등 여섯 assert가 그대로 통과했다. 모델 응답은 4회, 실제 도구는 3회였다. 같은 세션의 후속 설명은 추가 도구 없이 한 번으로 끝났다. 두 턴 합계는 공급자 원시 입력 10856, 캐시 읽기 6144, 신규 입력 4712, 출력 521토큰이었다. 캐시 읽기 수치가 별도 집계되며 원시 입력을 무료 사용량으로 바꾸지 않는다. 검증용 파일은 실행 종료 후 제거했으며 제품 코드나 사용자 파일을 대신 수정하지 않았다.

장기 대화는 검증용 연결의 작업 예산만 4096/출력 512로 제한해 적은 비용으로 경계를 재현했다. 실제 공급자의 원래 연결·보고된 문맥 능력은 변경하지 않았다. 요약 잘림으로 멈추는 문제를 재현한 뒤, 두 차례 자동 압축을 거쳐도 동일 세션에서 최신 정정·정확한 암호·라이브러리 제약·폴더 제약·미완료 작업을 모두 재현했다. 원본 메시지 18개를 보존했고 정답을 세션 밖의 사용자 선호에 넣어 검증하지 않았다. 이 기록은 실제 실행 확인이며 모든 자연어 요구에 대한 형식적 완전성이나 모든 모델의 품질 보증은 아니다.


## 대화 화면과 캐시 연속성 (2026-12-11)

자동 모드의 대화·개발 전환은 같은 시스템 지침과 캐시 정체성을 사용한다. 이미 노출한 도구는 최대 12개 범위에서 순서를 유지하며 필요할 때만 추가한다. 매 턴 현재 권한·프로필·읽기 전용 제약으로 다시 걸러, 권한이 회수된 도구는 보존하지 않는다. 공급자의 캐시 재사용률은 실제 입력·캐시 보고값으로 계산하며 98%를 보장하거나 캐시를 위해 문맥을 채우지 않는다.

개인·그룹 화면은 같은 실행의 메시지를 한 답변으로 묶는다. 도구 호출 전에 한 공개 답변은 보존하고, 도구 이름과 상세만 작은 접힌 내역으로 모은다. 원본 메시지와 실행 영수증은 바꾸지 않는다. 답변마다 붙던 토큰 숫자는 사용량 상세로 옮기고 실제 모델명·입력·캐시·출력과 문맥 변경 사유를 표시한다. 새 사용자의 추론 자동 선택은 `thinking: true`를 강제하지 않으며, 명시적인 추론 켜기·끄기·강도 선택은 유지한다. 추론 내용은 기본 화면에서 숨기고 사용자가 선택해 볼 수 있다.


## 자연어 실행 계약 정리 (2026-12-11)

수정·검증 순서: (1) 자동 모드와 명시적 에이전트의 실행 지침을 공유하고, 이미 허용한 일의 재확인·단순 작업의 계획 모델 호출을 줄인다. (2) 넓은 개발 요청에 팀 실행과 결과 조회를 직접 제공하고, 알려진 단일 파일은 작은 도구 목록을 유지한다. (3) 작업 조회에 제한된 이벤트 대기와 최종 답변을 결합해 상태 조회를 위한 모델 반복을 줄인다. (4) 새 설치의 독립 읽기는 최대 4개 병렬로 실행하되, 쓰기·선행 조건·현재 권한 검사와 기존에 선택한 알고리즘은 보존한다.

팀의 구체적인 `steps`를 부모가 제공하면 계획용 모델 호출 없이 기존 검증기로 배정한다. 생략한 `agentId`는 실제 활성 에이전트 안에서 배정한다. `general`은 읽기 전용이며 구현·검증은 기존 격리·승인 경계를 따른다. 단순 작업에 팀을 강제하지 않는다. `task_status(waitSeconds: 0..60)`는 소유권 확인 후 기존 이벤트 버스로 대기하며, 종료한 자식의 답변도 함께 반환한다. 부모에게는 완료 도구 영수증의 ID·이름·상태를 주고 자식이 읽은 파일과 실행 로그 원문을 중복 전송하지 않는다. 원본 증거는 저장소와 기존 상세 조회에 보존한다. 취소를 확인하고 제한 시간에는 실제 현재 상태를 반환한다. 사용자 지침·기억·기존 시스템 프롬프트 편집본은 바꾸지 않는다.

비교 참고: [Codex 공식 프롬프트 지침](https://developers.openai.com/cookbook/examples/gpt-5/codex_prompting_guide), [OpenCode 도구 계약](https://opencode.ai/docs/tools/), [OpenCode 에이전트 계약](https://opencode.ai/docs/agents/). 적용은 기존 Rust 실행기·도구·팀 DAG에 한정하며 별도 프레임워크나 실행 루프를 추가하지 않는다.


읽기 전용 병렬 요청의 “폴더 생성·파일 변경·셸 실행은 하지 마”가 파일 생성으로 오인되어 기존 파일 확인만 하고 모델 호출 없이 끝나는 오작동을 실제 모델 요청에서 재현했다. 생성 단축 경로는 긍정형 생성 명령에만 적용하고, 금지 조건의 생성·수정 명사로 변경 검증 조건을 만들지 않는다. 모호한 자연어는 같은 모델·도구 실행기로 넘기며 단축 경로에서 성공을 추정하지 않는다. 동일 문장을 HTTP 회귀 검사로 보존한다.


실제 팀 검증에서 정상 `queued` 응답이 외부 변경 미확정으로 분류되어, 부모가 이미 완료된 두 작업을 받기 위해 추가 복구 모델을 호출하는 문제를 재현했다(복구 단계 실측 13142토큰, 전체 약 90초). 네이티브 작업 예약·소유권 확인을 통과한 조회만 `status: submitted|observed`와 실제 `jobStatus`로 구분한다. 실패한 작업은 `jobStatus`와 `jobError`로 보존하며 작업 완료나 코드 반영 성공을 의미하지 않는다. MCP·외부 변경의 pending/unknown 판정은 그대로 유지한다. 모델용 `team_execute`는 기본 최대 60초 결과를 기다리며 `wait:false`로 기존 비동기 실행을 선택할 수 있다. UI의 비동기 팀 시작과 기존 실행기는 그대로 사용한다.


같은 실측에서 각 Worker의 임의 검색 문맥이 약 1880토큰 존재했다. 독립 위임에서는 개인 기억·경험의 자동 조회와 사전 검색을 생략하고, 명시적인 기억·스킬 요청에는 기존 조회를 유지한다. 부모의 대화 기록·원본 기억·상시 지침은 삭제하지 않는다. 모델용 팀 결과는 `nodes`의 답변·근거 ID를 보존하고 같은 답변을 재게시하는 `synthesis`의 중복을 줄인다.


사용자가 명시한 위임·병렬 에이전트 방식은 단순 작업의 직접 처리 기본값보다 우선한다. 같은 자연어 검증에서 직접 읽기로 대체한 결과는 병렬 위임 성공으로 세지 않는다.


### 최종 실측과 Claude Code 대조 (2026-12-11)

Claude Code의 [별도 서브에이전트 문맥과 요약 반환](https://code.claude.com/docs/en/sub-agents), [작업·검증·자동 문맥 관리](https://code.claude.com/docs/en/how-claude-code-works), [서브에이전트 비용 관리](https://code.claude.com/docs/en/best-practices)를 기준으로 현재 실행 경로를 대조했다. 도구 권한은 기존 Rust 실행 경계에서 강제하고, 위임 작업은 필요한 문맥만 조회하며 부모에게 답변과 근거 ID를 반환한다. 사용자가 지정한 위임 방식은 직접 처리 기본값보다 우선한다.

실제 `deepseek-v4.1-flash`에 동일한 자연어로 README의 목적과 Cargo의 버전을 서로 다른 에이전트에게 병렬로 확인하도록 요청했다. 수정 전 약 90.4초·부모와 두 자식 합계 46377토큰, 수정 후 약 21.3초·33644토큰을 기록했다. 자식 두 개의 실제 실행 시간이 겹쳤고 읽기 전용이었으며 새 작업 공간·파일 변경·셸 실행은 없었다. 수정 후 보조 복구 모델 호출은 없었고 자식의 검색 문맥은 각각 186토큰이었다. 토큰은 캐시 입력을 포함한 공급자 보고 합계이며, 한 번의 동일 요청 비교로 전체 모델의 성능이나 비용 감소율을 보장하지 않는다. 단순 파일 버전 확인은 3.4초·읽기 한 번, 같은 세션의 후속 질문은 1.5초·도구 없이 한 번으로 확인했다.

기능 커밋 `aa2154c1a46847c6b60f4874ebf6bcc2d0f12e7c`의 [개발 회귀](https://github.com/hushmind3/dominion/actions/runs/48721358896)와 [Windows·Mac 새 소스 실행](https://github.com/hushmind3/dominion/actions/runs/48721358954)이 모두 통과했다. 통합 128개(기존 명시적 제외 3개), 웹 단위 164개와 실제 HTTP/SSE·같은 세션 유지·재시작 복원을 확인했다. 이 항목은 검증 기록만 추가하며 실행 코드는 바꾸지 않는다.

## 병렬 사이드 채팅 공유 맥락 (2026-12-29)

개인 대화의 자동 비서가 팀 실행(`team_execute`)이나 단일 위임(`delegate_task`)으로 만든 작업자 세션은 모두 사이드 채팅이다. 작업자는 같은 작업 공간·로컬 기억 저장소·도구·승인 경계를 이미 공유한다. 여기에 상위 대화의 최근 사용자·어시스턴트 발화(최대 6개, 각 400자, 합계 1800자)와 압축 요약을 인용 데이터로 덧붙인다. 도구 출력·자동 프롬프트·다른 봇 발화·학습 보고는 옮기지 않는다.

개인 대화 화면은 현재 세션의 팀 작업과 사이드 채팅 링크를 함께 보여 주고, 작업자 카드에서 각 사이드 채팅을 연다. 기본 지침은 여러 갈래의 요청을 팀 실행으로 나눠 맡기고 결과를 한 답으로 합치도록 안내한다. 회귀 검사는 `addons::side_chat` 단위 검사, `side_chat_compiles_with_the_parent_conversation_excerpt`, `team_execute_runs_parallel_side_chats_with_shared_parent_context`에 있다.

## 토큰 사용량 표시 기준 (2026-12-30)

대화·방·실행 화면의 대표 토큰 수는 새 입력과 출력의 합이다. 캐시로 재사용한 앞부분은 도구 왕복마다 다시 읽히므로 대표 값에 합산하지 않고 `캐시 재사용`으로 따로 표시한다. 공급자가 캐시 사용량을 보고하지 않았거나 추정치인 호출은 기존 공급자 합계를 그대로 표시한다. 원본 공급자 입력 합계·캐시 값·호출별 내역은 실행 기록(`inputContext`, `modelCallUsage`)과 메시지 사용량에 그대로 보존한다. 회귀 검사는 `web/tests/token-usage.test.mjs`에 있다.

## 웹 조사 루프 최적화 (2026-12-30)

모델 반복 한도의 마지막 회차는 도구 목록 없이 답변만 작성합니다. 앞선 회차를 모두 도구에 쓴 조사도 찾은 내용과 확인하지 못한 내용을 구분해 최종 답변을 남기며 "반복 제한 도달" 실패로 끝나지 않습니다. 명시적 수락 조건이 있는 작업은 마지막 회차를 작업에 남겨 둡니다. `http_fetch`의 기본 페이지 조각은 4000자로 줄였고(최대 16000자 유지), 같은 실행에서 같은 주소·같은 시작 위치를 다시 읽거나 같은 검색어를 다시 검색하면 이전 영수증을 안내만 하고 본문을 다시 보내지 않습니다. 검색 공급자가 모두 실패하면 같은 검색을 반복하지 말고 한 번만 다른 방법을 시도하거나 공식 주소를 직접 읽거나 없다고 답하도록 오류와 기본 지침에 안내를 넣었습니다. 회귀 검사는 `a_loop_that_spends_every_tool_round_still_answers_on_the_last_round`, `repeated_fetch_and_search_reuse_receipts_without_resending_content`에 있습니다.

## 조사 회차·작업 예산과 사용량 표시 (2026-12-30)

웹 조사 성격의 요청(웹·인터넷·검색·조사·최신·약관 등)은 기본 8회 대신 최소 12회의 모델 회차를 받고, 새 작업 허용량도 48,000토큰 늘어납니다. 알고리즘이 더 큰 회차를 고른 경우 그 값을 유지하며, SDK 누적 회차 제한은 그대로 우선합니다. 마지막 회차는 도구 없는 답변 전용이고, 명시적 수락 조건이 있는 작업은 예외입니다. 프론트의 사용량 숫자는 대화 머리·방 머리·운영 목록·실행 모니터·성장 화면 모두 새 입력+출력 기준으로 표시하고, 캐시 재사용은 따로 보여줍니다. 모델 사용량 요약(`/api/model-usage`)도 freshTokens·cachedPromptTokens를 함께 돌려줍니다. 회귀 검사는 `web_research::tests::research_turns_get_more_model_rounds_than_ordinary_work`, `db::tests::usage_summary_separates_fresh_tokens_from_cache_reuse`, `http_execution::a_loop_that_spends_every_tool_round_still_answers_on_the_last_round`에 있습니다.

## 긴 대화 도구 기록 정리 (2026-12-30)

개인 대화 기록에서 도구 출력 합계가 40,000자를 넘으면 최근 도구 결과 3개는 그대로 두고 오래된 읽기 결과(웹 검색·페이지 읽기·파일 읽기 등)만 머리·꼬리 또는 구조 보존 축약으로 한 번 접습니다. 이미 접힌 결과는 다시 펼치지 않아 변경 지점 앞의 캐시는 유지되고, SQLite 원문과 실행 기록은 바뀌지 않습니다. 큰 컨텍스트 창(1M) 모델에서도 이전 조사 페이지 전체가 매 턴 재전송되던 문제를 막습니다. 회귀 검사는 `long_private_history_compacts_only_old_large_tool_reads`와 기존 `context_budget` 검사에 있습니다.

## 제공되지 않은 도구 요청 복구 (2026-12-30)

모델이 그 턴에 제공되지 않은 도구를 텍스트 도구 호출로 요청하면 실행하지 않고, 기능 검색 게이트웨이(`dominion_tool_search`·`dominion_tool_call`)가 제공된 턴에서는 교정 안내를 한 번 보내고 한 회차 더 기회를 줍니다. 같은 실수가 반복되거나 검색 도구가 없는 턴이면 기존처럼 명시적 실패로 끝납니다. 이는 이전 맥락에서 본 도구 이름을 그대로 부르는 로컬 모델의 실패가 턴 전체를 버리지 않게 합니다. 복사 버튼은 클릭 즉시 동기 복사 → 비동기 클립보드 순으로 시도하고 성공하면 "복사됨"만 표시합니다. 둘 다 막히면 창을 띄우지 않고 답변 본문을 선택해 두어 Cmd+C로 바로 복사하게 합니다. 회귀 검사는 `unoffered_tool_call_gets_one_correction_round_before_failing`, `web/tests/clipboard.test.mjs`, `runtime-ux-contract`의 복사 검사에 있습니다.

## 검색 차단 회피·예산 마무리·배포 주기 (2026-12-30)

DuckDuckGo가 캡차/이상 트래픽으로 막으면 10분 동안 그 두 경로를 건너뛰고 바로 Bing으로 갑니다(차단 사실은 응답의 시도 내역에 남습니다). 작업량 예산이 다음 도구 회차를 감당하지 못하면 실패 대신 마지막 회차를 도구 없는 답변 전용으로 바꾸고, 답변에 필요한 입력과 출력 한도만 그 회차에 추가로 허용합니다. 수락 조건이 있는 작업은 기존처럼 예산 오류로 끝납니다. 감시 데몬 기본 확인 주기는 120초에서 60초로 줄였습니다. 회귀 검사는 `blocked_duckduckgo_is_skipped_during_cooldown`, `forced_final_round_gets_a_bounded_answer_allowance_after_budget_runs_out`에 있습니다.

## 큰 한 턴의 대화 압축 (2026-12-30)

요약 모델의 입력 창보다 한 턴이 큰 경우(긴 붙여넣기·웹페이지·도구 로그)에도 압축을 거부하지 않습니다. 앞선 턴들은 그대로 넣고, 한 턴만으로 창을 넘으면 그 턴의 모든 행을 유지한 채 긴 행만 앞·뒤를 남기고 줄여 요약 입력을 만듭니다. 원문과 실행 기록은 SQLite에 그대로 남습니다. 회귀 검사는 `oversized_turn_is_clipped_for_the_summary_instead_of_blocking_compaction`, `complete_turns_that_fit_are_not_clipped_by_the_summary_builder`에 있습니다.

## 컨텍스트 한도 표시와 직접 설정 (2026-12-30)

개인 대화의 시스템 프롬프트에 현재 모델의 컨텍스트 한도를 알려 줍니다. 한도가 제공자 정보에 없으면 보수적 기준 32,768토큰으로 동작한다고 알립니다. 제공자 편집 창에서 `컨텍스트 한도 (토큰)`과 `최대 출력 토큰`을 직접 넣거나 비워 자동값으로 되돌릴 수 있고, 직접 넣은 값은 선언된 기능 정보보다 우선해 압축 기준·출력 예약·모델 안내에 함께 쓰입니다. 입력 검증은 `owner_context_and_output_limits_are_validated_and_can_be_cleared`, 우선순위는 `explicit_owner_context_limit_overrides_capability_profiles`가 확인합니다.

## 기기 모델 컨텍스트 공유와 자동 압축 실패 시 계속 (2026-12-30)

다른 기기로 공유하는 로컬 모델은 이제 실제로 적용 중인 컨텍스트 한도(사용자 직접 설정 → 선언된 기능 → 실행기 요청·관측 순)를 함께 등록합니다. 값이 바뀌면 모델 목록이 같아도 다시 등록합니다. 받은 기기는 기기 목록에 실린 컨텍스트 값을 해당 `device/…` 제공자의 관측 한도로 반영하되, 사용자가 직접 넣은 한도가 항상 우선합니다. 클라우드 모델 목록이 `context` 계열 값을 주면 모델 등록 시 한도로 함께 저장합니다. 한편 자동 대화 압축이 빈 요약·시간 초과·재시도 대기 등으로 실패해도 사용자 요청을 버리지 않고, 원문을 보존한 채 이번 턴을 이어갑니다. 건너뛴 이유는 실행 기록의 `contextCompactionError`에 남고 화면에는 정리 상태 안내가 표시됩니다. 회귀 검사는 `shared_models_report_the_context_this_machine_actually_honors`, `registration_is_resent_when_a_shared_model_context_changes`, `device_context_updates_observed_capability_without_overriding_the_owner`, `relay_model_context_fields_are_read_as_published_limits`, `failed_auto_compaction_keeps_the_owners_turn_alive_without_losing_originals`에 있습니다.

## 사이트 로그인 금고·안전 입력·이메일 IMAP/SMTP (2026-12-30)

- **사이트 로그인 금고**: `/api/settings/site-logins`에서 사이트(호스트 정규화)·아이디·비밀번호·선택 TOTP 비밀키를 관리합니다. 비밀번호와 TOTP 비밀키는 기존 Vault(ChaCha20-Poly1305, OS 키체인 키)에 봉인 저장하고 목록·저장 응답·감사 기록에는 존재 여부만 노출합니다.
- **`fill_secret` 도구**: 입력은 `site`, `field`(password|totp), `selector`뿐입니다. 브라우저의 실제 페이지 URL을 먼저 확인해 저장된 사이트 호스트와 다르면 복호화 전에 거부하고, 같을 때만 복호화한 값(TOTP는 현재 6자리)을 페이지 입력창에 직접 채웁니다. 도구 결과·로그·모델 문맥에는 비밀 값을 넣지 않으며 제출 버튼은 별도 동작입니다. `fill_secret`은 승인 경계가 있고 격리 위임에서는 실행할 수 없습니다.
- **이메일 IMAP/SMTP**: `/api/settings/email-accounts`에서 Gmail·네이버·Outlook 계정을 연결하고 앱 비밀번호는 Vault에 암호화 저장합니다. `/test`는 IMAP 로그인·INBOX 선택과 SMTP EHLO/인증까지 실제로 확인하고 실패 사유를 쉬운 한국어로 돌려줍니다. 도구는 `mail_search`·`mail_read`(읽기 전용), `mail_draft`(로컬 초안 저장), `mail_send`(실제 발송, 항상 주인 확인을 거치는 Payment 위험 등급)입니다.
- **설정 화면**: 설정 > 일반 설정에 사이트 로그인 금고와 이메일 연결 패널을 추가했습니다. 비밀번호 입력은 마스킹되며 저장 후에는 다시 표시하지 않습니다.
- **회귀 검사**: `fill_secret_host_mismatch_is_blocked_before_decryption`, `public_views_and_records_never_contain_plaintext_secrets`, `vault_reopen_decrypts_saved_login_after_restart`, `totp_matches_rfc6238_vector`, `account_api_never_exposes_the_app_password`, `draft_is_created_locally_and_send_requires_recipient_validation`, `composed_mail_encodes_unicode_subject_and_stuffs_dots`, `mime_reader_decodes_multipart_encoded_words_and_charsets`, `personal_secret_and_mail_tools_enforce_confirmation_boundaries`, `site_login_and_email_settings_never_return_plaintext_secrets`.

## 대화 맥락 기반 도구 노출과 깨진 도구 호출 재시도 (2026-12-30)

짧은 후속 요청("수정했다는데 해봐")에서도 앞선 주인 메시지의 주제를 함께 보고 도구를 고릅니다. 최근 주인 메시지 3개를 최대 500자씩 도구 선택에만 사용하고 모델 문맥에는 넣지 않습니다. 메일·이메일·IMAP/SMTP·초안 표현은 `mail_search`·`mail_read`·`mail_draft`·`mail_send`를, 사이트 로그인·비밀번호·금고·TOTP 표현은 `browser_control`·`fill_secret`을 우선 노출합니다. 모델이 깨진 텍스트 도구 호출만 반환해 답변이 비면 빈 말풍선으로 끝내지 않고 한 번 교정 회차를 보내며, 그래도 비면 명시적 오류로 알립니다. 회귀 검사는 `mail_question_and_short_follow_up_keep_personal_tools_advertised`, `malformed_text_tool_call_gets_one_retry_instead_of_a_blank_answer`, `mail_and_site_vault_queries_advertise_their_personal_tools`에 있습니다.

## 개인 비서 계층: 캘린더·예약 작업·단일 실행 파일 배포 (2026-12-30)

- **개인 비서 연결 팝업**: 연결 페이지의 `개인 비서 연결` 버튼이 팝업을 열고 요약·이메일(IMAP/SMTP)·사이트 로그인 금고·캘린더·예약 작업 탭을 제공합니다. 설정 화면에도 같은 패널이 있습니다.
- **캘린더**: 로컬 일정 CRUD와 비공개 iCal(.ics) 구독을 지원합니다. 구독 주소는 Vault에 암호화 저장하며 화면·API에 다시 노출하지 않습니다. `/api/assistant/events`, `/api/assistant/feeds`, `/api/assistant/feeds/:id/sync`가 실제 SQLite 레코드에 반영합니다.
- **예약 작업**: `/api/assistant/automations`가 once/daily/weekdays 일정을 저장하고, 엔진 스케줄러가 20초마다 due 항목을 원자적으로 선점해 기존 durable job 큐에 `prompt` 작업으로 넣습니다. 같은 예약 시각은 결정적 job ID로 한 번만 실행됩니다. 도구는 `assistant_status`, `calendar_list/add/remove`, `reminder_create/list/cancel`이며 메일 도구처럼 최근 주제를 따라 노출됩니다.
- **4317 단일 실행 파일**: `build.rs`가 빌드 시 `web/dist`를 바이너리에 포함하고, `web/dist`가 없는 배포 환경에서는 `dominion` 실행 파일 하나가 API 서버와 웹 클라이언트를 함께 제공합니다(SPA 경로는 index.html로 폴백). 릴리스 워크플로는 기존 데스크톱 설치 파일과 함께 `DOMINION_<버전>_server_aarch64.zip`·`_server_x64.zip`(웹 UI 내장 단일 실행 파일)을 게시합니다. Android 모바일 동반 앱(A-4)은 별도 Android 파이프라인에서 빌드·배포합니다.

## 자연어 로그인 창 인계 (`browser_login`, 2026-12-30)

로그인·회원가입·본인 인증이 필요한 사이트에서 모델은 `browser_login(url, reason?)` 도구를 사용합니다. 도구는 관리형 영구 프로필을 **보이는 Chrome 창**으로 열어 해당 주소를 띄우고, 웹 UI에 로그인 안내 팝업(`/api/browser/login`)을 표시한 채 사용자가 완료 또는 취소를 누를 때까지 기다립니다. 완료되면 같은 로그인 세션(쿠키 유지) 그대로 같은 턴에서 `browser_control` 작업을 이어가고, 취소·시간 초과는 명시적 오류로 돌려줍니다. 비밀번호·인증 코드는 열린 브라우저 창에서만 입력되며 모델·도구 결과·로그에 전달되지 않습니다. 결제·최종 제출은 기존 승인 경계를 그대로 거칩니다. 회귀 검사는 `login_handoff_validates_urls_and_resolves_exactly_once`, `mail_and_site_vault_queries_advertise_their_personal_tools`, `site_login_and_email_settings_never_return_plaintext_secrets`에 있습니다.

## 오래 걸리는 비서 작업의 지속 실행 (2026-12-30)

로그인·회원가입·메일·일정·예약·주문·브라우저·양식 같은 실제 비서 작업에는 기본 8회차 대신 16회차, 새 작업 토큰 허용량 96,000, 최대 실행 시간 20분을 적용합니다. 일반 파일·코드 작업은 기존 8회차·10분을 유지합니다. 로그인 인계 완료 후에는 “이제 무엇을 할까요?”라고 되묻지 않고 원래 요청의 남은 단계를 같은 턴에서 계속 수행하도록 시스템 지침과 `browser_login` 결과 문구를 강화했습니다. 회귀 검사는 `personal_assistant_tasks_get_persistent_rounds`와 기존 8/12회차 E2E 계약으로 확인합니다.

## 이메일 연결 팝업 핸드오프 (2027-01-01)

사용자가 "이메일 연결해봐"처럼 계정 연동을 요청하면 모델이 `email_connect` 도구를 호출합니다. 서버는 SSE `email_connect` 이벤트와 `/api/settings/email-accounts/connect` 대기 상태를 만들고, 웹 UI는 기존 `EmailAccountsPanel`을 담은 연결 팝업을 띄웁니다. 사용자가 Gmail·네이버·Outlook 계정과 앱 비밀번호를 직접 입력·테스트·저장한 뒤 "완료, 계속 진행"을 누르면 같은 턴이 이어지고, 도구 결과에는 비밀번호 없이 공개 계정 정보만 돌아갑니다. 취소·시간 초과는 도구 오류로 처리하며, 회귀 검사는 `email_connect_tool_opens_owner_popup_and_continues_after_completion` E2E와 `connections-ui.test.mjs` 계약입니다.
