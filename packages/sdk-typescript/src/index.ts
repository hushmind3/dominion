/**
 * Optional TypeScript client for Dominion's shared native Rust runtime.
 * All control flow, policy, execution and journals remain in the Rust server.
 */
export type SdkRunStatus =
  | 'queued' | 'running' | 'awaiting_approval' | 'in_doubt'
  | 'interrupted' | 'completed' | 'cancelled' | 'exhausted'
  | 'denied' | 'failed' | 'needs_review';


/** Identical execution identity emitted by the SQLite event bus and SDK. */
export interface RunEventRef {
  schemaVersion: number;
  executionId: string;
  sessionId?: string;
  jobId?: string;
  parentExecutionId?: string;
  externalRunId?: string;
  taskId?: string;
  roomId?: string;
  agentId?: string;
  sourceMessageId?: string;
  /** Native execution lifecycle; this is not the SDK presentation status. */
  lifecycle?: 'queued' | 'running' | 'awaiting_approval' | 'paused'
    | 'needs_review' | 'interrupted' | 'completed' | 'failed' | 'cancelled';
}
export interface RunEventEnvelope {
  seq: number;
  type: string;
  runRef: RunEventRef;
  [field: string]: unknown;
}
export interface RunEventPage {
  schemaVersion: number;
  executionId: string;
  after: number;
  nextAfter: number;
  hasMore: boolean;
  earliestAvailableSeq: number | null;
  historyTruncated: boolean;
  events: RunEventEnvelope[];
}
/** Remote workers have independent native SDKs; a report is NOT a core receipt. */
/** Ordinary queued Rust jobs are distinct from native SDK runs and
 * externally leased workers. Their status is not a verification verdict. */
export type NativeJobStatus='queued'|'running'|'completed'|'failed'
 |'cancelled'|'needs_review'|'interrupted';
export interface NativeJob {
 id:string;
 kind:string;
 status:NativeJobStatus|string;
 input?:{prompt?:string;goal?:string;sessionId?:string;agentId?:string;providerId?:string;model?:string};
 result?:unknown;
 error?:string;
 queuedAt?:string;
 createdAt?:string;
}
export interface StartNativeJob {
 kind?:'prompt';
 idempotencyKey?:string;
 input:{
  prompt:string;
  sessionId?:string;
  agentId?:string;
  providerId?:string;
  model?:string;
  reasoningEffort?:string;
  thinking?:boolean;
  toolsEnabled?:boolean;
  tokenBudget?:number;
  budgetUsd?:number;
  workspaceDir?:string;
  shellSandbox?:'required'|'off';
  verifyCommand?:string;
 };
}
export interface TeamJobSteps {
 teamId:string;
 jobs:NativeJob[];
 missing:string[];
}
export interface RemoteJob {
  id: string;
  kind: 'remote_sdk';
  instruction: string;
  status: 'queued' | 'leased' | 'needs_review' | 'owner_accepted'
    | 'owner_rejected' | 'cancelled';
  workerId?: string;
  targetWorkerId?: string | null;
  requiredCapabilities?: string[];
  leaseExpiresAt?: string;
  workerReport?: Record<string, unknown>;
  nativeVerified: false;
}
export interface RemoteJobRequest {
  instruction: string;
  verifyCommand?: string;
  maxRounds?: number;
  targetWorkerId?: string;
  requiredCapabilities?: string[];
}
/** Worker identity is configured by the owner, not self-attested by a model. */
export interface RemoteWorker {
  id: string;
  kind: 'remote_worker';
  status: 'enabled' | 'disabled';
  capabilities: string[];
  protocolVersion: number;
  registeredAt: string;
  lastSeenAt?: string | null;
}
/** One-time response; neither list nor event history returns this plaintext. */
export interface RemoteWorkerEnrollment {
  worker: RemoteWorker;
  token: string;
}
/** Untrusted cross-host Git patch: owner-reviewed evidence, never a core receipt. */
export interface RemoteArtifactManifest {
  id: string;
  jobId: string;
  workerId: string;
  baseCommit: string;
  patchSha256: string;
  patchBytes: number;
  status: 'quarantined' | 'owner_accepted' | 'owner_rejected';
  nativeVerified: false;
}
export interface RemoteArtifactInspection {
  manifest: RemoteArtifactManifest;
  patch: string;
}

