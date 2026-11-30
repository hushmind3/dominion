import {ExecutionPermissionsSetting} from '../components/ExecutionPermissions'
import {RoomActions} from '../components/rooms/RoomActions'
import {RoomSettings} from '../components/rooms/RoomConfiguration'
import type {RoomDraft,RoomModel,RoutingMode} from '../components/rooms/roomTypes'
import {RoomAvatar as Avatar} from '../components/rooms/RoomAvatar'
import {RoomMessage as TranscriptMessage,RoomMessageBody as MessageBody} from '../components/rooms/RoomMessage'
import {ConversationRail} from '../components/chat/ConversationRail'
import {useConversationSidebar} from '../hooks/useConversationSidebar'
import {selectAttachments} from '../features/chat/attachmentPolicy'
import type {CSSProperties} from 'react'
import {ConversationSettings} from '../components/ConversationSettings'
import {usePersistentConversationToggle,usePersistentKoreanReasoning} from '../hooks/usePersistentConversationPreference'
import {matchesRoomRefresh,type RefreshScope} from '../refreshEvents'
import {createPortal} from 'react-dom'
import {useAnchoredPanel} from '../hooks/useAnchoredPanel'
import {ConversationSwitch} from '../components/WorkspaceShell'
import {TeamWorkflowPanel} from '../components/TeamWorkflowPanel'
import {RoomTeamLauncher} from '../components/RoomTeamLauncher'
import {RunEventTimeline} from '../components/RunEventTimeline'
import {OwnerProfileEditor} from '../components/OwnerProfile'
import {useTranscriptScroll} from '../hooks/useTranscriptScroll'
import {useCallback,useEffect,useMemo,useRef,useState,type ChangeEvent,type FormEvent} from 'react'
import {Activity,ArrowDown,ArrowRight,ArrowUp,BookOpenText,Check,ChevronDown,FileText,Hash,LoaderCircle,Menu,PanelLeftClose,PanelLeftOpen,Search,Paperclip,Settings,Plus,RefreshCw,RotateCcw,ShieldCheck,Square,TerminalSquare,Trash2,UsersRound,X} from 'lucide-react'
import {get,post,del,resolveApproval,uploadAttachment,type Agent,type ChatMessage,type Provider} from '../api'
import {Button,TextArea,TextInput,SelectInput} from '../components/Primitives'
import {DialogBackdrop,DialogPanel} from '../components/Dialog'
import {FormField,Notice,refresh,useRemote} from '../components/UI'
import {RoomReasoningSelect} from '../components/ReasoningSelect'
import './Rooms.css'
import '../styles/group-workspace.css'
import {t,useLocale,getLocale,type LocaleKey} from '../i18n'
import {translateError} from '../i18n/errors'

