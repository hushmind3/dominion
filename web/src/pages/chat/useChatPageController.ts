import {resolveConversationRoute} from '../../features/conversations/resolveRoute'
import {ConversationComposer,ComposerSendButton} from '../../components/chat/ConversationComposer'
import {ChatWelcome} from '../../components/chat/ChatWelcome'
import {McpQuickConnect} from '../../components/chat/McpQuickConnect'
import {ConversationTargetPicker} from '../../components/chat/ConversationTargetPicker'
import {ConversationSettings} from '../../components/ConversationSettings'
import {ChatMessageView} from '../../components/chat/ChatMessageView'
import {ChatRichText} from '../../components/ChatRichText'
import {usePersistentConversationToggle,usePersistentReasoningEffort,usePersistentKoreanReasoning} from '../../hooks/usePersistentConversationPreference'
import {compatibleConversationEffort,nextReasoningDisplayState} from '../../conversationPreferences'
import {ExecutionPermissionsSetting} from '../../components/ExecutionPermissions'
import {createPortal} from 'react-dom'
import {Button} from '../../components/Primitives'
import {FormEvent,useEffect,useLayoutEffect,useRef,useState,type ChangeEvent,type KeyboardEvent} from 'react'
import {ArrowDown,ArrowRight,ArrowUp,BrainCircuit,Check,ChevronRight,CircleHelp,Copy,Menu,LoaderCircle,Paperclip,ShieldAlert,Sparkles,Square,TerminalSquare,Wrench,X} from 'lucide-react'
import {Agent,Approval,ChatMessage,ChatSession,Provider,del,get,post,resolveApproval,streamChat,uploadAttachment} from '../../api'
import {Action,refresh,useRemote} from '../../components/UI'
import {SlashMenu,slashCandidates,slashCommandLabel,slashCommands,type SlashChoice} from '../../components/SlashMenu'
import {registryLaunch,parseMcpQuickCommand,standardMcpDestination,findInstalledMcp,discoveryForMcp,type InstalledMcp,type RegistryMcp,type McpAvailableTool} from '../../features/mcp/quickCommands'
import {ReasoningSelect,reasoningOptions} from '../../components/ReasoningSelect'
import {useProviderModels} from '../../hooks/useProviderModels'
import {useTranscriptScroll} from '../../hooks/useTranscriptScroll'
import {useChatDraft} from '../../hooks/useChatDraft'
import {useJob,jobFinished,type JobState} from '../../hooks/useJob'
import {t,useLocale} from '../../i18n'
import {translateError} from '../../i18n/errors'
import {LearningResult,LearningJob,ModelOverride,PendingImage,OptimisticOwner,ATTACH_ALLOWED,ATTACH_LIMIT} from './contracts'