/** Room-local committed delivery facts; seq is NOT the global SSE seq. */
export interface RoomEvent {
  schemaVersion: number;
  roomId: string;
  seq: number;
  eventId: string;
  author: string;
  replyTo: string | null;
  originRun: string | null;
  kind: 'owner_message' | 'agent_reply';
  createdAt: string;
}
export interface RoomEventPage {
  schemaVersion: number;
  roomId: string;
  after: number;
  nextAfter: number;
  hasMore: boolean;
  events: RoomEvent[];
}

export interface RunEventsOptions {
  after?: number;
  limit?: number;
}

export interface ToolCall {
  id: string;
  name: string;
  arguments: Record<string, unknown>;
}
export interface ModelUsage {
  prompt_tokens: number | null;
  completion_tokens: number | null;
  cached_prompt_tokens: number | null;
  estimated?: boolean;
}
export interface RunCheckpoint {
  state: { state: string; detail?: Record<string, unknown> };
  rounds: number;
  toolCalls: number;
  usage: ModelUsage | null;
  pendingCall: ToolCall | null;
  events: Array<{ kind: string; detail: unknown }>;
  answer: string | null;
  taskOutcome?: 'succeeded' | 'failed' | 'cancelled' | 'answered_unverified' | null;
  verified?: boolean;
  acceptancePassed?: boolean | null;
  failureClass?: string | null;
}
export interface RunActions {
  approve: boolean; deny: boolean; cancel: boolean; resume: boolean;
  reconcile: boolean; steer: boolean; refresh: boolean;
}
export interface AgentRun {
  extension?: {id:string;version:string;schemaVersion:number};
  actions?: RunActions;
  uncertainEffectCount?: number;
  sessionId?: string;
  readOnly?: boolean;
  id: string;
  status: SdkRunStatus;
  instruction: string;
  providerId?: string;
  model?: string;
  answer?: string;
  error?: string;
  /** True only after the Rust acceptance evaluator proved task success. */
  verified?: boolean;
  taskOutcome?: 'succeeded' | 'failed' | 'cancelled' | 'answered_unverified' | null;
  acceptancePassed?: boolean | null;
  failureClass?: string | null;
  evidenceExecutionId?: string;
  /** Shared native execution identity, when an execution has been admitted. */
  runRef?: RunEventRef;
  checkpoint?: RunCheckpoint | null;
}
export interface RunSummary {
  id: string; status: SdkRunStatus; sessionId?: string | null;
  source?: {kind: string; id: string} | null; taskOutcome?: AgentRun['taskOutcome'];
  verified?: boolean | null; createdAt?: string;
}
export interface InferenceRoute { providerId: string; model: string }
export interface InferenceSupport extends InferenceRoute { thinkingToggle: boolean; reasoningEfforts: string[] }
export interface ExtensionManifest {
  schemaVersion: 1; id: string; name: string; version: string; description?: string;
}
export interface ExtensionGrantInput {providerId:string;model:string;tokenBudget:number;maxRuns:number;allowTaskRequests?:boolean}
export interface ExtensionGrant {id:string;providerId:string;model:string;tokenBudget:number;remainingRuns:number;capability:'isolated_chat';generation:string;allowTaskRequests?:boolean}
export interface SharedArtifact {id:string;name:string;sha256:string;bytes:number}
export interface ArtifactContent {artifact:SharedArtifact;contentBase64:string}
export interface TaskRequestReceipt {id:string;status:'pending'|'approved'|'rejected';runStatus?:SdkRunStatus|null;taskOutcome?:string|null;verified?:boolean|null;message?:string|null;parentRequestId?:string|null;artifacts?:SharedArtifact[]}
export interface ScopedRun {id:string;status:SdkRunStatus;answer?:string|null;taskOutcome?:string|null;verified?:boolean|null;providerId:string;model:string;extension:string}
export interface ExtensionRegistration {
  id: string; manifest: ExtensionManifest; enabled: boolean;
}
export interface StartRun {
  instruction: string;
  providerId?: string;
  model?: string;
  agentId?: string;
  idempotencyKey?: string;
  source?: {kind: string; id: string};
  verifyCommand?: string;
  maxRounds?: number;
  workspaceDir?: string;
  tokenBudget?: number;
  budgetUsd?: number;
  shellSandbox?: 'required' | 'off';
}

