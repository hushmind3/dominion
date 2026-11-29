/**
 * Public SDK for the SAME /api/* Axum Rust server as the Dominion GUI.
 * No second agent engine, shadow job state or /api/v1 prototype endpoints.
 */
export type JobStatus = 'queued' | 'running' | 'completed' | 'failed' | 'cancelled' | 'needs_review' | 'interrupted';
export type RecordItem = { id: string; [key: string]: unknown };
export interface Job extends RecordItem {
  kind: string; status: JobStatus; input: Record<string, unknown>;
  attempts?: number; stepIndex?: number; stepTotal?: number;
  sessionId?: string; error?: string; result?: unknown;
  steeringRevision?: number;
  steering?: Array<{revision:number;instruction:string;mode?:'append'|'replace'}>;
  autonomousState?: {phase?:string;activeGoal?:string;attempt?:number;plan?:unknown;verification?:unknown};
}
export interface Execution extends RecordItem { status: string; sessionId?: string; startedAt?: string; finishedAt?: string }
export interface Agent extends RecordItem { name: string; systemPrompt?: string; providerId?: string; model?: string }
export interface Session extends RecordItem { title: string; agentId?: string; roomId?: string; providerId?: string; model?: string; conversationMode?:'chat'|'agent' }
/** Session-wide Stop acknowledgement. requestRecorded means a delayed POST is tombstoned. */
export interface ChatCancellation { cancelled:boolean; running?:boolean; requestRecorded?:boolean }
/** Durable release status: do not abort the stream solely on the Stop acknowledgement. */
export interface ChatStopStatus { sessionId:string; stopped:boolean; active:boolean; running:boolean }
export interface Room extends RecordItem { name: string; agentIds: string[]; sessionId?: string; rounds?: number; tokenBudget?: number }
export interface Approval extends RecordItem { status: string; sessionId?: string; tool?: string; args?: unknown }
export interface StreamEvent { type: string; [key: string]: unknown }
export interface DurableEvent extends StreamEvent { seq: number }
export type RunKind = 'execution' | 'job' | 'room_work_assignment' | 'task_team_work' | 'managed_team' | 'managed_team_task' | 'remote_task';
export type RunState = 'queued' | 'running' | 'completed' | 'failed' | 'cancelled' | 'interrupted' | 'needs_review' | 'skipped';
/** Source-addressed, versioned state from the one Rust journal. */
export interface RunStateEvent extends DurableEvent {
  type:'run_state'; schemaVersion:1; runKind:RunKind;
  runId:string; sourceMessageId:string|null; eventSeq:number;
  state:RunState; agentId:string|null;
  /** Native Task Team work carries its parent execution and DAG references. */
  parentRunId?:string|null; teamNodeId?:string|null; nodeId?:string|null;
  dependsOn?:string[]|null; evidenceStatus?:string|null;
  verified?:boolean|null; workerJobId?:string|null;
  remoteWorkerId?:string|null; leaseUntilMs?:number|null;
  evidenceOrigin?:'remote_worker_reported'|null;
  /** Remote node's observed provider counters; never a billing attestation. */
  remoteUsage?:{calls:number;promptTokens:number;completionTokens:number;
    totalTokens:number;cachedPromptTokens:number;cacheObservedCalls:number;
    estimatedCalls:number}|null;
}
/** A runtime guard: do not promote unknown or mismatched event versions. */
export function isRunStateEvent(event:DurableEvent):event is RunStateEvent {
  return event.type==='run_state' && event.schemaVersion===1
    && ['execution','job','room_work_assignment','task_team_work','managed_team','managed_team_task','remote_task'].includes(String(event.runKind))
    && typeof event.runId==='string' && event.runId.length>0
    && (typeof event.sourceMessageId==='string' || event.sourceMessageId===null)
    && (typeof event.agentId==='string' || event.agentId===null)
    && ['queued','running','completed','failed','cancelled','interrupted','needs_review','skipped']
      .includes(String(event.state))
    && Number.isSafeInteger(event.seq) && event.seq>0
    && event.eventSeq===event.seq;
}
export interface Health { ok: boolean; service: string; version: string; runtime: string; engine: string }
export interface ChatInput {
  sessionId: string; input: string; conversationMode?:'chat'|'agent'; webSearch?:boolean;
  agentId?: string; providerId?: string; model?: string; attachmentIds?: string[];
  toolsEnabled?: boolean; toolsExecutionEnabled?: boolean; autoLearning?: boolean;
  reasoningLanguage?: string; reasoningEffort?: string; thinking?: boolean; requestId?: string;
}
export interface AttachmentUpload {
  sessionId?:string;roomId?:string;name:string;mimeType?:string;
  /** Base64 encoded exact bytes. Upload at most 8 MiB per file. */
  data:string;
}
export interface Attachment extends RecordItem {
  name:string;sessionId:string;roomId?:string|null;mimeType:string;size:number;
  isImage:boolean;supportedForModel:'image'|'text'|'download';url:string;
}
export interface RoomMessageInput {
  input: string; clientMessageId?: string; agentIds?: string[]; attachmentIds?: string[];
  reasoningLanguage?: 'ko' | 'default'; reasoningEffort?: string;
  thinking?: boolean; providerId?: string; model?: string;
}
export interface PromptJobInput {
  kind: 'prompt';
  input: { prompt: string; toolsEnabled?: boolean; agentId?: string; providerId?: string; model?: string; reasoningEffort?: string; thinking?: boolean;
    /** Engine-owned autonomous verification/replan (default true). */ autonomous?: boolean;
    /** Existing absolute project directory, scoped to this job only. */ workspaceDir?: string;
    /** Token budget for this one job, enforced before provider calls. */ tokenBudget?: number;
    /** Bounded Rust repair loop, 1..6, default 3. */ maxAutonomousAttempts?: number;
    executionStrategy?: 'focused' | 'conservative';
  };
}
export type CreateJobInput = PromptJobInput;
/** Extension package management is independent of MCP and model registries. */
export interface ExtensionManifest {
  sdkVersion: 1; id: string; name: string; version: string; description: string;
  runtime: 'node'|'python'|'native'; targets?: string[];
  artifact: {url:string;sha256:string};
  tools: Array<{name:string;description:string;parameters:unknown}>;
}
export interface ExtensionCatalogEntry {
  manifest: ExtensionManifest; source: string; revision: string; compatible: boolean;
}
export interface ExtensionCatalog {
  items: ExtensionCatalogEntry[]; errors: Array<{source:string;error:string}>;
}
export interface ExtensionVersions {
  installedRevision:string; items:ExtensionCatalogEntry[]; reason:'local'|'source_disabled'|'checked';
}
export interface ExtensionRegistries { urls: string[]; githubDiscovery: boolean }
export interface InstalledExtension {
  id:string; manifest:ExtensionManifest; source:string; revision:string; enabled:boolean;
}
export interface ExtensionStatus {
  id:string; enabled:boolean; compatible:boolean; integrityOk:boolean; runtimeOk:boolean;
  integrityError?:string|null; runtimeError?:string|null;
}
export interface ExtensionBundle {
  bundleVersion:1; manifest:ExtensionManifest; artifactBase64:string;
}
export interface ClientOptions { baseUrl?: string; token?: string; fetch?: typeof globalThis.fetch }
export interface RequestOptions { signal?: AbortSignal }
export interface WaitOptions extends RequestOptions { intervalMs?: number; timeoutMs?: number }
export interface EventOptions extends RequestOptions {
  after?: number; maxReconnects?: number; reconnectDelayMs?: number;
}

