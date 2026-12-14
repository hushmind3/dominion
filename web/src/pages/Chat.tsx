import {routeWithTools,type ConversationMode} from '../conversationRouting'
import {toolLabel,toolDescription} from '../toolPresentation'
import {ChatMessageView} from '../components/chat/ChatMessageView'
import {composerClass,composerControlsClass,composerInputClass,composerOptionsClass,composerSendClass,composerWrapClass,} from '../components/chat/uiClasses'
import {ConversationSettings} from '../components/ConversationSettings'
import {usePersistentConversationToggle,usePersistentReasoningEffort,usePersistentKoreanReasoning} from '../hooks/usePersistentConversationPreference'
import {compatibleConversationEffort,conversationThinking,resetConversationThinking} from '../conversationPreferences'
import {groupChatTurns} from '../utils/chatTurns'
import {ExecutionPermissions} from '../components/ExecutionPermissions'
import {ConversationSwitch} from '../components/WorkspaceShell'
import {VoiceButton} from '../components/VoiceButton'
import {Button,TextArea,SelectInput} from '../components/Primitives'
import {FormEvent,useEffect,useLayoutEffect,useMemo,useRef,useState,type ChangeEvent,type ClipboardEvent,type KeyboardEvent} from 'react'
import {ArrowDown,ArrowRight,ArrowUp,Check,ChevronDown,CircleHelp,Command,Cpu,HardDrive,Menu,Settings,LoaderCircle,Paperclip,Power,ShieldAlert,Square,TerminalSquare,X} from 'lucide-react'
import {Agent,Approval,ChatMessage,ChatSession,Provider,get,post,resolveApproval,streamChat,uploadAttachment} from '../api'
import {Action,Empty,Notice,StateTag,refresh,useRemote} from '../components/UI'
import {statusLabel} from '../components/StatusPill'
import {SlashMenu,slashCandidates,slashCommandLabel,slashCommands,type SlashChoice} from '../components/SlashMenu'
import {ModelPicker} from '../components/ModelPicker'
import {ReasoningSelect,reasoningOptions} from '../components/ReasoningSelect'
import {useProviderModels} from '../hooks/useProviderModels'
import {declaredImageSupport} from '../utils/modelVision'
import {clipboardImageFiles} from '../utils/clipboardImages'
import {formatRunEventDetail} from '../runEventPresentation'
import {useTranscriptScroll} from '../hooks/useTranscriptScroll'
import {useChatDraft} from '../hooks/useChatDraft'
import {useAnchoredPanel} from '../hooks/useAnchoredPanel'
import {useJob,jobFinished,type JobState} from '../hooks/useJob'
import {t,useLocale,type LocaleKey} from '../i18n'
import {HistorySidebar} from './chat/HistorySidebar'
import {LocalModelPanel,type InstalledModel,type LocalRuntime} from './chat/LocalModelPanel'
import {SessionUsage,type SessionUsageData} from './chat/SessionUsage'
import {EmptyChatState} from './chat/EmptyChatState'
import {LiveTurn} from './chat/LiveTurn'
import {translateError} from '../i18n/errors'