type RoomConfig={id:string;name:string;topic?:string;description?:string;ownerName?:string;agentIds:string[];routingMode?:RoutingMode;rounds?:number;maxTurns?:number;tokenBudget?:number;contextBudgetTokens?:number;toolsEnabled?:boolean;autoLearning?:boolean;autoModels?:boolean;models?:RoomModel[];reasoningEffort?:string;sessionId?:string;status?:string;activeAgentId?:string;pauseReason?:string;updatedAt?:string}
type Job={id:string;kind:string;status:string;stepIndex?:number;stepTotal?:number;error?:string;createdAt?:string;input?:{roomId?:string;sessionId?:string};result?:{memories?:number;status?:string};roomState?:{activeAgentId?:string;inFlight?:boolean}}
type Execution={id:string;status:string;agentId?:string;sessionId?:string;toolCalls?:number;tokens?:number;reason?:string}
type Operation={id:string;runId?:string;tool?:string;toolName?:string;name?:string;status?:string;result?:unknown;error?:string;arguments?:unknown}
type Approval={id:string;tool:string;args?:unknown;status:string}
type TokenUsage={promptTokens?:number;completionTokens?:number;totalTokens?:number;calls?:number;estimatedCalls?:number}
type FeedState={room?:RoomConfig;sessionId?:string;jobs:Job[];executions:Execution[];learningJobs:Job[];operations:Operation[];approvals:Approval[];activeAgentId?:string;status?:string;queueDepth?:number;usage?:TokenUsage}
type LiveDraft={turnId:string;agentId:string;text:string;reasoning:string;tool:string;error:string;done:boolean;messageId?:string}
type RoomEvent={roomId:string;agentId:string;turnId?:string;event:{type:string;text?:string;name?:string;message?:string;messageId?:string;terminal?:boolean;memories?:number;skill?:boolean;inserted?:number;updated?:number;promoted?:number}}
type PendingRoomImage={key:string;file:File;preview:string}
const ROOM_ATTACH_ALLOWED=['image/png','image/jpeg','image/webp','image/gif']
const emptyLive=(turnId:string,agentId:string):LiveDraft=>({turnId,agentId,text:'',reasoning:'',tool:'',error:'',done:false})
const initialFeed=():FeedState=>({jobs:[],executions:[],learningJobs:[],operations:[],approvals:[]})
const labels:Record<string,LocaleKey>={queued:'rooms.st.waiting',running:'rooms.st.running',completed:'rooms.st.completed',idle:'rooms.st.idle',paused:'rooms.st.stopped',stopped:'rooms.st.stopped',cancelled:'rooms.st.stopped',failed:'rooms.st.failed',needs_review:'rooms.st.needsReview',interrupted:'rooms.st.interrupted'}
const active=(status?:string)=>status==='queued'||status==='running'
const stamp=(value?:string)=>{if(!value)return '';const normalized=value.includes('T')?value:value.replace(' ','T')+'Z';const date=new Date(normalized);return Number.isNaN(date.getTime())?'':date.toLocaleTimeString(getLocale()==='en'?'en-US':'ko-KR',{hour:'2-digit',minute:'2-digit'})}
const draftOf=(room?:RoomConfig):RoomDraft=>({id:room?.id,name:room?.name||'',topic:room?.topic||room?.description||'',ownerName:room?.ownerName||t('rooms.me'),agentIds:room?.agentIds||[],routingMode:room?.routingMode||'discussion',rounds:room?.rounds||1,maxTurns:room?.maxTurns??0,tokenBudget:room?.tokenBudget??0,contextBudgetTokens:room?.contextBudgetTokens??2000,toolsEnabled:room?.toolsEnabled===true,autoLearning:room?.autoLearning===true,autoModels:room?.autoModels!==false,models:room?.models||[],reasoningEffort:room?.reasoningEffort||''})
export function RoomsPage({openSession,openSettings,switchMode,settingsTarget,active:visibleView=true}:{openSession:(id:string)=>void;openSettings:()=>void;switchMode:(mode:'chat'|'rooms')=>void;settingsTarget?:HTMLElement|null;active?:boolean}){
 useLocale()
 const rooms=useRemote<RoomConfig[]>('/api/rooms',[],visibleView)
 const agents=useRemote<Agent[]>('/api/agents',[],visibleView)
 const providers=useRemote<Provider[]>('/api/providers',[],visibleView)
 const [selected,setSelected]=useState(()=>{try{return localStorage.getItem('dominion.room.selected')||''}catch{return ''}})
 const {open:showList,setOpen:setShowList,width:sidebarWidth,resize:resizeSidebar,mobile:sidebarMobile,panel:sidebarPanel}=useConversationSidebar('dominion.room.sidebar',visibleView)
 const [creating,setCreating]=useState<RoomDraft|null>(null)
 const [saving,setSaving]=useState(false),[error,setError]=useState(''),[query,setQuery]=useState('')
 const current=rooms.value.find(room=>room.id===selected)
 useEffect(()=>{if(rooms.loading)return;if(!rooms.value.some(room=>room.id===selected))setSelected(rooms.value[0]?.id||'')},[rooms.value,rooms.loading,selected])
 useEffect(()=>{try{if(selected)localStorage.setItem('dominion.room.selected',selected)}catch{}},[selected])
 useEffect(()=>{
  const resetOwner=()=>{
   setSelected('');setCreating(null);setError('')
   try{localStorage.removeItem('dominion.room.selected')}catch{}
  }
  window.addEventListener('dominion-auth-changed',resetOwner)
  return()=>window.removeEventListener('dominion-auth-changed',resetOwner)
 },[])
 const selectRoom=(id:string)=>{setSelected(id);setError('');if(window.innerWidth<768)setShowList(false)}
 const createRoom=async()=>{
  if(!creating||saving)return;setSaving(true);setError('')
  try{const created=await post<RoomConfig>('/api/rooms',{...creating,name:creating.name.trim()||t('rooms.defaultName')});await rooms.reload();setSelected(created.id);setCreating(null);if(window.innerWidth<768)setShowList(false);refresh()}
  catch(e){setError((e as Error).message)}finally{setSaving(false)}
 }
 const filtered=rooms.value.filter(room=>(room.name+' '+(room.topic||'')).toLowerCase().includes(query.toLowerCase()))
 return <div style={{'--conversation-sidebar-width':sidebarWidth+'px','--conversation-nav-width':showList?sidebarWidth+'px':'52px'} as CSSProperties} className="rooms-app">
  {showList&&<Button variant="bare" className="room-list-scrim" aria-label={t('rooms.listClose')} onClick={()=>setShowList(false)}/>}
  <aside ref={sidebarPanel} role={sidebarMobile&&showList?'dialog':undefined} aria-modal={sidebarMobile&&showList?true:undefined} tabIndex={-1} id="room-sidebar" className={'md:relative room-list '+(showList?'room-list-open':'room-list-closed')} aria-label={t('rooms.listAria')}>
   <div className="chat-history-brand"><span className="workspace-logo">D</span><strong>dominion<span> / </span></strong><Button variant="ghost" size="icon" className="chat-history-collapse" aria-label={t('rooms.listCollapse')} title={t('rooms.listCollapse')} aria-controls="room-sidebar" aria-expanded="true" onClick={()=>setShowList(false)}><PanelLeftClose size={18}/></Button></div>
   <Button className="chat-new-button" variant="primary" onClick={()=>{setCreating(draftOf());setError('')}}><Plus size={17}/>{t('rooms.create')}</Button>
   <div className="chat-history-modes"><ConversationSwitch mode="rooms" onChange={switchMode}/></div>
   <label className="chat-history-search"><Search size={15}/><TextInput aria-label={t('rooms.searchAria')} placeholder={t('rooms.search')} value={query} onChange={e=>setQuery(e.target.value)}/>{query&&<Button variant="bare" onClick={()=>setQuery('')} aria-label={t('history.clear')}><X size={14}/></Button>}</label>
   <div className="room-list-items">{filtered.map(room=><Button variant="bare" key={room.id} className={'room-list-item '+(selected===room.id?'is-selected':'')} onClick={()=>selectRoom(room.id)} aria-current={selected===room.id?'true':undefined}><span className="room-list-icon"><Hash size={18}/></span><span className="room-list-copy"><strong>{room.name}</strong><small>{room.topic||t('rooms.space')}</small><span className="room-list-meta">{t('rooms.me')} + {room.agentIds?.length||0}{t('rooms.people')}{room.status==='running'&&<i title={t('rooms.st.running')}/>}</span></span></Button>)}
    {!rooms.loading&&!filtered.length&&<div className="room-list-empty">{query?t('rooms.noSearch'):t('rooms.empty')}</div>}
   </div>
   <div className="room-list-footer"><OwnerProfileEditor compact active={visibleView}/><Button variant="ghost" onClick={openSettings} className="w-full !justify-start gap-2 !text-xs" aria-label={t('nav.settings')}><Settings size={17}/>{t('nav.settings')}</Button></div>
   <div {...resizeSidebar} className="chat-history-resize" aria-label={t('history.resize')} title={t('history.resizeHint')}/>
  </aside>
  {!showList&&<ConversationRail mode="rooms" sidebarId="room-sidebar" onExpand={()=>setShowList(true)} onNew={()=>{setCreating(draftOf());setError('')}} onSwitchMode={switchMode} onSettings={openSettings}/>}
  {current?<RoomConversation sidebarModal={showList&&sidebarMobile} settingsTarget={settingsTarget} key={current.id} room={current} openSettings={openSettings} visibleView={visibleView} switchMode={switchMode} agents={agents.value} providers={providers.value} openList={()=>setShowList(v=>!v)} showList={showList} openSession={openSession} onSaved={async()=>{await rooms.reload();refresh()}} onRemoved={async()=>{setSelected('');await rooms.reload()}}/>:rooms.loading?<div className="room-feed-loading" role="status"><LoaderCircle size={20} className="animate-spin"/>{t('rooms.loading')}</div>:<div inert={showList&&sidebarMobile} aria-hidden={showList&&sidebarMobile||undefined} className="room-welcome"><Button variant="ghost" className="room-empty-menu" onClick={()=>setShowList(true)} aria-label={t('rooms.listExpand')}><PanelLeftOpen size={18}/>{t('rooms.listTitle')}</Button><div className="room-welcome-mark"><UsersRound size={40}/></div><span className="room-eyebrow">{t('ui.label.teamPlace')}</span><h1>{t('rooms.welcome.title')}</h1><p>{t('rooms.welcome.line1')}<br/>{t('rooms.welcome.line2')}<br/>{t('rooms.welcome.line3')}</p><Button variant="primary" onClick={()=>{setCreating(draftOf());setError('')}}><Plus size={16}/> {t('rooms.create')}</Button><Button variant="bare" className="room-mobile-list-button" onClick={()=>setShowList(true)}>{t('rooms.viewSaved')}</Button></div>}
  {(error||rooms.error||agents.error)&&!creating&&<div className="room-global-error"><Notice message={error||rooms.error||agents.error||providers.error} retrying={rooms.refreshing||agents.refreshing||providers.refreshing} onRetry={!error?()=>{void Promise.all([rooms.reload(),agents.reload(),providers.reload()])}:undefined}/></div>}
  {visibleView&&creating&&<DialogBackdrop onDismiss={()=>{if(!saving)setCreating(null)}}><DialogPanel size="wide" className="room-settings-dialog" aria-label={t('rooms.newTitle')}><div className="room-dialog-header"><div><span className="room-eyebrow">{t('ui.label.startConversation')}</span><h2>{t('rooms.who')}</h2></div><Button size="icon" variant="ghost" aria-label={t('rooms.close')} onClick={()=>setCreating(null)} disabled={saving}><X size={18}/></Button></div><div className="room-dialog-body">{!agents.loading&&!agents.value.length&&<div className="room-setup-next-step"><strong>{t('rooms.setupAssistants')}</strong><p>{t('rooms.setupAssistantsDescription')}</p><Button variant="primary" onClick={()=>{window.location.hash='#/agents'}}><Plus size={15}/>{t('rooms.setupAssistantsAction')}</Button></div>}<RoomSettings value={creating} onChange={setCreating} agents={agents.value} providers={providers.value} disabled={saving}/><Notice message={error}/></div><div className="room-dialog-footer"><span>{t('rooms.createHint')}</span><Button variant="primary" onClick={()=>void createRoom()} disabled={saving||!creating.agentIds.length}>{saving?<LoaderCircle size={15} className="animate-spin"/>:<Plus size={15}/>} {t('rooms.create')}</Button></div></DialogPanel></DialogBackdrop>}
 </div>
}

