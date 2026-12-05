// Presentation transport only. The vendored PI-Desktop main process owns
// every model, session, permission, tool, worker, queue and persistence operation.
type Desktop = {
 invoke:(channel:string,...args:any[])=>Promise<any>;
 on:(channel:string,fn:(payload:any)=>void)=>()=>void;
 channels:{invoke:Record<string,string>;event:Record<string,string>};
};
const desktop=()=>(window as Window & {piDesktop?:Desktop}).piDesktop;
export const isPiDesktop=()=>Boolean(desktop()?.invoke);
export async function piInvoke<T=any>(key:string,...args:any[]):Promise<T>{
 const d=desktop(),channel=d?.channels.invoke[key];
 if(!d||!channel)throw Error('PI-Desktop API 미지원: '+key);
 const result=await d.invoke(channel,...args);
 if(!result?.ok)throw Error(result?.error?.message||'PI-Desktop 요청 실패: '+key);
 return result.data as T;
}
export function onNative(key:string,fn:(v:any)=>void){
 const d=desktop(),channel=d?.channels.event[key];
 return d&&channel?d.on(channel,fn):()=>{};
}
export function nativeEventSource():{onmessage:((e:{data:string})=>void)|null;close:()=>void}{
 const source:{onmessage:((e:{data:string})=>void)|null;close:()=>void}={onmessage:null,close:()=>{}};
 const send=(v:any)=>source.onmessage?.({data:JSON.stringify(v)});
 const off=[
 onNative('sessionsChanged',()=>send({type:'record',kind:'session'})),
 onNative('pluginChanged',()=>send({type:'event_gap',resyncRequired:true})),
 onNative('settingsChanged',()=>send({type:'event_gap',resyncRequired:true})),
 onNative('hostStatus',()=>send({type:'event_gap',resyncRequired:true})),
 onNative('agentMessage',envelope=>{
  const e=envelope?.event,id=envelope?.sessionId;
  if(!e||!id)return;
  if(['message_end','user_message_persisted','agent_end','error'].includes(e.type))
   send({type:'record',kind:'message',sessionId:id});
  if(['agent_start','agent_end','error','status'].includes(e.type))send({type:'job_event',sessionId:id});
  if(['tool_permission_request','agent_end','error','tool_end'].includes(e.type))send({type:'approval'});
 })
 ];
 source.close=()=>off.forEach(fn=>fn());
 return source;
}
const selectedWorkspaceKey='dominion.piDesktop.workspace';
const isolatedKey='dominion.piDesktop.isolated';
export function setDesktopWorkspace(path:string){localStorage.setItem(selectedWorkspaceKey,path)}
export function isolatedDraft(){return localStorage.getItem(isolatedKey)==='1'}
export function setIsolatedDraft(value:boolean){localStorage.setItem(isolatedKey,value?'1':'0')}
export const draftMode=()=>localStorage.getItem('dominion.piDesktop.mode')||'agent';
export const setDraftMode=(mode:string)=>localStorage.setItem('dominion.piDesktop.mode',mode);
const importedAttachments=new Map<string,{sessionId:string;attachment:any}>();