export function useChatPageController({sessionId,initialAgent,initialProvider,initialModel,onSession,openModels,openSettings,openExtensions,switchMode,settingsTarget,active=true,onOpenNavigation,newConversationRevision=0}:{sessionId?:string;initialAgent?:string;initialProvider?:string;initialModel?:string;onSession:(x:string|undefined)=>void;openModels:()=>void;openSettings:()=>void;openExtensions:()=>void;switchMode:(mode:'chat'|'rooms')=>void;settingsTarget?:HTMLElement|null;active?:boolean;onOpenNavigation?:()=>void;newConversationRevision?:number}){
 const loc=useLocale()
 const legacyMcpRuntime=useRemote<{available:boolean}>('/api/mcp/runtime',{available:false},active)
 const sessions=useRemote<ChatSession[]>('/api/sessions',[],active);
 const agents=useRemote<Agent[]>('/api/agents',[],active);
 const providers=useRemote<Provider[]>('/api/providers',[],active);
 const current=sessionId;
 const selectedSession=sessions.value.find(session=>session.id===current);
 const transcript=useRemote<ChatMessage[]>(current?'/api/sessions/'+encodeURIComponent(current)+'/messages':null,[],active);
 const messages=transcript.value
 const approvals=useRemote<Approval[]>('/api/approvals',[],active);
 const [input,setInput,adoptNewSession]=useChatDraft(current);
 const [pickerRevision,setPickerRevision]=useState(0);
 const chooseAI=()=>setPickerRevision(value=>value+1);
 const [agentChoice,setAgentChoice]=useState<{scope?:string;id:string}>();
 const [chatModeOverride,setChatModeOverride]=useState<{scope?:string;mode:'chat'|'agent'}>();
 const [override,setOverride]=useState<ModelOverride>();
 const defaultAgent=agents.value.find(agent=>agent.id==='default')||agents.value.find(agent=>agent.name==='기본값')||agents.value.find(agent=>agent.id==='general');
 const agentMode=(chatModeOverride&&chatModeOverride.scope===current?chatModeOverride.mode:
  current?(selectedSession?.agentId?'agent':'chat'):(initialAgent?'agent':'chat'))==='agent';
 const agentId=agentMode?((agentChoice?.scope===current?agentChoice?.id:undefined)??selectedSession?.agentId??(!current?initialAgent:undefined)??defaultAgent?.id??''):'';
 const activeAgent=agents.value.find(agent=>agent.id===agentId);
 const manual=override&&override.scope===current?override:
  !current&&initialProvider?{providerId:initialProvider,model:initialModel??''}:undefined;
 const restoringRoute=sessions.loading&&!manual&&!activeAgent;
 const route=resolveConversationRoute({providers:providers.value,sessions:sessions.value,session:selectedSession,
  agent:activeAgent,manual,restoring:restoringRoute});
 const {providerId,model,provider:selectedProvider,providers:enabledProviders}=route;
 const catalogue=useProviderModels(route.configured?providerId:'',active);
 const {value:models,error:modelError}=catalogue;
 const selectedModel=models.find(item=>item.id===model);
 useEffect(()=>{
  if(!model&&!catalogue.loading&&!catalogue.error&&models.length){
   const choice=models.find(item=>item.isDefault)||models[0];
   setOverride({scope:current,providerId,model:choice.id});
  }
 },[model,catalogue.loading,catalogue.error,models,providerId,current]);
 const canDisableThinking=selectedProvider?.kind!=='codex'||reasoningOptions(selectedModel,true).includes('none');
 const setRoute=(providerId:string,model:string)=>setOverride({scope:current,providerId,model});
 useEffect(()=>{if(!current){setOverride(undefined);setAgentChoice(undefined)}},[initialAgent,initialProvider,initialModel]);
 const [turnSession,setTurnSession]=useState<string>();
 const [savedMessageId,setSavedMessageId]=useState<string>();
 const [optimisticOwner,setOptimisticOwner]=useState<OptimisticOwner>();
 const [approvalBusy,setApprovalBusy]=useState(false);
 const [liveApproval,setLiveApproval]=useState<Approval|null>(null);
 const [learningJob,setLearningJob]=useState<{id:string;scope:string}>();
 const job=useJob<LearningJob>(learningJob?'/api/jobs/'+encodeURIComponent(learningJob.id):null);
 const approval=(liveApproval?.sessionId===current?liveApproval:null)||
  approvals.value.find(item=>item.sessionId===current&&item.status==='pending');
 const [dismissedError,setDismissedError]=useState<{session?:string;message:string}>();
 const [error,setError]=useState(''),[busy,setBusy]=useState(false),[live,setLive]=useState(''),[thought,setThought]=useState(''),[thinking,setThinking]=useState(false),[toolStatus,setToolStatus]=useState('');

 const [reasoningKo,setReasoningKo]=usePersistentKoreanReasoning();
 const [showReasoning,setShowReasoning]=usePersistentConversationToggle('showReasoning');
 const [toolsEnabled,setToolsEnabled]=usePersistentConversationToggle('toolsEnabled');
 const [thinkingEnabled,setThinkingEnabled]=usePersistentConversationToggle('thinkingEnabled');
 const [autoLearn,setAutoLearn]=usePersistentConversationToggle('autoLearn');
 const [reasoningEffort,setReasoningEffort]=usePersistentReasoningEffort();
 // A model without the 'none' tier cannot honor the off switch. Keep the
 // owner's stored preference so switching back does not silently erase it.
 const effectiveReasoningEffort=compatibleConversationEffort(
  reasoningEffort,reasoningOptions(selectedModel,selectedProvider?.kind==='codex')
 );
 const effectiveThinkingEnabled=!canDisableThinking||thinkingEnabled;
 const [learning,setLearning]=useState(false);
 const [slashOpen,setSlashOpen]=useState(false),[slashActive,setSlashActive]=useState(0),[commandInfo,setCommandInfo]=useState('');
 const [mcpQuickOpen,setMcpQuickOpen]=useState(false);
 const [mcpInstalled,setMcpInstalled]=useState<InstalledMcp[]>([]);
 const [mcpResults,setMcpResults]=useState<RegistryMcp[]>([]);
 const [mcpQuickBusy,setMcpQuickBusy]=useState(false);
 const [mcpNotice,setMcpNotice]=useState('');
 const [mcpLastQuery,setMcpLastQuery]=useState('');
 const inputRef=useRef<HTMLTextAreaElement>(null);
 // Refit restored and newly typed drafts; a session switch does not emit an
 // input event and can otherwise leave multiline drafts visually clipped.
 useLayoutEffect(()=>{
  const el=inputRef.current;
  if(!el)return;
  el.style.height='auto';
  el.style.height=Math.min(el.scrollHeight,180)+'px';
 },[current,input]);
 const imageInputRef=useRef<HTMLInputElement>(null);
 const [pendingImages,setPendingImages]=useState<PendingImage[]>([]);
 const [uploading,setUploading]=useState(false);
 const pendingImagesRef=useRef<PendingImage[]>([]);
 pendingImagesRef.current=pendingImages;
 useEffect(()=>()=>{pendingImagesRef.current.forEach(item=>URL.revokeObjectURL(item.preview))},[]);
 const onPickImages=(event:ChangeEvent<HTMLInputElement>)=>{
  const files=Array.from(event.target.files??[]);
  event.target.value='';
  if(!files.length)return;
  if(files.some(file=>!ATTACH_ALLOWED.includes(file.type))){setError(t('chat.attachOnlyImages'));return}
  if(pendingImages.length+files.length>ATTACH_LIMIT){setError(t('chat.attachLimit'));return}
  setPendingImages(previous=>[...previous,...files.map(file=>({
   key:`${file.name}:${file.lastModified}:${Math.random().toString(36).slice(2)}`,
   file,preview:URL.createObjectURL(file),
  }))]);
 };
 const discardPendingImages=()=>setPendingImages(previous=>{
  previous.forEach(item=>URL.revokeObjectURL(item.preview));
  return [];
 });
 const removeImage=(key:string)=>{
  setPendingImages(previous=>{
   const target=previous.find(item=>item.key===key);
   if(target)URL.revokeObjectURL(target.preview);
   return previous.filter(item=>item.key!==key);
  });
 };
 const stream=useRef<AbortController|null>(null);
 // Keep the same logical turn key when a disconnected request is retried.
 // The Rust session lease then refuses a duplicate owner write or tool effect.
 const pendingTurn=useRef<{scope?:string;text:string;id:string}|null>(null);
 const streamBuffer=useRef({text:'',reasoning:'',frame:0});
 const clearStreamBuffer=()=>{
  const pending=streamBuffer.current;
  if(pending.frame)cancelAnimationFrame(pending.frame);
  pending.frame=0;pending.text='';pending.reasoning='';
 };
 const flushStreamBuffer=()=>{
  const pending=streamBuffer.current;
  if(pending.frame)cancelAnimationFrame(pending.frame);
  pending.frame=0;
  const text=pending.text,reasoning=pending.reasoning;
  pending.text='';pending.reasoning='';
  if(text)setLive(previous=>previous+text);
  if(reasoning)setThought(previous=>previous+reasoning);
 };
 const queueStreamDelta=(kind:'text'|'reasoning',delta:string)=>{
  if(!delta)return;
  const pending=streamBuffer.current;
  pending[kind]+=delta;
  if(!pending.frame)pending.frame=requestAnimationFrame(flushStreamBuffer);
 };
 const activeTurnSession=useRef<string|undefined>(undefined);
 const stoppingRef=useRef(false);
 const [stopping,setStopping]=useState(false);
 // Pending attachments must never follow a sidebar/browser-history switch to
 // another conversation. The first send adopting a new session is not a switch.
 const attachmentScope=useRef(current);
 useLayoutEffect(()=>{
  if(attachmentScope.current===current)return;
  const previous=attachmentScope.current;
  attachmentScope.current=current;
  if(previous===undefined&&activeTurnSession.current===current)return;
  discardPendingImages();
 },[current]);
 const view=useRef(current);
 view.current=current;
 const viewingTurn=turnSession===current&&(!savedMessageId||!messages.some(message=>message.id===savedMessageId));
 const lastSeenOwnerIndex=optimisticOwner?.lastSeenMessageId
  ?messages.findIndex(message=>message.id===optimisticOwner.lastSeenMessageId):-1;
 const ownerReceived=Boolean(optimisticOwner&&messages.some((message,index)=>
  optimisticOwner.persistedId
   ?message.id===optimisticOwner.persistedId
   :index>lastSeenOwnerIndex&&message.role==='user'&&message.content===optimisticOwner.content));
 const showOptimisticOwner=Boolean(optimisticOwner?.sessionId===current&&!ownerReceived&&(busy||optimisticOwner?.persistedId||savedMessageId));
 const slashItems=slashOpen?slashCandidates(input,agents.value,models,legacyMcpRuntime.value.available):[];
 const transcriptRevision=JSON.stringify([messages.at(-1)?.id,messages.length,showOptimisticOwner,busy&&viewingTurn,viewingTurn?live.length:0,viewingTurn?thought.length:0,viewingTurn?toolStatus:'',approval?.id]);
 const alertMessage=error||transcript.error||translateError(job.error||'');
 const visibleAlert=alertMessage&&!(dismissedError?.session===current&&dismissedError?.message===alertMessage)?alertMessage:'';
 const [moreBelow,setMoreBelow]=useState(false);
 const {scrollRef,onScroll,jumpDown}=useTranscriptScroll(current,transcriptRevision,setMoreBelow);
 useEffect(()=>()=>{stream.current?.abort();clearStreamBuffer()},[]);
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
   const response=await post<{jobId?:string;result?:LearningResult;message?:string}>('/api/sessions/'+current+'/learn',{});
   if(response.jobId){queued=true;setLearningJob({id:response.jobId,scope:current});return;}
   if(view.current===current){
    if(response.message)setCommandInfo(response.message);
    else if(response.result)reportLearning(response.result);
   }
  }catch(e){if(view.current===current)setError((e as Error).message)}
  finally{if(!queued)setLearning(false)}
 };
 const chooseAgent=(id:string)=>{setAgentChoice({scope:current,id});setChatModeOverride({scope:current,mode:'agent'});setOverride(undefined)};
 const pickSession=(s:ChatSession)=>{
  onSession(s.id);setAgentChoice(undefined);setChatModeOverride(undefined);setOverride(undefined);
  setDismissedError(undefined);setError('');setCommandInfo('');setSlashOpen(false);
 };
 const resetLocal=()=>{
  onSession(undefined);setAgentChoice(undefined);setChatModeOverride(undefined);setOverride(undefined);
  discardPendingImages();
  if(!current)setInput('');
  setDismissedError(undefined);setError('');setCommandInfo('');setSlashOpen(false);
  inputRef.current?.focus({preventScroll:true});
 };
 // A browser abort alone leaves the native model running. First wait for
 // the server's cancellation acknowledgement AND native session release, then
 // close the local SSE reader and unblock the composer.
 const stopChat=async()=>{
  if(stoppingRef.current)return;
  const id=activeTurnSession.current??current;
  const controller=stream.current;
  if(!id){
   if(controller){
    controller.abort();stream.current=null;clearStreamBuffer();
    // No session exists yet, so the owner prompt cannot be recovered from
    // SQLite. Return it to the draft before dismissing the optimistic bubble.
    if(optimisticOwner&&optimisticOwner.sessionId===undefined)
     setInput(previous=>previous.trim()?previous:optimisticOwner.content);
    setOptimisticOwner(undefined);
    pendingTurn.current=null;
    setBusy(false);setLive('');setThought('');setToolStatus('');setTurnSession(undefined);
    setCommandInfo(t('chat.stopped'));
   }else setError(t('chat.cmd.noSessionStop'));
   return;
  }
  stoppingRef.current=true;setStopping(true);setError('');
  try{
   const outcome=await post<{cancelled:boolean;stopped:boolean}>('/api/sessions/'+encodeURIComponent(id)+'/cancel',{});
   if(!outcome.stopped)throw Error(t('chat.stopPending'));
   // A STOP must preserve already streamed text, even when the native
   // execution was cancelled before the assistant answer was saved.
   if(controller)flushStreamBuffer();
   // STOP during attachment upload or before the owner-save acknowledgment
   // must keep the unsent prompt available. A retry reuses clientTurnId, so
   // an already-persisted operation still cannot run twice.
   if(optimisticOwner?.sessionId===id&&!optimisticOwner.persistedId)
    setInput(previous=>previous.trim()?previous:optimisticOwner.content);
   controller?.abort();
   if(stream.current===controller){
    stream.current=null;activeTurnSession.current=undefined;
    setBusy(false);setLiveApproval(null);setToolStatus('');
   }
   refresh('/api/sessions','/api/approvals','/api/sessions/'+encodeURIComponent(id)+'/messages','/api/sessions/'+encodeURIComponent(id)+'/usage');
   setCommandInfo(outcome.cancelled||controller?t('chat.stopped'):t('chat.cmd.nothingRunning'));
  }catch(e){
   setError(translateError((e as Error).message));
  }finally{
   stoppingRef.current=false;setStopping(false);
  }
 };
 // MCP management stays in the native MCP registry/API rather than creating
 // a second plugin runtime. Tool discovery proves a connection; saving alone does not.
 const loadQuickMcp=async()=>{
  const items=await get<InstalledMcp[]>('/api/mcp');
  setMcpInstalled(items);
  return items;
 };
 const verifyQuickMcp=async(record:InstalledMcp)=>{
  try{
   const discovered=await get<McpAvailableTool[]>('/api/mcp/discover');
   const {tools:own,error:failure}=discoveryForMcp(discovered,record.id);
   setMcpNotice(failure
    ?record.name+' · 연결 실패: '+failure
    :own.length
     ?record.name+' · 연결 성공 · '+own.length+'개 도구 사용 가능'
     :record.name+' · 등록 완료. 서버에서 사용 가능한 도구가 발견되지 않았습니다.');
  }catch(e){setMcpNotice(record.name+' · 등록 완료. 연결 확인 실패: '+(e as Error).message);}
 };
 const registerQuickMcp=async(entry:RegistryMcp)=>{
  if(mcpQuickBusy)return;
  setMcpQuickOpen(true);setMcpQuickBusy(true);setMcpNotice('MCP 연결 정보를 확인하는 중…');
  try{
   const existing=await loadQuickMcp();
   if(existing.some(record=>record.name.toLocaleLowerCase()===entry.name.toLocaleLowerCase()))
    throw Error('이미 등록된 MCP입니다: '+entry.name);
   const launch=registryLaunch(entry);
   if(!launch)throw Error('이 항목은 설치 버전 또는 필수 설정을 확인해야 합니다. 연결 관리에서 직접 설정하세요.');
   if(launch.transport==='stdio'&&!window.confirm(entry.name+' 외부 프로그램을 실행합니다.\n'+[launch.command,...launch.args].join(' ')+'\n계속하시겠습니까?')){
    setMcpNotice('설치를 취소했습니다.');return;
   }
   const payload={name:entry.name,...launch,enabled:true};
   const saved=await post<InstalledMcp>('/api/mcp',payload);
   await loadQuickMcp();
   refresh('/api/mcp','/api/tools');
   setMcpNotice(saved.name+' · 등록 완료. 실제 연결을 확인하는 중…');
   await verifyQuickMcp(saved);
  }catch(e){setMcpNotice('MCP 연결 실패: '+(e as Error).message);}
  finally{setMcpQuickBusy(false);}
 };
 const toggleQuickMcp=async(record:InstalledMcp,enabled:boolean)=>{
  if(mcpQuickBusy)return;
  setMcpQuickBusy(true);
  try{
   await post('/api/mcp',{...record,enabled});
   await loadQuickMcp();refresh('/api/mcp','/api/tools');
   setMcpNotice(record.name+' · '+(enabled?'활성화했습니다.':'비활성화했습니다.'));
  }catch(e){setMcpNotice('변경 실패: '+(e as Error).message);}
  finally{setMcpQuickBusy(false);}
 };
 const removeQuickMcp=async(record:InstalledMcp)=>{
  if(mcpQuickBusy||!window.confirm(record.name+' MCP 연결을 삭제하시겠습니까?'))return;
  setMcpQuickBusy(true);
  try{
   await del('/api/mcp/'+encodeURIComponent(record.id));
   await loadQuickMcp();refresh('/api/mcp','/api/tools');
   setMcpNotice(record.name+' · 연결을 삭제했습니다.');
  }catch(e){setMcpNotice('삭제 실패: '+(e as Error).message);}
  finally{setMcpQuickBusy(false);}
 };
 const executeMcpCommand=async(input:string)=>{
  const action=parseMcpQuickCommand(input);
  if(action.kind==='invalid')throw Error(action.message);
  const runtime=await get<{available:boolean}>('/api/mcp/runtime');
  if(runtime.available!==true){
   const destination=standardMcpDestination(action);
   if(destination){window.location.hash=destination;return}
   if(action.kind==='help'){setCommandInfo('/mcp · 확장 마켓 /mcp search 검색어 · 서버 레지스트리 /mcp list · 설치된 확장');return}
   throw Error('기본 MCP 엔진은 분리되었습니다. /mcp list에서 설치된 커넥터의 설정과 도구를 관리하세요.');
  }
  setMcpQuickOpen(true);
  if(action.kind==='add'){await registerQuickMcp({name:action.name,url:action.url});return;}
  setMcpQuickBusy(true);
  try{
   const items=await loadQuickMcp();
   if(action.kind==='open'||action.kind==='list'){
    setMcpNotice('등록된 MCP '+items.length+'개 · 검색으로 새 서버를 연결할 수 있습니다.');return;
   }
   if(action.kind==='help'){
    setMcpNotice('/mcp search 검색어 · /mcp add 이름 https://주소 · /mcp list · /mcp enable 이름 · /mcp disable 이름 · /mcp remove 이름');return;
   }
   if(action.kind==='search'){
    setMcpLastQuery(action.query);
    setMcpResults([]);
    setMcpNotice('공식 MCP 레지스트리에서 검색 중…');
    const results=await get<RegistryMcp[]>('/api/mcp/catalog?q='+encodeURIComponent(action.query));
    setMcpResults(results);
    setMcpNotice(results.length?results.length+'개 검색됨 · 연결할 MCP를 선택하세요.':'검색 결과가 없습니다.');
    return;
   }
   const target=findInstalledMcp(items,action.name);
   if(!target)throw Error('MCP가 없거나 이름이 중복됩니다. 연결 관리에서 대상을 직접 선택하세요: '+action.name);
   if(action.kind==='remove'){
    if(!window.confirm(target.name+' MCP 연결을 삭제하시겠습니까?')){setMcpNotice('삭제를 취소했습니다.');return;}
    await del('/api/mcp/'+encodeURIComponent(target.id));
    await loadQuickMcp();refresh('/api/mcp','/api/tools');
    setMcpNotice(target.name+' · 연결을 삭제했습니다.');return;
   }
   await post('/api/mcp',{...target,enabled:action.kind==='enable'});
   await loadQuickMcp();refresh('/api/mcp','/api/tools');
   setMcpNotice(target.name+' · '+(action.kind==='enable'?'활성화했습니다.':'비활성화했습니다.'));
  }catch(e){setMcpNotice('MCP 명령 실패: '+(e as Error).message);}
  finally{setMcpQuickBusy(false);}
 };
 const executeCommand=async(text:string)=>{
  const found=text.trim().match(/^\/([a-zA-Z]+)(?:\s+([\s\S]*))?$/);
  if(!found){setError(t('chat.cmd.invalid'));return;}
  const name=found[1].toLowerCase(),arg=(found[2]||'').trim();
  if(!slashCommands.some(x=>x.key===name)){setError(t('chat.cmd.unknown',{name}));return;}
  if(['name','model','agent','goal'].includes(name)&&!arg){
   setInput('/'+name+' ');setSlashOpen(name==='model'||name==='agent');inputRef.current?.focus({preventScroll:true});return;
  }
  setError('');setCommandInfo('');setInput('');setSlashOpen(false);
  try{
   if(name==='new'){resetLocal();setCommandInfo(t('chat.cmd.new'));return;}
   if(name==='history'){onOpenNavigation?.();await sessions.reload();setCommandInfo(t('chat.cmd.history'));return;}
   if(name==='model'){
    const found=models.find(x=>x.id===arg);if(!found)throw Error(t('chat.cmd.modelMissing',{model:arg}));
    setRoute(providerId,found.id);setCommandInfo(t('chat.cmd.modelSwitched',{model:found.id}));return;
   }
   if(name==='agent'){
    const found=agents.value.find(x=>x.id===arg);if(!found)throw Error(t('chat.cmd.agentMissing',{agent:arg}));
    chooseAgent(found.id);setCommandInfo(t('chat.cmd.agentSwitched',{agent:found.name}));return;
   }
   if(name==='think'){
    const enabled=nextReasoningDisplayState(arg,showReasoning);
    if(enabled===null)throw Error('사용법: /think on 또는 /think off');
    setShowReasoning(enabled);setThinking(enabled);
    setCommandInfo(t('chat.cmd.thinking',{state:enabled?t('chat.cmd.on'):t('chat.cmd.off')}));return;
   }
   if(name==='help'){setCommandInfo(slashCommands.map(x=>x.command+' · '+slashCommandLabel(x,loc).name).join('\n')+(legacyMcpRuntime.value.available?'\n/mcp search 검색어 · /mcp add 이름 https://주소 · /mcp enable/disable/remove 이름':'\n/mcp search 검색어 · /mcp list'));return;}
   if(name==='stop'){await stopChat();return;}
   if(name==='status'){
    const state=await get<{agents:number;providers:number;jobs:number;executions:number}>('/api/status');
    setCommandInfo(t('chat.cmd.status',{agents:state.agents,providers:state.providers,executions:state.executions,jobs:state.jobs}));return;
   }
   if(name==='tools'){
    const found=await get<{name:string}[]>('/api/tools');
    setCommandInfo(t('chat.cmd.tools',{count:found.filter(x=>x.name).length,list:found.filter(x=>x.name).map(x=>x.name).join(' · ')}));return;
   }
   if(name==='mcp'){await executeMcpCommand(arg);return;}
   if(name==='goal'){
    const job=await post<{id:string}>('/api/jobs',{kind:'prompt',input:{
     prompt:arg,toolsEnabled,toolsExecutionEnabled:toolsEnabled,
     ...(agentMode&&agentId?{agentId}:{}),
     ...(providerId?{providerId}:{}),...(model?{model}:{}),
     ...(current?{sessionId:current}:{})
    }});
    if(!job?.id)throw Error('작업 접수 응답에 실행 ID가 없습니다.');
    setCommandInfo('자율 작업이 접수됐습니다 · '+job.id+' · /workflows로 진행 상태를 확인하세요.');
    refresh('/api/jobs');return;
   }
   if(name==='workflows'){window.location.hash='#/tasks';return;}
   if(['skills','memory','agents','settings'].includes(name)){
    const route=name==='skills'?'extensions':name==='agents'?'prompts?view=personas':name;
    window.location.hash='#/'+route;return;
   }
   if(!current)throw Error(t('chat.cmd.noSession'));
   if(name==='name'){
    await post('/api/sessions/'+current+'/rename',{title:arg});await sessions.reload();
    setCommandInfo(t('chat.cmd.renamed',{name:arg}));return;
   }
   if(name==='clear'){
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
    setCommandInfo(t('chat.cmd.compacted',{summarized:result.summarized,remaining:result.remaining}));return;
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
  e?.preventDefault();const text=input.trim();
  if(!text&&!pendingImages.length)return;
  if(text.startsWith('/')){
   if(busy&&text!=='/stop')return;
   await executeCommand(text);return;
  }
  if(stream.current||stoppingRef.current||selectedSession?.roomId||(current&&sessions.loading))return;
  if(providerId&&!selectedProvider){setError(t('chat.err.agentApi'));return;}
  if(!providerId||!route.configured){chooseAI();return;}
  if(!model){setError(t('chat.err.pickModel'));return;}
  const previousTurn=pendingTurn.current;
  const clientTurnId=previousTurn&&previousTurn.scope===current&&previousTurn.text===text
   ?previousTurn.id
   :typeof crypto!=='undefined'?crypto.randomUUID?.():undefined;
  if(clientTurnId)pendingTurn.current={scope:current,text,id:clientTurnId};
  const controller=new AbortController();
  clearStreamBuffer();
  stream.current=controller;
  activeTurnSession.current=current;
  setTurnSession(current);setSavedMessageId(undefined);
  setOptimisticOwner({sessionId:current,content:text,lastSeenMessageId:messages.at(-1)?.id});
  setBusy(true);setDismissedError(undefined);setError('');setCommandInfo('');setLive('');setThought('');setSlashOpen(false);setToolStatus('');
  jumpDown();
  let id=current;
  let streamStarted=false;
  let serverTerminal=false;
  let ownerSaved=false;
  // Retain local image previews until the owner turn is durably recorded.
  // Failed uploads and rejected requests must be retryable without reselecting files.
  let releasedSentImages=false;
  const releaseSentImages=()=>{
   if(releasedSentImages||!pendingImages.length)return;
   releasedSentImages=true;
   const sentKeys=new Set(pendingImages.map(item=>item.key));
   pendingImages.forEach(item=>URL.revokeObjectURL(item.preview));
   setPendingImages(previous=>previous.filter(item=>!sentKeys.has(item.key)));
  };
  try{
   if(!id){
    const session=await post<ChatSession>('/api/sessions',{title:t('chat.sessionTitle'),agentId:agentMode?agentId:undefined,
     providerId:agentMode?manual?.providerId:providerId,model:agentMode?manual?.model:model});
    if(controller.signal.aborted)return;
    id=session.id;
    if(clientTurnId&&pendingTurn.current?.id===clientTurnId)pendingTurn.current.scope=id;
    activeTurnSession.current=id;
    if(view.current===current){
     adoptNewSession(id,text);
     onSession(id);setTurnSession(id);
     setOptimisticOwner(previous=>previous?.content===text?{...previous,sessionId:id}:previous);
     setChatModeOverride({scope:id,mode:agentMode?'agent':'chat'});
     if(agentMode&&agentId)setAgentChoice({id:agentId,scope:id});
     if(manual)setOverride({...manual,scope:id});
    }
    void sessions.reload();
   }
   // A background turn must never clear the draft of another selected chat.
   if(view.current===current||view.current===id){
    setInput(previous=>previous.trim()===text?'':previous);
   }
   if(inputRef.current)inputRef.current.style.height='';
   let attachmentIds:string[]|undefined;
   if(pendingImages.length){
    setUploading(true);
    try{
     const uploaded=await Promise.all(pendingImages.map(item=>uploadAttachment({sessionId:id!},item.file,controller.signal)));
     if(controller.signal.aborted)return;
     attachmentIds=uploaded.map(item=>item.id);
    }finally{
     setUploading(false);
    }
   }
   streamStarted=true;
   await streamChat({
    sessionId:id,clientTurnId,agentId:agentMode?agentId:undefined,mode:agentMode||toolsEnabled?'agent':'chat',
    providerId:agentMode?manual?.providerId:providerId,model:agentMode?manual?.model:model,input:text,
    toolsEnabled,toolsExecutionEnabled:toolsEnabled,autoLearning:agentMode&&autoLearn,attachmentIds,
    reasoningLanguage:reasoningKo?'ko':'original',reasoningEffort:effectiveReasoningEffort||undefined,thinking:selectedProvider?.kind==='codex'?(effectiveReasoningEffort==='none'?false:canDisableThinking?effectiveThinkingEnabled:undefined):effectiveThinkingEnabled,
   },event=>{
    if(controller.signal.aborted||stoppingRef.current||stream.current!==controller)return;
    if(event.type==='owner_saved'){
     ownerSaved=true;
     if(pendingTurn.current?.id===clientTurnId)pendingTurn.current=null;
     releaseSentImages();
     setOptimisticOwner(previous=>previous&&previous.sessionId===id?{...previous,persistedId:String(event.messageId)}:previous);
     refresh('/api/sessions/'+encodeURIComponent(id!)+'/messages');
    }
    if(event.type==='assistant_saved'){
     if(pendingTurn.current?.id===clientTurnId)pendingTurn.current=null;
     releaseSentImages();flushStreamBuffer();setSavedMessageId(event.messageId);refresh('/api/sessions',...(id?['/api/sessions/'+encodeURIComponent(id)+'/messages']:[]));}
    if(event.type==='text')queueStreamDelta('text',event.text);
    if(event.type==='reasoning')queueStreamDelta('reasoning',event.text);
    if(event.type==='approval'){setLiveApproval({id:event.id,tool:event.tool,args:event.args,sessionId:id!,status:'pending'});void approvals.reload();}
    if(event.type==='tool_start'){setLiveApproval(null);setToolStatus(t('chat.tool.running',{name:event.name}));}
    if(event.type==='tool_end')setToolStatus(t('chat.tool.done',{name:event.name}));
    if(event.type==='tool_error')setToolStatus(t('chat.tool.error',{error:translateError(event.error)}));
    if(event.type==='goal_progress')setToolStatus(t('chat.tool.goal',{event:event.event,status:event.status}));
    if(event.type==='done')serverTerminal=true;
    if(event.type==='error'){serverTerminal=true;throw Error(event.message);}
   },controller.signal);
  }catch(e){
   if(!controller.signal.aborted&&view.current===id){
    let notice=translateError((e as Error).message);
    // A failed upload or pre-stream request cannot have persisted the owner
    // input. After SSE begins, reconcile against SQLite before offering retry:
    // blindly restoring it can duplicate an effectful agent instruction.
    if(!streamStarted){
     setInput(previous=>previous.trim()?previous:text);
     setOptimisticOwner(previous=>previous?.sessionId===id?undefined:previous);
    }else if(!ownerSaved&&id){
     let persisted:ChatMessage|undefined;
     let lookupFailed=false;
     try{
      const rows=await get<ChatMessage[]>('/api/sessions/'+encodeURIComponent(id)+'/messages');
      const oldId=messages.at(-1)?.id;
      const lastIndex=oldId?rows.findIndex(row=>row.id===oldId):-1;
      persisted=rows.find((row,index)=>row.role==='user'&&(
       clientTurnId&&row.metadata?.clientTurnId===clientTurnId||
       index>lastIndex&&row.metadata?.clientTurnId==null&&row.content===text
      ));
     }catch{lookupFailed=true;}
     if(view.current===id){
      if(persisted){
       if(pendingTurn.current?.id===clientTurnId)pendingTurn.current=null;
       releaseSentImages();
       setOptimisticOwner(previous=>previous&&previous.sessionId===id?{...previous,persistedId:persisted!.id}:previous);
      }else{
       setInput(previous=>previous.trim()?previous:text);
       setOptimisticOwner(previous=>previous?.sessionId===id?undefined:previous);
       if(lookupFailed||!serverTerminal)
        notice+=' · 실행 종료 여부를 확인하지 못했습니다. 재전송 전 대화 기록과 실행 상태를 확인하세요.';
      }
     }
    }
    if(view.current===id)setError(notice);
   }
  }finally{
   if(stream.current===controller){
    flushStreamBuffer();
    stream.current=null;activeTurnSession.current=undefined;
    refresh('/api/sessions',...(id?['/api/sessions/'+encodeURIComponent(id)+'/messages']:[]));
    setBusy(false);setLiveApproval(null);setToolStatus('');
    // Keep an unsaved partial answer visible after a provider/network failure.
    // The next send clears it; a successful save is replaced by the transcript.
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
 const emptyConversation=!messages.length&&!showOptimisticOwner&&!(busy&&viewingTurn);
 useEffect(()=>{if(!active){setSlashOpen(false)}},[active]);
 const lastNewConversation=useRef(0);
 useEffect(()=>{if(lastNewConversation.current!==newConversationRevision){lastNewConversation.current=newConversationRevision;resetLocal()}},[newConversationRevision]);
 return {sessionId,initialAgent,initialProvider,initialModel,onSession,openModels,openSettings,openExtensions,switchMode,settingsTarget,active,onOpenNavigation,newConversationRevision,loc,legacyMcpRuntime,sessions,agents,providers,current,selectedSession,transcript,messages,approvals,input,setInput,adoptNewSession,pickerRevision,setPickerRevision,chooseAI,agentChoice,setAgentChoice,chatModeOverride,setChatModeOverride,override,setOverride,defaultAgent,agentMode,agentId,activeAgent,manual,restoringRoute,route,providerId,model,selectedProvider,enabledProviders,catalogue,models,modelError,selectedModel,canDisableThinking,setRoute,turnSession,setTurnSession,savedMessageId,setSavedMessageId,optimisticOwner,setOptimisticOwner,approvalBusy,setApprovalBusy,liveApproval,setLiveApproval,learningJob,setLearningJob,job,approval,dismissedError,setDismissedError,error,setError,busy,setBusy,live,setLive,thought,setThought,thinking,setThinking,toolStatus,setToolStatus,reasoningKo,setReasoningKo,showReasoning,setShowReasoning,toolsEnabled,setToolsEnabled,thinkingEnabled,setThinkingEnabled,autoLearn,setAutoLearn,reasoningEffort,setReasoningEffort,effectiveReasoningEffort,effectiveThinkingEnabled,learning,setLearning,slashOpen,setSlashOpen,slashActive,setSlashActive,commandInfo,setCommandInfo,mcpQuickOpen,setMcpQuickOpen,mcpInstalled,setMcpInstalled,mcpResults,setMcpResults,mcpQuickBusy,setMcpQuickBusy,mcpNotice,setMcpNotice,mcpLastQuery,setMcpLastQuery,inputRef,imageInputRef,pendingImages,setPendingImages,uploading,setUploading,pendingImagesRef,onPickImages,discardPendingImages,removeImage,stream,pendingTurn,streamBuffer,clearStreamBuffer,flushStreamBuffer,queueStreamDelta,activeTurnSession,stoppingRef,stopping,setStopping,attachmentScope,view,viewingTurn,lastSeenOwnerIndex,ownerReceived,showOptimisticOwner,slashItems,transcriptRevision,alertMessage,visibleAlert,moreBelow,setMoreBelow,scrollRef,onScroll,jumpDown,reportLearning,learnSession,chooseAgent,pickSession,resetLocal,stopChat,loadQuickMcp,verifyQuickMcp,registerQuickMcp,toggleQuickMcp,removeQuickMcp,executeMcpCommand,executeCommand,chooseSlash,send,approve,appendKey,emptyConversation,lastNewConversation}
}
