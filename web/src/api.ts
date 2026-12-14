import {t} from './i18n'
import {translateError} from './i18n/errors'
import {SseFrameDecoder} from './sseFrames'

export type RecordItem = {id:string;name?:string;createdAt?:string;updatedAt?:string;[key:string]:any}
export type Provider = RecordItem & {name:string;baseUrl:string;kind:string;enabled:boolean;hasKey?:boolean;model?:string;learning?:boolean;reflection?:boolean;reflectionModel?:string;accountId?:string;allowRemoteFallback?:boolean;allowCredentialedFallback?:boolean;dataClass?:string;presetTier?:string}
export type Agent = RecordItem & {name:string;description?:string;systemPrompt:string;providerId:string;model:string;reasoningEffort?:string;thinking?:boolean;color?:string;aliases?:string[];avatarUrl?:string;personaSource?:string;sourceProfile?:string;role?:string;maxUtterances?:number}
export type ChatMessage = {id:string;session_id:string;role:string;content:string;reasoning?:string;agent_id?:string;tool_calls?:any[];tool_call_id?:string;metadata?:{authorKind?:string;roomId?:string;replyToMessageId?:string;executionId?:string;usage?:{promptTokens?:number;cachedPromptTokens?:number|null;uncachedPromptTokens?:number|null;completionTokens?:number;totalTokens?:number;estimated?:boolean;model?:string;providerId?:string};[key:string]:unknown};created_at:string}
export type ChatSession = RecordItem & {title:string;agentId:string;chatMode?:'chat'|'agent';providerId?:string;model?:string;roomId?:string}
export type Attachment = {id:string;name:string;mimeType:string;size:number;isImage:boolean;url:string;sessionId:string;roomId?:string|null;createdAt?:string}
export type Room = RecordItem & {name:string;agentIds:string[];rounds:number;maxTurns?:number;sessionId?:string}
export type StreamEvent = {type:string;[key:string]:any}
export const koreanReasoningKey='dominion.chat.reasoningKo'
export function koreanReasoningEnabled(){
 try{return localStorage.getItem(koreanReasoningKey)!=='0'}catch{return true}
}
let authToken = ''
export function setAuthToken(value: string) {
 const next=value.trim()
 if(authToken===next)return
 authToken=next
 // Existing authenticated SSE transports cannot change credentials midflight.
 // Never keep an old session's subscription alive after changing owner keys.
 if(typeof window!=='undefined')window.dispatchEvent(new Event('dominion-owner-token-change'))
}

export function apiFetch(url: string, init: RequestInit = {}) {
 const headers = new Headers(init.headers)
 if (typeof init.body === 'string' && !headers.has('Content-Type')) {
  headers.set('Content-Type', 'application/json')
 }
 if (authToken) headers.set('X-Dominion-Token', authToken)
 return fetch(url, {...init, headers, cache: 'no-store'})
}

export class ApiError extends Error {
 constructor(readonly status: number, message: string) { super(message) }
}

async function readJson(res: Response) {
 const content = await res.text()
 try { return JSON.parse(content) }
 catch {
  // Never surface a raw proxy/server body (HTML, stack text) to the owner.
  throw new ApiError(res.status, t('common.badResponse'))
 }
}

export async function request<T = any>(url: string, init?: RequestInit): Promise<T> {
 const res = await apiFetch(url, init)
 const data = await readJson(res)
 if (!res.ok) throw new ApiError(res.status, translateError(data?.error || t('common.requestFailed')))
 return data as T
}

export const get = <T = any>(url: string, signal?: AbortSignal) => request<T>(url, {signal})
export const post = <T = any>(url: string, data: unknown) =>
 request<T>(url, {method: 'POST', body: JSON.stringify(data)})
export const del = (url: string) => request(url, {method: 'DELETE'})

export type ModelOption = {id: string; name?: string; free?: boolean|null; freeStatus?: 'free'|'paid'|'unknown'; freeSource?: string; reasoningEfforts?: string[]; defaultReasoningEffort?: string|null; catalogStale?: boolean}
export type ApprovalCard = {effect: string; target: string; reversible: boolean;
 risk: 'routine'|'sensitive'|'payment'; individualOnly: boolean; batchable: boolean; scopes: string[]}