type LearningResult={memories:number;skill:boolean}
type LearningJob=JobState & {result?:LearningResult}
type ModelOverride={scope?:string;providerId:string;model:string}
type PendingImage={key:string;file:File;preview:string}
type OptimisticOwner={sessionId:string|undefined;content:string;lastSeenMessageId:string|undefined;persistedId?:string}
const ATTACH_ALLOWED=['image/png','image/jpeg','image/webp','image/gif']
const ATTACH_LIMIT=8
export function ChatPage({sessionId,initialAgent,initialProvider,initialModel,onSession,openModels,openSettings,switchMode,active=true}:{sessionId?:string;initialAgent?:string;initialProvider?:string;initialModel?:string;onSession:(x:string|undefined)=>void;openModels:()=>void;openSettings:()=>void;switchMode:(mode:'chat'|'rooms')=>void;active?:boolean}){
 const loc=useLocale()
 const sessions=useRemote<ChatSession[]>('/api/sessions',[],active);
 const agents=useRemote<Agent[]>('/api/agents',[],active);
 const providers=useRemote<Provider[]>('/api/providers',[],active);
 const [historyQuery,setHistoryQuery]=useState(''),[historyLimit,setHistoryLimit]=useState(20)
 const history=sessions.value.filter(session=>!session.roomId&&session.title.toLocaleLowerCase().includes(historyQuery.trim().toLocaleLowerCase()))
 const [preferredRoute,setPreferredRoute]=useState<{providerId:string;model:string}|undefined>(()=>{
  try{const saved=JSON.parse(localStorage.getItem('dominion.chat.model')||'null');if(typeof saved?.providerId==='string'&&typeof saved?.model==='string')return saved}catch{}
 })
 const current=sessionId;
 const selectedSession=sessions.value.find(session=>session.id===current);
 const transcript=useRemote<ChatMessage[]>(current?'/api/sessions/'+encodeURIComponent(current)+'/messages':null,[],active);
 const messages=transcript.value
 const turns=useMemo(()=>groupChatTurns(messages),[messages])
 const messageUsage=useMemo(()=>messages.reduce((sum,message)=>sum+(Number(message.metadata?.usage?.totalTokens)||0),0),[messages])
 const [serverUsage,setServerUsage]=useState<SessionUsageData>({});
 const approvals=useRemote<Approval[]>('/api/approvals',[],active);
 const [input,setInput,adoptNewSession]=useChatDraft(current);
 const [agentChoice,setAgentChoice]=useState<{scope?:string;id:string}>();
 const [chatModeOverride,setChatModeOverride]=useState<{scope?:string;mode:ConversationMode}>();
 const [override,setOverride]=useState<ModelOverride>();
 const defaultAgent=agents.value.find(agent=>agent.id==='default')||agents.value.find(agent=>agent.name==='기본값')||agents.value.find(agent=>agent.id==='general');
 const interactionMode:ConversationMode=(()=>{
  if(chatModeOverride&&chatModeOverride.scope===current)return chatModeOverride.mode
  try{const stored=localStorage.getItem('dominion.chat.mode.'+(current||'new'));if(stored==='chat'||stored==='auto'||stored==='agent')return stored}catch{}
  return (current?selectedSession?.agentId:initialAgent)?'agent':'auto'
 })();
 const agentMode=interactionMode==='agent';
 const autoMode=interactionMode==='auto';
 useEffect(()=>{if(chatModeOverride&&chatModeOverride.scope===current){try{localStorage.setItem('dominion.chat.mode.'+(current||'new'),chatModeOverride.mode)}catch{}}},[chatModeOverride,current]);
 const agentId=agentMode?((agentChoice?.scope===current?agentChoice?.id:undefined)??selectedSession?.agentId??(!current?initialAgent:undefined)??defaultAgent?.id??''):'';
 const activeAgent=agents.value.find(agent=>agent.id===agentId);
 const manual=override&&override.scope===current?override:
  !current&&initialProvider?{providerId:initialProvider,model:initialModel??''}:undefined;
 const enabledProviders=providers.value.filter(provider=>provider.enabled!==false);
 const sessionProvider=enabledProviders.find(provider=>provider.id===selectedSession?.providerId);
 const rememberedProvider=enabledProviders.find(provider=>provider.id===preferredRoute?.providerId)
 const providerId=manual?.providerId??(activeAgent?.providerId||sessionProvider?.id||rememberedProvider?.id||enabledProviders[0]?.id||'');
 const selectedProvider=enabledProviders.find(provider=>provider.id===providerId);
 const model=manual?.model||((activeAgent?.providerId===providerId?activeAgent.model:'')||
  (selectedSession?.providerId===providerId&&(!agentMode||selectedSession.agentId===agentId)?selectedSession.model:'')||(rememberedProvider?.id===providerId?preferredRoute?.model:'')||selectedProvider?.model||'');
 const catalogue=useProviderModels(providerId);
 const {value:models,error:modelError}=catalogue;
 const selectedModel=models.find(item=>item.id===model);
 const supportsImages=declaredImageSupport(selectedProvider,model)
 const imageProvider=enabledProviders.find(provider=>
  provider.model&&declaredImageSupport(provider,provider.model))
 const canDisableThinking=selectedProvider?.kind!=='codex'||reasoningOptions(selectedModel,true).includes('none');
 const setRoute=(providerId:string,model:string)=>{
  const route={providerId,model};setOverride({scope:current,...route});setPreferredRoute(route)
  try{localStorage.setItem('dominion.chat.model',JSON.stringify(route))}catch{}
 };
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
 const [error,setError]=useState(''),[busy,setBusy]=useState(false),[live,setLive]=useState(''),[thought,setThought]=useState(''),[thinking,setThinking]=useState(false),[showSettings,setShowSettings]=useState(false),[showHistory,setShowHistory]=useState(()=>{try{if(window.innerWidth<768)return false;return localStorage.getItem('dominion.chat.sidebar')!=='0'}catch{return true}}),[toolStatus,setToolStatus]=useState('');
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
 const [permissionOpen,setPermissionOpen]=useState(false);
 const [modelMenu,setModelMenu]=useState(false),[installed,setInstalled]=useState<InstalledModel[]>([]),[modelsLoading,setModelsLoading]=useState(false),[runtime,setRuntime]=useState<LocalRuntime>({status:'idle'}),[modelBusy,setModelBusy]=useState(''),[unloading,setUnloading]=useState(false),[learning,setLearning]=useState(false),[menuError,setMenuError]=useState('');
 const [slashOpen,setSlashOpen]=useState(false),[slashActive,setSlashActive]=useState(0),[commandInfo,setCommandInfo]=useState('');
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
 const addImages=(files:File[])=>{
  if(!files.length)return;
  if(files.some(file=>!ATTACH_ALLOWED.includes(file.type))){setError(t('chat.attachOnlyImages'));return}
  if(pendingImages.length+files.length>ATTACH_LIMIT){setError(t('chat.attachLimit'));return}
  setPendingImages(previous=>[...previous,...files.map(file=>({
   key:`${file.name}:${file.lastModified}:${Math.random().toString(36).slice(2)}`,
   file,preview:URL.createObjectURL(file),
  }))]);
 };
 const onPickImages=(event:ChangeEvent<HTMLInputElement>)=>{
  const files=Array.from(event.target.files??[]);
  event.target.value='';
  addImages(files);
 };
 // A screenshot on the clipboard is an attachment, not text to paste.
 const onPasteImages=(event:ClipboardEvent<HTMLTextAreaElement>)=>{
  const files=clipboardImageFiles(event.clipboardData);
  if(!files.length)return;
  event.preventDefault();
  addImages(files);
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
 // How many persisted messages the transcript held when this turn was sent.
 // Rows after that index belong to the in-flight turn only.
 const turnStart=useRef(0);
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
 // The message bus can deliver the saved assistant row before the SSE
 // `assistant_saved` event reaches this window, so the in-flight bubble must
 // stand down as soon as the transcript already owns this turn's answer.
 // Otherwise the same reply is painted twice until the event arrives.
 const liveIsPersisted=Boolean(live)&&turnSession===current&&messages
  .slice(turnStart.current)
  .some(message=>message.role==='assistant'&&String(message.content||'').trim()===live.trim());
 const viewingTurn=turnSession===current&&!liveIsPersisted&&(!savedMessageId||!messages.some(message=>message.id===savedMessageId));
 const lastSeenOwnerIndex=optimisticOwner?.lastSeenMessageId
  ?messages.findIndex(message=>message.id===optimisticOwner.lastSeenMessageId):-1;
 const ownerReceived=Boolean(optimisticOwner&&messages.some((message,index)=>
  optimisticOwner.persistedId
   ?message.id===optimisticOwner.persistedId
   :index>lastSeenOwnerIndex&&message.role==='user'&&message.content===optimisticOwner.content));
 const showOptimisticOwner=Boolean(optimisticOwner?.sessionId===current&&!ownerReceived&&(busy||optimisticOwner?.persistedId||savedMessageId));
 const slashItems=slashOpen?slashCandidates(input,agents.value,models):[];
 const transcriptRevision=JSON.stringify([messages.at(-1)?.id,messages.length,showOptimisticOwner,busy&&viewingTurn,viewingTurn?live.length:0,viewingTurn?thought.length:0,viewingTurn?toolStatus:'',approval?.id]);
 const usageRevision=JSON.stringify([messages.at(-1)?.id,messages.length]);
 useEffect(()=>{if(!current){setServerUsage({});return}let alive=true;get<typeof serverUsage>('/api/sessions/'+encodeURIComponent(current)+'/usage').then(usage=>{if(alive)setServerUsage(usage)}).catch(()=>{});return()=>{alive=false}},[current,usageRevision])
 const alertMessage=error||transcript.error||translateError(job.error||'');
 const visibleAlert=alertMessage&&!(dismissedError?.session===current&&dismissedError?.message===alertMessage)?alertMessage:'';
 const [moreBelow,setMoreBelow]=useState(false);
 const {scrollRef,onScroll,jumpDown}=useTranscriptScroll(current,transcriptRevision,setMoreBelow);
 const modelPanel=useAnchoredPanel(modelMenu,()=>setModelMenu(false),380);
 useEffect(()=>()=>{stream.current?.abort();clearStreamBuffer()},[]);
 useEffect(()=>{if(window.innerWidth<768)return;try{localStorage.setItem('dominion.chat.sidebar',showHistory?'1':'0')}catch{}},[showHistory]);
 useEffect(()=>{
  if(!active)return;
  const controller=new AbortController();
  let timer:ReturnType<typeof setTimeout>;
  const check=async()=>{
   try{const state=await get<LocalRuntime>('/api/model-library/runtime',controller.signal);if(!controller.signal.aborted)setRuntime(state)}
   catch{if(!controller.signal.aborted)setRuntime({status:'unknown'})}
   if(!controller.signal.aborted&&providerId==='dominion-native')timer=setTimeout(check,4000)
  };
  void check();
  return()=>{controller.abort();clearTimeout(timer)};
 },[providerId,active]);
 const loadModelMenu=async()=>{
  setMenuError('');setModelsLoading(true)
  try{
   const [list,state]=await Promise.all([get<InstalledModel[]>('/api/model-library/installed'),get<LocalRuntime>('/api/model-library/runtime')])
   setInstalled(list);setRuntime(state)
  }catch(e){setMenuError((e as Error).message)}finally{setModelsLoading(false)}
 }
 const openModelMenu=()=>{
  const next=!modelMenu;setModelMenu(next);setPermissionOpen(false);setShowSettings(false)
  if(next)void loadModelMenu()
 }
 const switchLocalModel=async(m:InstalledModel)=>{
  if(modelBusy)return
  setModelBusy(m.id);setMenuError('')
  try{
   const state=await get<LocalRuntime>('/api/model-library/runtime');
   const ready=state.status==='ready'&&state.id===m.id?state:
    await post<LocalRuntime>('/api/model-library/runtime/load',{id:m.id});
   setRuntime(ready);
   if(ready.status!=='ready'||ready.id!==m.id||!ready.model)throw Error(ready.error||t('chat.model.loadFailed'));
   await providers.reload();
   if(providerId==='dominion-native')void catalogue.reload();
   setRoute('dominion-native',ready.model);
   setCommandInfo(t('chat.model.switched',{repo:m.repo,label:m.label}))
   setModelMenu(false)
  }catch(e){setMenuError((e as Error).message)}finally{setModelBusy('')}
 }
 const unloadModel=async()=>{
  if(unloading)return
  if(!window.confirm(t('chat.model.unloadConfirm')))return
  setUnloading(true);setError('')
  try{
   await post('/api/model-library/runtime/unload',{})
   setRuntime({status:'idle'});if(manual?.providerId==='dominion-native')setOverride(undefined)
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
  if(window.innerWidth<768)setShowHistory(false);
 };
 const resetLocal=()=>{
  onSession(undefined);setAgentChoice(undefined);setChatModeOverride(undefined);setOverride(undefined);
  discardPendingImages();
  if(!current)setInput('');
  setDismissedError(undefined);setError('');setCommandInfo('');setSlashOpen(false);
  if(window.innerWidth<768)setShowHistory(false);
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
    const enabled=arg==='on'?true:arg==='off'?false:!showReasoning;
    setShowReasoning(enabled);setCommandInfo(t('chat.cmd.thinking',{state:enabled?t('chat.cmd.on'):t('chat.cmd.off')}));return;
   }
   if(name==='help'){setCommandInfo(slashCommands.map(x=>x.command+' · '+slashCommandLabel(x,loc).name).join('\n'));return;}
   if(name==='stop'){await stopChat();return;}
   if(name==='status'){
    const state=await get<{agents:number;providers:number;jobs:number;executions:number}>('/api/status');
    setCommandInfo(t('chat.cmd.status',{agents:state.agents,providers:state.providers,executions:state.executions,jobs:state.jobs}));return;
   }
   if(name==='tools'){
    const found=await get<{name:string}[]>('/api/tools');
    setCommandInfo(t('chat.cmd.tools',{count:found.filter(x=>x.name).length,list:found.filter(x=>x.name).map(x=>x.name).join(' · ')}));return;
   }
   if(name==='mcp'){
    if(!arg){window.location.hash='#/market';return}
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
   if(name==='goal'){
    if(!arg)throw Error('/goal 뒤에 실행할 내용을 적어주세요.');
    const job=await post<{id?:string}>('/api/jobs',{prompt:arg});
    setCommandInfo('자율 작업을 등록했습니다.'+(job.id?' ('+job.id.slice(0,8)+')':''));return;
   }
   if(name==='workflows'){window.location.hash='#/operations';return;}
   if(['skills','memory','agents','settings'].includes(name)){
    window.location.hash='#/'+(name==='skills'?'market':name);return;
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
  if(!providerId){setError(t('chat.err.connectApi'));return;}
  if(!model){setError(t('chat.err.pickModel'));return;}
  if(pendingImages.length&&!supportsImages){setError(t('chat.visionRequired'));return;}
  const previousTurn=pendingTurn.current;
  const clientTurnId=previousTurn&&previousTurn.scope===current&&previousTurn.text===text
   ?previousTurn.id
   :typeof crypto!=='undefined'?crypto.randomUUID?.():undefined;
  if(clientTurnId)pendingTurn.current={scope:current,text,id:clientTurnId};
  const controller=new AbortController();
  clearStreamBuffer();
  stream.current=controller;
  activeTurnSession.current=current;
  turnStart.current=messages.length;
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
     setChatModeOverride({scope:id,mode:interactionMode});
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
     const uploaded=await Promise.all(pendingImages.map(item=>uploadAttachment({sessionId:id!},item.file)));
     if(controller.signal.aborted)return;
     attachmentIds=uploaded.map(item=>item.id);
    }finally{
     setUploading(false);
    }
   }
   streamStarted=true;
   await streamChat({
    sessionId:id,clientTurnId,agentId:agentMode?agentId:undefined,directChat:interactionMode==='chat',interactionMode,
    providerId:agentMode?manual?.providerId:providerId,model:agentMode?manual?.model:model,input:text,
    toolsEnabled:routeWithTools(interactionMode,toolsEnabled),toolsExecutionEnabled:routeWithTools(interactionMode,toolsEnabled),autoLearning:(agentMode||autoMode)&&autoLearn,attachmentIds,
    reasoningLanguage:reasoningKo?'ko':'original',reasoningEffort:effectiveReasoningEffort||undefined,thinking:conversationThinking(effectiveReasoningEffort,effectiveThinkingEnabled,canDisableThinking),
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
    if(event.type==='context_compaction')setToolStatus(t('chat.tool.compacting'));
    if(event.type==='tool_start'){flushStreamBuffer();setLive('');setThought('');setLiveApproval(null);setToolStatus(t('chat.tool.running',{name:toolLabel(event.name)}));}
    if(event.type==='tool_end')setToolStatus(t('chat.tool.done',{name:toolLabel(event.name)}));
    if(event.type==='tool_error')setToolStatus(t('chat.tool.error',{error:translateError(event.error)}));
    if(event.type==='goal_progress')setToolStatus(t('chat.tool.goal',{status:statusLabel(String(event.status||''))}));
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
 useEffect(()=>{if(!active){setModelMenu(false);setPermissionOpen(false);setShowSettings(false);setSlashOpen(false)}},[active]);
 return <div className={'relative grid h-full min-h-0 grid-cols-1 grid-rows-[minmax(0,1fr)] bg-surface '+(showHistory?'md:grid-cols-[232px_minmax(0,1fr)]':'')}>
  {showHistory&&<Button type="button" aria-label={t('chat.listCollapse')} className="absolute inset-0 z-20 !h-auto !w-auto cursor-default !rounded-none !border-0 !bg-slate-900/30 md:hidden" onClick={()=>setShowHistory(false)}/>}
  <HistorySidebar showHistory={showHistory} history={history} historyLimit={historyLimit} historyQuery={historyQuery} current={current} onNewChat={resetLocal} onQueryChange={query=>{setHistoryQuery(query);setHistoryLimit(20)}} onMore={()=>setHistoryLimit(limit=>limit+20)} onPick={pickSession} onOpenSettings={openSettings}/>
  <div className="relative flex min-h-0 min-w-0 flex-col">
   <header className="relative flex h-14 min-h-14 shrink-0 items-center justify-between gap-2 border-b border-divider bg-surface px-4">
    <Button size="icon" variant="ghost" onClick={()=>setShowHistory(x=>!x)} title={showHistory?t('chat.listCollapse'):t('chat.listExpand')} aria-label={showHistory?t('chat.listCollapse'):t('chat.listExpand')}><Menu size={18}/></Button>
    <ConversationSwitch mode="chat" onChange={switchMode}/>
    <div className="flex min-w-0 flex-1 items-center gap-1.5">
     <div className="relative flex min-w-0 flex-1 items-center gap-1">
      <SelectInput aria-label={t('chat.selectProvider')} title={selectedProvider?.name||t('chat.autoProvider')} value={providerId} onChange={e=>{if(e.target.value)setRoute(e.target.value,'');else{setOverride(undefined);if(initialProvider)onSession(undefined)}}} className="!w-[124px] !pl-1.5 !border-0 !bg-transparent !py-1 !pr-6 !text-ui-xs max-[1100px]:!w-[100px] max-[767px]:!w-16 max-[767px]:!text-ui-micro"><option value="" disabled>{t('chat.selectProvider')}</option>{providers.value.filter(p=>p.enabled).map(p=><option value={p.id} key={p.id}>{p.name}</option>)}</SelectInput>
      <span className="text-muted">/</span>
      <ModelPicker providerId={providerId} value={model} catalogue={catalogue} onChange={value=>setRoute(providerId,value)} placeholder={providerId?t('chat.modelPick'):t('chat.connectApi')} className="!h-7 !w-[220px] max-w-[260px] flex-1 !border-0 !bg-transparent !py-1 !pl-1.5 !pr-2 !text-ui-tiny !font-semibold max-[1100px]:!w-auto max-[767px]:!min-w-10" ariaLabel={t('chat.modelPick')}/>
      <Button variant="ghost" size="sm" ref={modelPanel.trigger} onClick={openModelMenu} title={t('chat.localModel')} className="ml-auto !border !border-divider !bg-white !text-ink-muted hover:!bg-surface-soft max-[767px]:!px-1.5 max-[767px]:!py-1" aria-label={t('chat.localModel')} aria-expanded={modelMenu}><HardDrive size={14}/><span className="hidden lg:inline">{t('chat.localModel')}</span><ChevronDown size={12}/></Button>
      <Button variant="ghost" size="sm" title={t('chat.unload')} aria-label={t('chat.unload')} onClick={()=>void unloadModel()} disabled={unloading||runtime.status!=='ready'} className="!border !border-divider !bg-white !text-ink-muted hover:!bg-surface-soft disabled:opacity-40 max-[767px]:!px-1.5 max-[767px]:!py-1"><Power size={14}/><span className="hidden xl:inline">{unloading?t('chat.unloading'):t('chat.unload')}</span></Button>
      {modelMenu&&<LocalModelPanel position={modelPanel.position} panelRef={modelPanel.panel} runtime={runtime} menuError={menuError} modelsLoading={modelsLoading} installed={installed} modelBusy={modelBusy} onRefresh={loadModelMenu} onSwitch={switchLocalModel} onOpenModels={()=>{setModelMenu(false);openModels()}}/>}
     </div>
    </div>
    <div className="flex shrink-0 items-center gap-1">
     <SessionUsage serverUsage={serverUsage} messageUsage={messageUsage}/>

     
     <Button size="icon" variant="ghost" title={t('chat.modelManage')} aria-label={t('chat.modelManage')} onClick={openModels}><Cpu size={18}/></Button>
     <Button size="icon" variant="ghost" className="conversation-settings" title={t('nav.settings')} aria-label={t('nav.settings')} onClick={openSettings}><Settings size={18}/></Button>
    </div>
   </header>
   <div ref={scrollRef} onScroll={onScroll} data-chat-scroll aria-label={t('ui.label.conversations')} className="min-h-0 flex-1 overflow-y-auto overscroll-contain motion-reduce:scroll-auto">{!messages.length&&!showOptimisticOwner&&!(busy&&viewingTurn)?<div className="mx-auto flex min-h-full max-w-xl flex-col justify-center px-5 py-8">
    <EmptyChatState model={model} onExample={example=>{setInput(example);inputRef.current?.focus({preventScroll:true})}} onOpenModels={openModels}/>
   </div>:<div className={'mx-auto flex min-h-full w-full max-w-[860px] flex-col gap-7 px-4 py-7 sm:px-7 '+(busy&&viewingTurn?"after:block after:min-h-[min(38vh,280px)] after:shrink-0 after:content-['']":'')}>{turns.map(({id:turnId,message:m,steps})=><ChatMessageView key={turnId} message={m} steps={steps} agentName={agents.value.find(a=>a.id===m.agent_id)?.name} showReasoning={showReasoning} />)}{showOptimisticOwner&&<ChatMessageView key="optimistic-owner" message={{id:'optimistic-owner',session_id:current||'',role:'user',content:optimisticOwner!.content,created_at:''}}/>}{viewingTurn&&(live||thought||busy)&&<LiveTurn busy={busy} live={live} thought={thought} showReasoning={showReasoning} thinking={thinking} savedMessageId={savedMessageId} onToggleThinking={()=>setThinking(x=>!x)}/>}{viewingTurn&&toolStatus&&<div className="inline-flex items-center gap-2 rounded-lg bg-surface-soft px-3 py-1.5 text-xs text-muted"><TerminalSquare size={15}/>{toolStatus}</div>}</div>}</div>
   {moreBelow&&<Button type="button" variant="ghost" onClick={jumpDown} aria-label="최신 메시지로 이동" className="chat-scroll-to-bottom absolute bottom-[132px] left-1/2 z-20 -translate-x-1/2 inline-flex items-center gap-2 rounded-full border border-divider bg-white px-3 py-2 text-ui-xs font-semibold text-ink-muted shadow-md hover:bg-surface-active"><ArrowDown size={16}/>최신 메시지</Button>}
   <div className={composerWrapClass+' sticky bottom-0 z-10'}><div className="mx-auto w-full max-w-[860px]">{approval&&<div className="mb-3 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-200 bg-amber-50 p-3 text-xs text-amber-900"><div><ShieldAlert size={20}/><span><strong>{t('chat.approval')}</strong><small title={toolDescription(approval.tool)}>{toolLabel(approval.tool)} · {formatRunEventDetail(approval.args??{}).slice(0,150)}</small></span></div><div><Action variant="secondary" disabled={approvalBusy} onClick={()=>approve(false)}>{t('chat.deny')}</Action><Action disabled={approvalBusy} onClick={()=>approve(true)}><Check size={15}/> {t('chat.approve')}</Action></div></div>}
    {visibleAlert&&<div role="alert" className="mb-3 rounded-xl border border-rose-200 bg-rose-50 p-3 text-xs text-rose-700"><CircleHelp size={16}/>{visibleAlert}<Button type="button" aria-label="오류 닫기" onClick={()=>setDismissedError({session:current,message:visibleAlert})}><X size={14}/></Button></div>}
    {modelError&&!model&&<div className="mb-3 text-xs text-muted">{t('chat.connectionUnavailable')} <Button onClick={openModels}>{t('chat.manage')} <ArrowRight size={13}/></Button></div>}
    {commandInfo&&<div role="status" className="mb-3 max-h-36 overflow-auto whitespace-pre-wrap rounded-xl border border-brand-wash bg-brand-subtle p-3 text-xs leading-6 text-ink-warm">{commandInfo}</div>}
    <div className="relative">
    {pendingImages.length>0&&<div className="mb-2 flex flex-wrap items-center gap-2">
     {pendingImages.map(item=><div key={item.key} className="relative h-16 w-16 overflow-hidden rounded-lg border border-divider bg-surface-soft">
      <img src={item.preview} alt={item.file.name} className="h-full w-full object-cover"/>
      <button type="button" onClick={()=>removeImage(item.key)} aria-label={t('chat.attachRemove')} title={t('chat.attachRemove')} className="absolute right-0.5 top-0.5 grid size-5 place-items-center rounded-full bg-black/60 text-white hover:bg-black/80"><X size={12}/></button>
     </div>)}
    </div>}
    {pendingImages.length>0&&!supportsImages&&<div role="alert" className="mb-2 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-divider-warm bg-surface-muted px-3 py-2 text-ui-xs">
     <span className="text-ink">{t('chat.visionRequired')}</span>
     <Button type="button" variant="secondary" disabled={busy||uploading}
      onClick={()=>imageProvider?.model?setRoute(imageProvider.id,imageProvider.model):openModels()}>
      {imageProvider?.model?t('chat.visionSwitch',{provider:imageProvider.name,model:imageProvider.model}):t('chat.manage')}
     </Button>
    </div>}
    {slashOpen&&<SlashMenu items={slashItems} active={slashActive} onChoose={chooseSlash}/>}
    <form onSubmit={send} className={composerClass}>
     <TextArea ref={inputRef} rows={1} placeholder={t("chat.inputPlaceholder")} value={input} onChange={e=>{const next=e.target.value;setInput(next);setSlashOpen(next.startsWith('/')&&!next.includes('\n'));setSlashActive(0);const el=e.currentTarget;el.style.height='auto';el.style.height=Math.min(el.scrollHeight,180)+'px'}} onKeyDown={appendKey} onPaste={onPasteImages} aria-controls="dominion-slash-menu" aria-expanded={slashOpen} data-composer-input className={composerInputClass}/>
     <div className={composerControlsClass}>
      <div className={composerOptionsClass}>
       <Button type="button" variant="ghost" size="icon" className="!border-0 !bg-transparent !text-ink-muted max-md:min-h-11 max-md:min-w-11" title={t('chat.attach')} aria-label={t('chat.attach')} onClick={()=>imageInputRef.current?.click()} disabled={busy||uploading||Boolean(selectedSession?.roomId)}>{uploading?<LoaderCircle size={16} className="animate-spin"/>:<Paperclip size={16}/>}</Button>
       <input ref={imageInputRef} type="file" accept={ATTACH_ALLOWED.join(',')} multiple className="sr-only" aria-label={t('chat.attach')} onChange={onPickImages}/>
       {(agentMode||autoMode)&&<ExecutionPermissions active={active} open={permissionOpen} onOpenChange={open=>{setPermissionOpen(open);if(open){setShowSettings(false);setModelMenu(false)}}} onError={setError} onChanged={label=>setCommandInfo(t('chat.perm.changed',{label}))}/>}

       <ReasoningSelect value={effectiveReasoningEffort} onChange={effort=>{setReasoningEffort(effort);if(effort)setThinkingEnabled(effort!=='none');else resetConversationThinking()}} model={selectedModel} requireCatalog={selectedProvider?.kind==='codex'} defaultLabel={activeAgent?.reasoningEffort?`에이전트 설정 (${activeAgent.reasoningEffort})`:t('chat.reasoningAuto')} className="!h-7 !w-auto !border-0 !bg-transparent !py-1 !pl-1.5 !pr-6 !text-ui-tiny !font-semibold !text-ink-muted max-[767px]:!max-w-20"/>
       <SelectInput aria-label="대화 모드 및 에이전트 선택" value={agentMode?agentId:autoMode?'__auto__':''} onChange={e=>{if(e.target.value&&e.target.value!=='__auto__')chooseAgent(e.target.value);else{setChatModeOverride({scope:current,mode:e.target.value==='__auto__'?'auto':'chat'});setPermissionOpen(false)}}} className="!h-7 !w-auto !max-w-[140px] !border-0 !bg-transparent !py-1 !pl-1.5 !pr-6 !text-ui-tiny !font-semibold !text-ink-muted max-[767px]:!max-w-[76px]"><option value="__auto__">대화 · 작업 자동</option><option value="">대화만</option>{agents.value.map(a=><option key={a.id} value={a.id}>{'에이전트 · '+a.name}</option>)}</SelectInput>
       <ConversationSettings open={showSettings} onOpenChange={open=>{setShowSettings(open);if(open){setPermissionOpen(false);setModelMenu(false)}}} showReasoning={showReasoning} setShowReasoning={setShowReasoning} reasoningKo={reasoningKo} setReasoningKo={setReasoningKo} thinkingEnabled={effectiveThinkingEnabled} setThinkingEnabled={setThinkingEnabled} canDisableThinking={canDisableThinking} reasoningEffort={effectiveReasoningEffort} setReasoningEffort={setReasoningEffort} toolsEnabled={(agentMode||autoMode)&&toolsEnabled} setToolsEnabled={setToolsEnabled} autoLearn={(agentMode||autoMode)&&autoLearn} setAutoLearn={setAutoLearn} optionsBusy={!agentMode&&!autoMode} optionsHint={!agentMode&&!autoMode?'대화만 모드에서는 도구와 자동 학습이 꺼져 있습니다. 아래에서 에이전트나 자동 모드를 고르면 켤 수 있습니다.':undefined} learning={learning} learnDisabled={!agentMode||!current||Boolean(selectedSession?.roomId)||busy} onLearn={learnSession}/>
      </div>
      <div className="ml-auto flex items-center gap-2">
       <span className="hidden text-ui-micro text-muted sm:inline">{t('chat.enterHint')}</span>
       <VoiceButton key={selectedSession?.id||'new-session'} disabled={busy||Boolean(selectedSession?.roomId)} onText={text=>setInput(previous=>(previous?previous+' ':'')+text)}/>
       {busy?<Button className={composerSendClass} data-composer-send type="button" onClick={()=>void stopChat()} disabled={stopping} title={stopping?t('chat.stopping'):t('chat.stop')} aria-label={stopping?t('chat.stopping'):t('chat.stop')}>{stopping?<LoaderCircle size={18} className="animate-spin"/>:<Square size={18} fill="currentColor"/>}</Button>
       :<Button className={composerSendClass} data-composer-send disabled={stopping||uploading||Boolean(selectedSession?.roomId)||(Boolean(current)&&sessions.loading)||(!input.trim()&&!pendingImages.length)||(pendingImages.length>0&&!supportsImages)} type="submit" title={t('chat.send')}><ArrowUp size={19}/></Button>}
      </div>
     </div>
    </form></div>
   </div></div>
  </div>
 </div>
}