function RoomConversation({sidebarModal,settingsTarget,room,agents,providers,openList,showList,openSession,onSaved,onRemoved,switchMode,visibleView,openSettings}:{sidebarModal:boolean;settingsTarget?:HTMLElement|null;openSettings:()=>void;switchMode:(mode:'chat'|'rooms')=>void;visibleView:boolean;room:RoomConfig;agents:Agent[];providers:Provider[];openList:()=>void;showList:boolean;openSession:(id:string)=>void;onSaved:()=>Promise<void>;onRemoved:()=>Promise<void>}){
 useLocale()
 const [messages,setMessages]=useState<ChatMessage[]>([]),[feed,setFeed]=useState<FeedState>(initialFeed)
 const [loading,setLoading]=useState(true),[loadError,setLoadError]=useState(''),[error,setError]=useState('')
 const [optionsBusy,setOptionsBusy]=useState(false)
 const optionWriteInFlight=useRef(false)
 const [optionError,setOptionError]=useState('')
 const [reasoningKo,setReasoningKo]=usePersistentKoreanReasoning()
 const [showReasoning,setShowReasoning]=usePersistentConversationToggle('showReasoning')
 const [recipientsOpen,setRecipientsOpen]=useState(false)
 const recipientsPanel=useAnchoredPanel(recipientsOpen,()=>setRecipientsOpen(false),280,'top')
 useEffect(()=>{if(!visibleView){setRecipientsOpen(false)}},[visibleView])
 const [input,setInput]=useState(''),[targets,setTargets]=useState<string[]>([]),[sending,setSending]=useState(false),[stopping,setStopping]=useState(false)
 const [inspector,setInspector]=useState(false),[draft,setDraft]=useState<RoomDraft>(()=>draftOf(room)),[dirty,setDirty]=useState(false),[saving,setSaving]=useState(false),[saved,setSaved]=useState(false)
 const [knowledgeOpen,setKnowledgeOpen]=useState(false),[knowledge,setKnowledge]=useState<any[]>([]),[knowledgeBusy,setKnowledgeBusy]=useState(false),[knowledgeNotice,setKnowledgeNotice]=useState('')
 const [approvalBusy,setApprovalBusy]=useState('')
 const [promptOpen,setPromptOpen]=useState(false),[promptAgent,setPromptAgent]=useState(''),[prompt,setPrompt]=useState<{prompt:string;chars:number;tokens:number;common:string;commonChars:number;commonTokens:number;persona:string;personaChars:number;personaTokens:number}|null>(null),[promptBusy,setPromptBusy]=useState(false),[promptError,setPromptError]=useState('')
 const [personaDraft,setPersonaDraft]=useState(''),[promptSaving,setPromptSaving]=useState(false),[promptNotice,setPromptNotice]=useState('')
 const promptSequence=useRef(0)
 const promptDirty=Boolean(prompt&&personaDraft!==prompt.persona)
 const [learningNotice,setLearningNotice]=useState('')
 const [teamOpen,setTeamOpen]=useState(false)
 const [showActivity,setShowActivity]=useState(false),[live,setLive]=useState<LiveDraft|null>(null),[moreBelow,setMoreBelow]=useState(false)
 const inputRef=useRef<HTMLTextAreaElement>(null),approvalRef=useRef<HTMLDivElement>(null),requestInFlight=useRef(false),reloadRequested=useRef(false),dataVersion=useRef(0),mounted=useRef(true),sendAttempt=useRef<{input:string;targets:string[];attachmentIds:string[];id:string;reasoningLanguage:'ko'|'default'}|null>(null)
 const activeTurnId=useRef<string|null>(null),retiredTurnIds=useRef(new Set<string>()),terminalTurnIds=useRef(new Set<string>())
 const imageInputRef=useRef<HTMLInputElement>(null),pendingImagesRef=useRef<PendingRoomImage[]>([])
 const [pendingImages,setPendingImages]=useState<PendingRoomImage[]>([])
 const [uploading,setUploading]=useState(false)
 pendingImagesRef.current=pendingImages
 useEffect(()=>()=>{pendingImagesRef.current.forEach(item=>URL.revokeObjectURL(item.preview))},[])
 const onPickImages=(event:ChangeEvent<HTMLInputElement>)=>{
  const files=Array.from(event.target.files??[])
  event.target.value=''
  if(!files.length||sending||uploading)return
  const choice=selectAttachments(pendingImages.map(item=>item.file),files,'room')
  if(choice.error){
   setError(choice.error==='type'?t('chat.attachOnlyImages')
    :choice.error==='file-size'?(getLocale()==='ko'?'이미지 하나는 최대 8MiB입니다.':'Each image must be at most 8MiB.')
    :choice.error==='count'?t('chat.attachLimit')
    :(getLocale()==='ko'?'첨부 합계는 최대 24MiB입니다.':'Attachments must total at most 24MiB.'))
   return
  }
  setPendingImages(previous=>[...previous,...choice.files.map(file=>({
   key:crypto.randomUUID(),file,preview:URL.createObjectURL(file),
  }))])
 }
 const removeImage=(key:string)=>{
  setPendingImages(previous=>{
   const target=previous.find(item=>item.key===key)
   if(target)URL.revokeObjectURL(target.preview)
   return previous.filter(item=>item.key!==key)
  })
 }
 const viewActive=useRef(visibleView);viewActive.current=visibleView
 const current=feed.room||room
 const roster=useMemo(()=>current.agentIds.map(id=>agents.find(agent=>agent.id===id)).filter((a):a is Agent=>Boolean(a)),[current.agentIds,agents])
 const runningJobs=feed.jobs.filter(job=>active(job.status))
 const running=runningJobs.length>0||current.status==='running'||feed.status==='running'
 const activeAgentId=live?.agentId||feed.activeAgentId||current.activeAgentId||runningJobs.find(job=>job.roomState?.activeAgentId)?.roomState?.activeAgentId
 const speaker=agents.find(agent=>agent.id===activeAgentId)
 const latestJob=feed.jobs[0]
 const pendingApprovals=feed.approvals.filter(approval=>approval.status==='pending')
 const mode=current.routingMode||'discussion'
 const sessionId=feed.sessionId||current.sessionId
 const sessionRef=useRef(sessionId);sessionRef.current=sessionId
 const visible=messages.filter(message=>(message.role==='user'&&!message.agent_id&&(!('metadata' in message)||(message as any).metadata?.authorKind!=='agent_context'))||(message.role==='assistant'&&Boolean(message.content.trim())))
 const learningActive=feed.learningJobs.filter(job=>active(job.status)).length
 const memoryCount=feed.learningJobs.filter(job=>job.status==='completed').reduce((sum,job)=>sum+(typeof job.result?.memories==='number'?job.result.memories:0),0)
 const load=useCallback(async():Promise<void>=>{
  if(requestInFlight.current){reloadRequested.current=true;return}
  requestInFlight.current=true
  const version=dataVersion.current
  try{
   const [rows,state]=await Promise.all([get<ChatMessage[]>('/api/rooms/'+room.id+'/messages'),get<FeedState>('/api/rooms/'+room.id+'/state')])
   if(!mounted.current)return
   // A GET begun before a confirmed write must not erase its owner message,
   // queued job or saved settings. Schedule one fresh read after it completes.
   if(version!==dataVersion.current){reloadRequested.current=true;return}
   const actualRows=Array.isArray(rows)?rows:[]
   setMessages(actualRows);setFeed({...initialFeed(),...state});setLoadError('')
   setLive(previous=>previous?.messageId&&actualRows.some(message=>message.role==='assistant'&&message.id===previous.messageId)?null:previous)
  }catch(e){if(mounted.current&&version===dataVersion.current)setLoadError((e as Error).message)}finally{
   requestInFlight.current=false
   if(mounted.current){setLoading(false);if(reloadRequested.current){reloadRequested.current=false;void load()}}
  }
 },[room.id])
 useEffect(()=>{
  mounted.current=true;void load();let debounce:ReturnType<typeof setTimeout>|undefined
  const update=()=>{if(!viewActive.current)return;clearTimeout(debounce);debounce=setTimeout(()=>void load(),160)}
  const stream=(event:Event)=>{
   const detail=(event as CustomEvent<RoomEvent>).detail;if(detail.roomId!==room.id)return
   const item=detail.event,turnId=detail.turnId||'legacy:'+detail.agentId
   if(retiredTurnIds.current.has(turnId))return
   if(item.type==='turn_start'){
    if(activeTurnId.current===turnId||terminalTurnIds.current.has(turnId))return
    if(activeTurnId.current){retiredTurnIds.current.add(activeTurnId.current);if(retiredTurnIds.current.size>100)retiredTurnIds.current.delete(retiredTurnIds.current.values().next().value!)}
    activeTurnId.current=turnId;setLive(emptyLive(turnId,detail.agentId));return
   }
   // Opening a tab halfway through a turn can miss turn_start. The first
   // observed invocation becomes current; other turns require their own start.
   if(activeTurnId.current===null)activeTurnId.current=turnId
   if(activeTurnId.current!==turnId)return
   if(['text','reasoning','tool_start','tool_end','tool_error'].includes(item.type)){
    if(terminalTurnIds.current.has(turnId))return
    setLive(previous=>{
     const base=previous?.turnId===turnId?previous:emptyLive(turnId,detail.agentId)
     if(base.done)return base
     return {...base,text:item.type==='text'?base.text+(item.text||''):base.text,reasoning:item.type==='reasoning'?base.reasoning+(item.text||''):base.reasoning,tool:item.type==='tool_start'?(item.name||t('rooms.toolFallback')):['tool_end','tool_error'].includes(item.type)?'':base.tool}
    })
   }
   if(item.type==='learning'){
    setLearningNotice(t('rooms.event.memory',{count:Number(item.memories||0)}))
    window.setTimeout(()=>setLearningNotice(''),5000)
    return
   }
   if(item.type==='knowledge'){
    const gained=Number(item.inserted||0)+Number(item.updated||0)
    if(gained>0){
     setLearningNotice(t('rooms.event.knowledge',{count:gained}))
     window.setTimeout(()=>setLearningNotice(''),5000)
    }
    return
   }
   if(item.type==='error'){
    terminalTurnIds.current.add(turnId)
    setLive(previous=>({...previous?.turnId===turnId?previous:emptyLive(turnId,detail.agentId),done:true,tool:'',error:item.message||t('chat.tool.error',{error:''})}));update()
   }
   if(item.type==='assistant_saved'){
    terminalTurnIds.current.add(turnId)
    setLive(previous=>previous?.turnId===turnId?{...previous,done:true,tool:'',messageId:item.messageId}:previous);update()
   }
   if(item.type==='done'){
    terminalTurnIds.current.add(turnId)
    setLive(previous=>previous?.turnId===turnId?(previous.error||previous.messageId?{...previous,done:true,tool:''}:null):previous);update()
   }
  }
  const scopedUpdate=(event:Event)=>{
   const scope=(event as CustomEvent<RefreshScope>).detail
   if(scope&&matchesRoomRefresh(scope,room.id,sessionRef.current))update()
  }
  window.addEventListener('dominion-refresh',update)
  window.addEventListener('dominion-data-change',scopedUpdate)
  window.addEventListener('dominion-room-event',stream)
  // SSE carries live events; this poll is only a fallback. Ten seconds and no
  // hidden-tab traffic removes the duplicate 2.5s loop.
  const timer=setInterval(()=>{if(!document.hidden&&viewActive.current)void load()},10000)
  const onVisible=()=>{if(!document.hidden&&viewActive.current)void load()}
  document.addEventListener('visibilitychange',onVisible)
  return()=>{mounted.current=false;clearTimeout(debounce);clearInterval(timer);document.removeEventListener('visibilitychange',onVisible);window.removeEventListener('dominion-refresh',update);window.removeEventListener('dominion-data-change',scopedUpdate);window.removeEventListener('dominion-room-event',stream)}
 },[room.id,load])
 useEffect(()=>{if(visibleView)void load()},[visibleView,load])
 useEffect(()=>{if(!dirty)setDraft(draftOf(current))},[current,dirty])
 useEffect(()=>{setTargets(previous=>previous.filter(id=>current.agentIds.includes(id)))},[current.agentIds])
 const transcriptRevision=JSON.stringify([messages.at(-1)?.id,messages.length,live?.turnId,live?.text.length,live?.reasoning.length,live?.tool,live?.done]);
 const {scrollRef,onScroll,jumpDown}=useTranscriptScroll(room.id,transcriptRevision,setMoreBelow);
 const updateDraft=(value:RoomDraft)=>{setDraft(value);setDirty(true);setSaved(false)}
 const save=async()=>{if(saving)return;setSaving(true);setError('');try{const savedRoom=await post<RoomConfig>('/api/rooms',draft);dataVersion.current+=1;setFeed(previous=>({...previous,room:savedRoom}));setDirty(false);setSaved(true);await load();await onSaved()}catch(e){setError((e as Error).message)}finally{setSaving(false)}}
 const changeRoomOption=async(field:'toolsEnabled'|'autoLearning'|'reasoningEffort',value:boolean|string)=>{
  if(optionWriteInFlight.current)return
  optionWriteInFlight.current=true;setOptionsBusy(true);setOptionError('')
  try{
   const updated=await post<RoomConfig>('/api/rooms',{id:room.id,[field]:value})
   dataVersion.current+=1;setFeed(previous=>({...previous,room:updated}));setDraft(previous=>({...previous,[field]:updated[field]}))
   await onSaved()
  }catch(e){setOptionError((e as Error).message)}finally{optionWriteInFlight.current=false;setOptionsBusy(false)}
 }
 const remove=async()=>{if(!confirm(t('rooms.deleteConfirm',{name:current.name})))return;setError('');try{await del('/api/rooms/'+room.id);await onRemoved()}catch(e){setError((e as Error).message)}}
 const reset=async()=>{if(!confirm(t('rooms.resetConfirm',{name:current.name})))return;setError('');setStopping(true);try{const result=await post<{sessionId:string}>('/api/rooms/'+room.id+'/reset',{});dataVersion.current+=1;if(activeTurnId.current)terminalTurnIds.current.add(activeTurnId.current);setMessages([]);setLive(null);setFeed(previous=>({...previous,sessionId:result.sessionId,jobs:[],executions:[],operations:[],approvals:[],status:'idle',activeAgentId:undefined}));setInspector(false);await load();await onSaved()}catch(e){setError((e as Error).message)}finally{setStopping(false)}}
 const previewPrompt=(id:string)=>get<NonNullable<typeof prompt>>(`/api/rooms/${room.id}/system-prompt?agentId=${encodeURIComponent(id)}`)
 const closePrompt=()=>{
  if(promptSaving)return
  if(promptDirty&&!window.confirm(t('rooms.promptDiscard')))return
  promptSequence.current+=1;setPromptOpen(false)
 }
 const openPrompt=async(agentId?:string)=>{
  if(promptSaving)return
  if(promptOpen&&promptDirty&&!window.confirm(t('rooms.promptDiscard')))return
  const id=agentId||promptAgent||current.agentIds[0]||'',sequence=++promptSequence.current
  setPromptAgent(id);setPromptOpen(true);setPromptBusy(true);setPrompt(null);setPromptError('');setPromptNotice('')
  try{
   const preview=await previewPrompt(id)
   if(!mounted.current||sequence!==promptSequence.current)return
   setPrompt(preview);setPersonaDraft(preview.persona)
  }catch(e){if(mounted.current&&sequence===promptSequence.current)setPromptError((e as Error).message)}
  finally{if(mounted.current&&sequence===promptSequence.current)setPromptBusy(false)}
 }
 const savePrompt=async()=>{
  if(promptSaving||promptBusy||!prompt||!promptDirty)return
  const id=promptAgent;let persisted=false
  setPromptSaving(true);setPromptError('');setPromptNotice('')
  try{
   if(personaDraft!==prompt.persona){
    const latest=(await get<Agent[]>('/api/agents')).find(agent=>agent.id===id)
    if(!latest)throw Error(t('rooms.noAgents'))
    const saved=await post<Agent>('/api/agents',{...latest,systemPrompt:personaDraft})
    persisted=true;setPrompt(previous=>previous?{...previous,persona:saved.systemPrompt}:previous)
   }
   refresh()
   const preview=await previewPrompt(id)
   setPrompt(preview);setPersonaDraft(preview.persona);setPromptNotice(t('rooms.promptSaved'))
  }catch(e){setPromptError((persisted?t('rooms.promptPartialSave')+' ':'')+(e as Error).message)}
  finally{setPromptSaving(false)}
 }
 const loadKnowledge=async()=>{setKnowledgeBusy(true);try{setKnowledge(await get<any[]>('/api/rooms/'+room.id+'/knowledge'))}catch(e){setError((e as Error).message)}finally{setKnowledgeBusy(false)}}
 const openKnowledge=async()=>{setKnowledgeOpen(true);setKnowledgeNotice('');await loadKnowledge()}
 const learnKnowledge=async()=>{if(knowledgeBusy)return;setKnowledgeBusy(true);setKnowledgeNotice('');try{await post('/api/rooms/'+room.id+'/knowledge/learn',{});setKnowledgeNotice(t('rooms.knowledgeQueued'));setTimeout(()=>void loadKnowledge(),2500)}catch(e){setError((e as Error).message)}finally{setKnowledgeBusy(false)}}
 const send=async(event?:FormEvent)=>{
  event?.preventDefault()
  if((!input.trim()&&!pendingImages.length)||sending)return
  setSending(true);setError('');jumpDown()
  const contents=input.trim(),recipients=[...targets]
  let attachmentIds:string[]=[]
  try{
   if(pendingImages.length){
    setUploading(true)
    const uploaded=await Promise.all(pendingImages.map(item=>uploadAttachment({roomId:room.id},item.file)))
    attachmentIds=uploaded.map(item=>item.id)
    pendingImages.forEach(item=>URL.revokeObjectURL(item.preview))
    setPendingImages([])
   }
  }catch(e){setError((e as Error).message);setUploading(false);setSending(false);return}
  setUploading(false)
  if(!sendAttempt.current||sendAttempt.current.input!==contents||JSON.stringify(sendAttempt.current.targets)!==JSON.stringify(recipients)||JSON.stringify(sendAttempt.current.attachmentIds)!==JSON.stringify(attachmentIds)||sendAttempt.current.reasoningLanguage!==(reasoningKo?'ko':'default'))sendAttempt.current={input:contents,targets:recipients,attachmentIds,id:crypto.randomUUID(),reasoningLanguage:reasoningKo?'ko':'default'}
  try{const result=await post<{room:RoomConfig;message:ChatMessage;job:Job;sessionId:string}>('/api/rooms/'+room.id+'/messages',{input:contents,...(attachmentIds.length?{attachmentIds}:{}),...(recipients.length?{agentIds:recipients}:{}),clientMessageId:sendAttempt.current.id,reasoningLanguage:sendAttempt.current.reasoningLanguage});dataVersion.current+=1;setMessages(previous=>previous.some(message=>message.id===result.message.id)?previous:[...previous,result.message]);setFeed(previous=>({...previous,room:result.room,sessionId:result.sessionId,jobs:[result.job,...previous.jobs.filter(job=>job.id!==result.job.id)]}));setInput('');if(inputRef.current)inputRef.current.style.height='';setTargets([]);setRecipientsOpen(false);sendAttempt.current=null;await load();await onSaved();inputRef.current?.focus({preventScroll:true})}
  catch(e){setError((e as Error).message)}finally{setSending(false)}
 }
 const approve=async(id:string,allow:boolean)=>{if(approvalBusy)return;setApprovalBusy(id);setError('');try{await resolveApproval(id,allow);dataVersion.current+=1;setFeed(previous=>({...previous,approvals:previous.approvals.filter(approval=>approval.id!==id)}));refresh()}catch(e){setError((e as Error).message)}finally{await load();setApprovalBusy('')}}
 const stop=async()=>{if(stopping)return;setStopping(true);setError('');try{await post('/api/rooms/'+room.id+'/stop',{});dataVersion.current+=1;if(activeTurnId.current)terminalTurnIds.current.add(activeTurnId.current);setLive(null);await load();await onSaved()}catch(e){setError((e as Error).message)}finally{setStopping(false)}}
 const mention=(agent:Agent)=>setTargets(previous=>previous.includes(agent.id)?previous.filter(id=>id!==agent.id):[...previous,agent.id])
 return <div className="room-conversation">
  {settingsTarget&&createPortal(<ConversationSettings permissionControl={<ExecutionPermissionsSetting/>} hideThinking reasoningControl={<RoomReasoningSelect room={current} agents={agents} providers={providers} value={current.reasoningEffort||''} onChange={effort=>void changeRoomOption('reasoningEffort',effort)} defaultLabel={t('rooms.reasoningDefault')} disabled={optionsBusy} className="w-full"/>} showReasoning={showReasoning} setShowReasoning={setShowReasoning} reasoningKo={reasoningKo} setReasoningKo={setReasoningKo} toolsEnabled={current.toolsEnabled===true} setToolsEnabled={value=>void changeRoomOption('toolsEnabled',value)} autoLearn={current.autoLearning===true} setAutoLearn={value=>void changeRoomOption('autoLearning',value)} optionsBusy={optionsBusy} optionSaving={optionsBusy} optionError={optionError} learning={knowledgeBusy} learnDisabled={!sessionId||running} onLearn={learnKnowledge} notice={knowledgeNotice}/>,settingsTarget)}
  <section inert={sidebarModal} aria-hidden={sidebarModal||undefined} className="room-main" aria-label={t('rooms.headerAria',{name:current.name})}>
   <header className="flex shrink-0 items-center gap-3 border-b border-divider bg-surface px-4 py-3 sm:px-6">
    <div className="grid size-10 shrink-0 place-items-center rounded-xl border border-divider bg-canvas text-brand-hover"><Hash size={20}/></div>
    <div className="min-w-0 flex-1"><h1 className="truncate text-base font-semibold text-ink">{current.name}</h1><p className="truncate text-xs text-muted">{current.topic||t('rooms.topicFallback')}</p></div>
    <span className="hidden shrink-0 items-center gap-1.5 text-xs text-muted sm:flex"><UsersRound size={14}/>{current.ownerName||t('rooms.me')}{t('rooms.withAgents',{count:roster.length})}</span>
    <Button variant="ghost" size="sm" className="shrink-0" onClick={()=>setInspector(true)}><Settings size={15}/><span className="hidden sm:inline">{t('rooms.groupSettings')}</span></Button>
   </header>

   <div className="room-scroll" ref={scrollRef} onScroll={onScroll} role="log" aria-label={t('rooms.logAria')} aria-busy={loading}>
    {loading?<div className="room-feed-loading"><LoaderCircle size={20} className="animate-spin"/> {t('rooms.loading')}</div>:!visible.length?<div className="room-first-message"><div className="room-empty-avatars"><Avatar owner/>{roster.slice(0,3).map((agent,index)=><Avatar key={agent.id} agent={agent} index={index}/>)}</div><h2>{t('rooms.firstTitle')}</h2><p>{t('rooms.firstDesc')}<br/>{t('rooms.firstDesc2')}</p><div><span><UsersRound size={14}/> {t('rooms.mentionOne')}</span><span><BookOpenText size={14}/> {t('rooms.roomContinues')}</span></div></div>:<><div className="room-transcript-start"><span>{t('rooms.records')}</span></div>{visible.map(message=>{const owner=message.role==='user';const shared=message.metadata?.kind==='learning_report'&&(message.metadata?.learningScope==='room'||message.metadata?.source==='knowledge');const agent=shared?undefined:agents.find(item=>item.id===message.agent_id);return <TranscriptMessage key={message.id} active={visibleView} message={message} showReasoning={showReasoning} agent={agent} name={shared?t('rooms.sharedKnowledge'):owner?(current.ownerName||t('rooms.me')):(agent?.name||message.agent_id||t('rooms.agentFallback'))} owner={owner} index={Math.max(0,current.agentIds.indexOf(message.agent_id||''))}/>})}</>}
    {live&&<div className="room-message room-message-agent room-message-live"><Avatar agent={agents.find(agent=>agent.id===live.agentId)}/><div className="room-message-main"><div className="room-message-byline"><strong>{agents.find(agent=>agent.id===live.agentId)?.name||live.agentId}</strong><span className="room-live-label">{!live.done&&<i/>}{live.error?t('rooms.live.stopped'):live.done?t('rooms.live.saving'):t('rooms.live.responding')}</span></div>{showReasoning&&live.reasoning&&<details className="room-reasoning"><summary>{t('rooms.live.showReasoning')}</summary><pre>{live.reasoning}</pre></details>}{live.text?<MessageBody text={live.text}/>:!live.error&&<span className="room-typing"><i/><i/><i/></span>}{live.tool&&<div className="room-tool-live"><TerminalSquare size={13}/>{t('rooms.live.toolRunning',{tool:live.tool})}</div>}{live.error&&<p className="room-message-error">{translateError(live.error)}</p>}</div></div>}
    {running&&!live&&<div className="room-message room-message-agent room-message-live"><Avatar agent={speaker}/><div className="room-message-main"><div className="room-message-byline"><strong>{speaker?.name||t('rooms.waitingSpeaker')}</strong><span className="room-live-label">{speaker?t('rooms.preparing'):t('rooms.queuedWait')}</span></div>{speaker&&<span className="room-typing"><i/><i/><i/></span>}</div></div>}
    {loadError&&<Notice message={loadError}/>}
   </div>
   {moreBelow&&<Button variant="bare" className="room-new-messages" onClick={jumpDown}><ArrowDown size={14}/> {t('rooms.newMessages')}</Button>}
   <div className="conversation-composer-wrap">
    {pendingImages.length>0&&<div className="mb-2 flex flex-wrap items-center gap-2">
     {pendingImages.map(item=><div key={item.key} className="relative h-16 w-16 overflow-hidden rounded-lg border border-divider bg-[#FAF7F1]">
      <img src={item.preview} alt={item.file.name} className="h-full w-full object-cover"/>
      <button type="button" onClick={()=>removeImage(item.key)} aria-label={t('chat.attachRemove')} title={t('chat.attachRemove')} className="absolute right-0.5 top-0.5 grid size-5 place-items-center rounded-full bg-black/60 text-white hover:bg-black/80"><X size={12}/></button>
     </div>)}
    </div>}

    {pendingApprovals.length>0&&<div className="room-approvals-stack" ref={approvalRef} tabIndex={-1}>{pendingApprovals.map(approval=><div key={approval.id} className="room-approval" data-room-approval><div><ShieldCheck size={15}/><strong>{approval.tool}</strong><span>{t('rooms.approvalRequest')}</span></div><details><summary>{t('rooms.approvalShow')}</summary><pre>{JSON.stringify(approval.args,null,2)}</pre></details><div className="room-approval-actions"><Button size="sm" variant="ghost" disabled={Boolean(approvalBusy)} onClick={()=>void approve(approval.id,false)}>{t('rooms.deny')}</Button><Button size="sm" variant="primary" disabled={Boolean(approvalBusy)} onClick={()=>void approve(approval.id,true)}>{approvalBusy===approval.id?t('rooms.processing'):t('rooms.approveOnce')}</Button></div></div>)}</div>}
    {error&&<Notice message={error}/>}
    <form className="conversation-composer" onSubmit={send}>
     <TextArea ref={inputRef} className="conversation-composer-input" aria-label={t('rooms.messageAria')} placeholder={mode==='mentioned'?t('rooms.mentionPlaceholder'):t('rooms.composerPlaceholder',{name:current.name})} value={input} onChange={e=>{setInput(e.target.value);e.currentTarget.style.height='auto';e.currentTarget.style.height=Math.min(e.currentTarget.scrollHeight,180)+'px'}} onKeyDown={e=>{if(e.key==='Enter'&&!e.shiftKey&&!e.nativeEvent.isComposing){e.preventDefault();void send()}}} rows={1} disabled={sending}/>
     <div className="chat-composer-controls conversation-composer-controls">
      <div className="chat-composer-options conversation-composer-options">
       <Button variant="ghost" size="icon" className="md:hidden" onClick={openList} aria-label={showList?t('rooms.listCollapse'):t('rooms.listExpand')}><Menu size={17}/></Button>
       <RoomActions active={visibleView} actions={[
        {label:t('rooms.taskAction'),icon:<UsersRound size={16}/>,run:()=>{setTeamOpen(true);setInspector(false)}},
        {label:t('rooms.editParticipants'),icon:<UsersRound size={16}/>,run:()=>{setInspector(true);setRecipientsOpen(false)}},
        {label:t('rooms.sharedKnowledge'),icon:<BookOpenText size={16}/>,run:()=>void openKnowledge()},
        {label:t('rooms.systemPrompt'),icon:<FileText size={16}/>,run:()=>void openPrompt()},
       ]}/>
       <Button type="button" variant="ghost" size="icon" className="!h-7 !w-7 !border-0 !bg-transparent !text-[#5C544A]" title={t('chat.attach')} aria-label={t('chat.attach')} onClick={()=>imageInputRef.current?.click()} disabled={sending||uploading}>{uploading?<LoaderCircle size={16} className="animate-spin"/>:<Paperclip size={16}/>}</Button>
       <input ref={imageInputRef} type="file" accept={ROOM_ATTACH_ALLOWED.join(',')} multiple className="sr-only" aria-label={t('chat.attach')} onChange={onPickImages}/>

       <div className="relative">
        <Button variant="ghost" ref={recipientsPanel.trigger} onClick={()=>{setRecipientsOpen(value=>!value)}} className="conversation-recipients chat-agent !h-7 !min-h-0 !border-0 !px-2 !py-1 !text-[11px]" aria-label={t('rooms.mentionOptions')} aria-expanded={recipientsOpen} aria-haspopup="dialog"><UsersRound size={13}/><span className="truncate">{targets.length===roster.length&&targets.length?t('rooms.everyone'):targets.length===1?roster.find(agent=>agent.id===targets[0])?.name:targets.length?t('rooms.responders',{count:targets.length}):t('rooms.replyAuto')}</span><ChevronDown size={11}/></Button>
        {recipientsOpen&&recipientsPanel.position&&createPortal(<div ref={recipientsPanel.panel} style={recipientsPanel.position} role="dialog" aria-label={t('rooms.mentionOptions')} className="z-[80] overflow-y-auto rounded-xl border border-divider bg-surface p-2 shadow-xl">
         <Button variant="ghost" className="mb-1 w-full !justify-start !text-xs" aria-pressed={!targets.length} onClick={()=>setTargets([])}>{t('rooms.autoResponders')}{!targets.length&&<Check size={13}/>}</Button>
         <Button variant="ghost" className="mb-1 w-full !justify-start !text-xs" aria-pressed={targets.length===roster.length&&targets.length>0} onClick={()=>setTargets(roster.map(agent=>agent.id))}>{t('rooms.everyone')}{targets.length===roster.length&&targets.length>0&&<Check size={13}/>}</Button>
         {roster.map((agent,index)=><Button variant="ghost" key={agent.id} className="flex w-full !justify-start gap-2 !text-xs" aria-pressed={targets.includes(agent.id)} onClick={()=>mention(agent)}><Avatar agent={agent} size="small" index={index}/><span className="min-w-0 flex-1 truncate text-left">{agent.name}</span>{targets.includes(agent.id)&&<Check size={13}/>}</Button>)}
        </div>,document.body)}
       </div>

      </div>
      <div className="ml-auto flex shrink-0 items-center gap-2">

       {running&&<Button size="sm" variant="ghost" disabled={stopping} onClick={()=>void stop()}><Square size={12} fill="currentColor"/>{stopping?t('rooms.stopping'):t('rooms.stop')}</Button>}
       <Button type="submit" className="conversation-composer-send" aria-label={t('rooms.sendAria')} disabled={sending||uploading||(!input.trim()&&!pendingImages.length)||!current.agentIds.length}>{sending?<LoaderCircle size={18} className="animate-spin"/>:<ArrowUp size={19}/>}</Button>
      </div>
     </div>
    </form>
   </div>
   {visibleView&&showActivity&&<DialogBackdrop onDismiss={()=>setShowActivity(false)}><DialogPanel size="wide" aria-label={t('rooms.activityTitle')}><RoomActivity jobs={feed.jobs} executions={feed.executions} learningJobs={feed.learningJobs} recordedOperations={feed.operations} sessionId={sessionId} openSession={openSession} onClose={()=>setShowActivity(false)}/></DialogPanel></DialogBackdrop>}
  </section>
  {visibleView&&teamOpen&&<DialogBackdrop onDismiss={()=>setTeamOpen(false)}>
   <DialogPanel size="wide" className="room-team-dialog" aria-label={getLocale()==='en'?'AI collaboration':'AI 협업 작업'}>
    <header className="room-team-dialog-header">
     <div className="min-w-0"><span className="room-team-eyebrow">{getLocale()==='en'?'GROUP COLLABORATION':'그룹 협업'}</span>
      <h2>{getLocale()==='en'?'Assign a team task':'AI에게 협업 작업 맡기기'}</h2>
      <p>{getLocale()==='en'?'Keep chatting normally. Plan, progress and outcomes are tracked here.':'그룹 대화는 그대로 두고, 작업 계획과 진행 결과는 이곳에서 확인합니다.'}</p>
     </div>
     <Button size="icon" variant="ghost" className="!size-10" aria-label={getLocale()==='en'?'Close collaboration':'협업 창 닫기'} onClick={()=>setTeamOpen(false)}><X size={20}/></Button>
    </header>
    <div className="room-team-dialog-content">
     <RoomTeamLauncher roomId={room.id} sessionId={sessionId} participantCount={roster.length} agents={roster.map(agent=>({id:agent.id,name:agent.name}))} toolsEnabled={current.toolsEnabled===true}
      onEnableTools={()=>changeRoomOption('toolsEnabled',true)} active={visibleView}/>
    </div>
   </DialogPanel>
  </DialogBackdrop>}
  {visibleView&&inspector&&<DialogBackdrop onDismiss={()=>setInspector(false)}><DialogPanel size="wide" className="room-settings-dialog" aria-label={t('rooms.groupSettings')}><div className="room-dialog-header"><h2>{t('rooms.groupSettings')}</h2><Button variant="ghost" size="icon" onClick={()=>setInspector(false)} aria-label={t('rooms.settingsClose')}><X size={18}/></Button></div><div className="room-dialog-body"><RoomSettings value={draft} onChange={updateDraft} agents={agents} providers={providers} disabled={saving}/>{saved&&<p className="room-saved"><Check size={13}/> {t('rooms.settingsSaved')}</p>}<Button variant="ghost" className="mt-3 w-full !justify-start !text-xs" onClick={()=>{setShowActivity(true);setInspector(false)}} aria-expanded={showActivity}><Activity size={14}/>{t('rooms.activity')}{feed.jobs.length>0&&' '+feed.jobs.length}</Button>{(learningNotice||learningActive>0||memoryCount>0)&&<p className="room-note">{learningNotice}{learningActive>0&&` · ${t('rooms.learning')} ${learningActive}`}{memoryCount>0&&` · ${t('rooms.memory',{count:memoryCount})}`}</p>}<Button variant="bare" className="room-reset" onClick={()=>void reset()} disabled={stopping}><RotateCcw size={13}/> {t('rooms.reset')}</Button><Button variant="bare" className="room-delete" onClick={()=>void remove()}><Trash2 size={13}/> {t('rooms.deleteRoom')}</Button></div><div className="room-dialog-footer"><Button variant="primary" disabled={!dirty||saving||!draft.name.trim()||!draft.agentIds.length} onClick={()=>void save()}>{saving?<LoaderCircle size={14} className="animate-spin"/>:<Check size={14}/>} {t('rooms.saveChanges')}</Button></div></DialogPanel></DialogBackdrop>}
  {visibleView&&promptOpen&&<DialogBackdrop onDismiss={closePrompt}><DialogPanel size="wide" aria-label={t('rooms.systemPrompt')}><div className="room-dialog-header"><div><span className="room-eyebrow">{t('rooms.systemPrompt')}</span><h2>{t('rooms.systemPromptHint')}</h2></div><Button size="icon" variant="ghost" aria-label={t('rooms.close')} disabled={promptSaving} onClick={closePrompt}><X size={18}/></Button></div><div className="room-dialog-body">{roster.length>1&&<FormField label={t('rooms.systemPromptAgent')}><SelectInput disabled={promptSaving||promptBusy} value={promptAgent} onChange={e=>void openPrompt(e.target.value)}>{roster.map(agent=><option key={agent.id} value={agent.id}>{agent.name}</option>)}</SelectInput></FormField>}{prompt&&!promptBusy&&<p className="room-note">{t('rooms.systemPromptStats',{chars:prompt.chars.toLocaleString(),tokens:prompt.tokens.toLocaleString(),personaChars:prompt.personaChars.toLocaleString(),personaTokens:prompt.personaTokens.toLocaleString()})}</p>}{promptBusy?<p className="room-note"><LoaderCircle size={14} className="animate-spin"/> {t('rooms.systemPromptLoading')}</p>:prompt&&<><details className="room-prompt-part" open><summary>{t('rooms.systemPromptCommon')} · {prompt.commonChars.toLocaleString()}자 / {prompt.commonTokens.toLocaleString()}토큰</summary><pre className="room-system-prompt">{prompt.common}</pre></details><details className="room-prompt-part"><summary>{t('rooms.systemPromptPersona')} · {prompt.personaChars.toLocaleString()}자 / {prompt.personaTokens.toLocaleString()}토큰</summary><TextArea aria-label={t('rooms.systemPromptPersona')} className="room-system-prompt" rows={10} disabled={promptSaving} value={personaDraft} onChange={e=>setPersonaDraft(e.target.value)}/></details><details className="room-prompt-part"><summary>{t('rooms.systemPromptCombined')} · {prompt.chars.toLocaleString()}자 / {prompt.tokens.toLocaleString()}토큰</summary><pre className="room-system-prompt">{prompt.prompt}</pre></details></>}<Notice message={promptError}/>{promptNotice&&<p role="status" className="room-saved"><Check size={13}/>{promptNotice}</p>}</div><div className="room-dialog-footer"><span>{t('rooms.systemPromptHint')}</span><Button variant="primary" disabled={promptSaving||promptBusy||!promptDirty} onClick={()=>void savePrompt()}>{promptSaving?<LoaderCircle size={14} className="animate-spin"/>:<Check size={14}/>} {t('rooms.saveChanges')}</Button><Button disabled={promptSaving} onClick={closePrompt}>{t('rooms.close')}</Button></div></DialogPanel></DialogBackdrop>}
{visibleView&&knowledgeOpen&&<DialogBackdrop onDismiss={()=>setKnowledgeOpen(false)}><DialogPanel size="wide" aria-label={t('rooms.sharedKnowledge')}><div className="room-dialog-header"><div><span className="room-eyebrow">{t('ui.label.sharedKnowledge')}</span><h2>{t('rooms.knowledgeOf',{name:current.name})}</h2></div><Button size="icon" variant="ghost" aria-label={t('rooms.close')} onClick={()=>setKnowledgeOpen(false)}><X size={18}/></Button></div><div className="room-dialog-body"><p className="room-note">{t('rooms.knowledgeDesc')}</p><div className="room-knowledge-list">{knowledgeBusy&&!knowledge.length&&<p className="room-note"><LoaderCircle size={14} className="animate-spin"/> {t('rooms.knowledgeLoading')}</p>}{!knowledgeBusy&&!knowledge.length&&<p className="room-note">{t('rooms.knowledgeEmpty')}</p>}{knowledge.map(item=>{const sources=(item.sources||[]).map((source:any)=>[source.agentName||source.agentId||'?',source.model||t('rooms.modelUnrecorded')].filter(Boolean).join(' · ')).filter(Boolean).join(', ');return <div className={'room-knowledge-item '+(item.status==='superseded'?'is-superseded':'')} key={item.id}><div className="room-knowledge-head"><strong>{item.type}</strong><span>{item.verification||'unverified'}</span><span>{item.status==='active'?t('rooms.knowledgeActive'):t('rooms.knowledgeSuperseded')}</span></div><p>{item.text}</p><small>{t('rooms.source')}: {sources||t('rooms.noRecord')}</small></div>})}</div>{knowledgeNotice&&<p className="room-saved"><Check size={13}/>{knowledgeNotice}</p>}</div><div className="room-dialog-footer"><span>{t('rooms.selectedKnowledge')}</span><div className="flex gap-2"><Button variant="secondary" disabled={knowledgeBusy} onClick={()=>void learnKnowledge()}>{knowledgeBusy?<LoaderCircle size={14} className="animate-spin"/>:<RefreshCw size={14}/>} {t('rooms.learnNow')}</Button><Button onClick={()=>setKnowledgeOpen(false)}>{t('rooms.close')}</Button></div></div></DialogPanel></DialogBackdrop>}
 </div>
}