export class DominionError extends Error {
  constructor(public readonly status: number, message: string, public readonly details?: unknown) {
    super(message); this.name = 'DominionError';
  }
}
export class StreamInterruptedError extends Error {
  constructor() { super('Stream interrupted before completion'); this.name = 'StreamInterruptedError'; }
}
/** Rust may stream an error followed by a terminal done over HTTP 200.
 * Preserve that failure instead of reporting a successful Chat turn.
 */
export class ChatTurnFailedError extends Error {
  constructor(public readonly event:StreamEvent) {
    super(typeof event.message==='string' && event.message.trim()
      ?event.message:'Chat turn failed');
    this.name='ChatTurnFailedError';
  }
}
function id(value: string): string {
  if (typeof value !== 'string' || !value.length) throw new TypeError('A nonempty ID is required');
  return encodeURIComponent(value);
}
function asApiPath(path: string): string {
  // Do not allow an external URL or a path traversal to receive the local admin token.
  if (!path.startsWith('/api/') || path.includes('\\') || path.includes('..') || path.startsWith('//') || /[\r\n]/.test(path)) {
    throw new TypeError('Dominion requests must use a relative /api/* path');
  }
  return path;
}
async function fail(response: Response): Promise<never> {
  const raw = await response.text();
  let body: any;
  try { body = JSON.parse(raw); } catch { body = undefined; }
  throw new DominionError(response.status, typeof body?.error === 'string' ? body.error :
    (raw && !raw.trimStart().startsWith('<') ? raw : 'HTTP ' + response.status), body);
}
/** Shared SSE parser: supports CR, LF, CRLF and mixed line endings across chunks.
 * A line ending split at CR must wait for the next chunk before deciding if
 * it is CRLF. Otherwise a transport chunk boundary can fabricate a blank line.
 */