export interface WaitRunOptions {
  /** Maximum elapsed time. A timeout never cancels the remote run. */
  timeoutMs?: number;
  /** Poll interval for durable checkpoints. */
  intervalMs?: number;
  signal?: AbortSignal;
  /** Called once for each authoritative snapshot received from Rust. */
  onUpdate?: (run: AgentRun) => void;
}

/** Returns when work is finished or the owner must take action. */
export const isRunSettled = (run: AgentRun): boolean =>
  run.status !== 'queued' && run.status !== 'running';

export interface WaitTaskRequestOptions {timeoutMs?:number;intervalMs?:number;signal?:AbortSignal;requireMessage?:boolean;onUpdate?:(receipt:TaskRequestReceipt)=>void}
export interface ClientOptions {
  baseUrl?: string;
  adminToken?: string;
  fetch?: typeof fetch;
}

export class DominionSdkError extends Error {
  constructor(
    message: string,
    public readonly status: number,
  ) {
    super(message);
    this.name = 'DominionSdkError';
  }
}

export class DominionAgentClient {
  private readonly baseUrl: string;
  private readonly adminToken?: string;
  private readonly transport: typeof fetch;

  constructor(options: ClientOptions = {}) {
    this.baseUrl = (options.baseUrl ?? 'http://127.0.0.1:4323').replace(/\/$/, '');
    this.adminToken = options.adminToken;
    this.transport = options.fetch ?? fetch;
  }

  private async request<T>(
    method: 'GET' | 'POST' | 'DELETE',
    path: string,
    data?: unknown,
    signal?: AbortSignal,
  ): Promise<T> {
    const headers: Record<string, string> = {};
    if (data !== undefined) headers['content-type'] = 'application/json';
    if (this.adminToken) headers['x-dominion-token'] = this.adminToken;
    const response = await this.transport(this.baseUrl + path, {
      method, headers, body: data === undefined ? undefined : JSON.stringify(data), signal, redirect: 'error',
    });
    const raw = await response.text();
    let decoded: unknown;
    try { decoded = raw ? JSON.parse(raw) : null; }
    catch {
      throw new DominionSdkError('Dominion returned a non-JSON response', response.status);
    }
    if (!response.ok) {
      const detail = decoded && typeof decoded === 'object' && 'error' in decoded
        ? String((decoded as {error: unknown}).error) : `HTTP ${response.status}`;
      throw new DominionSdkError(detail, response.status);
    }
    return decoded as T;
  }