function RoomActivity({jobs,executions,learningJobs,recordedOperations,sessionId,openSession,onClose}:{jobs:Job[];executions:Execution[];learningJobs:Job[];recordedOperations:Operation[];sessionId?:string;openSession:(id:string)=>void;onClose:()=>void}){
 useLocale()
 const [selected,setSelected]=useState(''),[operations,setOperations]=useState<Operation[]>([]),[error,setError]=useState(''),[loading,setLoading]=useState(false)
 useEffect(()=>{let valid=true;setOperations([]);setError('');if(!selected)return;setLoading(true);get<Operation[]>('/api/executions/'+selected+'/operations').then(rows=>{if(valid)setOperations(rows)}).catch(e=>{if(valid)setError(e.message)}).finally(()=>{if(valid)setLoading(false)});return()=>{valid=false}},[selected])
 return <div className="room-activity"><div className="room-activity-title"><span><Activity size={15}/> {t('rooms.activityTitle')}</span><div>{sessionId&&<Button size="sm" variant="ghost" onClick={()=>openSession(sessionId)}>{t('rooms.originalSession')} <ArrowRight size={12}/></Button>}<Button size="icon" variant="ghost" aria-label={t('rooms.activityClose')} onClick={onClose}><X size={15}/></Button></div></div><div className="room-activity-scroll">{!jobs.length&&!executions.length&&<p className="room-note">{t('rooms.noActivity')}</p>}{jobs.slice(0,8).map(job=><div key={job.id} className="room-job-row"><span className={'room-job-status '+(active(job.status)?'is-running':'')}>{labels[job.status]?t(labels[job.status]):job.status}</span><span>{t('rooms.turns',{current:job.stepIndex||0,total:job.stepTotal||0})}</span><time>{stamp(job.createdAt)}</time>{job.error&&<p>{translateError(job.error)}</p>}</div>)}{executions.length>0&&<div className="room-execution-buttons">{executions.slice(0,12).map(execution=><Button variant="bare" key={execution.id} className={selected===execution.id?'is-selected':''} onClick={()=>setSelected(selected===execution.id?'':execution.id)}><TerminalSquare size={12}/>{t('rooms.executionButton',{status:labels[execution.status]?t(labels[execution.status]):execution.status,tools:execution.toolCalls||0,tokens:execution.tokens||0})}</Button>)}</div>}{loading&&<span className="room-note">{t('rooms.loadingEvidence')}</span>}{selected&&!loading&&!operations.length&&!error&&<p className="room-note">{t('rooms.noToolCalls')}</p>}{(selected?operations:recordedOperations.slice(0,10)).map(operation=><details className="room-operation" key={operation.id}><summary><TerminalSquare size={12}/>{operation.tool||operation.toolName||operation.name||t('rooms.toolFallback')}<span>{operation.status?t(labels[operation.status]||'rooms.recordFallback'):t('rooms.recordFallback')}</span></summary><pre>{JSON.stringify(operation,null,2)}</pre></details>)}{learningJobs.length>0&&<div className="room-learning-log"><BookOpenText size={13}/><span>{t('rooms.learningJobs',{total:learningJobs.length,done:learningJobs.filter(job=>job.status==='completed').length})}</span></div>}{selected&&<RunEventTimeline executionId={selected}/>}<TeamWorkflowPanel filterSessionId={sessionId}/><Notice message={error}/></div></div>
}
