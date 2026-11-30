# Dominion auxiliary TypeScript client

The Rust `dominion-core` harness and the product SQLite adapters own
execution, approvals, checkpoints, policies and verification. This small package only calls the
native Rust server over HTTP. It is **not** an independent agent harness.

```ts
import { DominionAgentClient } from '@hushmind3/dominion-sdk'

const agent = new DominionAgentClient({
  baseUrl: 'http://127.0.0.1:4323',
})
const run = await agent.startRun({
  instruction: 'Check and repair this repository',
  verifyCommand: 'cargo test',
  workspaceDir: '/absolute/path/to/project',
  tokenBudget: 100000,
})
const current = await agent.getRun(run.id)
if (current.status === 'awaiting_approval') {
  const call = current.checkpoint?.pendingCall
  // Inspect call.name and call.arguments before approving:
  if (call) await agent.approveCall(run.id, call.id)
}
```

A model reply and a verified task are different. Inspect `run.verified === true`
and `run.taskOutcome === 'succeeded'` before claiming a task was completed
successfully. A requested `verifyCommand` without successful acceptance
evidence returns `status: 'failed'` while retaining the model answer for review.

For external integrations, `await agent.waitForRun(run.id)` returns the
authoritative snapshot at completion, interruption, approval or reconciliation
boundaries. `await agent.waitForVerifiedRun(run.id)` accepts only independently
verified `taskOutcome: 'succeeded'` and rejects an unverified text reply.
Both helpers support `AbortSignal`, bounded timeouts and progress callbacks.

Other methods: `listRuns`, `resumeRun`, `cancelRun`, `reconcileRun`,
`steerRun(run.id, instruction, "append" | "replace")`. Steering changes the
active owner goal in the same native execution; usage and effect receipts remain
cumulative. `budgetUsd` is an alternative to `tokenBudget` and requires configured
provider prices. `shellSandbox: "required"` rejects shell execution when the OS
sandbox backend is unavailable.
`reconcileRun` requires manual observation of interrupted effects; it never
silently repeats a potentially applied filesystem or shell operation.

Build separately with `npm install && npm run build` inside this package.
Publication is not implied. See [Rust SDK architecture](../../docs/HARNESS.md).

## Optional source provenance

`POST /api/sdk/runs` accepts an optional agent ID and source reference
such as `{"kind":"task_request","id":"issue-123"}`. The source reference
is untrusted display provenance, not authorization or tool permission.
`GET /api/sdk/runs/source/:kind` retrieves recent indexed runs for that
source kind. All executions share the same native Rust approval and
verification pipeline.

Pass an optional `idempotencyKey` when creating a native SDK run through `POST /api/sdk/runs` to make retries safe. An identical retry returns the same persisted run; a changed request with the same key is rejected with HTTP 409. No new API endpoint, model runner or database is required.

SDK completion status and manual effect reconciliation now read only the matching session's latest native execution and exact child frames. API request/response contracts remain unchanged; evidence lookup errors surface instead of silently accepting an unverified result.

If a native run reports `status: "needs_review"` and `failureClass: "completion_evidence_unavailable"`, `POST /api/sdk/runs/:id/resume` rechecks only persisted completion evidence without replaying LLM or tools. It returns HTTP 409 when the completed execution is missing or has unresolved side effects.

## Durable Run/Event contract

A frontend or external integrator can page native run events in global SQLite
journal order. SDK facades and native execution IDs are different namespaces.
`getRunEvents(sdkRunId)` resolves the actual `runRef.executionId` instead
of guessing from the SDK run ID.

```ts
const page = await agent.getRunEvents(run.id, {after: 0, limit: 100})
for (const event of page.events) {
  // Persist the global event.seq cursor only after processing each event.
  console.log(event.seq, event.runRef.executionId, event.type)
}
const next = await agent.getExecutionEvents(page.executionId, {
  after: page.nextAfter, limit: 100,
})
```

`historyTruncated` indicates an actual retention gap; in that case retrieve
the authoritative execution state before continuing. Room speaker delivery,
Lead/Worker outcomes and external read-only agent receipts share the same event
journal while keeping their different execution identities and permissions.
For external agents, an `externalRunId` is **not** a native tool receipt.

`npm test` compiles the client and exercises run cursors, SDK facade lookup,
explicit 409 for unadmitted runs, approval boundaries and verified-success
gating. The development GitHub workflow runs this package independently.

## Optional remote Rust workers