  /** Retry-safe queued prompt work (never a second runner). Same-key retries
   * return the existing durable job; mismatched inputs return HTTP 409. */
  createJob(input:StartNativeJob,signal?:AbortSignal):Promise<NativeJob>{
    return this.request('POST','/api/jobs',input,signal);
  }
  listJobs(signal?:AbortSignal):Promise<NativeJob[]>{
    return this.request('GET','/api/jobs',undefined,signal);
  }
  getJob(id:string,signal?:AbortSignal):Promise<NativeJob>{
    return this.request('GET','/api/jobs/'+encodeURIComponent(id),undefined,signal);
  }
  /** A queued job may own a native execution; never mistake its job ID for
   * the run ID or fabricate evidence before the engine creates a receipt. */
  async getJobEvents(jobId:string,options:RunEventsOptions={},
   signal?:AbortSignal):Promise<RunEventPage>{
    const job=await this.getJob(jobId,signal);
    const result=job.result&&typeof job.result==='object'
      ?job.result as {executionId?:unknown}:null;
    const executionId=(job as NativeJob&{executionId?:unknown}).executionId
      ??result?.executionId;
    if(typeof executionId!=='string'||!executionId){
      throw new DominionSdkError('Native execution has not been admitted yet',409);
    }
    return this.getExecutionEvents(executionId,options,signal);
  }
  cancelJob(id:string,signal?:AbortSignal):Promise<NativeJob>{
    return this.request('POST','/api/jobs/'+encodeURIComponent(id)+'/cancel',{},signal);
  }
  steerJob(id:string,instruction:string,mode:'append'|'replace'='append',
   signal?:AbortSignal):Promise<unknown>{
    return this.request('POST','/api/jobs/'+encodeURIComponent(id)+'/steer',
      {instruction,mode},signal);
  }
  getTeamSteps(teamJobId:string,signal?:AbortSignal):Promise<TeamJobSteps>{
    return this.request('GET','/api/jobs/'+encodeURIComponent(teamJobId)+'/team-steps',undefined,signal);
  }

  listRemoteWorkers(signal?: AbortSignal): Promise<RemoteWorker[]> {
    return this.request('GET','/api/remote/workers',undefined,signal);
  }
  enrollRemoteWorker(workerId:string,capabilities:string[]=['sdk'],
      signal?:AbortSignal):Promise<RemoteWorkerEnrollment> {
    return this.request('POST','/api/remote/workers',{workerId,capabilities},signal);
  }
  rotateRemoteWorkerToken(id:string,signal?:AbortSignal):Promise<RemoteWorkerEnrollment> {
    return this.request('POST',
      `/api/remote/workers/${encodeURIComponent(id)}/rotate`,{},signal);
  }
  setRemoteWorkerEnabled(id:string,enabled:boolean,signal?:AbortSignal):Promise<RemoteWorker> {
    return this.request('POST',
      `/api/remote/workers/${encodeURIComponent(id)}/state`,{enabled},signal);
  }
  /** Submit work for an explicitly connected remote DOMINION Rust SDK host. */
  createRemoteJob(input: RemoteJobRequest, signal?: AbortSignal): Promise<RemoteJob> {
    return this.request('POST','/api/remote/jobs',input,signal);
  }
  listRemoteJobs(signal?: AbortSignal): Promise<RemoteJob[]> {
    return this.request('GET','/api/remote/jobs',undefined,signal);
  }
  getRemoteJob(id: string, signal?: AbortSignal): Promise<RemoteJob> {
    return this.request('GET',
      `/api/remote/jobs/${encodeURIComponent(id)}`,undefined,signal);
  }
  cancelRemoteJob(id: string, signal?: AbortSignal): Promise<RemoteJob> {
    return this.request('POST',
      `/api/remote/jobs/${encodeURIComponent(id)}/cancel`,{},signal);
  }
  /** Mark expired remote leases for review, never retry unknown effects. */
  reconcileRemoteLeases(signal?: AbortSignal): Promise<{count:number;needsReview:string[]}> {
    return this.request('POST','/api/remote/reconcile',{},signal);
  }
  /** Owner review acknowledges a report; it NEVER grants nativeVerified. */
  reviewRemoteJob(id: string, accept: boolean, signal?: AbortSignal): Promise<RemoteJob> {
    return this.request('POST',
      `/api/remote/jobs/${encodeURIComponent(id)}/review`,{accept},signal);
  }

