import {piWebEnabled,piApi,piCommand,piWorkspace,setPiWorkspace} from '../pi-web'
import {ConversationSettings} from '../components/ConversationSettings'
import {ExecutionPermissions} from '../components/ExecutionPermissions'
import {TeamRunStrip} from '../components/TeamActivity'
import {ConversationSidebarHeader} from '../components/chat/ConversationSidebarHeader'
import {ChatHistory} from '../components/chat/ChatHistory'
import {ConversationMessage} from '../components/chat/ConversationMessage'
import {ConversationInput,DraftAttachments,ConversationUsage} from '../components/chat/ConversationParts'
import {useConversationCatalog} from '../components/chat/ConversationCatalog'
import {Button,TextInput,TextArea,SelectInput} from '../components/Primitives'
import {FormEvent,useEffect,useMemo,useRef,useState,type ClipboardEvent,type DragEvent,type KeyboardEvent} from 'react'
import {ArrowRight,ArrowUp,BrainCircuit,Check,ChevronRight,CircleHelp,Clock3,Code2,Command,Compass,Copy,CornerDownLeft,Menu,Settings,List,LoaderCircle,MessageCircle,Hash,PanelLeftClose,MoreHorizontal,Globe2,Paperclip,Plus,ShieldAlert,ShieldCheck,Sparkles,Square,TerminalSquare,X} from 'lucide-react'
import {Agent,Approval,ChatMessage,ChatSession,Provider,get,post,del,resolveApproval,streamChat,koreanReasoningEnabled} from '../api'
import {Action,Empty,Notice,StateTag,refresh,useRemote} from '../components/UI'
import {SlashMenu,slashCandidates,slashCommandLabel,slashCommands,type SlashChoice} from '../components/SlashMenu'
import {ConversationTargetPicker} from '../components/chat/ConversationTargetPicker'
import {ConversationRail} from '../components/chat/ConversationRail'
import {ReasoningSelect,reasoningOptions} from '../components/ReasoningSelect'
import {useProviderModels} from '../hooks/useProviderModels'
import {useTranscriptScroll} from '../hooks/useTranscriptScroll'
import {useJob,jobFinished,type JobState} from '../hooks/useJob'
import {t,useLocale,type LocaleKey} from '../i18n'
import {translateError} from '../i18n/errors'
import {localRuntimeSetupHref} from '../utils/modelHubRoute'