export type Approval = {id: string; tool: string; args: unknown; status: string; sessionId: string; card?: ApprovalCard}
export async function resolveApproval(id: string, allow: boolean) {
 const result = await post<{resolved: boolean; error?: string}>('/api/approvals', {id, allow})
 if (!result.resolved) throw Error(result.error ? translateError(result.error) : t('chat.approvalGone'))
}

export async function openOAuth(id: string) {
 const path = '/api/oauth/' + encodeURIComponent(id)
 if ('__DOMINION_NATIVE__' in window) {
  await post(path + '/open', {})
  return
 }
 const popup = window.open('', 'dominion_oauth', 'width=650,height=780')
 if (!popup) throw Error(t('oauth.popupBlocked'))
 try {
  const {url} = await get<{url: string}>(path + '/start')
  popup.location.replace(url)
 } catch (error) {
  popup.close()
  throw error
 }
}

export type ChatRequest = {
 sessionId: string; clientTurnId?: string; agentId?: string; directChat?: boolean; interactionMode?: 'auto' | 'chat' | 'agent'; providerId?: string; model?: string; input: string;
 toolsEnabled: boolean; toolsExecutionEnabled: boolean; autoLearning: boolean;
 reasoningLanguage?: string; reasoningEffort?: string; thinking?: boolean;
 attachmentIds?: string[];
}

function fileToBase64(file: File): Promise<string> {
 return new Promise((resolve, reject) => {
  const reader = new FileReader()
  reader.onerror = () => reject(new Error(t('chat.attachReadFailed')))
  reader.onload = () => {
   const result = typeof reader.result === 'string' ? reader.result : ''
   const comma = result.indexOf(',')
   if (comma < 0) reject(new Error(t('chat.attachReadFailed')))
   else resolve(result.slice(comma + 1))
  }
  reader.readAsDataURL(file)
 })
}

/** Store one file for this session or room. The server validates the real
 *  bytes and owns the provider URL; callers only receive the verified record. */
export async function uploadAttachment(target: {sessionId:string}|{roomId:string}, file: File): Promise<Attachment> {
 const data = await fileToBase64(file)
 return post<Attachment>('/api/attachments', {
  ...target, name: file.name, mimeType: file.type || 'application/octet-stream', data,
 })
}

export async function streamChat(data: ChatRequest, onEvent: (e: StreamEvent) => void, signal: AbortSignal) {
 // A token change must not continue delivering a previous owner's output.
 const controller=new AbortController()
 const abort=()=>controller.abort()
 if(signal.aborted)abort()
 signal.addEventListener('abort',abort,{once:true})
 window.addEventListener('dominion-owner-token-change',abort)
 let reader:ReadableStreamDefaultReader<Uint8Array>|null=null
 try {
  const res=await apiFetch('/api/chat',{
   method:'POST',body:JSON.stringify(data),signal:controller.signal
  })
  if(!res.ok)throw new ApiError(res.status,translateError(
   (await readJson(res))?.error||'HTTP '+res.status))
  if(!res.body||!res.headers.get('Content-Type')?.startsWith('text/event-stream'))
   throw Error('No streaming response')
  reader=res.body.getReader()
  const decoder=new TextDecoder()
  const frames=new SseFrameDecoder()
  while(true){
   const {done,value}=await reader.read()
   if(controller.signal.aborted)throw new DOMException('Stream cancelled','AbortError')
   if(done)throw Error(t('chat.streamInterrupted'))
   for(const frame of frames.feed(decoder.decode(value,{stream:true}))){
    const event=JSON.parse(frame.data) as StreamEvent
    if(!event||typeof event!=='object'||Array.isArray(event))continue
    onEvent(event)
    if(event.type==='done')return
    if(controller.signal.aborted)throw new DOMException('Stream cancelled','AbortError')
   }
  }
 }finally{
  signal.removeEventListener('abort',abort)
  window.removeEventListener('dominion-owner-token-change',abort)
  // Proxy cancellation may hang forever; it cannot block completed responses.
  if(reader)void reader.cancel().catch(()=>{})
 }
}
