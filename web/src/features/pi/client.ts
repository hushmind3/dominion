// Direct Pi Web 0.21.0 wire types and transport. No legacy /api/chat contracts.
export type PiBlock={type:string;text?:string;thinking?:string;name?:string;id?:string;arguments?:unknown;mimeType?:string;data?:string}
export type PiMessage={role:string;content:string|PiBlock[];timestamp?:number;toolName?:string;toolCallId?:string;isError?:boolean;model?:string;provider?:string;usage?:{input:number;output:number;cacheRead:number;cacheWrite:number;totalTokens:number};errorMessage?:string}
export type PiSession={id:string;cwd:string;name?:string;firstMessage:string;modified:string;transient?:boolean;relation?:{kind:string;parentSessionId?:string;profile?:string;status?:string}}
export type PiModel={id:string;provider:string;name:string;providerName?:string}
export type PiModelSelection={provider:string;modelId:string}
export type PiCatalog={modelList:PiModel[];defaultModel?:PiModelSelection;thinkingLevels?:Record<string,string[]>;modelError?:string}
export type PiTree={entry:{id:string;type:string;timestamp:string};children:PiTree[];branchPreview?:{role?:string;text:string}}
export type PiSnapshot={sessionId:string;info:PiSession;context:{messages:PiMessage[];entryIds:string[];model:PiModelSelection|null;thinkingLevel:string;hasMore:boolean;oldestEntryId:string|null};leafId:string|null;tree:PiTree[];toolNames?:string[];stats:{tokens:{input:number;output:number;cacheRead:number;cacheWrite:number;total:number};toolCalls:number;cost:number}}
export type PiQueue={steering:string[];followUp:string[]}
export type PiAgentState={isStreaming:boolean;isPromptRunning:boolean;isCompacting:boolean;model?:{id:string;provider:string};thinkingLevel:string;queuedMessages:PiQueue;extensionStatuses?:{key:string;text:string}[];extensionWidgets?:{key:string;lines:string[];placement:string}[]}
export type PiExtensionRequest={id:string;method:string;title?:string;message?:string;options?:string[];placeholder?:string;prefill?:string;lines?:string[];text?:string;statusKey?:string;statusText?:string;widgetKey?:string;widgetLines?:string[];widgetPlacement?:string}
export type PiEvent=PiExtensionRequest&{type:string;sessionId?:string;isStreaming?:boolean;pendingExtensionUiIds?:string[];message?:any;assistantMessageEvent?:{type:string;delta?:string;content?:string;thinking?:string};errorMessage?:string;error?:string;toolCallId?:string;toolName?:string;isError?:boolean;result?:unknown;partialResult?:unknown;steering?:string[];followUp?:string[];aborted?:boolean;subagentsActive?:boolean}
export type PiImage={type:'image';data:string;mimeType:string}
export type PiPreset='configured'|'none'|'read-only'|'default'|'full'
const presets:Record<Exclude<PiPreset,'configured'>,string[]>={none:[],'read-only':['read','grep','find','ls'],default:['read','bash','edit','write'],full:['bash','read','edit','write','grep','find','ls']}
export const toolNames=(preset:PiPreset)=>preset==='configured'?undefined:presets[preset]
export function presetOf(names:string[]|undefined):PiPreset|undefined{
 if(names===undefined)return 'configured'
 const sorted=[...names].sort().join(',')
 return (Object.keys(presets) as Exclude<PiPreset,'configured'>[]).find(k=>[...presets[k]].sort().join(',')===sorted)
}
export const apiPath=(path:string)=>'/pi-api'+path.slice(4)
export const agentPath=(id:string)=>'/api/agent/'+encodeURIComponent(id)
export const sessionPath=(id:string)=>'/api/sessions/'+encodeURIComponent(id)
export async function piRequest<T>(path:string,method='GET',body?:unknown,signal?:AbortSignal):Promise<T>{
 const response=await fetch(apiPath(path),{method,signal,cache:'no-store',...(body===undefined?{}:{headers:{'Content-Type':'application/json'},body:JSON.stringify(body)})})
 const value=await response.json().catch(()=>null)
 if(!response.ok||!value||value.error)throw Object.assign(Error(value?.error||'Pi Web HTTP '+response.status),{status:response.status,code:value?.code,accepted:value?.accepted})
 return value as T
}
export async function piCommand<T=unknown>(id:string,body:Record<string,unknown>):Promise<T>{
 const response=await piRequest<{success:boolean;data:T}>(agentPath(id),'POST',body)
 if(response.success!==true)throw Error('Pi 명령이 수락되지 않았습니다.')
 return response.data
}
export async function validateCwd(cwd:string){
 const result=await piRequest<{success:boolean;cwd:string}>('/api/cwd/validate','POST',{cwd})
 if(!result.success||!result.cwd)throw Error('작업 폴더를 선택하지 못했습니다.')
 return result.cwd
}
export async function defaultCwd(){return validateCwd((await piRequest<{cwd:string}>('/api/default-cwd','POST',{})).cwd)}
export async function modelsFor(cwd:string){const d=await piRequest<PiCatalog>('/api/models?cwd='+encodeURIComponent(cwd));if(d.modelError)throw Error(d.modelError);return d}
export const getSessions=()=>piRequest<{sessions:PiSession[];runningSessionIds:string[];awaitingInputSessionIds:string[]}>('/api/sessions?summary=1')
export const getSession=(id:string,signal?:AbortSignal)=>piRequest<PiSnapshot>(sessionPath(id)+'?tree=summary&tail=100','GET',undefined,signal)
export async function ensureSession(cwd:string,model:PiModelSelection|undefined,preset:PiPreset,thinkingLevel:string){
 return piRequest<{sessionId:string;model:PiModelSelection|null;thinkingLevel:string}>('/api/agent/new','POST',{type:'ensure_session',cwd,...(model||{}),toolNames:toolNames(preset),...(thinkingLevel?{thinkingLevel}:{})})
}
export function textOf(message:PiMessage,type='text'){return typeof message.content==='string'?(type==='text'?message.content:''):(message.content||[]).filter(b=>b.type===type).map(b=>type==='thinking'?b.thinking:b.text).filter(Boolean).join('\n')}
export async function encodeImages(files:File[]):Promise<PiImage[]>{
 return Promise.all(files.map(async file=>{const bytes=new Uint8Array(await file.arrayBuffer());let binary='';for(let i=0;i<bytes.length;i+=32768)binary+=String.fromCharCode(...bytes.subarray(i,i+32768));return {type:'image' as const,data:btoa(binary),mimeType:file.type}}))
}