  /** Read the immutable quarantined diff before deciding to accept it. */
  getRemoteArtifact(id:string,signal?:AbortSignal):Promise<RemoteArtifactInspection> {
    return this.request('GET',
      `/api/remote/jobs/${encodeURIComponent(id)}/artifact`,undefined,signal);
  }
  /** An owner's acceptance records provenance; it never merges or executes code. */
  reviewRemoteArtifact(id:string,accept:boolean,
      signal?:AbortSignal):Promise<RemoteArtifactManifest> {
    return this.request('POST',
      `/api/remote/jobs/${encodeURIComponent(id)}/artifact/review`,{accept},signal);
  }

  runsBySource(kind: string, signal?: AbortSignal): Promise<RunSummary[]> {
    return this.request('GET', `/api/sdk/runs/source/${encodeURIComponent(kind)}`, undefined, signal);
  }
  inferenceSupport(route: InferenceRoute, signal?: AbortSignal): Promise<InferenceSupport> {
    return this.request('GET', '/api/chat/inference-support?' + new URLSearchParams({providerId:route.providerId,model:route.model}).toString(), undefined, signal);
  }
  inferenceSupportBatch(routes: InferenceRoute[], signal?: AbortSignal): Promise<InferenceSupport[]> {
    return this.request('POST', '/api/chat/inference-support', routes, signal);
  }
  listRuns(signal?: AbortSignal): Promise<AgentRun[]> {
    return this.request('GET', '/api/sdk/runs', undefined, signal);
  }
  getRun(id: string, signal?: AbortSignal): Promise<AgentRun> {
    return this.request('GET', `/api/sdk/runs/${encodeURIComponent(id)}`, undefined, signal);
  }

  /** Durable room-local event cursor, independently of global run seq. */
  getRoomEvents(
    roomId: string, options: RunEventsOptions = {}, signal?: AbortSignal,
  ): Promise<RoomEventPage> {
    const params = new URLSearchParams();
    if (options.after !== undefined) params.set('after', String(options.after));
    if (options.limit !== undefined) params.set('limit', String(options.limit));
    const query = params.toString();
    return this.request('GET',
      `/api/rooms/${encodeURIComponent(roomId)}/events${query ? `?${query}` : ''}`,
      undefined, signal);
  }

  /** Replay a durable, execution-scoped timeline without guessing a job/room ID. */
  getExecutionEvents(
    executionId: string, options: RunEventsOptions = {}, signal?: AbortSignal,
  ): Promise<RunEventPage> {
    const params = new URLSearchParams();
    if (options.after !== undefined) params.set('after', String(options.after));
    if (options.limit !== undefined) params.set('limit', String(options.limit));
    const query = params.toString();
    return this.request('GET',
      `/api/executions/${encodeURIComponent(executionId)}/events${query ? `?${query}` : ''}`,
      undefined, signal);
  }

  /** Resolve an SDK facade run to its independently recorded native execution. */
  async getRunEvents(
    sdkRunId: string, options: RunEventsOptions = {}, signal?: AbortSignal,
  ): Promise<RunEventPage> {
    const run = await this.getRun(sdkRunId, signal);
    const executionId = run.runRef?.executionId ?? run.evidenceExecutionId;
    if (!executionId) {
      throw new DominionSdkError('Native execution has not been admitted yet', 409);
    }
    return this.getExecutionEvents(executionId, options, signal);
  }