export function selectedWorkspace(){return localStorage.getItem(selectedWorkspaceKey)||''}
export async function chooseWorkspace(){
 const result=await piInvoke('projectPickFolders');
 const path=result?.folders?.[0];
 if(!path)return selectedWorkspace();
 setDesktopWorkspace(path);
 return path;
}
const bootId=crypto.randomUUID();let seq=0;
export async function setActiveDesktopSession(id:string|null){
 if(!isPiDesktop())return;
 const requestSeq=++seq;
 const session=id&&!id.startsWith('remote:')?(await piInvoke('sessionGet',{id,messageLimit:1})).session:null;
 if(requestSeq!==seq)return;
 await piInvoke('pluginSessionActive',{sessionId:session?id:null,projectPath:session?.projectPath||null,seq:requestSeq,bootId});
}
const rows=async()=>(await piInvoke('sessionList')).sessions as any[];
const providers=async()=>(await piInvoke('providersList')).providers as any[];
const sessionRow=(s:any)=>({id:s.id,title:s.title,agentId:'pi',providerId:s.providerId,model:s.modelId,conversationMode:'agent',nativeMode:s.mode,worktree:s.worktree,source:s.source,createdAt:s.createdAt,updatedAt:s.updatedAt,projectPath:s.projectPath});
const providerRow=(p:any)=>({id:p.id,name:p.name,kind:p.hasOauth?'codex':['anthropic_messages','anthropic-messages'].includes(p.apiStyle)?'anthropic':'openai',baseUrl:p.baseUrl||'',local:/^https?:\/\/(localhost|127\.0\.0\.1|\[::1\])(?::|\/|$)/i.test(p.baseUrl||''),enabled:p.enabled,hasKey:p.hasSecret,model:p.defaultModelId||p.models?.[0]?.id});
const messageRow=(id:string,m:any)=>({id:m.id,session_id:id,role:m.role,content:m.content||'',reasoning:m.thinking,agent_id:m.role==='assistant'?'pi':undefined,created_at:m.createdAt,metadata:{...(m.toolName?{nativeTool:{name:m.toolName,status:m.toolStatus,args:m.toolArgs,result:m.toolResult,duration:m.toolDurationMs}}:{}),...(m.attachments?.length?{nativeAttachments:m.attachments.map((a:any)=>({name:a.name,kind:a.kind}))}:{}),...(m.usage?{usage:{promptTokens:m.usage.inputTokens,cachedPromptTokens:m.usage.cacheReadTokens,completionTokens:m.usage.outputTokens,totalTokens:m.usage.totalTokens}}:{}),...(m.parentToolCallId?{parentToolCallId:m.parentToolCallId,agentName:m.agentName}:{}),...(m.sessionMessage?{sessionMessage:m.sessionMessage}:{})}});
const json=(v:any,status=200)=>new Response(JSON.stringify(v),{status,headers:{'Content-Type':'application/json'}});
const unsupported=(route:string)=>json({error:'PI-Desktop 연결 미지원: '+route},501);
async function readSession(id:string){
 const result=await piInvoke('sessionGet',{id,messageLimit:1000});
 if(!result.session)throw Error('세션을 찾을 수 없습니다.');
 return result.session;
}
async function activeApprovals(){
 const ss=await piInvoke('sessionList');
 const running=ss.runningSessionIds||[];
 const results=await Promise.all(running.map(async(id:string)=>{
  const p=await piInvoke('pendingInteractive',{sessionId:id});
  return (p.permissions||[]).map((q:any)=>({id:q.requestId,tool:q.toolName,args:q.argsPreview,status:'pending',sessionId:id}));
 }));
 return results.flat();
}
function providerInput(p:any,existing?:any){
 if(p.kind==='codex')throw Error('구독 OAuth는 원본 PI-Desktop 설정에서 연결하세요.');
 if(p.reflection||p.requestsPerMinute)throw Error('자동 학습 및 자체 분당 제한은 원본 호스트에 연결되지 않았습니다.');
 const baseUrl=String(p.baseUrl||'').trim(),model=String(p.model||'').trim();
 if(!baseUrl||!model)throw Error('서버 URL과 기본 모델 ID가 필요합니다.');
 const url=new URL(baseUrl);
 if(!['http:','https:'].includes(url.protocol)||url.username||url.password)throw Error('HTTP(S) API 주소만 허용됩니다.');
 const local=Boolean(p.local),key=typeof p.apiKey==='string'&&p.apiKey.trim()?p.apiKey.trim():undefined;
 const apiStyle=p.kind==='anthropic'?'anthropic_messages':'chat_completions';
 // Use the upstream provider's legacy defaultModelId conversion and limits
 // rather than inventing token budgets or a parallel provider database.
 return {name:String(p.name||model),vendorKey:'custom',type:'openai_compatible',protocol:'openai_compatible',apiStyle,baseUrl,authKind:key||existing?.hasSecret?'api_key_and_base_url':local?'none':'api_key_and_base_url',defaultModelId:model,...(key?{secretValue:key}:{})};
}
type NativePermission='ask'|'accept-edits'|'auto';
const draftPermissionKey='dominion.piDesktop.draftPermission';
function draftPermission():NativePermission{
 const mode=localStorage.getItem(draftPermissionKey);
 return mode==='accept-edits'||mode==='auto'?mode:'ask';
}
export async function getNativePermission(id?:string):Promise<NativePermission>{
 if(!id)return draftPermission();
 const session=await readSession(id);
 if(session.permissionMode==='inherit'){
  const settings=await piInvoke('settingsGet');return settings.defaultPermissionMode||'ask';
 }
 return session.permissionMode||'ask';
}
export async function setNativePermission(id:string|undefined,mode:NativePermission){
 if(!['ask','accept-edits','auto'].includes(mode))throw Error('잘못된 권한 모드');
 if(!id){localStorage.setItem(draftPermissionKey,mode);return;}
 const session=await readSession(id);
 await piInvoke('sessionConfigure',id,{mode:session.mode,permissionMode:mode});
}
export async function nativeFetch(url:string,init:RequestInit={}):Promise<Response>{
 const u=new URL(url,window.location.href),path=u.pathname,method=init.method||'GET';
 try{
 const body=typeof init.body==='string'?JSON.parse(init.body):{};
  if(init.signal?.aborted)throw new DOMException('Aborted','AbortError');
  if(path==='/api/health'&&method==='GET'){
   const h=await piInvoke('appHealth');if(!h.ok)throw Error('PI-Desktop 호스트 준비 중');
   return json({...h,branch:'branch3',commit:'PI-Desktop 0.25.0-beta.2',runtime:'pi-desktop'});
  }
  if(path==='/api/status'&&method==='GET'){
   const s=await piInvoke('sessionList');return json({jobs:(s.runningSessionIds||[]).length});
  }
  if(path==='/api/providers'&&method==='GET')return json((await providers()).map(providerRow));
  if(path==='/api/providers'&&method==='POST'){
   const existing=body.id?(await providers()).find(p=>p.id===body.id):undefined;
   if(body.id&&!existing)throw Error('존재하지 않는 공급자입니다.');
   const input=providerInput(body,existing);
   const result=await piInvoke(existing?'providersUpdate':'providersCreate',existing?{id:existing.id,...input,enabled:body.enabled!==false}:input);
   if(!result.provider)throw Error('공급자 저장 실패');
   return json(providerRow(result.provider));
  }
  const provider=/^\/api\/providers\/([^/]+)(?:\/(models|test))?$/.exec(path);
  if(provider){
   const id=decodeURIComponent(provider[1]),action=provider[2];
   if(!action&&method==='DELETE'){await piInvoke('providersDelete',id);return json({deleted:true});}
   if(action==='models'&&method==='GET'){
    const p=(await providers()).find(p=>p.id===id);if(!p)throw Error('공급자를 찾을 수 없습니다.');
    // Only configured bindings are selectable. Endpoint discovery alone does
    // not mean the model has been registered in the native host.
    return json((p.models||[]).map((m:any)=>({id:m.id,name:m.alias||m.id,reasoningEfforts:m.thinkingLevels?.map((x:string)=>x==='off'?'none':x),defaultReasoningEffort:m.defaultThinkingLevel})));
   }
   if(action==='test'&&method==='POST'){
    if(id!=='new'&&!body.apiKey){
     const p=(await providers()).find(p=>p.id===id);
     if(p&&p.baseUrl===body.baseUrl)return json(await piInvoke('providersTest',id));
    }
    const result=await piInvoke('providersListModels',{baseUrl:body.baseUrl,apiKey:body.apiKey,apiStyle:body.kind==='anthropic'?'anthropic_messages':'chat_completions',source:'refresh'});
    return json({ok:result.source==='remote'&&result.models?.length>0,message:result.source==='remote'?'API 모델 목록 확인':result.error||'실시간 목록 확인 실패: '+result.source});
   }
  }
  if(path==='/api/agents'&&method==='GET'){
   const list=await providers();
   const settings=await piInvoke('settingsGet');
   const p=list.find(p=>p.id===settings.defaultProviderId&&p.enabled)||list.find(p=>p.enabled&&(p.models?.length||p.defaultModelId));
   return json([{id:'pi',name:'PI-Desktop',description:'공식 Agent / Task / SessionTask',systemPrompt:'',providerId:p?.id||'',model:(p?.id===settings.defaultProviderId?settings.defaultModelId:undefined)||p?.defaultModelId||p?.models?.[0]?.id||''}]);
  }
  if(path==='/api/sessions'&&method==='GET')return json((await rows()).map(sessionRow));
  if(path==='/api/sessions'&&method==='POST'){
   if(body.conversationMode!=='agent')throw Error('현재 PI-Desktop 연동은 에이전트 실행 모드만 지원합니다.');
   const result=await piInvoke('sessionCreate',{title:body.title,mode:draftMode(),permissionMode:draftPermission(),...(isolatedDraft()?{isolated:true}:{}),...(selectedWorkspace()?{projectPath:selectedWorkspace()}:{}),...(body.providerId?{providerId:body.providerId}:{}),...(body.model?{modelId:body.model}:{})});
   if(!result.session)throw Error('세션 생성 실패');return json(sessionRow(result.session),201);
  }
  const session=/^\/api\/sessions\/([^/]+)(?:\/(messages|usage|cancel|cancel-status|rename|fork|compact|collaboration|clear))?$/.exec(path);
  if(session){
   const id=decodeURIComponent(session[1]),action=session[2];
   if(!action&&method==='DELETE'){await piInvoke('sessionDelete',id);return json({deleted:true});}
   if(action==='messages'&&method==='GET')return json((await readSession(id)).messages.filter((m:any)=>!m.modelSystem).map((m:any)=>messageRow(id,m)));
   if(action==='usage'&&method==='GET'){
    const ss=await readSession(id);
    // Do not report a partial history page as total session usage.
    if(ss.hasMoreBefore||ss.hasMoreAfter)return unsupported(path);
    const usage=ss.messages.filter((m:any)=>m.usage&&!m.parentToolCallId).reduce((sum:number,m:any)=>sum+(m.usage.totalTokens||0),0);
    return json({totalTokens:usage});
   }
   if(action==='cancel'&&method==='POST'){const result=await piInvoke('agentAbort',{sessionId:id});return json({cancelled:result?.aborted!==false});}
   if(action==='cancel-status'&&method==='GET')return json({stopped:!(await piInvoke('agentGetStatus',id)).status.isRunning});
   if(action==='rename'&&method==='POST')return json(await piInvoke('sessionRename',id,body.title));
   if(action==='fork'&&method==='POST'){const result=await piInvoke('sessionFork',{sessionId:id});return json(sessionRow(result.session));}
   if(action==='collaboration'&&method==='GET')return json(await piInvoke('sessionCollaboration',{sessionId:id}));
   if(action==='compact'&&method==='POST')return json(await piInvoke('agentCompact',{sessionId:id}));
   if(action==='clear'&&method==='POST'){
    if((await piInvoke('agentGetStatus',id)).status.isRunning)throw Error('실행 중인 세션은 지울 수 없습니다.');
    await piInvoke('sessionReplaceMessages',{sessionId:id,messages:[]});return json({cleared:true});
   }
  }
  if(path==='/api/attachments'&&method==='POST'){
   if(typeof body.sessionId!=='string'||typeof body.data!=='string'||body.data.length>35000000)throw Error('첨부 데이터 형식 또는 크기 오류');
   if(body.sessionId.startsWith('remote:'))throw Error('원격 파일 첨부는 지원되지 않습니다.');
   const bytes=Uint8Array.from(atob(body.data),c=>c.charCodeAt(0));
   const result=await piInvoke('composerPasteFiles',{sessionId:body.sessionId,files:[{name:body.name,mimeType:body.mimeType,data:bytes.buffer}]});
   const file=result.files?.[0];if(!file?.path)throw Error('원본 호스트의 첨부 저장 실패');
   const id=crypto.randomUUID();
   importedAttachments.set(id,{sessionId:body.sessionId,attachment:file});
   return json({id});
  }
  if(path==='/api/approvals'&&method==='GET')return json(await activeApprovals());
  if(path==='/api/approvals'&&method==='POST'){
   if(typeof body.allow!=='boolean')throw Error('승인 여부가 필요합니다.');
   await piInvoke('toolResolvePermission',{requestId:body.id,decision:body.allow?'allow-once':'deny'});
   return json({resolved:true});
  }
  if(path==='/api/pi/collaborations'&&method==='GET')return json(await piInvoke('sessionCollaborationList'));
  return unsupported(method+' '+path);
 }catch(e){if(init.signal?.aborted)throw e;return json({error:e instanceof Error?e.message:String(e)},400);}
}
export async function nativeStream(data:any,onEvent:(e:any)=>void,signal:AbortSignal){
 if(data.conversationMode!=='agent'||!data.toolsExecutionEnabled)throw Error('에이전트 실행 및 도구 사용을 선택하세요.');
 if(data.webSearch||data.autoLearning)throw Error('별도 검색 토글·자동 학습은 이 연결에서 지원하지 않습니다. 원본 스킬/MCP 및 모델 검색 설정을 사용하세요.');
 if(signal.aborted)throw new DOMException('Aborted','AbortError');
 const id=data.sessionId,ss=await readSession(id);
 const remote=ss.source==='remote'||id.startsWith('remote:');
 if(ss.source==='pi-native')throw Error('기존 native Pi 세션은 원본 PI-Desktop에서 열어 주세요.');
 if(remote&&data.attachmentIds?.length)throw Error('원격 첨부는 원본 PI-Desktop의 원격 기능 범위에서만 지원합니다.');
 const providerId=data.providerId||ss.providerId,modelId=data.model||ss.modelId;
 if(!remote&&(!providerId||!modelId))throw Error('모델 공급자와 모델을 선택하세요.');
 const reasoning=data.reasoningEffort==='none'?'off':data.reasoningEffort;
 const config={mode:ss.mode||'agent',providerId,modelId,...(reasoning&&reasoning!=='auto'?{thinkingLevel:reasoning}:data.thinking===false?{thinkingLevel:'off'}:{})};
 const status=await piInvoke('agentGetStatus',id);
 if(status.status.isRunning)throw Error('실행 중입니다. 작업 큐 또는 추가 지시를 사용하세요.');
 if(!remote)await piInvoke('sessionConfigure',id,config);
 const attachments=(data.attachmentIds||[]).map((key:string)=>{const entry=importedAttachments.get(key);if(!entry||entry.sessionId!==id)throw Error('이 세션에서 등록한 첨부가 아닙니다.');return entry.attachment;});
 if(signal.aborted)throw new DOMException('Aborted','AbortError');
 // Listen before admission: a fast model can emit before the prompt receipt.
 // The official host owns the turn, not the lifetime of this UI subscriber.
 await new Promise<void>((resolve,reject)=>{
  let settled=false,turnId:string|undefined;const pending:any[]=[];
  const finish=(error?:Error)=>{if(settled)return;settled=true;off();signal.removeEventListener('abort',abort);error?reject(error):resolve()};
  const abort=()=>finish(new DOMException('Aborted','AbortError'));
  const consume=(envelope:any)=>{
   if(settled||envelope?.sessionId!==id||envelope?.parentToolCallId||envelope?.turnId!==turnId)return;
   const e=envelope.event;
   if(!e)return;
   if(e.type==='message_update'&&e.message?.role==='assistant'){
    if(e.deltaText)onEvent({type:'text',text:e.deltaText});
    if(e.deltaThinking)onEvent({type:'reasoning',text:e.deltaThinking});
   }
   if(e.type==='tool_start')onEvent({type:'tool_start',name:e.toolName});
   if(e.type==='tool_end')onEvent(e.isError?{type:'tool_error',error:'도구 실행 실패'}:{type:'tool_end',name:e.toolCallId});
   if(e.type==='tool_permission_request')onEvent({type:'approval',id:e.request.requestId,tool:e.request.toolName,args:e.request.argsPreview});
   if(e.type==='message_end'&&e.message?.role==='assistant')onEvent({type:'assistant_saved',messageId:e.message.id});
   if(e.type==='error')finish(new Error(e.error?.message||'PI-Desktop 실행 오류'));
   if(e.type==='agent_end'){onEvent({type:'done'});finish();}
  };
  const off=onNative('agentMessage',envelope=>{
   if(envelope?.sessionId!==id||settled)return;
   if(!turnId){if(pending.length<10000)pending.push(envelope);else finish(new Error('초기 이벤트 한도 초과'));return;}
   try{consume(envelope)}catch(e){finish(e instanceof Error?e:new Error(String(e)))}
  });
  signal.addEventListener('abort',abort,{once:true});
  if(signal.aborted){abort();return;}
  piInvoke('agentPrompt',{sessionId:id,content:data.input,viewingSessionId:id,...(attachments.length?{attachments}:{}),...((data.startGoal||ss.mode==='goal')?{startGoal:true}:{})}).then(receipt=>{
   if(!receipt.accepted||!receipt.turnId)throw Error('PI-Desktop 실행 요청이 거부되었습니다.');
   turnId=receipt.turnId;
   // UI receipt map is not durable storage; Host owns materialized files.
   // Keep receipt until a successful turn so the original composer can retry.

   for(const envelope of pending)consume(envelope);
  }).catch(e=>finish(e instanceof Error?e:new Error(String(e))));
 });
}