type SessionUsageBreakdown={byPurpose?:{purpose:string;calls:number;promptTokens:number;completionTokens:number;totalTokens:number;observedCachedTokens:number;cacheObservedCalls:number;estimatedCalls:number;tokensSinceClear:number}[];recentPromptProfiles?:{profile?:{totalEstimatedTokens?:number;components?:Record<string,number>}}[];latestSourceCharacterCounts?:{fixedSystemPrompt?:number;ownerInstructions?:number;agentPersona?:number;systemOverride?:number;retrievedMemoryAndExperience?:number;selectedHistory?:number};hasClearMarker?:boolean}
type LearningResult={memories:number;skill:boolean}
type LearningJob=JobState & {result?:LearningResult}
type ModelOverride={scope?:string;providerId:string;model:string}
type InstalledModel={id:string;repo:string;label:string;format:string;bytes:number;source?:string}
type Runtime={status:string;id?:string;name?:string;model?:string;provider?:string;error?:string;log?:string}
type ManagedLocalState={engine:string|null;library:{id:string;name:string;path:string;size:number;source:string;repo?:string}[];runtime:Runtime;jobs:{id:string;status:string;message:string}[]}
async function localRequest<T>(route='',body?:unknown,signal?:AbortSignal):Promise<T>{const r=await fetch('/product-api/local-models'+route,{cache:'no-store',signal,...(body===undefined?{}:{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(body)})});const data=await r.json();if(!r.ok)throw Error(data.error||'HTTP '+r.status);return data as T}
const localRuntime=(runtime:Runtime):Runtime=>({...runtime,status:runtime.status==='running'?'ready':runtime.status==='starting'?'loading':runtime.status})
type PendingFile=File
type UploadedFile={id:string;sessionId:string}
const maxFileBytes=8*1024*1024,maxTotalBytes=24*1024*1024,maxFileCount=8
async function fileToBase64(file:File):Promise<string>{
 const data=new Uint8Array(await file.arrayBuffer())
 let binary=''
 for(let at=0;at<data.length;at+=32768)binary+=String.fromCharCode(...data.subarray(at,at+32768))
 return btoa(binary)
}
function supportedChatFile(file:File):boolean{
 return /^(?:image\/(?:png|jpeg|gif|webp)|text\/|application\/(?:json|xml|pdf))/.test(file.type)||
  /\.(?:pdf|txt|md|csv|ts|tsx|js|mjs|json|py|rs|yaml|yml|xml|html|css|log|sql)$/i.test(file.name)
}
const chatDraftPrefix='dominion.chat.draft.v1:'
type ChatExecutionMode='chat'|'agent'
const chatModePrefix='dominion.chat.execution-mode.v1:'
const chatWebPrefix='dominion.chat.web-search.v1:'
function readChatWeb(scope:string):boolean{
 try{return sessionStorage.getItem(chatWebPrefix+scope)==='1'}
 catch{return false}
}
function storeChatWeb(scope:string,enabled:boolean){
 try{sessionStorage.setItem(chatWebPrefix+scope,enabled?'1':'0')}
 catch{/* Storage may be blocked by the browser. */}
}
function readChatMode(scope:string,fallback:ChatExecutionMode='chat'):ChatExecutionMode{
 try{
  const saved=sessionStorage.getItem(chatModePrefix+scope)
  return saved==='agent'||saved==='chat'?saved:fallback
 }catch{return fallback}
}
function storeChatMode(scope:string,mode:ChatExecutionMode){
 try{sessionStorage.setItem(chatModePrefix+scope,mode)}
 catch{/* Session storage can be unavailable in private mode. */}
}
function readChatDraft(scope:string):string{
 try{
  const text=sessionStorage.getItem(chatDraftPrefix+scope)
  return text&&text.length<=64000?text:''
 }catch{return ''}
}
function storeChatDraft(scope:string,text:string){
 try{
  if(text)sessionStorage.setItem(chatDraftPrefix+scope,text)
  else sessionStorage.removeItem(chatDraftPrefix+scope)
 }catch{/* Private mode or quota may reject browser storage. */}
}
export function ChatPage({sessionId,initialAgent,initialProvider,initialModel,onSession,openModels,openSettings,switchMode,sidebarOpen:showHistory,setSidebarOpen:setShowHistory,active=true}:{sidebarOpen:boolean;setSidebarOpen:(value:boolean|((previous:boolean)=>boolean))=>void;sessionId?:string;initialAgent?:string;initialProvider?:string;initialModel?:string;onSession:(x:string|undefined)=>void;openModels:()=>void;openSettings:()=>void;switchMode:(mode:'chat'|'rooms')=>void;active?:boolean}){
 const loc=useLocale()
 const sessions=useRemote<ChatSession[]>('/api/sessions',[],active);
 const {agents,providers}=useConversationCatalog()
 const current=sessionId;
 const [piCwd,setCwd]=useState(''),[cwdDraft,setCwdDraft]=useState(''),[piRunning,setPiRunning]=useState<string[]>([]),[piQueue,setPiQueue]=useState<{steering:string[];followUp:string[]}>({steering:[],followUp:[]});
 const [piSession,setPiSession]=useState<{id:string;model?:{provider:string;modelId:string};toolNames?:string[];thinkingLevel?:string}>();
 useEffect(()=>{if(!piWebEnabled||!current)return;let live=true;void piApi('/api/sessions/'+encodeURIComponent(current)+'?tail=1&tree=summary').then(d=>{if(live)setPiSession({id:current,model:d.context?.model,toolNames:d.toolNames,thinkingLevel:d.context?.thinkingLevel})}).catch(()=>{});return()=>{live=false}},[current]);
 const selectedSession=sessions.value.find(session=>session.id===current);
 const nativeSession=piSession?.id===current?piSession:undefined;
 const transcript=useRemote<ChatMessage[]>(current?'/api/sessions/'+encodeURIComponent(current)+'/messages':null,[],active);
 const messages=transcript.value
 const messageUsage=useMemo(()=>messages.reduce((sum,message)=>sum+(Number(message.metadata?.usage?.totalTokens)||0),0),[messages])
 const [serverUsage,setServerUsage]=useState(0);
 const [usageSession,setUsageSession]=useState('');
 const [usageBreakdown,setUsageBreakdown]=useState<SessionUsageBreakdown>();
 const [usageUnavailable,setUsageUnavailable]=useState(false)
 const approvals=useRemote<Approval[]>('/api/approvals',[],active);
 // Composer state belongs to its exact conversation, not the current tab's
 // last displayed textarea. Switching Chat sessions cannot transplant an
 // unfinished owner instruction into another run.
 const draftScope=current||'new'
 const draftValues=useRef<Record<string,string>>({})
 const [,redrawDraft]=useState(0)
 const input=Object.hasOwn(draftValues.current,draftScope)
  ?draftValues.current[draftScope]:readChatDraft(draftScope)
 const setInput=(update:string|((previous:string)=>string))=>{
  const before=Object.hasOwn(draftValues.current,draftScope)
   ?draftValues.current[draftScope]:readChatDraft(draftScope)
  const value=typeof update==='function'?update(before):update
  draftValues.current[draftScope]=value
  storeChatDraft(draftScope,value)
  redrawDraft(revision=>revision+1)
 };
 const modeValues=useRef<Record<string,ChatExecutionMode>>({})
 const [,redrawMode]=useState(0)
 const executionMode=Object.hasOwn(modeValues.current,draftScope)?
  modeValues.current[draftScope]:readChatMode(draftScope,
   (nativeSession?.toolNames?nativeSession.toolNames.length>0:selectedSession?.conversationMode==='agent'||(!current&&initialAgent))?'agent':'chat')
 const setExecutionMode=(mode:ChatExecutionMode)=>{
  modeValues.current[draftScope]=mode
  storeChatMode(draftScope,mode)
  redrawMode(revision=>revision+1)
 }
 const webChoice=useRef<Record<string,boolean>>({})
 const [,redrawWeb]=useState(0)
 const webSearchEnabled=Object.hasOwn(webChoice.current,draftScope)
  ?webChoice.current[draftScope]:readChatWeb(draftScope)
 const setWebSearchEnabled=(enabled:boolean)=>{
  webChoice.current[draftScope]=enabled
  storeChatWeb(draftScope,enabled)
  redrawWeb(revision=>revision+1)
 }
 // Keep an unsent owner request recoverable when a provider/network turn
 // fails, without replacing anything the owner typed during that attempt.
 const restoreFailedDraft=(scope:string,text:string)=>{
  const existing=Object.hasOwn(draftValues.current,scope)
   ?draftValues.current[scope]:readChatDraft(scope)
  if(existing.trim())return
  draftValues.current[scope]=text
  storeChatDraft(scope,text)
  redrawDraft(revision=>revision+1)
 }
 const fileDrafts=useRef<Record<string,PendingFile[]>>({})
 const uploadedFiles=useRef<WeakMap<File,UploadedFile>>(new WeakMap())
 const [,redrawFiles]=useState(0)
 const draftFiles=fileDrafts.current[draftScope]||[]
 const addFiles=(selection:FileList|null)=>{
  if(!selection)return
  const next=[...draftFiles]
  for(const file of Array.from(selection)){
   if(!supportedChatFile(file)){setError('이미지(PNG/JPG/WEBP/GIF), PDF 또는 텍스트 파일만 첨부할 수 있습니다.');continue}
   if(file.size>maxFileBytes){setError('파일 한 개는 최대 8MiB입니다.');continue}
   if(next.some(item=>item.name===file.name&&item.size===file.size&&item.lastModified===file.lastModified))continue
   if(next.length>=maxFileCount||next.reduce((sum,item)=>sum+item.size,0)+file.size>maxTotalBytes){
    setError('첨부는 최대 8개, 합계 24MiB까지 가능합니다.');break
   }
   next.push(file)
  }
  fileDrafts.current[draftScope]=next
  redrawFiles(value=>value+1)
 }
 const removeFile=(at:number)=>{
  fileDrafts.current[draftScope]=draftFiles.filter((_,i)=>i!==at)
  redrawFiles(value=>value+1)
 }
 const [agentChoice,setAgentChoice]=useState<{scope?:string;id:string}>();
 const [override,setOverride]=useState<ModelOverride>();
 const defaultAgent=piWebEnabled?undefined:agents.value.find(agent=>agent.id==='default')||agents.value.find(agent=>agent.name==='기본값')||agents.value.find(agent=>agent.id==='general');
 const agentId=(agentChoice?.scope===current?agentChoice?.id:undefined)??selectedSession?.agentId??(!current?initialAgent:undefined)??defaultAgent?.id??'';
 const activeAgent=piWebEnabled?undefined:agents.value.find(agent=>agent.id===agentId);
 const manual=override&&override.scope===current?override:
  !current&&initialProvider?{providerId:initialProvider,model:initialModel??''}:undefined;
 const enabledProviders=providers.value.filter(provider=>provider.enabled!==false);
 const sessionProvider=enabledProviders.find(provider=>provider.id===(nativeSession?.model?.provider||selectedSession?.providerId));
 const providerId=manual?.providerId??(executionMode==='agent'
  ?activeAgent?.providerId||sessionProvider?.id||enabledProviders[0]?.id||''
  :sessionProvider?.id||enabledProviders[0]?.id||'');
 const selectedProvider=enabledProviders.find(provider=>provider.id===providerId);
 const model=manual?.model||(nativeSession?.model?.provider===providerId?nativeSession.model.modelId:'')||((executionMode==='agent'&&activeAgent?.providerId===providerId?activeAgent.model:'')||
  (selectedSession?.providerId===providerId&&(executionMode==='chat'||selectedSession.agentId===agentId)?selectedSession.model:'')||
  selectedProvider?.model||'');
 const catalogue=useProviderModels(providerId);
 const {value:models,error:modelError}=catalogue;
 const selectedModel=models.find(item=>item.id===model);
 const canDisableThinking=piWebEnabled?reasoningOptions(selectedModel,true).includes('none'):selectedProvider?.kind!=='codex'||reasoningOptions(selectedModel,true).includes('none');
 const setRoute=(providerId:string,model:string)=>setOverride({scope:current,providerId,model});
 useEffect(()=>{if(!current){setOverride(undefined);setAgentChoice(undefined)}},[initialAgent,initialProvider,initialModel]);
 const [isDropping,setIsDropping]=useState(false)
 const handleFileDrop=(event:DragEvent<HTMLFormElement>)=>{
  setIsDropping(false)
  if(!event.dataTransfer.files.length)return
  // Only file drops are intercepted. Dropped text still reaches textarea.
  event.preventDefault()
  addFiles(event.dataTransfer.files)
 }
 const handleClipboardFiles=(event:ClipboardEvent<HTMLTextAreaElement>)=>{
  if(event.clipboardData.files.length===0)return
  event.preventDefault()
  addFiles(event.clipboardData.files)
 }
 const [deletingSessionId,setDeletingSessionId]=useState('')
 const [turnSession,setTurnSession]=useState<string>();
 const [savedMessageId,setSavedMessageId]=useState<string>();
 const [approvalBusy,setApprovalBusy]=useState(false);
 const [liveApproval,setLiveApproval]=useState<Approval|null>(null);
 const [learningJob,setLearningJob]=useState<{id:string;scope:string}>();
 const job=useJob<LearningJob>(learningJob?'/api/jobs/'+encodeURIComponent(learningJob.id):null);
 const approval=(liveApproval?.sessionId===current?liveApproval:null)||
  approvals.value.find(item=>item.sessionId===current&&item.status==='pending');
 const [error,setError]=useState(''),[busy,setBusy]=useState(false),[live,setLive]=useState(''),[thought,setThought]=useState(''),[thinking,setThinking]=useState(false),[reasoningKo,setReasoningKo]=useState(koreanReasoningEnabled),[showReasoning,setShowReasoning]=useState(true),[showSettings,setShowSettings]=useState(false),[toolsEnabled,setToolsEnabled]=useState(true),[thinkingEnabled,setThinkingEnabled]=useState(true),[reasoningEffort,setReasoningEffort]=useState(''),[autoLearn,setAutoLearn]=useState(false),[toolStatus,setToolStatus]=useState('');
 useEffect(()=>{const level=nativeSession?.thinkingLevel;setReasoningEffort(level==='off'?'none':level||'');setThinkingEnabled(level!=='off')},[providerId,model,agentId,current,nativeSession?.thinkingLevel]);
 const [permissionOpen,setPermissionOpen]=useState(false);
 useEffect(()=>{if(!piWebEnabled)return;let alive=true;void piWorkspace().then(v=>{if(alive){setCwd(v);setCwdDraft(v)}}).catch(e=>{if(alive)setError(e.message)});return()=>{alive=false}},[]);
 useEffect(()=>{if(!piWebEnabled||!active)return;let alive=true;const poll=async()=>{try{const d=await piApi('/api/agent/running');if(alive)setPiRunning(d.runningSessionIds);if(current){const state=await piApi('/api/agent/'+encodeURIComponent(current)+'?systemPrompt=0');if(alive)setPiQueue(state.state?.queuedMessages||{steering:[],followUp:[]})}}catch(e){if(alive)setError((e as Error).message)}};void poll();const timer=setInterval(poll,5000);return()=>{alive=false;clearInterval(timer)}},[current,active]);
 const piBusy=piWebEnabled&&Boolean(current&&piRunning.includes(current));
 const queuePi=async(behavior:'steer'|'followUp')=>{if(!current||!input.trim()||draftFiles.length)return;try{const message=input;await piCommand(current,{type:'prompt',message,streamingBehavior:behavior});setInput(previous=>previous===message?'':previous);const d=await piApi('/api/agent/'+encodeURIComponent(current)+'?systemPrompt=0');setPiQueue(d.state?.queuedMessages||{steering:[],followUp:[]});}catch(e){setError((e as Error).message)}};
 const restorePiQueue=(recall?:{steering?:string[];followUp?:string[];images?:{data:string;mimeType:string}[]})=>{if(!recall)return;setInput(previous=>[previous,...(recall.steering||[]),...(recall.followUp||[])].filter(Boolean).join('\n'));if(recall.images?.length){const scope=current||'new';const files=recall.images.map((image,i)=>new File([Uint8Array.from(atob(image.data),c=>c.charCodeAt(0))],'pi-recalled-'+(i+1)+'.'+image.mimeType.split('/').pop(),{type:image.mimeType}));fileDrafts.current[scope]=[...(fileDrafts.current[scope]||[]),...files];redrawFiles(v=>v+1)}setPiQueue({steering:[],followUp:[]})};
 const [installed,setInstalled]=useState<InstalledModel[]>([]),[modelsLoading,setModelsLoading]=useState(false),[runtime,setRuntime]=useState<Runtime>({status:'idle'}),[modelBusy,setModelBusy]=useState(''),[unloading,setUnloading]=useState(false),[learning,setLearning]=useState(false),[menuError,setMenuError]=useState('');
 const [slashOpen,setSlashOpen]=useState(false),[slashActive,setSlashActive]=useState(0),[commandInfo,setCommandInfo]=useState('');
 const fileInputRef=useRef<HTMLInputElement>(null);
 const inputRef=useRef<HTMLTextAreaElement>(null);
 const stream=useRef<AbortController|null>(null);
 const activeTurnRequestId=useRef<string|undefined>(undefined);
 const activeTurnSession=useRef<string|undefined>(undefined);
 const stoppingRef=useRef(false);
 const [stopping,setStopping]=useState(false);
 const view=useRef(current);
 view.current=current;
 const viewingTurn=turnSession===current&&(!savedMessageId||!messages.some(message=>message.id===savedMessageId));
 const slashItems=slashOpen?slashCandidates(input,agents.value,models):[];
 const transcriptRevision=JSON.stringify([messages.at(-1)?.id,messages.length,viewingTurn?live.length:0,viewingTurn?thought.length:0,viewingTurn?toolStatus:'',approval?.id]);
 const usageRevision=JSON.stringify([messages.at(-1)?.id,messages.length]);
 const tokenUsageTip=useMemo(()=>{
  if(!usageBreakdown)return undefined
  const lines=["세션 전체 누적 · 삭제된 대화의 사용량도 포함"]
  for(const row of usageBreakdown.byPurpose||[]){
   lines.push(`${row.purpose==="chat"?"채팅":"보조 "+row.purpose}: ${row.totalTokens.toLocaleString()}토큰 (${row.calls}회)`)
   lines.push(`  입력 ${row.promptTokens.toLocaleString()} · 출력 ${row.completionTokens.toLocaleString()} · 캐시 확인 ${row.observedCachedTokens.toLocaleString()}${row.estimatedCalls?" · 추정치 포함":""}`)
  }
  if(usageBreakdown.hasClearMarker)lines.push(`대화 기록 삭제 이후: ${(usageBreakdown.byPurpose||[]).reduce((sum,row)=>sum+(row.tokensSinceClear||0),0).toLocaleString()}토큰`)
  const source=usageBreakdown.latestSourceCharacterCounts
  if(source){
   lines.push(`최근 입력 원문 크기: 전체 시스템 ${(source.fixedSystemPrompt||0).toLocaleString()}자 · 에이전트 지침 ${(source.agentPersona||0).toLocaleString()}자 · 공통 지침 ${(source.ownerInstructions||0).toLocaleString()}자`)
   lines.push(`  과거 대화 ${(source.selectedHistory||0).toLocaleString()}자 · 검색된 기억 ${(source.retrievedMemoryAndExperience||0).toLocaleString()}자 · 추가 지시 ${(source.systemOverride||0).toLocaleString()}자`)
  }
  const latest=usageBreakdown.recentPromptProfiles?.[0]?.profile
  if(latest?.components){
   const largest=Object.entries(latest.components).filter(([_,v])=>v>0).sort((a,b)=>b[1]-a[1]).slice(0,4)
   lines.push(`최근 요청 구성 추정 ${(latest.totalEstimatedTokens||0).toLocaleString()}토큰: ${largest.map(([name,value])=>`${name} ${value.toLocaleString()}`).join(" · ")}`)
  }
  lines.push("캐시 입력은 총 입력에 포함되며, 캐시 수치는 제공자가 보고한 경우만 표시")
  return lines.join("\n")
 },[usageBreakdown]);
 useEffect(()=>{
  setServerUsage(0);setUsageBreakdown(undefined);setUsageUnavailable(false);setUsageSession('');
  if(!current)return;
  let alive=true;
  get<{totalTokens?:number;breakdown?:SessionUsageBreakdown}>('/api/sessions/'+encodeURIComponent(current)+'/usage')
   .then(usage=>{if(alive){setServerUsage(Number(usage.totalTokens)||0);setUsageBreakdown(usage.breakdown);setUsageSession(current);setUsageUnavailable(false)}})
   .catch(()=>{if(alive){setUsageUnavailable(true);setUsageSession('')}})
  return()=>{alive=false}
 },[current,usageRevision])
 const totalUsedTokens=current?(usageSession===current&&!usageUnavailable?Math.max(serverUsage,messageUsage):messageUsage):0;
 const usageDetails=current?(usageSession===current&&!usageUnavailable
  ?tokenUsageTip||'세션 전체 누적 토큰 · 모델 제공자의 사용량 보고 기준'
  :'현재 대화 기록에서 확인한 토큰 합계 · 서버 누적 조회 대기 중이거나 실패'):'새 대화 · 아직 사용한 토큰이 없습니다.';
 const {scrollRef,onScroll,jumpDown}=useTranscriptScroll(current,transcriptRevision);
 useEffect(()=>()=>stream.current?.abort(),[]);
 useEffect(()=>{
  if(!active||providerId!=='dominion-managed-llama-runtime')return
  const controller=new AbortController()
  const check=()=>localRequest<ManagedLocalState>('',undefined,controller.signal).then(s=>{if(!controller.signal.aborted)setRuntime(localRuntime(s.runtime))}).catch(()=>{})
  void check();const timer=setInterval(check,4000)
  return()=>{controller.abort();clearInterval(timer)}
 },[providerId,active])
 const loadLocalModels=async()=>{
  setMenuError('');setModelsLoading(true)
  try{
   const state=await localRequest<ManagedLocalState>()
   setInstalled(state.library.map(m=>({id:m.id,repo:m.repo||m.name,label:m.name,format:'gguf',bytes:m.size,source:m.source})))
   setRuntime(localRuntime(state.runtime))
  }catch(e){setMenuError((e as Error).message)}finally{setModelsLoading(false)}
 }
 const openLocalRuntimeSetup=()=>{window.location.hash=localRuntimeSetupHref}
 const switchLocalModel=async(m:InstalledModel):Promise<boolean>=>{
  if(modelBusy)return false
  setModelBusy(m.id);setMenuError('')
  try{
   let state=await localRequest<ManagedLocalState>()
   if(!state.engine){openLocalRuntimeSetup();return false}
   if(state.runtime.status==='running'&&state.runtime.id!==m.id||['starting','stopping'].includes(state.runtime.status)){
    throw Error('다른 로컬 모델이 실행 또는 시작 중입니다. 중지한 뒤 선택하세요.')
   }
   if(state.runtime.status!=='running'){
    if(!window.confirm(m.label+' 모델을 기본 컨텍스트 8192, GPU 레이어 99로 실행할까요? 다른 설정은 로컬 모델 관리에서 선택하세요.'))return false
    const job=await localRequest<{id:string}>('/load',{id:m.id,confirm:true,context:8192,maxTokens:2048,gpuLayers:99})
    setRuntime({status:'loading',id:m.id,name:m.label})
    const deadline=Date.now()+12*60*1000
    while(Date.now()<deadline){
     state=await localRequest<ManagedLocalState>()
     setRuntime(localRuntime(state.runtime))
     const j=state.jobs.find(x=>x.id===job.id)
     if(j&&['failed','cancelled'].includes(j.status))throw Error(j.message||'모델 시작 실패')
     if(j?.status==='completed')break
     await new Promise(resolve=>setTimeout(resolve,1000))
    }
   }
   const ready=state.runtime
   if(ready.status!=='running'||ready.id!==m.id||!ready.model||!ready.provider)throw Error(ready.log||'로컬 모델 실행을 확인하지 못했습니다.')
   setRuntime(localRuntime(ready));await providers.reload()
   setExecutionMode('chat');setAgentChoice(undefined);setRoute(ready.provider,ready.model)
   setCommandInfo(t('chat.model.switched',{repo:m.repo,label:m.label}));return true
  }catch(e){setMenuError((e as Error).message);return false}finally{setModelBusy('')}
 }
 const unloadModel=async()=>{
  if(unloading||!window.confirm(t('chat.model.unloadConfirm')))return
  setUnloading(true);setError('')
  try{
   await localRequest('/stop',{})
   const deadline=Date.now()+15000;let state=await localRequest<ManagedLocalState>()
   while(state.runtime.status==='stopping'&&Date.now()<deadline){await new Promise(resolve=>setTimeout(resolve,500));state=await localRequest<ManagedLocalState>()}
   setRuntime(localRuntime(state.runtime));if(state.runtime.status==='stopping')throw Error('실행기 중지가 아직 완료되지 않았습니다.')
   if(manual?.providerId==='dominion-managed-llama-runtime')setOverride(undefined)
   await providers.reload();setCommandInfo(t('chat.model.unloaded'))
  }catch(e){setError((e as Error).message)}finally{setUnloading(false)}
 }
 const reportLearning=(result:LearningResult)=>setCommandInfo(
  t('chat.learn.done',{memories:result.memories,skills:result.skill?t('chat.learn.skillSuggested'):t('chat.learn.none')})+
  '\n'+t('chat.learn.hint'));
 useEffect(()=>{
  if(!learningJob||!jobFinished(job.value?.status))return;
  if(learningJob.scope===current){
   if(job.value?.status==='completed'&&job.value.result)reportLearning(job.value.result);
   else setError(job.value?.error||t('chat.learn.incomplete'));
  }
  setLearningJob(undefined);setLearning(false);refresh();
 },[job.value,learningJob,current]);
 const learnSession=async()=>{
  if(!current||learning||selectedSession?.roomId)return;
  setLearning(true);setError('');setCommandInfo('');
  let queued=false;
  try{
   const response=await post<{jobId?:string;result?:LearningResult;message?:string}>('/api/sessions/'+current+'/learn',{semantic:!piWebEnabled});
   if(response.jobId){queued=true;setLearningJob({id:response.jobId,scope:current});return;}
   if(view.current===current){
    if(response.message)setCommandInfo(response.message);
    else if(response.result)reportLearning(response.result);
   }
  }catch(e){if(view.current===current)setError((e as Error).message)}
  finally{if(!queued)setLearning(false)}
 };
 const chooseAgent=(id:string)=>{if(piWebEnabled){setCommandInfo('Pi 하위 에이전트 프로필은 직접 대화 상대가 아닙니다. 에이전트 실행 모드에서 해당 프로필을 호출하도록 요청하세요.');setExecutionMode('agent');return;}setAgentChoice({scope:current,id});setOverride(undefined);setExecutionMode('agent')};
 const chooseConversationModel=(id:string,nextModel:string)=>{if(!piWebEnabled)setExecutionMode('chat');setAgentChoice(undefined);setRoute(id,nextModel)};
 const pickSession=(s:ChatSession)=>{
  onSession(s.id);setAgentChoice(undefined);setOverride(undefined);
  setError('');setCommandInfo('');setSlashOpen(false);
  if(window.innerWidth<768)setShowHistory(false);
 };
 const removePrivateSession=async(session:ChatSession)=>{
  if(deletingSessionId)return;
  if((stream.current&&activeTurnSession.current===session.id)||(piWebEnabled&&piRunning.includes(session.id))){
   setError(t('chat.deleteSessionBusy'));return;
  }
  if(!window.confirm(t('chat.deleteSessionConfirm',{name:session.title})))return;
  setDeletingSessionId(session.id);setError('');
  try{
   await del('/api/sessions/'+encodeURIComponent(session.id));
   delete draftValues.current[session.id];
   delete modeValues.current[session.id];
   delete fileDrafts.current[session.id];
   try{
    for(const prefix of [chatDraftPrefix,chatModePrefix,chatWebPrefix])
     sessionStorage.removeItem(prefix+session.id);
   }catch{/* Browser storage may be unavailable. */}
   if(current===session.id){
    onSession(undefined);setTurnSession(undefined);setSavedMessageId(undefined);
   }
   await sessions.reload();
   refresh('/api/sessions');
  }catch(e){setError(translateError((e as Error).message))}
  finally{setDeletingSessionId('')}
 };
 const resetLocal=()=>{
  onSession(undefined);setAgentChoice(undefined);setOverride(undefined);
  // Keep the prior conversation's unsent text under its original scope.
  setError('');setCommandInfo('');setSlashOpen(false);
  if(window.innerWidth<768)setShowHistory(false);
  inputRef.current?.focus({preventScroll:true});
 };
 // A browser abort alone leaves the native model running. First wait for
 // the server's cancellation acknowledgement AND native session release, then
 // close the local SSE reader and unblock the composer.
 const stopChat=async()=>{
  if(stoppingRef.current)return;
  const id=activeTurnSession.current??current;
  const requestId=activeTurnRequestId.current;
  const controller=stream.current;
  if(!id){
   if(controller){
    controller.abort();stream.current=null;activeTurnRequestId.current=undefined;
    setBusy(false);setLive('');setThought('');setToolStatus('');setTurnSession(undefined);
    setCommandInfo(t('chat.stopped'));
   }else setError(t('chat.cmd.noSessionStop'));
   return;
  }
  stoppingRef.current=true;setStopping(true);setError('');
  try{
   // The cancellation acknowledgement reports the request tombstone, not
   // whether the model/tool and durable execution journal have settled.
   const outcome=await post<{cancelled:boolean;requestRecorded?:boolean;recalled?:{steering?:string[];followUp?:string[];images?:{data:string;mimeType:string}[]}}>(
    '/api/sessions/'+encodeURIComponent(id)+'/cancel',requestId?{requestId}:{});
   const statusPath='/api/sessions/'+encodeURIComponent(id)+'/cancel-status';
   let stopped=false;
   for(let attempt=0;attempt<60;attempt++){
    const status=await get<{stopped:boolean}>(statusPath);
    if(status.stopped){stopped=true;break;}
    await new Promise<void>(resolve=>setTimeout(resolve,200));
   }
   if(!stopped)throw Error(t('chat.stopPending'));
   if(piWebEnabled){restorePiQueue(outcome.recalled);setPiRunning(old=>old.filter(value=>value!==id))}
    controller?.abort();
   if(stream.current===controller){
    stream.current=null;activeTurnSession.current=undefined;activeTurnRequestId.current=undefined;
    setBusy(false);setLive('');setThought('');setLiveApproval(null);
    setToolStatus('');setTurnSession(undefined);setSavedMessageId(undefined);
   }
   refresh('/api/sessions','/api/approvals','/api/sessions/'+encodeURIComponent(id)+'/messages','/api/sessions/'+encodeURIComponent(id)+'/usage');
   setCommandInfo(outcome.cancelled||outcome.requestRecorded||controller?t('chat.stopped'):t('chat.cmd.nothingRunning'));
  }catch(e){
   setError(translateError((e as Error).message));
  }finally{
   stoppingRef.current=false;setStopping(false);
  }
 };
 const executeCommand=async(text:string)=>{
  const found=text.trim().match(/^\/([a-zA-Z]+)(?:\s+([\s\S]*))?$/);
  if(!found){setError(t('chat.cmd.invalid'));return;}
  const name=found[1].toLowerCase(),arg=(found[2]||'').trim();
  if(!slashCommands.some(x=>x.key===name)){setError(t('chat.cmd.unknown',{name}));return;}
  if(['name','model','agent'].includes(name)&&!arg){
   setInput('/'+name+' ');setSlashOpen(name==='model'||name==='agent');inputRef.current?.focus({preventScroll:true});return;
  }
  setError('');setCommandInfo('');setInput('');setSlashOpen(false);
  try{
   if(name==='new'){resetLocal();setCommandInfo(t('chat.cmd.new'));return;}
   if(name==='history'){setShowHistory(true);await sessions.reload();setCommandInfo(t('chat.cmd.history'));return;}
   if(name==='model'){
    const found=models.find(x=>x.id===arg);if(!found)throw Error(t('chat.cmd.modelMissing',{model:arg}));
    setRoute(providerId,found.id);setCommandInfo(t('chat.cmd.modelSwitched',{model:found.id}));return;
   }
   if(name==='agent'){
    const found=agents.value.find(x=>x.id===arg);if(!found)throw Error(t('chat.cmd.agentMissing',{agent:arg}));
    chooseAgent(found.id);setCommandInfo(t('chat.cmd.agentSwitched',{agent:found.name}));return;
   }
   if(name==='think'){
    const enabled=arg==='on'?true:arg==='off'?false:!thinking;
    setThinking(enabled);setCommandInfo(t('chat.cmd.thinking',{state:enabled?t('chat.cmd.on'):t('chat.cmd.off')}));return;
   }
   if(name==='help'){setCommandInfo(slashCommands.map(x=>x.command+' · '+slashCommandLabel(x,loc).name).join('\n'));return;}
   if(name==='stop'){await stopChat();return;}
   if(name==='status'){
     if(piWebEnabled){const state=await piApi('/api/agent/running');setCommandInfo('실행 중 세션 '+state.runningSessionIds.length+' · 입력 대기 '+state.awaitingInputSessionIds.length);return;}
     const state=await get<{agents:number;providers:number;jobs:number;executions:number}>('/api/status');
    setCommandInfo(t('chat.cmd.status',{agents:state.agents,providers:state.providers,executions:state.executions,jobs:state.jobs}));return;
   }
   if(name==='tools'){
     if(piWebEnabled){if(!current)throw Error('Pi 대화를 먼저 시작하세요.');const tools=await piCommand(current,{type:'get_tools'});setCommandInfo(tools.map((t:{name:string;active:boolean;description?:string})=>(t.active?'● ':'○ ')+t.name+' · '+(t.description||'')).join('\n'));return;}
     const found=await get<{name:string}[]>('/api/tools');
    setCommandInfo(t('chat.cmd.tools',{count:found.filter(x=>x.name).length,list:found.filter(x=>x.name).map(x=>x.name).join(' · ')}));return;
   }
   if(name==='mcp'){
    if(piWebEnabled){if(!arg){window.location.hash='#/extensions';return}if(arg==='list'){const d=await piApi('/api/mcp?cwd='+encodeURIComponent(await piWorkspace()));setCommandInfo(JSON.stringify(d.servers??d,null,2));return}throw Error('Pi MCP 설정의 서버 등록·연결 검사를 사용하세요.');}
    if(!arg){window.location.hash='#/extensions';return}
    if(arg==='list'){
     const servers=await get<{name?:string;transport?:string;enabled?:boolean}[]>('/api/mcp');
     setCommandInfo(servers.length?servers.map(server=>'• '+(server.name||'MCP')+' · '+(server.enabled===false?'비활성':'활성')+' · '+(server.transport||'stdio')).join('\n'):'등록된 MCP 서버가 없습니다.');
     return;
    }
    const query=arg.replace(/^search\s+/i,'').trim();
    if(!query||query===arg){setCommandInfo('사용법: /mcp search 검색어 · /mcp list · /mcp');return}
    const page=await get<{items?:{name?:string;displayName?:string;summary?:string}[]}>('/api/plugins/catalog?view=search&sort=recommended&q='+encodeURIComponent(query));
    const items=page.items||[];
    setCommandInfo(items.length?items.slice(0,10).map(item=>'• '+(item.displayName||item.name||'Plugin')+(item.summary?' — '+item.summary:'')).join('\n'):'검색 결과가 없습니다.');
    return;
   }
   if(['skills','memory','agents','settings'].includes(name)){
    window.location.hash='#/'+(name==='skills'?'extensions':name);return;
   }
   if(!current)throw Error(t('chat.cmd.noSession'));
   if(name==='name'){
    await post('/api/sessions/'+current+'/rename',{title:arg});await sessions.reload();
    setCommandInfo(t('chat.cmd.renamed',{name:arg}));return;
   }
   if(name==='clear'){
     if(piWebEnabled)throw Error('Pi에서는 기존 기록을 지우지 않고 새 대화 또는 트리 분기를 사용합니다.');
     if(!window.confirm(t('chat.cmd.confirmClear')))return;
    await post('/api/sessions/'+current+'/clear',{});await transcript.reload();
    setCommandInfo(t('chat.cmd.cleared'));return;
   }
   if(name==='fork'){
    const copied=await post<ChatSession>('/api/sessions/'+current+'/fork',{});
    pickSession(copied);await sessions.reload();
    setCommandInfo(t('chat.cmd.forked',{title:copied.title}));return;
   }
   if(name==='compact'){
    if(!model||!providerId)throw Error(t('chat.cmd.needModel'));
    const result=await post<{summarized:number;remaining:number}>('/api/sessions/'+current+'/compact',{providerId,model});
    await transcript.reload();
    setCommandInfo(piWebEnabled?'Pi 컨텍스트 압축 완료':t('chat.cmd.compacted',{summarized:result.summarized,remaining:result.remaining}));return;
   }
   if(name==='export'){
    const exported=await get<ChatMessage[]>('/api/sessions/'+current+'/messages');
    const blob=new Blob([JSON.stringify({sessionId:current,messages:exported},null,2)],{type:'application/json'});
    const url=URL.createObjectURL(blob),link=document.createElement('a');link.href=url;link.download='dominion-session-'+current+'.json';
    link.click();URL.revokeObjectURL(url);setCommandInfo(t('chat.cmd.exported'));return;
   }
  }catch(e){setError((e as Error).message);}
 };
 const chooseSlash=(item:SlashChoice)=>{
  setSlashActive(0);
  if(item.submenu||item.requiresArg){
   setInput(item.command+' ');setSlashOpen(Boolean(item.submenu));inputRef.current?.focus({preventScroll:true});return;
  }
  setSlashOpen(false);void executeCommand(item.command);
 };
 const send=async(e?:FormEvent)=>{
  e?.preventDefault();
  const filesToSend=[...draftFiles]
  const text=input.trim()||(filesToSend.length?'첨부한 파일을 확인해 주세요.':'')
  if(!text)return;
  if(text.startsWith('/')&&(!piWebEnabled||slashCommands.some(x=>x.command.split(' ')[0]===text.split(/\s+/)[0]))){
   if(busy&&text!=='/stop')return;
   await executeCommand(text);return;
  }
  if(piWebEnabled&&(piBusy||busy)){if(!draftFiles.length)await queuePi('steer');else setError('실행 중 첨부가 있는 요청은 현재 작업 완료 후 전송하세요.');return;}
   if(stream.current||stoppingRef.current||selectedSession?.roomId||(current&&sessions.loading))return;
  if(providerId&&!selectedProvider){setError(t('chat.err.agentApi'));return;}
  if(!providerId){setError(t('chat.err.connectApi'));return;}
  if(!model){setError(t('chat.err.pickModel'));return;}
  const controller=new AbortController();
  const requestId=crypto.randomUUID();
  activeTurnRequestId.current=requestId;
  stream.current=controller;
  activeTurnSession.current=current;
  setTurnSession(current);setSavedMessageId(undefined);
  setBusy(true);setError('');setCommandInfo('');setLive('');setThought('');setSlashOpen(false);setToolStatus('');
  jumpDown();
  let id=current;
  let saved=false;
  try{
   if(!id){
    const session=await post<ChatSession>('/api/sessions',{
     title:t('chat.sessionTitle'),
     conversationMode:executionMode,
     toolsExecutionEnabled:executionMode==='agent'&&toolsEnabled,
     agentId:executionMode==='agent'?agentId:undefined,
     providerId:piWebEnabled||executionMode==='chat'?providerId:manual?.providerId,
     model:piWebEnabled||executionMode==='chat'?model:manual?.model
    });
    if(controller.signal.aborted)return;
    id=session.id;
    if(filesToSend.length){
     fileDrafts.current[id]=filesToSend
     delete fileDrafts.current.new
     redrawFiles(value=>value+1)
    }
    modeValues.current[id]=executionMode
    storeChatMode(id,executionMode)
    webChoice.current[id]=webSearchEnabled
    storeChatWeb(id,webSearchEnabled)
    activeTurnSession.current=id;
    if(view.current===current){
     onSession(id);setTurnSession(id);
     if(agentId)setAgentChoice({id:agentId,scope:id});
     if(manual)setOverride({...manual,scope:id});
    }
    void sessions.reload();
   }
   const attachmentIds:string[]=[]
   if(filesToSend.length)setToolStatus('첨부 파일 업로드 중…')
   for(const file of filesToSend){
    if(controller.signal.aborted)return
    const reused=uploadedFiles.current.get(file)
    if(reused?.sessionId===id){attachmentIds.push(reused.id);continue}
    const uploaded=await post<{id:string}>('/api/attachments',{
     sessionId:id,name:file.name,mimeType:file.type||'application/octet-stream',
     data:await fileToBase64(file)
    })
    if(controller.signal.aborted)return
    uploadedFiles.current.set(file,{id:uploaded.id,sessionId:id!})
    attachmentIds.push(uploaded.id)
   }
   setToolStatus('')
   setInput(previous=>previous.trim()===text?'':previous);
   if(inputRef.current)inputRef.current.style.height='';
   await streamChat({
    sessionId:id,requestId,conversationMode:executionMode,
    webSearch:!piWebEnabled&&executionMode==='chat'&&webSearchEnabled,
    agentId:executionMode==='agent'?agentId:undefined,
    providerId:piWebEnabled||executionMode==='chat'?providerId:manual?.providerId,
    model:piWebEnabled||executionMode==='chat'?model:manual?.model,input:text,attachmentIds,
    toolsEnabled:executionMode==='agent'&&toolsEnabled,
    toolsExecutionEnabled:executionMode==='agent'&&toolsEnabled,
    autoLearning:executionMode==='agent'&&autoLearn,
    reasoningLanguage:reasoningKo?'ko':'original',reasoningEffort:reasoningEffort||undefined,thinking:selectedProvider?.kind==='codex'?(reasoningEffort==='none'?false:canDisableThinking?thinkingEnabled:undefined):thinkingEnabled,
   },event=>{
    if(controller.signal.aborted||stoppingRef.current||stream.current!==controller)return;
    if(event.type==='assistant_saved'){
     saved=true;setSavedMessageId(event.messageId)
     if(id&&filesToSend.length){fileDrafts.current[id]=[];redrawFiles(value=>value+1)}
     refresh('/api/sessions',...(id?['/api/sessions/'+encodeURIComponent(id)+'/messages']:[]))
    }
    if(event.type==='queue_update')setPiQueue({steering:event.steering||[],followUp:event.followUp||[]});
     if(event.type==='approval_closed')setLiveApproval(null);
     if(event.type==='notice')setCommandInfo(event.message);
     if(event.type==='text')setLive(old=>old+event.text);
    if(event.type==='reasoning')setThought(old=>old+event.text);
    if(event.type==='approval'){setLiveApproval({id:event.id,tool:event.tool,args:event.args,sessionId:id!,status:'pending'});void approvals.reload();}
    if(event.type==='tool_start'){setLiveApproval(null);setToolStatus(t('chat.tool.running',{name:event.name}));}
    if(event.type==='tool_end')setToolStatus(t('chat.tool.done',{name:event.name}));
    if(event.type==='tool_error')setToolStatus(t('chat.tool.error',{error:translateError(event.error)}));
    if(event.type==='goal_progress')setToolStatus(t('chat.tool.goal',{event:event.event,status:event.status}));
    if(event.type==='error')throw Error(event.message);
   },controller.signal);
  }catch(e){
   if(!controller.signal.aborted){
    if(!saved)restoreFailedDraft(id||draftScope,text)
    if(view.current===id)setError(translateError((e as Error).message))
   }
  }finally{
   if(stream.current===controller){
    stream.current=null;activeTurnSession.current=undefined;activeTurnRequestId.current=undefined;
    refresh('/api/sessions',...(id?['/api/sessions/'+encodeURIComponent(id)+'/messages']:[]));
    setBusy(false);setLiveApproval(null);setToolStatus('');
    if(!saved){setLive('');setThought('');}
   }
  }
 };
 const approve=async(ok:boolean)=>{
  if(!approval||approvalBusy)return;
  setApprovalBusy(true);
  try{await resolveApproval(approval.id,ok);setLiveApproval(null)}
  catch(e){setError((e as Error).message)}
  finally{await approvals.reload();setApprovalBusy(false)}
 };
 const appendKey=(e:KeyboardEvent<HTMLTextAreaElement>)=>{
  if(e.nativeEvent.isComposing)return;
  if(slashOpen){
   if(e.key==='Escape'){e.preventDefault();setSlashOpen(false);return;}
   if(e.key==='ArrowDown'){e.preventDefault();setSlashActive(x=>slashItems.length?(x+1)%slashItems.length:0);return;}
   if(e.key==='ArrowUp'){e.preventDefault();setSlashActive(x=>slashItems.length?(x+slashItems.length-1)%slashItems.length:0);return;}
   if((e.key==='Enter'||e.key==='Tab')&&slashItems.length){
    e.preventDefault();chooseSlash(slashItems[Math.min(slashActive,slashItems.length-1)]);return;
   }
  }
  if(e.key==='Enter'&&!e.shiftKey){e.preventDefault();void send();}
 };
 useEffect(()=>{if(!active){setPermissionOpen(false);setShowSettings(false);setSlashOpen(false)}else setReasoningKo(koreanReasoningEnabled())},[active]);
 return <div className={'relative grid h-dvh min-h-0 grid-cols-1 grid-rows-[minmax(0,1fr)] bg-surface '+(showHistory?'md:grid-cols-[232px_minmax(0,1fr)]':'md:grid-cols-[56px_minmax(0,1fr)]')}>
  {showHistory&&<Button type="button" aria-label={t('chat.listCollapse')} className="absolute inset-y-0 right-0 left-[232px] z-20 !h-auto !w-auto cursor-default !rounded-none !border-0 !bg-slate-900/30 md:hidden" onClick={()=>setShowHistory(false)}/>}
  <aside id="conversation-sidebar" aria-label={t('chat.recent')} className={'flex min-h-0 flex-col overflow-hidden border-r border-divider bg-surface-soft '+(showHistory?'max-md:absolute max-md:inset-y-0 max-md:left-0 max-md:z-30 max-md:w-[232px] max-md:shadow-2xl':'hidden')}>
   <ConversationSidebarHeader mode="chat" sidebarId="conversation-sidebar" onClose={()=>setShowHistory(false)} onNew={resetLocal} onSwitchMode={switchMode}/>
   <ChatHistory sessions={sessions.value} current={current} loading={sessions.loading} error={sessions.error} deletingSessionId={deletingSessionId}
    isSessionBusy={id=>Boolean(stream.current&&activeTurnSession.current===id)||piRunning.includes(id)} onSelect={pickSession} onDelete={session=>void removePrivateSession(session)}/>
   <div className="shrink-0 border-t border-divider p-2"><Button variant="ghost" onClick={openSettings} className="w-full !justify-start gap-2 !text-xs" aria-label={t('nav.settings')}><Settings size={17}/>{t('nav.settings')}</Button></div>
  </aside>
  {!showHistory&&<ConversationRail sidebarId="conversation-sidebar" onExpand={()=>setShowHistory(true)}
   onNew={resetLocal} onSwitchMode={switchMode} onSettings={openSettings}/>}
  <div className="flex min-h-0 min-w-0 flex-col">
   <div className="chat-usage-bar conversation-topbar">
    <Button variant="ghost" size="icon" className="conversation-mobile-toggle" aria-label={showHistory?t('chat.listCollapse'):t('chat.listExpand')} aria-controls="conversation-sidebar" aria-expanded={showHistory} onClick={()=>setShowHistory(value=>!value)}><Menu size={18}/></Button>
    <span className="conversation-topbar-spacer"/>
    <ConversationUsage total={totalUsedTokens}>{usageDetails}</ConversationUsage>
   </div>
   <div ref={scrollRef} onScroll={onScroll} data-chat-scroll className="min-h-0 flex-1 overflow-y-auto overscroll-contain">{current&&transcript.loading&&!messages.length?<div className="flex min-h-full items-center justify-center p-6 text-sm text-ink-soft">{t('chat.transcriptLoading')}</div>:current&&transcript.error&&!messages.length?<div role="status" className="flex min-h-full items-center justify-center p-6 text-sm text-ink-soft">{t('chat.transcriptUnavailable')}</div>:!messages.length&&!(busy&&viewingTurn)?<div className="chat-welcome mx-auto flex min-h-full w-full max-w-[900px] flex-col items-center justify-center px-5 py-12 text-center">
    <div className="chat-welcome-mark"><MessageCircle size={30} strokeWidth={1.8}/></div>
    <h1 className="chat-welcome-title">{t('chat.newChatHeading')}</h1>
    <p className="chat-welcome-desc">{t('chat.newChatDesc')}</p>
    {!model&&<Button type="button" variant="ghost" onClick={openModels} className="chat-welcome-connect"><Compass size={15}/>{t('chat.connectFirst')}<ArrowRight size={14}/></Button>}
   </div>:<div className="chat-transcript mx-auto flex min-h-full w-full max-w-[860px] flex-col gap-6 px-6 py-7">{messages.filter(m=>piWebEnabled||m.role!=='tool').map(m=><ConversationMessage key={m.id} message={m} agentName={piWebEnabled?String(m.metadata?.piToolName||m.metadata?.piModel||'Pi'):agents.value.find(a=>a.id===m.agent_id)?.name} showReasoning={showReasoning} active={active}/>)}{viewingTurn&&(live||thought||busy)&&<div className="chat-turn chat-turn-assistant chat-turn-live"><div className="grid size-9 shrink-0 place-items-center rounded-xl bg-surface-hover text-ink-tone ai"><Sparkles size={17}/></div><div className="chat-turn-body"><div className="mb-2 flex items-center gap-2 text-xs font-bold text-ink-tone">DOMINION <span>{t('ui.label.live')}</span>{busy&&thought&&!showReasoning&&<span className="inline-flex items-center gap-1 rounded bg-surface-hover px-1.5 py-0.5 text-[10px] font-medium text-muted"><BrainCircuit size={11}/> {t('chat.thinkingNow')}</span>}</div>{showReasoning&&thought&&<details className="mb-3 max-h-56 overflow-y-auto rounded-xl border border-divider bg-surface-soft p-3 text-[11px] leading-5 text-muted" open={thinking}><summary className="cursor-pointer select-none" onClick={e=>{e.preventDefault();setThinking(x=>!x)}}><BrainCircuit size={14} className="inline"/> {t('chat.reasoningProcess',{count:thought.length.toLocaleString()} )} <ChevronRight size={13} className="inline"/></summary><div className="mt-2 whitespace-pre-wrap">{thought}</div></details>}{live&&<div className="chat-turn-text">{live}</div>}{busy&&!live&&<div className="flex items-center gap-2 text-xs text-ink-subtle"><i/><i/><i/></div>}</div></div>}{viewingTurn&&toolStatus&&<div className="inline-flex items-center gap-2 rounded-lg bg-surface-soft px-3 py-1.5 text-xs text-muted"><TerminalSquare size={15}/>{toolStatus}</div>}</div>}</div>
   <div className="conversation-composer-wrap sticky bottom-0 z-10"><div className="mx-auto w-full max-w-[860px]">{approval&&<div className="mb-3 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-200 bg-amber-50 p-3 text-xs text-amber-900"><div><ShieldAlert size={20}/><span><strong>{t('chat.approval')}</strong><small>{approval.tool} · {JSON.stringify(approval.args??{}).slice(0,150)}</small></span></div><div><Action variant="secondary" disabled={approvalBusy} onClick={()=>approve(false)}>{t('chat.deny')}</Action><Action disabled={approvalBusy} onClick={()=>approve(true)}><Check size={15}/> {t('chat.approve')}</Action></div></div>}
    <Notice message={agents.error||providers.error||approvals.error}/>
    {(error||transcript.error||job.error)&&<div className="mb-3 rounded-xl border border-rose-200 bg-rose-50 p-3 text-xs text-rose-700"><CircleHelp size={16}/>{error||transcript.error||translateError(job.error||'')}<Button onClick={()=>setError('')}><X size={14}/></Button></div>}
    {modelError&&!model&&<div className="mb-3 text-xs text-muted">{t('chat.noModel')}: {modelError} <Button onClick={openModels}>{t('chat.manage')} <ArrowRight size={13}/></Button></div>}
    {commandInfo&&<div role="status" className="mb-3 max-h-36 overflow-auto whitespace-pre-wrap rounded-xl border border-[#EED9CC] bg-brand-wash p-3 text-xs leading-6 text-ink-tone">{commandInfo}</div>}
    {!piWebEnabled&&<TeamRunStrip sessionId={current} active={active} onDraft={draft=>{setInput(draft);setSlashOpen(false);inputRef.current?.focus({preventScroll:true})}}/>}
    <div className="relative">
    {piWebEnabled&&current&&[...piQueue.steering,...piQueue.followUp].length>0&&<div className="mb-2 rounded-lg border border-divider p-2 text-xs">{piQueue.steering.map((m,i)=><p key={'s'+i}>방향 수정: {m}</p>)}{piQueue.followUp.map((m,i)=><p key={'f'+i}>후속 요청: {m}</p>)}<Button type="button" onClick={()=>void piCommand(current,{type:'clear_queue'}).then(restorePiQueue).catch(e=>setError(e.message))}>대기 메시지 회수</Button></div>}
    {slashOpen&&<SlashMenu items={slashItems} active={slashActive} onChoose={chooseSlash}/>}
    <form onSubmit={send} className={'conversation-composer'+(isDropping?' chat-composer-drop':'')}
     onDragOver={event=>{if(Array.from(event.dataTransfer.types).includes('Files')){event.preventDefault();setIsDropping(true)}}}
     onDragLeave={event=>{if(!event.currentTarget.contains(event.relatedTarget as Node))setIsDropping(false)}}
     onDrop={handleFileDrop}>
     <div className="chat-execution-mode" role="group" aria-label="채팅 실행 방식">
      <Button type="button" className="chat-execution-mode-option" aria-pressed={executionMode==='chat'} disabled={busy} onClick={()=>setExecutionMode('chat')}><MessageCircle size={14}/> 일반 대화</Button>
      <Button type="button" className="chat-execution-mode-option" aria-pressed={executionMode==='agent'} disabled={busy} onClick={()=>setExecutionMode('agent')}><TerminalSquare size={14}/> 에이전트 실행</Button>
      {piWebEnabled&&!current&&<div className="flex min-w-0 items-center gap-1"><TextInput aria-label="Pi 작업 폴더" value={cwdDraft} onChange={e=>setCwdDraft(e.target.value)} className="!h-7 !text-xs"/><Button type="button" variant="ghost" disabled={!cwdDraft.trim()||busy} onClick={()=>void setPiWorkspace(cwdDraft).then(v=>{setCwd(v);setCwdDraft(v);refresh('/api/providers','/api/agents');void catalogue.reload()}).catch(e=>setError(e.message))}>폴더 적용</Button></div>}
       {piWebEnabled&&current&&<span className="truncate text-[10px] text-muted" title={String(selectedSession?.cwd||piCwd)}>{String(selectedSession?.cwd||piCwd)}</span>}
       <span className="chat-execution-mode-hint">{executionMode==='chat'?(webSearchEnabled?'공개 웹 검색만 허용':'도구 사용 없이 모델과 대화'):'파일·도구·MCP 작업 가능'}</span>
     </div>
     <DraftAttachments files={draftFiles} disabled={busy} onRemove={(_,index)=>removeFile(index)}/>
     <input ref={fileInputRef} type="file" className="sr-only" multiple accept="application/pdf,.pdf,image/png,image/jpeg,image/webp,image/gif,.txt,.md,.csv,.ts,.tsx,.js,.mjs,.json,.py,.rs,.yaml,.yml,.xml,.html,.css,.log,.sql" aria-label="첨부 파일 선택" disabled={busy} onChange={e=>{addFiles(e.currentTarget.files);e.currentTarget.value=''}}/>
     <ConversationInput ref={inputRef} placeholder={t("chat.inputPlaceholder")} value={input} onChange={e=>{const next=e.target.value;setInput(next);setSlashOpen(next.startsWith('/')&&!next.includes('\n'));setSlashActive(0)}} onKeyDown={appendKey} onPaste={handleClipboardFiles} aria-controls="dominion-slash-menu" aria-expanded={slashOpen}/>
     <div className="chat-composer-controls conversation-composer-controls">
      <div className="chat-composer-options conversation-composer-options">
       <ConversationTargetPicker active={active} disabled={busy}
        providers={enabledProviders} agents={agents.value}
        providerId={providerId} model={model} agentId={agentId} mode={executionMode}
        onModel={chooseConversationModel} onPersona={chooseAgent} onManage={openModels} onLocalSetup={()=>openLocalRuntimeSetup()}
        local={{installed,runtime,loading:modelsLoading,busy:modelBusy,unloading,error:menuError}}
        onLocalOpen={()=>void loadLocalModels()} onLocalLoad={switchLocalModel} onLocalUnload={unloadModel}/>
       <Button type="button" variant="ghost" disabled={busy} className="chat-file-add" title="이미지 또는 텍스트 파일 첨부" onClick={()=>fileInputRef.current?.click()}><Paperclip size={15}/><span className="hidden sm:inline">첨부</span></Button>
        {executionMode==='chat'&&<Button type="button" variant="ghost" disabled={busy||piWebEnabled}
          className="chat-web-search-toggle" aria-pressed={webSearchEnabled}
         title={piWebEnabled?'Pi에서는 에이전트 실행의 검색 MCP를 사용합니다.':webSearchEnabled?'공개 웹 검색 사용 중':'공개 웹에서 검색하고 출처 확인'}
         onClick={()=>setWebSearchEnabled(!webSearchEnabled)}><Globe2 size={14}/>웹 검색</Button>}
       {executionMode==='agent'&&!piWebEnabled&&<ExecutionPermissions active={active} open={permissionOpen} onOpenChange={open=>{setPermissionOpen(open);if(open){setShowSettings(false)}}} onError={setError} onChanged={label=>setCommandInfo(t('chat.perm.changed',{label}))}/>}

       <ReasoningSelect value={reasoningEffort} onChange={effort=>{setReasoningEffort(effort);setThinkingEnabled(effort!=='none')}} model={selectedModel} requireCatalog={piWebEnabled||selectedProvider?.kind==='codex'} defaultLabel={executionMode==='agent'&&activeAgent?.reasoningEffort?`에이전트 설정 (${activeAgent.reasoningEffort})`:t('chat.reasoningAuto')} className="chat-reasoning !h-7 !w-auto !border-0 !bg-transparent !py-1 !pl-1.5 !pr-6 !text-[11px] !font-semibold !text-[#5C544A]"/>

       <ConversationSettings open={showSettings} onOpenChange={open=>{setShowSettings(open);if(open){setPermissionOpen(false)}}} showReasoning={showReasoning} setShowReasoning={setShowReasoning} reasoningKo={reasoningKo} setReasoningKo={setReasoningKo} thinkingEnabled={thinkingEnabled} setThinkingEnabled={setThinkingEnabled} canDisableThinking={canDisableThinking} reasoningEffort={reasoningEffort} setReasoningEffort={setReasoningEffort} toolsEnabled={executionMode==='agent'&&toolsEnabled} setToolsEnabled={value=>{if(value)setExecutionMode('agent');setToolsEnabled(value)}} autoLearn={executionMode==='agent'&&autoLearn} setAutoLearn={value=>{if(value)setExecutionMode('agent');setAutoLearn(value)}} learning={learning} learnDisabled={!current||Boolean(selectedSession?.roomId)||busy} nativePi={piWebEnabled} onLearn={learnSession}/>
      </div>
      <div className="ml-auto flex items-center gap-2">
       <span className="hidden text-[10px] text-ink-subtle sm:inline">{t('chat.enterHint')}</span>
       {piWebEnabled&&(busy||piBusy)&&<><Button type="button" variant="ghost" disabled={!input.trim()||!current||draftFiles.length>0} onClick={()=>void queuePi('steer')}>방향 수정</Button><Button type="button" variant="ghost" disabled={!input.trim()||!current||draftFiles.length>0} onClick={()=>void queuePi('followUp')}>후속 요청</Button></>}
        {busy||piBusy?<Button className="conversation-composer-send !bg-rose-600 hover:!bg-rose-700" type="button" onClick={()=>void stopChat()} disabled={stopping} title={stopping?t('chat.stopping'):t('chat.stop')} aria-label={stopping?t('chat.stopping'):t('chat.stop')}>{stopping?<LoaderCircle size={18} className="animate-spin"/>:<Square size={18} fill="currentColor"/>}</Button>
       :<Button className="conversation-composer-send" disabled={stopping||Boolean(selectedSession?.roomId)||(Boolean(current)&&sessions.loading)||(!input.trim()&&!draftFiles.length)} type="submit" title={t('chat.send')}><ArrowUp size={19}/></Button>}
      </div>
     </div>
    </form></div>
   </div></div>
  </div>
 </div>
}