  issueExtensionGrant(id:string,input:ExtensionGrantInput,signal?:AbortSignal):Promise<{grant:ExtensionGrant;token:string}> {
    return this.request('POST','/api/extensions/apps/'+encodeURIComponent(id)+'/grant',input,signal);
  }
  extensionGrant(id:string,signal?:AbortSignal):Promise<ExtensionGrant|null>{
    return this.request('GET','/api/extensions/apps/'+encodeURIComponent(id)+'/grant',undefined,signal);
  }
  async revokeExtensionGrant(id:string,signal?:AbortSignal):Promise<void>{
    await this.request('DELETE','/api/extensions/apps/'+encodeURIComponent(id)+'/grant',undefined,signal);
  }
  listExtensions(signal?:AbortSignal):Promise<ExtensionRegistration[]> {
    return this.request('GET','/api/extensions/apps',undefined,signal);
  }
  registerExtension(manifest:ExtensionManifest,signal?:AbortSignal):Promise<ExtensionRegistration>{
    return this.request('POST','/api/extensions/apps',manifest,signal);
  }
  setExtensionEnabled(id:string,enabled:boolean,signal?:AbortSignal):Promise<ExtensionRegistration>{
    return this.request('POST','/api/extensions/apps/'+encodeURIComponent(id)+'/state',{enabled},signal);
  }
  async unregisterExtension(id:string,signal?:AbortSignal):Promise<void>{
    await this.request('DELETE','/api/extensions/apps/'+encodeURIComponent(id),undefined,signal);
  }
  startExtensionRun(id:string,input:Omit<StartRun,'source'>,signal?:AbortSignal):Promise<AgentRun>{
    return this.startRun({...input,source:{kind:'extension',id}},signal);
  }
  startRun(input: StartRun, signal?: AbortSignal): Promise<AgentRun> {
    return this.request('POST', '/api/sdk/runs', input, signal);
  }
  steerRun(id: string, instruction: string, mode: 'append' | 'replace' = 'append', signal?: AbortSignal): Promise<{id: string; revision: number; appliesAt: string}> {
    return this.request('POST', `/api/sdk/runs/${encodeURIComponent(id)}/steer`, {instruction, mode}, signal);
  }
  approveCall(id: string, callId: string, signal?: AbortSignal): Promise<AgentRun> {
    return this.request('POST', `/api/sdk/runs/${encodeURIComponent(id)}/approve`,
      {callId}, signal);
  }
  async denyCall(id: string, callId: string, signal?: AbortSignal): Promise<AgentRun> {
    const current = await this.getRun(id, signal);
    if (!current.actions?.deny || current.checkpoint?.pendingCall?.id !== callId)
      throw new DominionSdkError('Not the run’s pending approval', 409);
    const result = await this.request<{status:string}>('POST','/api/approvals',{id:callId,allow:false},signal);
    if (result.status !== 'denied') throw new DominionSdkError('Approval was not denied',409);
    return this.getRun(id,signal);
  }
  reconcileRun(
    id: string,
    observation: {applied: boolean; details: string},
    signal?: AbortSignal,
  ): Promise<AgentRun> {
    return this.request('POST', `/api/sdk/runs/${encodeURIComponent(id)}/reconcile`,
      observation, signal);
  }
  resumeRun(id: string, signal?: AbortSignal): Promise<AgentRun> {
    return this.request('POST', `/api/sdk/runs/${encodeURIComponent(id)}/resume`,
      {}, signal);
  }
  cancelRun(id: string, signal?: AbortSignal): Promise<AgentRun> {
    return this.request('POST', `/api/sdk/runs/${encodeURIComponent(id)}/cancel`,
      {}, signal);
  }

