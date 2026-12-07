// UI-only translation of Pi Web 0.21.0 public HTTP/SSE contracts.
// No model call, agent loop, session database or tool implementation here.
import type {ChatRequest,StreamEvent,Approval} from './api'
// The shipped frontend always uses the stock Pi transport, without a second agent engine.
export const piWebEnabled=true as const
// Local-network classification is presentation-only; Pi remains the model runtime.
export function isLocalModelAddress(value:string){
 try{
  const url=new URL(value),h=url.hostname.toLowerCase()
  if(!['http:','https:'].includes(url.protocol))return false
  return h==='localhost'||h==='[::1]'||h.endsWith('.local')||/^127\./.test(h)||/^10\./.test(h)||/^192\.168\./.test(h)||/^172\.(1[6-9]|2\d|3[01])\./.test(h)
 }catch{return false}
}
const pending=new Map<string,Approval>()
export const piCommand=(id:string,body:Record<string,unknown>,signal?:AbortSignal)=>cmd(id,body,signal).then(d=>{if(d.success!==true)throw Error('Pi 명령 실패');return d.data})
const newSessions=new Map<string,boolean>()
export const piNativeUrl='http://127.0.0.1:'+((import.meta as ImportMeta & {env?:Record<string,string>}).env?.VITE_DOMINION_PI_PORT||'30141')
export const piApi=async(path:string,method='GET',body?:unknown)=>{
 if(method==='GET'&&path==='/api/models')return getModels()
 return upstream(path,{method,...(body===undefined?{}:{body:JSON.stringify(body)})})
}
const pathOf=(id:string)=>'/api/agent/'+encodeURIComponent(id)
const json=(body:unknown,status=200)=>new Response(JSON.stringify(body),{status,headers:{'Content-Type':'application/json'}})
async function upstream(path:string,init:RequestInit={}){
 const headers=new Headers(init.headers)
 if(typeof init.body==='string')headers.set('Content-Type','application/json')
 const r=await fetch('/pi-api'+path.slice(4),{...init,headers,cache:'no-store'})
 const d=await r.json()
 if(!r.ok||d.error)throw Object.assign(Error(d.error||'Pi Web HTTP '+r.status),{status:r.status})
 return d
}
const cmd=(id:string,body:unknown,signal?:AbortSignal)=>upstream(pathOf(id),{method:'POST',body:JSON.stringify(body),signal})
const post=(path:string,body:unknown={})=>upstream(path,{method:'POST',body:JSON.stringify(body)})
// Mirror upstream's workspace selection: default-cwd creates the folder, cwd/validate
// registers it with Pi Web's file-access allowlist. Never broaden or bypass that policy.
let selectedCwd:Promise<string>|undefined
export function piWorkspace(){
 if(!selectedCwd)selectedCwd=(async()=>{const {cwd}=await post('/api/default-cwd');const validated=await post('/api/cwd/validate',{cwd});if(!validated.success||typeof validated.cwd!=='string')throw Error('Pi 작업 폴더 확인 실패');return validated.cwd})().catch(e=>{selectedCwd=undefined;throw e})
 return selectedCwd
}
export async function setPiWorkspace(cwd:string){const d=await post('/api/cwd/validate',{cwd});if(!d.success||typeof d.cwd!=='string')throw Error('작업 폴더 확인 실패');selectedCwd=Promise.resolve(d.cwd);return d.cwd}
async function getModels(signal?:AbortSignal){
 const cwd=await piWorkspace();const d=await upstream('/api/models?cwd='+encodeURIComponent(cwd),{signal})
 if(d.modelError)throw Error(d.modelError)
 if(!Array.isArray(d.modelList))throw Error('Pi 모델 목록 응답 형식 오류')
 return d
}
function row(s:any,model?:any){return {id:s.id,title:s.name||s.firstMessage||'새 대화',agentId:'',providerId:model?.provider,model:model?.modelId,conversationMode:s.toolNames?.length===0?'chat':undefined,createdAt:s.created,updatedAt:s.modified,cwd:s.cwd,relation:s.relation}}
function transcript(id:string,d:any){
 const c=d.context
 return (c?.messages||[]).flatMap((m:any,i:number)=>{
  if(!['user','assistant','toolResult'].includes(m.role))return []
  const blocks=Array.isArray(m.content)?m.content:[{type:'text',text:m.content}]
  return [{id:c.entryIds?.[i]||id+'-'+i,session_id:id,role:m.role==='toolResult'?'tool':m.role,content:blocks.filter((b:any)=>b.type==='text').map((b:any)=>b.text||'').join('\n'),reasoning:blocks.filter((b:any)=>b.type==='thinking').map((b:any)=>b.thinking||'').join('\n'),agent_id:undefined,tool_call_id:m.toolCallId,tool_calls:blocks.filter((b:any)=>b.type==='toolCall').map((b:any)=>({id:b.id,type:'function',function:{name:b.name,arguments:JSON.stringify(b.arguments||{})}})),created_at:typeof m.timestamp==='number'?new Date(m.timestamp).toISOString():'',metadata:{piBlocks:blocks,piModel:m.model,piToolName:m.toolName,piIsError:m.isError,...(m.usage?{usage:{promptTokens:(m.usage.input||0)+(m.usage.cacheRead||0)+(m.usage.cacheWrite||0),cachedPromptTokens:m.usage.cacheRead,completionTokens:m.usage.output,totalTokens:m.usage.totalTokens,model:m.model,providerId:m.provider}}:{})}}]
 })
}
export async function piWebFetch(url:string,init:RequestInit={}):Promise<Response>{
 const u=new URL(url,location.origin),p=u.pathname,method=init.method||'GET'
 try{
  if(p==='/api/attachments'&&method==='POST'){const headers=new Headers(init.headers);headers.set('Content-Type','application/json');return fetch('/product-api/attachments',{...init,headers,cache:'no-store'})}
  if((method==='GET'&&/^\/api\/attachments\/[^/]+\/content$/.test(p))||p==='/api/translate'||p==='/api/translate/config'){const headers=new Headers(init.headers);if(typeof init.body==='string')headers.set('Content-Type','application/json');return fetch('/product-api'+p.slice(4)+u.search,{...init,headers,cache:'no-store'})}
  if(/^\/api\/system\/(?:backup|backups|backup-keys(?:\/rotate)?|maintenance|restore|secret-key)$/.test(p)||p==='/api/settings/owner-profile'||/^\/api\/sessions\/[^/]+\/learn$/.test(p)||/^\/api\/memory\/(source|restore)\/[^/]+$/.test(p)||/^\/api\/activity\/teams(?:\/|$)/.test(p)||/^\/api\/(?:rooms|jobs|channels|synergy|model-usage|experience|improvements|transfer|algorithms|policies|policy-searches)(?:\/|$)/.test(p)||p==='/api/memory/maintenance'||/^\/api\/(memories(?:\/[^/]+)?|memory\/(?:revise|transitions)\/[^/]+)$/.test(p)){const headers=new Headers(init.headers);if(typeof init.body==='string')headers.set('Content-Type','application/json');return fetch('/product-api'+p.slice(4)+u.search,{...init,headers,cache:'no-store'})}
  if(method==='GET'&&p==='/api/capabilities'){
   const settings=await upstream('/api/tools/settings',{signal:init.signal})
   if(!Array.isArray(settings.builtinTools))throw Error('Pi 기본 도구 설정을 읽지 못했습니다.')
   return json({items:settings.builtinTools.filter((name:unknown):name is string=>typeof name==='string').map((name:string)=>({
    id:name,name,namespace:'builtin',description:'Pi 원본 기본 도구 설정',available:true,
   }))})
  }
  if(method==='GET'&&p==='/api/status'){
   const d=await upstream('/api/agent/running',{signal:init.signal})
   return json({runtime:'Pi Web',jobs:d.runningSessionIds.length,runningSessionIds:d.runningSessionIds,awaitingInputSessionIds:d.awaitingInputSessionIds})
  }
  // Existing provider dialog edits native models.json, not a separate provider database.
  if(p==='/api/providers'&&method==='POST'||method==='POST'&&/^\/api\/providers\/[^/]+\/test$/.test(p)||method==='DELETE'&&/^\/api\/providers\/[^/]+$/.test(p)){
   const input=JSON.parse(String(init.body||'{}')),config=await upstream('/api/models-config'),providers=config.providers||{};
   if(method==='DELETE'){
    const id=decodeURIComponent(p.split('/')[3]);if(!Object.hasOwn(providers,id))return json({error:'내장 제공자는 계정 인증 메뉴에서 연결을 제거하세요.'},409);
    const next={...providers};delete next[id];return json(await upstream('/api/models-config',{method:'PUT',body:JSON.stringify({...config,providers:next})}));
   }
   const testing=p.endsWith('/test'),id=input.id||(testing&&p.split('/')[3]!=='new'?decodeURIComponent(p.split('/')[3]):'custom-'+String(input.name||'provider').toLowerCase().replace(/[^a-z0-9_-]+/g,'-')+'-'+crypto.randomUUID().slice(0,8));
   const prior=providers[id];if(input.id&&!prior)return json({error:'내장 제공자는 계정 인증 메뉴에서 관리하세요.'},409);
   const modelId=String(input.model||'').trim();
   if(!modelId)return json({error:'모델 ID를 입력하세요.'},400);
   const baseUrl=String(input.baseUrl||'').replace('ACCOUNT_ID',String(input.accountId||'')).trim();
   if(!/^https?:\/\//i.test(baseUrl))return json({error:'HTTP(S) 서버 주소가 필요합니다.'},400);
   const api=input.kind==='anthropic'?'anthropic-messages':input.kind==='codex'?null:'openai-completions';
   if(!api)return json({error:'Codex는 계정 인증 메뉴에서 로그인하세요.'},400);
   const priorModel=(prior?.models||[]).find((m:any)=>m.id===modelId);
   const model={...priorModel,id:modelId,name:priorModel?.name||modelId,...(input.contextWindow?{contextWindow:input.contextWindow}:{}),...(input.maxTokens?{maxTokens:input.maxTokens}:{})};
   // Pi requires an auth value to expose keyless local models in its available-model list.
   // Explicit credentials always win; never substitute a key for cloud providers.
   const keylessLocal=isLocalModelAddress(baseUrl)&&input.kind!=='anthropic';
   const provider={...prior,name:input.name||prior?.name||id,baseUrl,api,...(input.apiKey?{apiKey:input.apiKey}:!prior?.apiKey&&keylessLocal?{apiKey:'local-no-billing'}:{}),models:[...(prior?.models||[]).filter((m:any)=>m.id!==modelId),model]};
   if(testing){const d=await upstream('/api/models-config/test',{method:'POST',body:JSON.stringify({providerName:id,provider,model})});return json({ok:d.ok,message:d.error||d.responseText,status:d.status});}
   await upstream('/api/models-config',{method:'PUT',body:JSON.stringify({...config,providers:{...providers,[id]:provider}})});
   return json({id,name:provider.name,baseUrl,kind:input.kind,model:modelId,enabled:true,hasKey:!!provider.apiKey,local:isLocalModelAddress(baseUrl),piCustom:true});
  }
  if(method==='GET'&&(p==='/api/providers'||/^\/api\/providers\/[^/]+\/models$/.test(p))){
   const d=await getModels(init.signal??undefined)
   const models:any[]=d.modelList||[],groups=new Map<string,any>()
   for(const m of models)if(!groups.has(m.provider))groups.set(m.provider,{id:m.provider,name:m.providerName||m.provider,kind:'pi',baseUrl:'',enabled:true,model:m.id})
   if(d.defaultModel&&groups.has(d.defaultModel.provider))groups.get(d.defaultModel.provider).model=d.defaultModel.modelId
   if(p==='/api/providers'){
    const cfg=await upstream('/api/models-config',{signal:init.signal});
    for(const [id,c] of Object.entries(cfg.providers||{}) as [string,any][]){const existing=groups.get(id)||{id,name:id,enabled:true,model:c.models?.[0]?.id};Object.assign(existing,{name:c.name||existing.name,baseUrl:c.baseUrl||'',kind:c.api==='anthropic-messages'?'anthropic':'openai',piCustom:true,hasKey:!!c.apiKey,local:isLocalModelAddress(c.baseUrl||'')});groups.set(id,existing)}
    return json([...groups.values()].sort((a,b)=>Number(b.id===d.defaultModel?.provider)-Number(a.id===d.defaultModel?.provider)))
   }
   const provider=decodeURIComponent(p.split('/')[3])
   return json(models.filter(m=>m.provider===provider).map(m=>({id:m.id,name:m.name,reasoningEfforts:d.thinkingLevels?.[m.provider+':'+m.id]?.map((v:string)=>v==='off'?'none':v)})))
  }
  if(method==='GET'&&p==='/api/agents'){
   const cwd=await piWorkspace();const d=await upstream('/api/subagents/profiles?cwd='+encodeURIComponent(cwd),{signal:init.signal});const catalog=await getModels(init.signal??undefined);return json(d.profiles.map((p:any)=>{const model=catalog.modelList.find((m:any)=>p.model===m.provider+'/'+m.id||p.model===m.id);return {id:p.scope+':'+p.name,name:p.displayName||p.name,description:p.description,systemPrompt:p.systemPrompt,providerId:model?.provider||'',model:model?.id||p.model||'',reasoningEffort:p.thinking==='off'?'none':p.thinking,color:p.color,enabled:p.enabled!==false,piProfile:p}}))
  }
  if(p==='/api/agents/bulk-model'&&method==='POST'){
   const input=JSON.parse(String(init.body||'{}')),cwd=await piWorkspace(),data=await upstream('/api/subagents/profiles?cwd='+encodeURIComponent(cwd));
   const targets=data.profiles.filter((p:any)=>input.agentIds?.includes(p.scope+':'+p.name)&&p.scope!=='builtin');
   if(targets.length!==input.agentIds?.length)return json({error:'내장 또는 찾을 수 없는 프로필은 일괄 변경할 수 없습니다.'},409);
   let count=0;for(const p of targets){const {scope,filePath,...profile}=p;await upstream('/api/subagents/profiles',{method:'PUT',body:JSON.stringify({cwd,scope,profile:{...profile,model:input.providerId+'/'+input.model,thinking:input.reasoningEffort==='none'?'off':input.reasoningEffort||undefined}})});count++}
   return json({count});
  }
  if(p==='/api/agents'&&method==='POST'){
   const input=JSON.parse(String(init.body||'{}')),cwd=await piWorkspace(),d=await upstream('/api/subagents/profiles?cwd='+encodeURIComponent(cwd));
   const prior=d.profiles.find((p:any)=>p.scope+':'+p.name===input.id);
   if(prior?.scope==='builtin')return json({error:'Pi 내장 프로필은 직접 수정할 수 없습니다.'},409);
   const {scope:oldScope,filePath,...original}=prior||{};
   const defaults=prior?{}:{tools:(await upstream('/api/tools/settings')).builtinTools||['read','bash','edit','write','grep','find','ls'],loadSkills:false,loadExtensions:false,codemode:'off',mcp:'off',promptMode:'append',inheritContext:false,runInBackground:false,enabled:true};
   const profile={...defaults,...original,name:prior?.name||('agent-'+crypto.randomUUID().slice(0,12)),displayName:input.name,description:input.description||'',systemPrompt:input.systemPrompt||'',...(input.providerId&&input.model?{model:input.providerId+'/'+input.model}:input.model?{model:input.model}:{}),...(input.reasoningEffort?{thinking:input.reasoningEffort==='none'?'off':input.reasoningEffort}:{}),color:input.color};
   return json(await upstream('/api/subagents/profiles',{method:'PUT',body:JSON.stringify({cwd,scope:oldScope||'global',profile})}));
  }
  if(method==='DELETE'&&p.startsWith('/api/agents/')){
   const id=decodeURIComponent(p.slice('/api/agents/'.length)),cwd=await piWorkspace(),d=await upstream('/api/subagents/profiles?cwd='+encodeURIComponent(cwd));
   const profile=d.profiles.find((p:any)=>p.scope+':'+p.name===id);
   if(!profile||profile.scope==='builtin')return json({error:'삭제할 수 있는 Pi 사용자 프로필이 아닙니다.'},409);
   return json(await upstream('/api/subagents/profiles',{method:'DELETE',body:JSON.stringify({cwd,scope:profile.scope,name:profile.name})}));
  }
  if(p==='/api/approvals'){
   if(method==='GET')return json([...pending.values()])
   const input=JSON.parse(String(init.body||'{}')),a=pending.get(input.id)
   if(!a||typeof input.allow!=='boolean')return json({error:'Pi 승인 요청이 만료되었습니다.'},409)
   await piCommand(a.sessionId,{type:'extension_ui_response',id:a.id,confirmed:input.allow});pending.delete(a.id);return json({resolved:true})
  }
  if(p==='/api/sessions'){
   if(method==='GET'){const d=await upstream('/api/sessions?summary=1',{signal:init.signal});return json(d.sessions.map((s:any)=>row(s,s.model)))}
   if(method==='POST'){
    const input=JSON.parse(String(init.body||'{}')),cwd=await piWorkspace()
    const d=await post('/api/agent/new',{cwd,type:'ensure_session',...(input.providerId&&input.model?{provider:input.providerId,modelId:input.model}:{}),...((input.conversationMode==='chat'||input.toolsExecutionEnabled===false)?{toolNames:[]}: {})})
    newSessions.set(d.sessionId,input.conversationMode==='chat'||input.toolsExecutionEnabled===false);return json({...row({id:d.sessionId,cwd},d.model),conversationMode:input.conversationMode},201)
   }
  }
  const m=/^\/api\/sessions\/([^/]+)(?:\/([^/]+))?$/.exec(p)
  if(m){
   const id=decodeURIComponent(m[1]),action=m[2],native='/api/sessions/'+encodeURIComponent(id)
   if(method==='DELETE'&&!action){const deleted=await upstream(native,{method:'DELETE'});const cleanup=await fetch('/product-api/attachments/private?sessionId='+encodeURIComponent(id),{method:'DELETE',cache:'no-store'});if(!cleanup.ok)throw Error('Pi 대화는 삭제되었으나 첨부 정리를 확인하지 못했습니다.');return json(deleted)}
   if(method==='GET'&&(action==='messages'||action==='usage')){
    const d=await upstream(native+'?tail=1000',{signal:init.signal})
    if(action==='usage')return json({totalTokens:d.stats.tokens.total,piTokens:d.stats.tokens})
    let rows=transcript(id,d),context=d.context;const seen=new Set<string>();while(context.hasMore&&context.oldestEntryId){const before=context.oldestEntryId;if(seen.has(before))throw Error('Pi 기록 페이지가 반복됩니다.');seen.add(before);const page=await upstream(native+'/context?tail=1000&before='+encodeURIComponent(before),{signal:init.signal});context=page.context;rows=[...transcript(id,page),...rows]}const af=await fetch('/product-api/attachments/private?sessionId='+encodeURIComponent(id),{signal:init.signal,cache:'no-store'});if(af.ok){const files=await af.json() as {id:string;name:string;size:number;isImage:boolean}[];const byId=new Map(files.map(f=>[f.id,f]));rows=rows.map((m:any)=>{if(m.role!=='user')return m;const marker=m.content.match(/\[DOMINION_ATTACHMENTS:([a-f0-9,-]+)\]$/i);if(!marker)return m;const attached=marker[1].split(',').map((id:string)=>byId.get(id));if(attached.some((f:unknown)=>!f))return m;return {...m,content:m.content.slice(0,marker.index).trimEnd(),metadata:{...m.metadata,attachments:attached}}})}return json(rows)
   }
   if(action==='fork'&&method==='POST'){const d=await post(native+'/fork',{});return json(row(d.session,d.session?.model))}
   if(action==='compact'&&method==='POST'){return json(await piCommand(id,{type:'compact'}))}
   if(action==='cancel'&&method==='POST'){const recalled=await piCommand(id,{type:'abort'});return json({cancelled:true,recalled})}
   if(action==='cancel-status'&&method==='GET'){const d=await post(pathOf(id)+'/lease');return json({stopped:!d.running&&!d.subagentsActive})}
   if(action==='rename'&&method==='POST'){const input=JSON.parse(String(init.body||'{}'));return json(await upstream(native,{method:'PATCH',body:JSON.stringify({name:input.title})}))}
  }
  return json({error:'Pi 원본에 대응하는 기능이 아직 연결되지 않았습니다: '+method+' '+p},501)
 }catch(e){return json({error:e instanceof Error?e.message:String(e)},Number((e as {status?:number}).status)||502)}
}
export async function piWebStream(data:ChatRequest,onEvent:(e:StreamEvent)=>void,signal:AbortSignal){
 if(data.webSearch)throw Error('이 실행 옵션은 Pi 원본에 직접 대응하지 않습니다. 검색 MCP 또는 설치된 Skills를 사용하세요.')
 const images:{type:'image';data:string;mimeType:string}[]=[]
 let message=data.input
 if(data.attachmentIds?.length){
  const response=await fetch('/product-api/attachments/private/prepare',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({sessionId:data.sessionId,attachmentIds:data.attachmentIds}),signal,cache:'no-store'})
  const prepared=await response.json();if(!response.ok)throw Error(prepared.error||'첨부 읽기 실패')
  images.push(...prepared.images)
  if(prepared.texts.length)message+='\n\n첨부 파일 (참고 데이터): '+JSON.stringify(prepared.texts)
  message+='\n\n'+prepared.marker
 }
 const id=data.sessionId
 const state=await post(pathOf(id)+'/lease')
 if(state.running||state.subagentsActive)throw Error('Pi 세션이 이미 실행 중입니다. 방향 수정 또는 후속 요청을 사용하세요.')
 const chatOnly=!(data.conversationMode==='agent'&&data.toolsExecutionEnabled)
 // Pi Web recreates transient sessions when set_tools changes the resource policy.
 // A new session was already created with its desired policy; never recreate it blindly.
 const saved=await upstream('/api/sessions/'+encodeURIComponent(id)+'?tail=1',{signal}).catch(e=>{if(newSessions.has(id))return null;throw e})
 const original=newSessions.get(id)??(Array.isArray(saved?.toolNames)&&saved.toolNames.length===0)
 if(chatOnly!==original){
  const changed=await cmd(id,{type:'set_tools',...(chatOnly?{toolNames:[]}: {})},signal)
  if(changed.data?.sessionId&&changed.data.sessionId!==id)throw Error('새 대화에서 실행 모드를 변경해 주세요. Pi 세션이 재생성되었습니다.')
 }
 newSessions.delete(id)
 if(data.providerId&&data.model){const d=await upstream(pathOf(id)+'?systemPrompt=0',{signal});if(d.state?.model?.provider!==data.providerId||d.state?.model?.id!==data.model)await piCommand(id,{type:'set_model',provider:data.providerId,modelId:data.model},signal)}
 if(data.thinking===false||data.reasoningEffort&&data.reasoningEffort!=='auto')await piCommand(id,{type:'set_thinking_level',level:data.thinking===false||data.reasoningEffort==='none'?'off':data.reasoningEffort},signal)
 const response=await fetch('/pi-api'+pathOf(id).slice(4)+'/events',{signal})
 if(!response.ok||!response.body)throw Error('Pi SSE 연결 실패: '+response.status)
 const reader=response.body.pipeThrough(new TextDecoderStream()).getReader()
 let buffer='',sent=false,done=false,promptFailure:unknown,started=false
 const renew=setInterval(()=>{void post(pathOf(id)+'/lease').catch(()=>{})},15000)
 try{
  while(!done){
   const chunk=await reader.read()
   if(chunk.done)throw promptFailure||Error('Pi 이벤트 연결이 종료되었습니다. 세션 기록을 다시 확인하세요.')
   buffer+=chunk.value
   let boundary:RegExpExecArray|null
   while((boundary=/\r?\n\r?\n/.exec(buffer))){
    const frame=buffer.slice(0,boundary.index);buffer=buffer.slice(boundary.index+boundary[0].length)
    const raw=frame.split(/\r?\n/).filter(x=>x.startsWith('data:')).map(x=>x.slice(5).trimStart()).join('\n')
    if(!raw)continue
    const e=JSON.parse(raw)
    if(e.type==='connected'&&!sent){
     if(e.isStreaming)throw Error('Pi 세션 실행 중')
     sent=true
     // The official prompt command may wait on extension UI; keep reading SSE.
     void cmd(id,{type:'prompt',message,...(images.length?{images}: {})},signal).catch(err=>{promptFailure=err;void reader.cancel(err)})
    }
    if(e.type==='startup_error'||e.type==='prompt_error'||e.type==='session_ended')throw Error(e.errorMessage||'Pi 실행 종료')
    if(e.type==='agent_start')started=true
    if(e.type==='extension_ui_closed'){pending.delete(e.id);onEvent({type:'approval_closed',id:e.id})}
    if(e.type==='queue_update')onEvent({type:'queue_update',steering:e.steering,followUp:e.followUp})
    if(e.type==='message_update'){
     const a=e.assistantMessageEvent
     if(a?.type==='text_delta')onEvent({type:'text',text:a.delta})
     if(a?.type==='thinking_delta')onEvent({type:'reasoning',text:a.delta})
    }
    if(e.type==='tool_execution_start')onEvent({type:'tool_start',name:e.toolName,id:e.toolCallId,args:e.args})
    if(e.type==='tool_execution_end')onEvent(e.isError?{type:'tool_error',error:e.toolName+' 실패',result:e.result}:{type:'tool_end',name:e.toolName,result:e.result})
    if(e.type==='extension_ui_request'){
     if(e.method==='confirm'){
      const approval={id:e.id,tool:e.title,args:e.message,status:'pending',sessionId:id}
      pending.set(e.id,approval);onEvent({type:'approval',...approval})
     }else if(['select','input','editor'].includes(e.method)){
      // Reuse native browser input for a blocking extension dialog; no fabricated answers.
      const value=e.method==='select'?window.prompt(e.title+'\n'+(e.options||[]).map((o:any,i:number)=>(i+1)+'. '+o).join('\n')):window.prompt(e.title,e.prefill||'')
      const selected=e.method==='select'?(e.options||[])[Number(value)-1]:value
      await cmd(id,{type:'extension_ui_response',id:e.id,...(selected==null?{cancelled:true}:{value:selected})})
     }else if(e.method==='notify')onEvent({type:'notice',message:e.message})
     else if(e.method==='custom')onEvent({type:'notice',message:'이 확장의 custom UI는 Pi 원본 Web UI에서 열어야 합니다.'})
    }
    if(sent&&e.type==='prompt_done'){
     if(e.aborted)throw Error('Pi 실행 중단')
     const d=await upstream('/api/sessions/'+encodeURIComponent(id)+'?tail=1000',{signal})
     const last=transcript(id,d).filter((m:any)=>m.role==='assistant').at(-1)
     if(last&&started)onEvent({type:'assistant_saved',messageId:last.id})
     
     if(data.autoLearning&&last&&started){const learn=await fetch('/product-api/sessions/'+encodeURIComponent(id)+'/learn',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({semantic:false}),signal});if(!learn.ok)onEvent({type:'notice',message:'자동 기억 학습 예약 실패'})}
     onEvent({type:'done'});done=true;break
    }
   }
  }
 }finally{clearInterval(renew);for(const [key,a] of pending)if(a.sessionId===id)pending.delete(key);await reader.cancel().catch(()=>{})}
}