export async function* parseSse(response: Response): AsyncGenerator<{id?: string; data: string}> {
  if (!response.ok) await fail(response);
  if (!response.headers.get('content-type')?.toLowerCase().startsWith('text/event-stream') || !response.body)
    throw new DominionError(response.status, 'Expected a text/event-stream response');
  const reader = response.body.getReader(), decoder = new TextDecoder();
  const maxFrameChars = 4 * 1024 * 1024;
  let buffer = '', frameChars = 0;
  let eventId: string | undefined;
  let data: string[] = [];
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (value) buffer += decoder.decode(value, { stream: true });
      if (done) buffer += decoder.decode();
      let lineStart = 0;
      for (let i = 0; i < buffer.length; i++) {
        const char = buffer[i];
        if (char !== '\r' && char !== '\n') continue;
        // Hold a final CR until the next chunk to distinguish CR from CRLF.
        if (char === '\r' && i + 1 === buffer.length && !done) break;
        const separatorLength = char === '\r' && buffer[i + 1] === '\n' ? 2 : 1;
        const line = buffer.slice(lineStart, i);
        frameChars += line.length + separatorLength;
        if (frameChars > maxFrameChars) throw new DominionError(0, 'SSE frame exceeds 4 MiB');
        if (!line) {
          if (data.length) yield { id: eventId, data: data.join('\n') };
          eventId = undefined;
          data = [];
          frameChars = 0;
        } else if (line.startsWith('id:')) {
          eventId = line.slice(3).replace(/^ /, '');
        } else if (line === 'data' || line.startsWith('data:')) {
          data.push(line === 'data' ? '' : line.slice(5).replace(/^ /, ''));
        }
        i += separatorLength - 1;
        lineStart = i + 1;
      }
      buffer = buffer.slice(lineStart);
      if (frameChars + buffer.length > maxFrameChars)
        throw new DominionError(0, 'SSE frame exceeds 4 MiB');
      // Per SSE semantics, an unterminated final frame is not dispatched.
      if (done) return;
    }
  } finally { await reader.cancel().catch(() => {}); reader.releaseLock(); }
}
function abortError(): Error { const e = new Error('Request aborted'); e.name = 'AbortError'; return e; }
function sleep(ms: number, signal?: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    if (signal?.aborted) return reject(signal.reason ?? abortError());
    const onAbort = () => { clearTimeout(timer); reject(signal?.reason ?? abortError()); };
    const timer = setTimeout(() => { signal?.removeEventListener('abort', onAbort); resolve(); }, ms);
    signal?.addEventListener('abort', onAbort, {once:true});
  });
}
export class Dominion {
  readonly baseUrl: string;
  private token: string;
  private readonly fetcher: typeof fetch;
  constructor(options: ClientOptions = {}) {
    // Match this candidate's Rust default. Explicit baseUrl can target another instance.
    this.baseUrl = (options.baseUrl ?? 'http://127.0.0.1:4321').replace(/\/+$/, '');
    if (this.baseUrl && !/^https?:\/\//i.test(this.baseUrl)) throw new TypeError('baseUrl must be HTTP(S) or empty for same-origin');
    this.token = options.token?.trim() ?? '';
    this.fetcher = options.fetch ?? globalThis.fetch.bind(globalThis);
  }
  setToken(token: string): void { this.token = token.trim(); }
  /** Raw fetch is used by the GUI too, including its authorization and cache rules. */
  raw(path: string, init: RequestInit = {}): Promise<Response> {
    const headers = new Headers(init.headers);
    if (typeof init.body === 'string' && !headers.has('Content-Type')) headers.set('Content-Type', 'application/json');
    if (this.token) headers.set('X-Dominion-Token', this.token);
    return this.fetcher(this.baseUrl + asApiPath(path), {...init, headers, cache:'no-store'});
  }
  async request<T>(method: 'GET'|'POST'|'DELETE', path: string, body?: unknown, options: RequestOptions = {}): Promise<T> {
    const response = await this.raw(path, {method, signal:options.signal,
      ...(body === undefined ? {} : {body:JSON.stringify(body)})});
    if (!response.ok) await fail(response);
    const raw = await response.text();
    try { return JSON.parse(raw) as T; }
    catch { throw new DominionError(response.status, 'Server response is not JSON'); }
  }
  readonly health = () => this.request<Health>('GET','/api/health');
  readonly status = () => this.request<Record<string,unknown>>('GET','/api/status');
  /** The same owner-only extension lifecycle as the GUI. No direct tool
   * invocation endpoint: execution stays inside the authorized agent run. */
  readonly extensions = {
    list: (options?:RequestOptions) => this.request<InstalledExtension[]>('GET','/api/extensions',undefined,options),
    registries: (options?:RequestOptions) => this.request<ExtensionRegistries>('GET','/api/extensions/registries',undefined,options),
    saveRegistries: (settings:ExtensionRegistries,options?:RequestOptions) => this.request<ExtensionRegistries>('POST','/api/extensions/registries',settings,options),
    search: (query='',options?:RequestOptions) => this.request<ExtensionCatalog>('GET','/api/extensions/catalog?q='+encodeURIComponent(query),undefined,options),
    install: (entry:Pick<ExtensionCatalogEntry,'source'|'manifest'>,confirmed:true,options?:RequestOptions) =>
      this.request<InstalledExtension>('POST','/api/extensions',{source:entry.source,manifest:entry.manifest,confirmed},options),
    importBundle: (bundle:ExtensionBundle,confirmed:true,options?:RequestOptions) =>
      this.request<InstalledExtension>('POST','/api/extensions/import',{...bundle,confirmed},options),
    enable: (reviewed:Pick<InstalledExtension,'id'|'revision'>,confirmed:true,options?:RequestOptions) =>
      this.request<InstalledExtension>('POST','/api/extensions/'+id(reviewed.id)+'/enable',{enabled:true,confirmed,expectedRevision:reviewed.revision},options),
    disable: (key:string,options?:RequestOptions) =>
      this.request<InstalledExtension>('POST','/api/extensions/'+id(key)+'/enable',{enabled:false},options),
    versions: (key:string,options?:RequestOptions) => this.request<ExtensionVersions>('GET','/api/extensions/'+id(key)+'/versions',undefined,options),
    status: (key:string,options?:RequestOptions) => this.request<ExtensionStatus>('GET','/api/extensions/'+id(key)+'/status',undefined,options),
    remove: (key:string,options?:RequestOptions) => this.request<{removed:boolean}>('DELETE','/api/extensions/'+id(key),undefined,options),
  };
  readonly evaluation = {
    /** Root-task outcomes from real Rust finalizers, not self-scoring. */
    summary:(options?:RequestOptions)=>this.request<Record<string,unknown>>(
      'GET','/api/evaluation/summary',undefined,options),
  };
  readonly jobs = {
    list: (options?: RequestOptions) => this.request<Job[]>('GET','/api/jobs',undefined,options),
    get: (key: string, options?: RequestOptions) => this.request<Job>('GET','/api/jobs/'+id(key),undefined,options),
    create: (input: CreateJobInput, options?: RequestOptions) => this.request<Job>('POST','/api/jobs',input,options),
    cancel: (key: string, options?: RequestOptions) => this.request<Job>('POST','/api/jobs/'+id(key)+'/cancel',{},options),
    /** Add a new binding instruction to the current goal. */
    steer: (key: string, instruction: string, options?: RequestOptions) => this.request<{jobId:string;steeringRevision:number;mode:'append';appliesAt:string}>('POST','/api/jobs/'+id(key)+'/steer',{instruction},options),
    /** Replace unfinished work in the SAME durable Rust job. */
    replaceGoal: (key: string, instruction: string, options?: RequestOptions) => this.request<{jobId:string;steeringRevision:number;mode:'replace';appliesAt:string}>('POST','/api/jobs/'+id(key)+'/steer',{instruction,mode:'replace'},options),
  };
  readonly executions = {
    list: (limit=200,offset=0,options?:RequestOptions) => this.request<Execution[]>('GET','/api/executions?limit='+limit+'&offset='+offset,undefined,options),
    get: (key:string,options?:RequestOptions) => this.request<Execution>('GET','/api/executions/'+id(key),undefined,options),
    operations: (key:string,options?:RequestOptions) => this.request<RecordItem[]>('GET','/api/executions/'+id(key)+'/operations',undefined,options),
    cancel: (key:string,options?:RequestOptions) => this.request<Execution>('POST','/api/executions/'+id(key)+'/cancel',{},options),
  };
  readonly sessions = {
    list: (options?:RequestOptions) => this.request<Session[]>('GET','/api/sessions',undefined,options),
    create: (input:{title?:string;agentId?:string;providerId?:string;model?:string;conversationMode?:'chat'|'agent'},options?:RequestOptions) => this.request<Session>('POST','/api/sessions',input,options),
    get: (key:string,options?:RequestOptions) => this.request<Session>('GET','/api/sessions/'+id(key),undefined,options),
    /** Delete a private transcript and revoke its stored attachments. Busy,
     * Room-owned and channel-owned sessions are refused by Rust. */
    delete: (key:string,options?:RequestOptions) => this.request<{ok:boolean}>(
      'DELETE','/api/sessions/'+id(key),undefined,options),
    messages: (key:string,options?:RequestOptions) => this.request<RecordItem[]>('GET','/api/sessions/'+id(key)+'/messages',undefined,options),
    usage: (key:string,options?:RequestOptions) => this.request<unknown>('GET','/api/sessions/'+id(key)+'/usage',undefined,options),
    cancel: (key:string,options?:RequestOptions) => this.request<ChatCancellation>('POST','/api/sessions/'+id(key)+'/cancel',{},options),
    /** Session-wide Stop plus a tombstone for this UUID, including a delayed Chat POST. */
    cancelTurn: (key:string,requestId:string,options?:RequestOptions) => {
      if(typeof requestId!=='string' || !/^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/i.test(requestId))
        throw new TypeError('cancelTurn requires a UUID requestId from streamChat');
      return this.request<ChatCancellation>('POST','/api/sessions/'+id(key)+'/cancel',{requestId},options);
    },
    /** Poll until stopped before treating model/tool execution as released. */
    cancelStatus: (key:string,options?:RequestOptions) =>
      this.request<ChatStopStatus>('GET','/api/sessions/'+id(key)+'/cancel-status',undefined,options),
    fork: (key:string,options?:RequestOptions) => this.request<Session>('POST','/api/sessions/'+id(key)+'/fork',{},options),
    compact: (key:string,body:Record<string,unknown>={},options?:RequestOptions) => this.request<unknown>('POST','/api/sessions/'+id(key)+'/compact',body,options),
  };
  readonly agents = {
    list: (options?:RequestOptions) => this.request<Agent[]>('GET','/api/agents',undefined,options),
    save: (input:Partial<Agent>&{name:string},options?:RequestOptions) => this.request<Agent>('POST','/api/agents',input,options),
  };
  readonly rooms = {
    list: (options?:RequestOptions) => this.request<Room[]>('GET','/api/rooms',undefined,options),
    get: (key:string,options?:RequestOptions) => this.request<Room>('GET','/api/rooms/'+id(key),undefined,options),
    save: (input:Partial<Room>&{name:string},options?:RequestOptions) => this.request<Room>('POST','/api/rooms',input,options),
    messages: (key:string,options?:RequestOptions) => this.request<RecordItem[]>('GET','/api/rooms/'+id(key)+'/messages',undefined,options),
    /** clientMessageId is the Rust engine's durable deduplication key. */
    send: (key:string,input:RoomMessageInput,options?:RequestOptions) => this.request<{jobId:string;status:string;sessionId:string;job:Job}>('POST','/api/rooms/'+id(key)+'/messages',input,options),
    stop: (key:string,options?:RequestOptions) => this.request<unknown>('POST','/api/rooms/'+id(key)+'/stop',{},options),
  };
  readonly attachments = {
    /** Upload to a specific private Chat session or room; Rust verifies bytes and scope. */
    upload: (input:AttachmentUpload,options?:RequestOptions) =>
      this.request<Attachment>('POST','/api/attachments',input,options),
    /** Read the protected binary body using the same token as other SDK APIs. */
    content: async (key:string,options:RequestOptions={}):Promise<ArrayBuffer> => {
      const response=await this.raw('/api/attachments/'+id(key)+'/content',
        {method:'GET',signal:options.signal});
      if(!response.ok)await fail(response);
      return response.arrayBuffer();
    },
  };
  readonly approvals = {
    list: (options?:RequestOptions) => this.request<Approval[]>('GET','/api/approvals',undefined,options),
    resolve: (key:string,allow:boolean,options?:RequestOptions) => this.request<{resolved:boolean;status:string}>('POST','/api/approvals',{id:key,allow},options),
  };
  /** Chat POST is never retried, to avoid duplicate tool/model actions. */
  async streamChat(input:ChatInput,onEvent:(event:StreamEvent)=>void,options:RequestOptions={}):Promise<void> {
    const response=await this.raw('/api/chat',{method:'POST',body:JSON.stringify(input),signal:options.signal});
    for await (const frame of parseSse(response)) {
      // Empty SSE data frames are keepalives, not paid Chat messages.
      if (!frame.data.trim()) continue;
      const event=JSON.parse(frame.data) as StreamEvent;
      onEvent(event);
      if (event.type==='error') throw new ChatTurnFailedError(event);
      if (event.type==='done') return;
    }
    if (options.signal?.aborted) throw options.signal.reason ?? abortError();
    throw new StreamInterruptedError();
  }
  /** Replays Rust durable events from their last sequence after transport loss. */
  async *events(options:EventOptions={}):AsyncGenerator<DurableEvent> {
    let cursor=Math.max(0,Math.floor(options.after??0));
    const maxReconnects=Math.max(0,options.maxReconnects??3);
    let attempts=0;
    while(true) {
      if(options.signal?.aborted) throw options.signal.reason??abortError();
      try {
        const response=await this.raw('/api/events?after='+cursor,{
          headers:{Accept:'text/event-stream','Last-Event-ID':String(cursor)},signal:options.signal
        });
        for await(const frame of parseSse(response)) {
          // Heartbeats must not interrupt the durable event cursor.
          if(!frame.data.trim())continue;
          const event=JSON.parse(frame.data) as DurableEvent;
          if(!Number.isSafeInteger(event.seq)||event.seq<=cursor) continue;
          cursor=event.seq;
          attempts=0;
          yield event;
        }
      } catch(error) {
        if(options.signal?.aborted) throw options.signal.reason??abortError();
        if(error instanceof DominionError&&error.status>=400&&error.status<500) throw error;
        if(attempts>=maxReconnects) throw error;
      }
      if(options.signal?.aborted) throw options.signal.reason??abortError();
      if(attempts>=maxReconnects) throw new StreamInterruptedError();
      attempts++;
      const requestedDelay=options.reconnectDelayMs;
       const baseDelay=Number.isFinite(requestedDelay)
         ?Math.max(0,requestedDelay!):500;
       await sleep(Math.min(30000,baseDelay*2**(attempts-1)),options.signal);
    }
  }
  /** Typed Chat/Room/SDK state changes over the same cursor and SSE feed.
   * Use event.seq for checkpointing, including unrelated filtered events.
   */
  async *runEvents(options:EventOptions={}):AsyncGenerator<RunStateEvent> {
    for await(const event of this.events(options)) {
      if(isRunStateEvent(event)) yield event;
    }
  }
  /** Durable state is server-owned, so callers can call this after a new process starts.
   * timeoutMs bounds the entire wait, including a stalled HTTP request.
   */
  async waitForJob(key:string,options:WaitOptions={}):Promise<Job> {
    const interval=Number.isFinite(options.intervalMs)
      ?Math.max(100,options.intervalMs!):800;
    const timeout=options.timeoutMs==null?Infinity:Math.max(0,options.timeoutMs);
    if(Number.isNaN(timeout))throw new TypeError('timeoutMs must be a number');
    const deadline=Date.now()+timeout;
    const controller=new AbortController();
    const timeoutError=()=>new DominionError(408,'Timed out waiting for durable job');
    const forwardAbort=()=>controller.abort(options.signal?.reason??abortError());
    options.signal?.addEventListener('abort',forwardAbort,{once:true});
    if(options.signal?.aborted)forwardAbort();
    let timer:ReturnType<typeof setTimeout>|undefined;
    // Re-arm long timers instead of overflowing the platform's 32-bit delay.
    const armDeadline=()=>{
      if(!Number.isFinite(deadline)||controller.signal.aborted)return;
      const remaining=deadline-Date.now();
      if(remaining<=0){controller.abort(timeoutError());return;}
      timer=setTimeout(armDeadline,Math.min(remaining,0x7fffffff));
    };
    armDeadline();
    let rejectStopped:(reason:unknown)=>void=()=>{};
    const stopped=new Promise<never>((_,reject)=>{rejectStopped=reject;});
    const onStop=()=>rejectStopped(controller.signal.reason??abortError());
    controller.signal.addEventListener('abort',onStop,{once:true});
    if(controller.signal.aborted)onStop();
    try {
      const poll=async():Promise<Job>=>{
        while(true) {
          if(controller.signal.aborted)throw controller.signal.reason??abortError();
          if(Date.now()>=deadline)throw timeoutError();
          const job=await this.jobs.get(key,{signal:controller.signal});
          if(controller.signal.aborted)throw controller.signal.reason??abortError();
          if(['completed','failed','cancelled','needs_review','interrupted'].includes(job.status))return job;
          const remaining=deadline-Date.now();
          if(remaining<=0)throw timeoutError();
          await sleep(Math.min(interval,remaining),controller.signal);
        }
      };
      // Abort-aware fetch stops immediately; Promise.race also bounds a
      // custom fetch adapter that neglects its AbortSignal contract.
      return await Promise.race([poll(),stopped]);
    } finally {
      if(timer!==undefined)clearTimeout(timer);
      controller.signal.removeEventListener('abort',onStop);
      options.signal?.removeEventListener('abort',forwardAbort);
    }
  }
}
export default Dominion;