  /**
   * Waits for a terminal snapshot or an owner-action boundary, without
   * inventing completion when approval or effect reconciliation is required.
   */
  async waitForRun(id: string, options: WaitRunOptions = {}): Promise<AgentRun> {
    const timeoutMs = options.timeoutMs ?? 30 * 60_000;
    const intervalMs = options.intervalMs ?? 1_000;
    if (!Number.isFinite(timeoutMs) || timeoutMs < 0 || timeoutMs > 2_147_483_647 ||
        !Number.isFinite(intervalMs) || intervalMs < 0 || intervalMs > 2_147_483_647) {
      throw new DominionSdkError('Invalid wait duration', 400);
    }
    const deadline = Date.now() + timeoutMs;
    const controller = new AbortController();
    const timeout = new DominionSdkError('Dominion run wait timed out; the remote run is still durable', 408);
    const callerAbort = () => controller.abort(options.signal?.reason);
    options.signal?.throwIfAborted();
    options.signal?.addEventListener('abort', callerAbort, {once:true});
    const timer = setTimeout(() => controller.abort(timeout), timeoutMs);
    try {
      for (;;) {
        controller.signal.throwIfAborted();
        const snapshot = await this.getRun(id, controller.signal);
        controller.signal.throwIfAborted();
        options.onUpdate?.(snapshot);
        if (isRunSettled(snapshot)) return snapshot;
        const remaining = deadline - Date.now();
        if (remaining <= 0) throw timeout;
        await new Promise<void>((resolve,reject) => {
          const signal = controller.signal;
          if (signal.aborted) { reject(signal.reason); return; }
          const abort = () => { clearTimeout(delay); reject(signal.reason); };
          const delay = setTimeout(() => {
            signal.removeEventListener('abort',abort);
            resolve();
          }, Math.min(Math.max(50,intervalMs),remaining));
          signal.addEventListener('abort',abort,{once:true});
        });
      }
    } catch (error) {
      if (controller.signal.aborted) throw controller.signal.reason;
      throw error;
    } finally {
      clearTimeout(timer);
      options.signal?.removeEventListener('abort',callerAbort);
    }
  }

  /** Strict success gate: a text reply alone never constitutes verified work. */
  async waitForVerifiedRun(id: string, options: WaitRunOptions = {}): Promise<AgentRun> {
    const run = await this.waitForRun(id, options);
    if (run.status === 'completed' && run.taskOutcome === 'succeeded'
        && run.verified === true) return run;
    throw new DominionSdkError(
      run.error ?? `Dominion task is ${run.status}; verified success evidence is missing`,
      ['awaiting_approval','in_doubt','interrupted','needs_review'].includes(run.status) ? 409 : 422,
    );
  }
}