`createRemoteJob({instruction, maxRounds, verifyCommand})` submits a
coordinator-owned task. `listRemoteJobs`, `getRemoteJob`,
`cancelRemoteJob` and `reviewRemoteJob(id, accept)` operate on the
coordinator HTTP API. They do not issue a worker credential to the frontend.
A remote result is always `nativeVerified: false` at the coordinator;
even an owner-reviewed report cannot impersonate local Tool Gateway evidence.

Worker setup and lease recovery: [Remote Worker](../../docs/REMOTE-WORKER-2026.md).

## Rust embedding and parity

See [dominion-sdk](../../crates/dominion-sdk/README.md) for the native Rust library
and its HTTP transport. Both clients expose `runsBySource` / `runs_by_source`
and single/batch model route capability queries. The wait deadline covers
in-flight HTTP reads and does not cancel server work. Explicit cancellation
requires `cancelRun`. Owner approval remains an explicit caller action.

### Opt-in real provider smoke

Use a disposable DOMINION test workspace with an explicitly configured provider.
Build the SDK, then run `DOMINION_LIVE_BASE=http://127.0.0.1:4317 DOMINION_LIVE_PROVIDER=<provider-id> DOMINION_LIVE_MODEL=<model-id> DOMINION_LIVE_CONFIRM=one-primary-round node packages/sdk-typescript/tests/live-provider.mjs`.
Set `DOMINION_LIVE_TOKEN` only if the test server requires it. This invokes a real model with one primary round, may incur provider charges (including auxiliary calls), requires a workspace without automatic tool approval, and does not grant tool approvals or change permissions. A connectivity reply is not a verified artifact. No credentials are stored by this script.

## External app registry (owner-managed)

Use the same SDK from your own independently installed program. Register
and enable once in Extensions > Installed > External SDK apps, or with:

```ts
await agent.registerExtension({
  schemaVersion: 1, id: 'example.assistant', name: 'External assistant', version: '1.0.0'
})
await agent.setExtensionEnabled('example.assistant', true)
const job = await agent.startExtensionRun('example.assistant', {
  instruction: 'Inspect this project', idempotencyKey: 'assistant-request-1'
})
console.log((await agent.waitForRun(job.id)).status)
```

`listExtensions`, `setExtensionEnabled(id, false)`, and
`unregisterExtension(id)` manage the persisted registration. Disable blocks
new managed requests but does not cancel already admitted work. Existing
retry receipts and job history remain available. No plugin source code is
installed or executed by registration. Owner API credentials are trusted;
this registry is not a sandbox or a per-app authentication service.

### Scoped application credentials

The owner can issue, rotate and revoke a per-app credential from Extensions > Installed > External SDK apps. The delegated mode is isolated text chat only: pinned provider/model, per-run token budget and 1–100 new requests per issuance; no tools, global instructions, other app results or owner API. Existing managed owner SDK jobs retain full native execution and approval semantics. Tokens are returned once, stored as hashes, and never sent to the model. Revocation/disable blocks new scoped requests; existing owner work remains recoverable. A scoped credential is an HTTP capability, not an OS sandbox for local processes. Do not give untrusted programs the owner's loopback access or admin token; use OS isolation or a restricted proxy for them.

Owner: `agent.issueExtensionGrant(id,{providerId,model,tokenBudget:8192,maxRuns:10})`. Pass only the returned token to the independent app. It uses `new DominionExtensionClient({id,token})`, then `start(instruction,retryKey)` and `get(runId)`. The app cannot approve effects, choose another model, or increase its allowance.

## Queue jobs with retry protection

The native queue is separate from `startRun`. It is useful for background
prompt work and records its own `job` ID. Always reuse the same
`idempotencyKey` when retrying an uncertain HTTP response:

```ts
const created = await agent.createJob({
  idempotencyKey: 'request-2026-11-30-a',
  input: {prompt: 'Inspect the project and save a report', toolsEnabled: true},
})
const job = await agent.getJob(created.id)
if (job.status === 'running') await agent.cancelJob(job.id)
```

An already completed or cancelled job cannot be restarted by the cancel API.
The live queue exposes `listJobs`, `steerJob` and `getTeamSteps` without
confusing a native `job` with a verified SDK `run`.

`getJobEvents(jobId, {after, limit})` resolves the job's recorded
`executionId` before fetching immutable run events. It returns HTTP 409 for
a queued job without native evidence, rather than presenting a fabricated
execution timeline.