/** Delegated application client; never accepts an owner/admin credential. */
export class DominionExtensionClient {
  private readonly base:string;
  private readonly transport:typeof fetch;
  private readonly id:string;
  private readonly token:string;
  constructor(options:{baseUrl?:string;id:string;token:string;fetch?:typeof fetch}){
    if(!/^[a-z][a-z0-9.-]{0,63}$/.test(options.id)||options.id.includes('..')||options.id.endsWith('.'))
      throw new DominionSdkError('Invalid extension ID',400);
    if(!/^[a-f0-9]{64}$/i.test(options.token))throw new DominionSdkError('Invalid extension credential',400);
    const url=new URL(options.baseUrl??'http://127.0.0.1:4323');
    if(!['http:','https:'].includes(url.protocol)||url.username||url.password||url.search||url.hash)
      throw new DominionSdkError('Invalid base URL',400);
    this.base=url.toString().replace(/\/$/,'');
    this.id=options.id;this.token=options.token;this.transport=options.fetch??fetch;
  }
  private async request<T=ScopedRun>(path:string,body?:{instruction:string;idempotencyKey:string;parentRequestId?:string},signal?:AbortSignal,family:'runs'|'requests'='runs'):Promise<T>{
    const headers:Record<string,string>={'x-dominion-extension-token':this.token,accept:'application/json'};
    if(body)headers['content-type']='application/json';
    const r=await this.transport(this.base+'/api/extensions/apps/'+encodeURIComponent(this.id)+'/'+family+path,
      {method:body?'POST':'GET',body:body?JSON.stringify(body):undefined,headers,signal,redirect:'error'});
    const v=await r.json().catch(()=>null);
    if(!r.ok)throw new DominionSdkError(typeof v?.error==='string'?v.error:'HTTP '+r.status,r.status);
    return v as T;
  }
  proposeTask(instruction:string,idempotencyKey:string,signal?:AbortSignal):Promise<TaskRequestReceipt>{
    return this.request<TaskRequestReceipt>('',{instruction,idempotencyKey},signal,'requests');
  }
  proposeFollowUp(parentRequestId:string,instruction:string,idempotencyKey:string,signal?:AbortSignal):Promise<TaskRequestReceipt>{
    if(!/^[0-9a-f]{64}$/i.test(parentRequestId))throw new DominionSdkError('Invalid parent request ID',400);
    return this.request<TaskRequestReceipt>('',{instruction,idempotencyKey,parentRequestId},signal,'requests');
  }
  artifact(requestId:string,artifactId:string,signal?:AbortSignal):Promise<ArtifactContent>{
    if(!/^[0-9a-f]{64}$/i.test(requestId)||! /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(artifactId))throw new DominionSdkError('Invalid artifact identity',400);
    return this.request<ArtifactContent>('/'+encodeURIComponent(requestId)+'/artifacts/'+encodeURIComponent(artifactId),undefined,signal,'requests');
  }
  taskRequest(id:string,signal?:AbortSignal):Promise<TaskRequestReceipt>{
    if(!/^[0-9a-f]{64}$/i.test(id))throw new DominionSdkError('Invalid task request ID',400);
    return this.request<TaskRequestReceipt>('/'+encodeURIComponent(id),undefined,signal,'requests');
  }
  /** Poll only the scoped receipt; owner approval and result release remain explicit. */
  async waitTaskRequest(id:string,options:WaitTaskRequestOptions={}):Promise<TaskRequestReceipt>{
    const timeoutMs=options.timeoutMs??30*60_000,intervalMs=options.intervalMs??1000;
    if(!Number.isFinite(timeoutMs)||timeoutMs<0||timeoutMs>2_147_483_647||
       !Number.isFinite(intervalMs)||intervalMs<0||intervalMs>2_147_483_647)
      throw new DominionSdkError('Invalid wait duration',400);
    const deadline=Date.now()+timeoutMs,controller=new AbortController();
    const timeout=new DominionSdkError('Task receipt wait timed out; request was not cancelled',408);
    const callerAbort=()=>controller.abort(options.signal?.reason);
    options.signal?.throwIfAborted();
    options.signal?.addEventListener('abort',callerAbort,{once:true});
    const timer=setTimeout(()=>controller.abort(timeout),timeoutMs);
    try{
      for(;;){
        controller.signal.throwIfAborted();
        const row=await this.taskRequest(id,controller.signal);
        controller.signal.throwIfAborted();
        options.onUpdate?.(row);
        if(row.status==='rejected'||row.message!=null||(!options.requireMessage&&
          ['completed','failed','cancelled','interrupted','in_doubt','needs_review','denied','exhausted'].includes(row.runStatus??'')))return row;
        const remaining=deadline-Date.now();
        if(remaining<=0)throw timeout;
        await new Promise<void>((resolve,reject)=>{
          const signal=controller.signal;
          if(signal.aborted){reject(signal.reason);return;}
          const abort=()=>{clearTimeout(delay);reject(signal.reason)};
          const delay=setTimeout(()=>{signal.removeEventListener('abort',abort);resolve()},Math.min(Math.max(50,intervalMs),remaining));
          signal.addEventListener('abort',abort,{once:true});
        });
      }
    }catch(error){if(controller.signal.aborted)throw controller.signal.reason;throw error}
    finally{clearTimeout(timer);options.signal?.removeEventListener('abort',callerAbort)}
  }
  start(instruction:string,idempotencyKey:string,signal?:AbortSignal):Promise<ScopedRun>{
    return this.request('',{instruction,idempotencyKey},signal);
  }
  get(run:string,signal?:AbortSignal):Promise<ScopedRun>{
    if(!/^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(run))
      throw new DominionSdkError('Invalid run ID',400);
    return this.request('/'+encodeURIComponent(run),undefined,signal);
  }
}

export {DominionCloudClient,DOMINION_CLOUD_URL} from './cloud.js';
export type {CloudPairing,CloudAppStatus,CloudModel,CloudApprovalOptions} from './cloud.js';
