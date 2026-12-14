import {toolLabel} from '../toolPresentation'
import {ConversationSettings} from '../components/ConversationSettings'
import {usePersistentConversationToggle,usePersistentReasoningEffort,usePersistentKoreanReasoning} from '../hooks/usePersistentConversationPreference'
import {matchesRoomRefresh,type RefreshScope} from '../refreshEvents'
import {ExecutionPermissions} from '../components/ExecutionPermissions'
import {createPortal} from 'react-dom'
import {useAnchoredPanel} from '../hooks/useAnchoredPanel'
import {groupChatTurns} from '../utils/chatTurns'
import {conversationThinking} from '../conversationPreferences'
import {RoomTeamLauncher} from '../components/RoomTeamLauncher'
import {formatRunEventDetail} from '../runEventPresentation'
import {useTranscriptScroll} from '../hooks/useTranscriptScroll'
import {clipboardImageFiles} from '../utils/clipboardImages'
import {useCallback,useEffect,useMemo,useRef,useState,type ChangeEvent,type ClipboardEvent,type FormEvent} from 'react'
import {Activity,ArrowDown,ArrowUp,AtSign,BookOpenText,Check,ChevronDown,FileText,Hash,LoaderCircle,Menu,Paperclip,Settings,Plus,RefreshCw,RotateCcw,Settings2,ShieldCheck,Square,TerminalSquare,Trash2,UsersRound,X} from 'lucide-react'
import {get,post,del,resolveApproval,uploadAttachment,type Agent,type ChatMessage,type Provider} from '../api'
import {Button,TextArea,TextInput,SelectInput} from '../components/Primitives'
import {DialogBackdrop,DialogPanel} from '../components/Dialog'
import {FormField,Notice,refresh,useRemote,Folded} from '../components/UI'
import {composerClass,composerControlsClass,composerInputClass,composerOptionsClass,composerSendClass,composerWrapClass} from '../components/chat/uiClasses'
import {t,useLocale} from '../i18n'
import {translateError} from '../i18n/errors'
import {tx} from '../i18n/uiExtra'
import {ROOM_ATTACH_ALLOWED,ROOM_ATTACH_LIMIT,emptyLive,initialFeed,labels,active,draftOf,eyebrowCls,noteCls,dialogBodyCls,dialogFooterCls,dialogFooterNoteCls,headerSettingsCls,avatarStackCls,liveLabelCls,pulseDotCls,systemPromptCls,promptPartCls,promptSummaryCls,Avatar,DialogHeader,SavedMessage,TypingDots,ReasoningBlock,messageAvatarCls,messageCls,messageMainCls,bylineCls,bylineNameCls,type RoomConfig,type RoomDraft,type FeedState,type LiveDraft,type RoomEvent,type PendingRoomImage,type Job} from './rooms/roomShared'
import {RoomSettings} from './rooms/RoomSettings'
import {TranscriptMessage,RoomActivity,MessageBody} from './rooms/RoomTranscript'

export function RoomsPage({openSession,openSettings,active:visibleView=true}:{openSession:(id:string)=>void;openSettings:()=>void;active?:boolean}){
 useLocale()
 const rooms=useRemote<RoomConfig[]>('/api/rooms',[],visibleView)
 const agents=useRemote<Agent[]>('/api/agents',[],visibleView)
 const providers=useRemote<Provider[]>('/api/providers',[],visibleView)
 const [selected,setSelected]=useState(()=>{try{return localStorage.getItem('dominion.room.selected')||''}catch{return ''}})
 const [showList,setShowList]=useState(false)
 useEffect(()=>{if(!visibleView)setShowList(false)},[visibleView])
 const [creating,setCreating]=useState<RoomDraft|null>(null)
 const [saving,setSaving]=useState(false),[error,setError]=useState(''),[query,setQuery]=useState('')
 const current=rooms.value.find(room=>room.id===selected)
 useEffect(()=>{if(rooms.loading)return;if(!rooms.value.some(room=>room.id===selected))setSelected(rooms.value[0]?.id||'')},[rooms.value,rooms.loading,selected])
 useEffect(()=>{try{if(selected)localStorage.setItem('dominion.room.selected',selected)}catch{}},[selected])
 const selectRoom=(id:string)=>{setSelected(id);setError('');if(window.innerWidth<840)setShowList(false)}
 const createRoom=async()=>{
  if(!creating||saving)return;setSaving(true);setError('')
  try{const created=await post<RoomConfig>('/api/rooms',creating);await rooms.reload();setSelected(created.id);setCreating(null);if(window.innerWidth<840)setShowList(false);refresh()}
  catch(e){setError((e as Error).message)}finally{setSaving(false)}
 }
 // Conversational start: the empty group screen teaches by doing.
 // One tap says the sentence; the setup command creates room/agent.
 const saySetup=async(text:string)=>{
  if(saving)return;setSaving(true);setError('')
  try{
   const setup=await post<{handled:boolean;error?:string;room?:RoomConfig}>('/api/setup/command',{text})
   if(!setup.handled||setup.error)throw new Error(setup.error||text)
   await rooms.reload();await agents.reload()
   if(setup.room?.id)setSelected(setup.room.id)
   refresh()
  }catch(e){setError((e as Error).message)}finally{setSaving(false)}
 }
 const filtered=rooms.value.filter(room=>(room.name+' '+(room.topic||'')).toLowerCase().includes(query.toLowerCase()))
 return <div className="relative flex h-full min-h-0 overflow-hidden bg-surface-soft">
  {showList&&<Button variant="bare" className="absolute inset-0 z-[34] hidden border-0 bg-[color-mix(in_srgb,var(--color-ink-soft)_13.3%,transparent)] max-[840px]:block" aria-label={t('rooms.listClose')} onClick={()=>setShowList(false)}/>}
  <aside className={'z-20 min-h-0 w-[228px] shrink-0 basis-[228px] flex-col border-r border-divider bg-surface-warm max-[1041px]:w-[205px] max-[1041px]:basis-[205px] max-[840px]:absolute max-[840px]:inset-y-0 max-[840px]:left-0 max-[840px]:z-[35] max-[840px]:w-[245px] max-[840px]:max-w-[85vw] max-[840px]:shadow-[10px_0_30px_color-mix(in_srgb,var(--color-ink-muted)_7.1%,transparent)] '+(showList?'flex':'hidden')} aria-label={t('rooms.listAria')}>
   <div className="flex items-center justify-between px-[18px] pt-[26px] pb-5 max-[1041px]:pr-3 max-[1041px]:pl-[15px]"><div><span className={eyebrowCls}>{t('ui.label.yourCircle')}</span><h2 className="m-0 !text-ui-emphasis font-[750] max-[1041px]:!text-ui-body">{t('rooms.listTitle')}</h2></div><Button size="icon" variant="ghost" className="!text-muted" title={t('rooms.new')} aria-label={t('rooms.newAria')} onClick={()=>{setCreating(draftOf());setError('')}}><Plus size={19}/></Button></div>
   <div className="px-3.5 pb-[15px]"><TextInput className="!border-divider !bg-surface-soft !px-[11px] !py-[9px] !text-ui-xs" aria-label={t('rooms.searchAria')} placeholder={t('rooms.search')} value={query} onChange={e=>setQuery(e.target.value)}/></div>
   <div className="min-h-0 flex-1 overflow-y-auto px-[9px]">{filtered.map(room=><Button variant="bare" key={room.id} className={'group mb-[5px] flex w-full items-start gap-2.5 rounded-xl border px-2.5 py-3.5 text-left text-muted transition duration-150 '+(selected===room.id?'border-divider-strong bg-surface shadow-[0_3px_12px_color-mix(in_srgb,var(--color-ink-muted)_3.1%,transparent)] hover:bg-surface':'border-transparent bg-transparent hover:bg-divider-quiet')} onClick={()=>selectRoom(room.id)} aria-current={selected===room.id?'true':undefined}><span className="grid h-[34px] w-[31px] shrink-0 basis-[31px] place-items-center rounded-[10px] bg-divider text-muted group-aria-[current=true]:bg-brand-subtle group-aria-[current=true]:text-brand"><Hash size={18}/></span><span className="flex min-w-0 flex-col gap-1"><strong className="truncate text-ui-sm text-ink-stone">{room.name}</strong><small className="line-clamp-1 text-ui-tiny text-muted">{room.topic||t('rooms.space')}</small><span className="mt-[3px] flex items-center gap-1.5 text-ui-micro text-muted">{t('rooms.me')} + {room.agentIds?.length||0}{t('rooms.people')}{room.status==='running'&&<i className="size-[5px] rounded-full bg-muted-medium" title={t('rooms.st.running')}/>}</span></span></Button>)}
    {!rooms.loading&&!filtered.length&&<div className="px-2.5 py-3 text-center text-ui-xs text-muted">{query?t('rooms.noSearch'):t('rooms.empty')}</div>}
   </div>
   <div className="flex shrink-0 items-center gap-[9px] border-t border-divider px-2.5 py-1.5 text-ui-micro leading-[1.8] text-muted"><Button variant="ghost" onClick={openSettings} className="w-full !justify-start gap-2 !text-xs" aria-label={t('nav.settings')}><Settings size={17}/>{t('nav.settings')}</Button></div>
  </aside>
  {current?<RoomConversation key={current.id} room={current} visibleView={visibleView} agents={agents.value} providers={providers.value} openList={()=>setShowList(v=>!v)} showList={showList} openSession={openSession} onSaved={async()=>{await rooms.reload();refresh()}} onRemoved={async()=>{setSelected('');await rooms.reload()}}/>:<div className="flex min-w-0 flex-1 flex-col items-center justify-center p-4 text-center"><header className="absolute inset-x-0 top-0 flex h-12 items-center px-3"><Button variant="ghost" size="icon" aria-label={t('rooms.listExpand')} onClick={()=>setShowList(value=>!value)}><Menu size={18}/></Button></header><div className="mb-[27px] grid size-10 -rotate-6 place-items-center rounded-[28px] border border-divider-strong bg-divider text-muted"><UsersRound size={40}/></div><h1 className="mt-2.5 mb-[18px] !text-ui-display text-muted-strong">{t('rooms.welcome.title')}</h1><p className="m-0 mb-6 text-ui-sm text-muted">{t('rooms.welcome.line1')}</p><div className="mb-5 flex flex-wrap items-center justify-center gap-2"><Button variant="primary" className="!rounded-full !text-ui-sm" disabled={saving} onClick={()=>void saySetup(t('rooms.welcome.exampleRoom'))}>“{t('rooms.welcome.exampleRoom')}”</Button><Button variant="ghost" className="!rounded-full !text-ui-sm" disabled={saving} onClick={()=>void saySetup(t('rooms.welcome.exampleAgent'))}>“{t('rooms.welcome.exampleAgent')}”</Button></div><Folded className="text-center" label={tx('roomspg.more.ways.to.start.67351a')}><Button variant="bare" className="mt-2 !border-0 !bg-transparent !text-ui-tiny !text-muted" onClick={()=>{setCreating(draftOf());setError('')}}>{t('rooms.welcome.orManual')}</Button></Folded><Button variant="bare" className="mt-4 hidden !border-0 !bg-transparent !text-ui-tiny !text-muted max-[840px]:block" onClick={()=>setShowList(true)}>{t('rooms.viewSaved')}</Button></div>}
  {(error||rooms.error||agents.error)&&!creating&&<div className="absolute right-5 bottom-2.5 left-[240px] z-40 max-[840px]:right-[15px] max-[840px]:left-[15px]"><Notice message={error||rooms.error||agents.error}/></div>}
  {creating&&<DialogBackdrop onDismiss={()=>{if(!saving)setCreating(null)}}><DialogPanel size="wide" aria-label={t('rooms.newTitle')}><DialogHeader eyebrow={t('ui.label.startConversation')} title={t('rooms.who')} onClose={()=>setCreating(null)} disabled={saving}/><div className={dialogBodyCls}><RoomSettings layout="grid" value={creating} onChange={setCreating} agents={agents.value} providers={providers.value} disabled={saving}/><Notice message={error}/></div><div className={dialogFooterCls}><span className={dialogFooterNoteCls}>{t('rooms.createHint')}</span><Button variant="primary" className="!text-ui-tiny" onClick={()=>void createRoom()} disabled={saving||!creating.name.trim()||!creating.agentIds.length}>{saving?<LoaderCircle size={15} className="animate-spin"/>:<Plus size={15}/>} {t('rooms.create')}</Button></div></DialogPanel></DialogBackdrop>}
 </div>
}

function RoomConversation({room,agents,providers,openList,showList,openSession,onSaved,onRemoved,visibleView}:{visibleView:boolean;room:RoomConfig;agents:Agent[];providers:Provider[];openList:()=>void;showList:boolean;openSession:(id:string)=>void;onSaved:()=>Promise<void>;onRemoved:()=>Promise<void>}){
 useLocale()
 const [messages,setMessages]=useState<ChatMessage[]>([]),[feed,setFeed]=useState<FeedState>(initialFeed)
 const [loading,setLoading]=useState(true),[loadError,setLoadError]=useState(''),[error,setError]=useState('')
 const [showSettings,setShowSettings]=useState(false),[optionsBusy,setOptionsBusy]=useState(false)
 const [reasoningKo]=usePersistentKoreanReasoning()
 const [showReasoning,setShowReasoning]=usePersistentConversationToggle('showReasoning')
 const [thinkingEnabled]=usePersistentConversationToggle('thinkingEnabled')
 const [reasoningEffort]=usePersistentReasoningEffort()
 const [permissionOpen,setPermissionOpen]=useState(false),[recipientsOpen,setRecipientsOpen]=useState(false)
 const recipientsPanel=useAnchoredPanel(recipientsOpen,()=>setRecipientsOpen(false),280,'top')
 useEffect(()=>{if(!visibleView){setRecipientsOpen(false);setPermissionOpen(false);setShowSettings(false)}},[visibleView])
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
 const inputRef=useRef<HTMLTextAreaElement>(null),approvalRef=useRef<HTMLDivElement>(null),requestInFlight=useRef(false),reloadRequested=useRef(false),dataVersion=useRef(0),mounted=useRef(true),sendAttempt=useRef<{input:string;targets:string[];attachmentIds:string[];id:string;reasoningLanguage:'ko'|'original';reasoningEffort?:string;thinking?:boolean}|null>(null)
 const activeTurnId=useRef<string|null>(null),retiredTurnIds=useRef(new Set<string>()),terminalTurnIds=useRef(new Set<string>())
 const imageInputRef=useRef<HTMLInputElement>(null),pendingImagesRef=useRef<PendingRoomImage[]>([])
 const [pendingImages,setPendingImages]=useState<PendingRoomImage[]>([])
 const [uploading,setUploading]=useState(false)
 pendingImagesRef.current=pendingImages
 useEffect(()=>()=>{pendingImagesRef.current.forEach(item=>URL.revokeObjectURL(item.preview))},[])
 const addImages=(files:File[])=>{
  if(!files.length)return
  if(files.some(file=>!ROOM_ATTACH_ALLOWED.includes(file.type))){setError(t('chat.attachOnlyImages'));return}
  if(pendingImages.length+files.length>ROOM_ATTACH_LIMIT){setError(t('chat.attachLimit'));return}
  setPendingImages(previous=>[...previous,...files.map(file=>({
   key:`${file.name}:${file.lastModified}:${Math.random().toString(36).slice(2)}`,
   file,preview:URL.createObjectURL(file),
  }))])
 }
 const onPickImages=(event:ChangeEvent<HTMLInputElement>)=>{
  const files=Array.from(event.target.files??[])
  event.target.value=''
  addImages(files)
 }
 // A screenshot on the clipboard is an attachment, not text to paste.
 const onPasteImages=(event:ClipboardEvent<HTMLTextAreaElement>)=>{
  const files=clipboardImageFiles(event.clipboardData)
  if(!files.length)return
  event.preventDefault()
  addImages(files)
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
 const pendingApprovals=feed.approvals.filter(approval=>approval.status==='pending')
 const mode=current.routingMode||'discussion'
 const sessionId=feed.sessionId||current.sessionId
 const sessionRef=useRef(sessionId);sessionRef.current=sessionId
 const visible=messages.filter(message=>(message.role==='user'&&!message.agent_id&&(!('metadata' in message)||(message as any).metadata?.authorKind!=='agent_context'))||(message.role==='assistant'&&Boolean(message.content.trim()||message.tool_calls?.length)))
 const visibleTurns=groupChatTurns(visible)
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
     return {...base,text:item.type==='tool_start'?'':item.type==='text'?base.text+(item.text||''):base.text,reasoning:item.type==='tool_start'?'':item.type==='reasoning'?base.reasoning+(item.text||''):base.reasoning,tool:item.type==='tool_start'?(item.name||t('rooms.toolFallback')):['tool_end','tool_error'].includes(item.type)?'':base.tool}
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
 const changeRoomOption=async(field:'toolsEnabled'|'autoLearning',value:boolean)=>{
  if(optionsBusy)return
  setOptionsBusy(true);setError('')
  try{
   const updated=await post<RoomConfig>('/api/rooms',{id:room.id,[field]:value})
   dataVersion.current+=1;setFeed(previous=>({...previous,room:updated}));setDraft(previous=>({...previous,[field]:value}))
   await onSaved()
  }catch(e){setError((e as Error).message)}finally{setOptionsBusy(false)}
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
  // Conversational setup: settings by talking. Deterministic commands
  // (create room/agent, rename, persona, pasted-image avatar) are handled
  // by the engine and never reach the agents as chat.
  if(/(그룹방|대화방|에이전트).*(만들어|생성)|이름.*(바꿔|변경)|(아이콘|아바타).*(이걸로|적용)|페르소나.*(설정|바꿔)|모델 추천|맞는 모델|모델 골라|어디까지 (됐|진행)|뭐 ?하고 있|진행 상황|작업 상황|아직 하고 있|작업 (다 됐|끝났)/.test(contents)){
   try{const setup=await post<{handled:boolean;message?:string;error?:string}>('/api/setup/command',{text:contents,attachmentIds})
    if(setup.handled){setInput('');if(setup.error||setup.message)setError(setup.error||setup.message||'');await load();await onSaved();setSending(false);return}
   }catch{/* fall through to normal chat */}
  }
  if(!sendAttempt.current||sendAttempt.current.input!==contents||JSON.stringify(sendAttempt.current.targets)!==JSON.stringify(recipients)||JSON.stringify(sendAttempt.current.attachmentIds)!==JSON.stringify(attachmentIds)||sendAttempt.current.reasoningEffort!==(reasoningEffort||undefined)||sendAttempt.current.thinking!==conversationThinking(reasoningEffort,thinkingEnabled)||sendAttempt.current.reasoningLanguage!==(reasoningKo?'ko':'original'))sendAttempt.current={input:contents,targets:recipients,attachmentIds,id:crypto.randomUUID(),reasoningLanguage:reasoningKo?'ko':'original',reasoningEffort:reasoningEffort||undefined,thinking:conversationThinking(reasoningEffort,thinkingEnabled)}
  try{const result=await post<{room:RoomConfig;message:ChatMessage;job:Job;sessionId:string}>('/api/rooms/'+room.id+'/messages',{input:contents,...(attachmentIds.length?{attachmentIds}:{}),...(recipients.length?{agentIds:recipients}:{}),clientMessageId:sendAttempt.current.id,reasoningLanguage:sendAttempt.current.reasoningLanguage,reasoningEffort:sendAttempt.current.reasoningEffort,thinking:sendAttempt.current.thinking});dataVersion.current+=1;setMessages(previous=>previous.some(message=>message.id===result.message.id)?previous:[...previous,result.message]);setFeed(previous=>({...previous,room:result.room,sessionId:result.sessionId,jobs:[result.job,...previous.jobs.filter(job=>job.id!==result.job.id)]}));setInput('');if(inputRef.current)inputRef.current.style.height='';setTargets([]);setRecipientsOpen(false);sendAttempt.current=null;await load();await onSaved();inputRef.current?.focus({preventScroll:true})}
  catch(e){setError((e as Error).message)}finally{setSending(false)}
 }
 const approve=async(id:string,allow:boolean)=>{if(approvalBusy)return;setApprovalBusy(id);setError('');try{await resolveApproval(id,allow);dataVersion.current+=1;setFeed(previous=>({...previous,approvals:previous.approvals.filter(approval=>approval.id!==id)}));refresh()}catch(e){setError((e as Error).message)}finally{await load();setApprovalBusy('')}}
 const stop=async()=>{if(stopping)return;setStopping(true);setError('');try{await post('/api/rooms/'+room.id+'/stop',{});dataVersion.current+=1;if(activeTurnId.current)terminalTurnIds.current.add(activeTurnId.current);setLive(null);await load();await onSaved()}catch(e){setError((e as Error).message)}finally{setStopping(false)}}
 const mention=(agent:Agent)=>setTargets(previous=>previous.includes(agent.id)?previous.filter(id=>id!==agent.id):[...previous,agent.id])
 const status=running?'running':feed.status||current.status||'idle'
 return <div className="relative flex min-h-0 min-w-0 flex-1">
  <section className="@container/room relative flex min-h-0 min-w-0 flex-1 flex-col bg-surface" aria-label={t('rooms.headerAria',{name:current.name})}>
   <header className="flex h-14 min-h-14 min-w-0 shrink-0 items-center gap-2 border-b border-divider-soft px-3"><Button variant="bare" className="inline-flex shrink-0 border-0 bg-transparent p-[5px] text-muted" aria-label={showList?t('rooms.listCollapse'):t('rooms.listExpand')} onClick={openList}><Menu size={18}/></Button><div className="min-w-0 flex-1"><h1 className="m-0 truncate !text-ui-body font-[750]">{current.name}</h1></div><div className={avatarStackCls}><Avatar owner size="small"/>{roster.slice(0,5).map((agent,index)=><Avatar key={agent.id} agent={agent} size="small" index={index}/>)}</div>{running&&<span className="flex shrink-0 items-center gap-[5px] text-ui-micro text-muted"><i className="size-[5px] rounded-full bg-ink animate-pulse motion-reduce:animate-none"/>{labels[status]?t(labels[status]):t('st.unknown')}</span>}<Button size="icon" variant="ghost" className={headerSettingsCls} title={t('rooms.groupSettings')} aria-label={t('rooms.groupSettings')} aria-expanded={inspector} onClick={()=>{setInspector(value=>!value);setRecipientsOpen(false);setPermissionOpen(false);setShowSettings(false)}}><Settings2 size={18}/></Button></header>


   <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-7 pt-[22px] pb-3 [scrollbar-gutter:stable] max-[1450px]:px-[22px] max-[840px]:px-[17px] max-[840px]:pt-5 max-[840px]:pb-2.5" ref={scrollRef} onScroll={onScroll} role="log" aria-label={t('rooms.logAria')} aria-busy={loading}>
    {loading?<div className="flex h-full items-center justify-center gap-2.5 text-ui-xs text-muted"><LoaderCircle size={20} className="animate-spin"/> {t('rooms.loading')}</div>:!visible.length?<div className="flex h-full min-h-0 flex-col items-center justify-center px-2.5 py-4 text-center [@media(max-height:760px)]:py-3"><div className="mb-[22px] flex [@media(max-height:760px)]:mb-3.5 [&>*]:!h-[43px] [&>*]:!w-[43px] [&>*]:basis-[43px] [&>*]:rounded-2xl [&>*]:border-[3px] [&>*]:border-surface [&>*+*]:-ml-[7px]"><Avatar owner/>{roster.slice(0,3).map((agent,index)=><Avatar key={agent.id} agent={agent} index={index}/>)}</div><h2 className="m-0 mb-3 !text-ui-title font-[650] text-ink-muted max-[840px]:!text-ui-xl">{t('rooms.firstTitle')}</h2><p className="m-0 text-ui-xs !leading-[1.95] text-muted max-[840px]:text-ui-tiny">{t('rooms.firstDesc')}<br/>{t('rooms.firstDesc2')}</p><div className="mt-[25px] flex flex-wrap justify-center gap-4 text-ui-micro text-muted max-[840px]:gap-2 [@media(max-height:760px)]:hidden"><span className="inline-flex items-center gap-[5px]"><AtSign size={14}/> {t('rooms.mentionOne')}</span><span className="inline-flex items-center gap-[5px]"><BookOpenText size={14}/> {t('rooms.roomContinues')}</span></div></div>:<><div className="mb-[27px] flex items-center gap-[15px] text-ui-micro text-muted before:h-px before:flex-1 before:bg-divider-quiet before:content-[''] after:h-px after:flex-1 after:bg-divider-quiet after:content-['']"><span>{t('rooms.records')}</span></div>{visibleTurns.map(({id:turnId,message,steps})=>{const owner=message.role==='user';const shared=message.metadata?.kind==='learning_report'&&(message.metadata?.learningScope==='room'||message.metadata?.source==='knowledge');const agent=shared?undefined:agents.find(item=>item.id===message.agent_id);return <TranscriptMessage key={turnId} message={message} steps={steps} showReasoning={showReasoning} agent={agent} name={shared?t('rooms.sharedKnowledge'):owner?(current.ownerName||t('rooms.me')):(agent?.name||message.agent_id||t('rooms.agentFallback'))} owner={owner} index={Math.max(0,current.agentIds.indexOf(message.agent_id||''))}/>})}</>}
    {live&&<div className={messageCls+' opacity-95'}><Avatar agent={agents.find(agent=>agent.id===live.agentId)} className={messageAvatarCls}/><div className={messageMainCls}><div className={bylineCls}><strong className={bylineNameCls}>{agents.find(agent=>agent.id===live.agentId)?.name||live.agentId}</strong><span className={liveLabelCls}>{!live.done&&<i className={pulseDotCls+' bg-ink'}/>}{live.error?t('rooms.live.stopped'):live.done?t('rooms.live.saving'):t('rooms.live.responding')}</span></div>{showReasoning&&live.reasoning&&<ReasoningBlock text={live.reasoning}/>}{live.text?<MessageBody text={live.text}/>:!live.error&&<TypingDots/>}{live.tool&&<div className="mt-[7px] flex items-center gap-[5px] text-ui-micro text-muted"><TerminalSquare size={13}/>{t('rooms.live.toolRunning',{tool:toolLabel(live.tool)})}</div>}{live.error&&<p className="text-ui-tiny text-brand-warm">{translateError(live.error)}</p>}</div></div>}
    {running&&!live&&<div className={messageCls+' opacity-95'}><Avatar agent={speaker} className={messageAvatarCls}/><div className={messageMainCls}><div className={bylineCls}><strong className={bylineNameCls}>{speaker?.name||t('rooms.waitingSpeaker')}</strong><span className={liveLabelCls}>{speaker?t('rooms.preparing'):t('rooms.queuedWait')}</span></div>{speaker&&<TypingDots/>}</div></div>}
    {loadError&&<Notice message={loadError}/>}
   </div>
   {moreBelow&&<Button variant="bare" className="absolute bottom-[208px] left-1/2 z-[5] flex -translate-x-1/2 items-center gap-[5px] rounded-full border border-divider-warm bg-surface-muted px-3 py-[7px] text-ui-micro whitespace-nowrap text-muted-placeholder shadow-[0_4px_15px_color-mix(in_srgb,var(--color-ink-soft)_8.6%,transparent)]" onClick={jumpDown}><ArrowDown size={14}/> {t('rooms.newMessages')}</Button>}
   <div className={composerWrapClass}>
    {pendingImages.length>0&&<div className="mb-2 flex flex-wrap items-center gap-2">
     {pendingImages.map(item=><div key={item.key} className="relative h-16 w-16 overflow-hidden rounded-lg border border-divider bg-surface-soft">
      <img src={item.preview} alt={item.file.name} className="h-full w-full object-cover"/>
      <button type="button" onClick={()=>removeImage(item.key)} aria-label={t('chat.attachRemove')} title={t('chat.attachRemove')} className="absolute right-0.5 top-0.5 grid size-5 place-items-center rounded-full bg-black/60 text-white after:absolute after:-inset-1.5 after:content-[''] hover:bg-black/80"><X size={12}/></button>
     </div>)}
    </div>}

    {pendingApprovals.length>0&&<div className="mb-2 max-h-[32vh] overflow-auto [&>*:last-child]:mb-0" ref={approvalRef} tabIndex={-1}>{pendingApprovals.map(approval=><div key={approval.id} className="mb-2.5 rounded-[11px] border border-divider-strong bg-surface-active px-[13px] py-[11px] text-muted" data-room-approval><div className="flex items-center gap-[7px] text-ui-tiny"><ShieldCheck size={15}/><strong>{toolLabel(approval.tool)}</strong><span className="ml-auto text-ui-micro">{t('rooms.approvalRequest')}</span></div><details className="mt-[7px] text-ui-micro"><summary className="cursor-pointer">{t('rooms.approvalShow')}</summary><pre className="max-h-[150px] overflow-auto rounded-md bg-divider-quiet p-[9px] text-ui-micro whitespace-pre-wrap">{formatRunEventDetail(approval.args)}</pre></details><div className="mt-[7px] flex justify-end gap-[5px]"><Button size="sm" variant="ghost" className="!text-ui-micro" disabled={Boolean(approvalBusy)} onClick={()=>void approve(approval.id,false)}>{t('rooms.deny')}</Button><Button size="sm" variant="primary" className="!text-ui-micro" disabled={Boolean(approvalBusy)} onClick={()=>void approve(approval.id,true)}>{approvalBusy===approval.id?t('rooms.processing'):t('rooms.approveOnce')}</Button></div></div>)}</div>}
    {error&&<Notice message={error}/>}
    <form className={composerClass} onSubmit={send}>
     <TextArea ref={inputRef} data-composer-input className={composerInputClass} aria-label={t('rooms.messageAria')} placeholder={mode==='mentioned'?t('rooms.mentionPlaceholder'):t('chat.inputPlaceholder')} value={input} onChange={e=>{setInput(e.target.value);e.currentTarget.style.height='auto';e.currentTarget.style.height=Math.min(e.currentTarget.scrollHeight,180)+'px'}} onKeyDown={e=>{if(e.key==='Enter'&&!e.shiftKey&&!e.nativeEvent.isComposing){e.preventDefault();void send()}}} onPaste={onPasteImages} rows={1} disabled={sending}/>
     <div className={composerControlsClass}>
      <div className={composerOptionsClass}>
       <Button type="button" variant="ghost" size="icon" className="!h-9 !w-9 !border-0 !bg-transparent !text-ink-muted" title={t('chat.attach')} aria-label={t('chat.attach')} onClick={()=>imageInputRef.current?.click()} disabled={sending||uploading}>{uploading?<LoaderCircle size={16} className="animate-spin"/>:<Paperclip size={16}/>}</Button>
       <input ref={imageInputRef} type="file" accept={ROOM_ATTACH_ALLOWED.join(',')} multiple className="sr-only" aria-label={t('chat.attach')} onChange={onPickImages}/>
       <ExecutionPermissions active={visibleView} open={permissionOpen} onOpenChange={open=>{setPermissionOpen(open);if(open){setRecipientsOpen(false);setShowSettings(false)}}} onError={setError}/>
       <div className="relative">
        <Button variant="ghost" ref={recipientsPanel.trigger} onClick={()=>{setRecipientsOpen(value=>!value);setPermissionOpen(false);setShowSettings(false)}} className="max-w-[140px] min-w-0 !h-9 !min-h-0 !border-0 !px-2 !py-1 !text-ui-tiny max-[767px]:!max-w-20" aria-label={t('rooms.mentionOptions')} aria-expanded={recipientsOpen} aria-haspopup="dialog"><UsersRound size={13}/><span className="truncate">{targets.length?t('rooms.responders',{count:targets.length}):t('rooms.participants')}</span><ChevronDown size={11}/></Button>
        {recipientsOpen&&recipientsPanel.position&&createPortal(<div ref={recipientsPanel.panel} style={recipientsPanel.position} role="dialog" aria-label={t('rooms.mentionOptions')} className="z-[80] overflow-y-auto rounded-xl border border-divider bg-surface p-2 shadow-xl">
         <Button variant="ghost" className="mb-1 w-full !justify-start !text-xs" aria-pressed={!targets.length} onClick={()=>setTargets([])}>{t('rooms.autoResponders')}{!targets.length&&<Check size={13}/>}</Button>
         {roster.map((agent,index)=><Button variant="ghost" key={agent.id} className="flex w-full !justify-start gap-2 !text-xs" aria-pressed={targets.includes(agent.id)} onClick={()=>mention(agent)}><Avatar agent={agent} size="small" index={index}/><span className="min-w-0 flex-1 truncate text-left">{agent.name}</span>{targets.includes(agent.id)&&<Check size={13}/>}</Button>)}
        </div>,document.body)}
       </div>
       <ConversationSettings open={showSettings} onOpenChange={open=>{setShowSettings(open);if(open){setPermissionOpen(false);setRecipientsOpen(false)}}} showReasoning={showReasoning} setShowReasoning={setShowReasoning} notice={knowledgeNotice}/>
      </div>
      <div className="ml-auto flex shrink-0 items-center gap-2">
       <span className="hidden text-ui-micro text-muted sm:inline">{t('chat.enterHint')}</span>
       {running&&<Button size="sm" variant="ghost" disabled={stopping} onClick={()=>void stop()}><Square size={12} fill="currentColor"/>{stopping?t('rooms.stopping'):t('rooms.stop')}</Button>}
       <Button type="submit" data-composer-send className={composerSendClass} aria-label={t('rooms.sendAria')} disabled={sending||uploading||(!input.trim()&&!pendingImages.length)||!current.agentIds.length}>{sending?<LoaderCircle size={18} className="animate-spin"/>:<ArrowUp size={19}/>}</Button>
      </div>
     </div>
    </form>
   </div>
   {showActivity&&<RoomActivity jobs={feed.jobs} executions={feed.executions} learningJobs={feed.learningJobs} recordedOperations={feed.operations} sessionId={sessionId} openSession={openSession} onClose={()=>setShowActivity(false)}/>}
  </section>
  {teamOpen&&<DialogBackdrop onDismiss={()=>setTeamOpen(false)}>
   <DialogPanel size="wide" className="!max-w-[860px] !bg-surface max-[640px]:h-auto max-[640px]:!max-h-[calc(100dvh-32px)] max-[640px]:!max-w-full max-[640px]:!rounded-[14px] [&_a:focus-visible]:outline-2 [&_a:focus-visible]:outline-offset-[3px] [&_a:focus-visible]:outline-brand-warm [&_button:focus-visible]:outline-2 [&_button:focus-visible]:outline-offset-[3px] [&_button:focus-visible]:outline-brand-warm [&_summary:focus-visible]:outline-2 [&_summary:focus-visible]:outline-offset-[3px] [&_summary:focus-visible]:outline-brand-warm" aria-label={tx('roomspg.ai.collaboration.30adb7')}>
    <header className="sticky top-0 z-[3] flex items-start justify-between gap-4 border-b border-divider bg-surface px-[26px] pt-[23px] pb-[19px] max-[640px]:px-[17px] max-[640px]:pt-[18px] max-[640px]:pb-[15px]">
     <div className="min-w-0"><span className="text-ui-tiny font-[750] tracking-[0.09em] text-brand-warm">{tx('roomspg.group.collaboration.5f83b7')}</span>
      <h2 className="mt-[5px] mb-1.5 !text-ui-title-lg leading-[1.35] font-[750] text-ink-soft max-[640px]:!text-ui-subtitle">{tx('roomspg.assign.a.team.task.8f9946')}</h2>
      <p className="m-0 max-w-[620px] text-ui-sm leading-[1.65] text-muted">{tx('roomspg.keep.chatting.normally.plan.progress.and.7a673a')}</p>
     </div>
     <Button size="icon" variant="ghost" className="!size-10" aria-label={tx('roomspg.close.collaboration.49e5b7')} onClick={()=>setTeamOpen(false)}><X size={20}/></Button>
    </header>
    <div className="px-[26px] pt-6 pb-[30px] max-[640px]:px-4 max-[640px]:pt-[18px] max-[640px]:pb-7">
     <RoomTeamLauncher roomId={room.id} sessionId={sessionId} participantCount={roster.length} agents={roster.map(agent=>({id:agent.id,name:agent.name}))} toolsEnabled={current.toolsEnabled===true}
      onEnableTools={()=>changeRoomOption('toolsEnabled',true)} active={visibleView}/>
    </div>
   </DialogPanel>
  </DialogBackdrop>}
  {inspector&&<><Button variant="bare" className="absolute inset-0 z-24 hidden border-0 bg-[color-mix(in_srgb,var(--color-ink-soft)_14.5%,transparent)] max-[1450px]:block" aria-label={t('rooms.inspectorClose')} onClick={()=>setInspector(false)}/><aside className="z-25 flex min-h-0 w-[332px] shrink-0 basis-[332px] flex-col border-l border-divider bg-surface-soft max-[1450px]:absolute max-[1450px]:top-0 max-[1450px]:right-0 max-[1450px]:bottom-0 max-[1450px]:shadow-[-10px_0_35px_color-mix(in_srgb,var(--color-ink-soft)_8.2%,transparent)] max-[840px]:w-[min(332px,94%)] max-[840px]:basis-auto" aria-label={t('rooms.groupSettings')}><div className="flex items-center justify-between px-[19px] pt-6 pb-[18px]"><div><span className={eyebrowCls}>{t('ui.label.inThisRoom')}</span><h2 className="m-0 !text-ui-emphasis text-ink-muted">{t('rooms.groupSettings')}</h2></div><Button size="icon" variant="ghost" aria-label={t('rooms.settingsClose')} onClick={()=>setInspector(false)}><X size={17}/></Button></div><div className="mx-4 mb-[17px] flex items-center gap-2.5 border-b border-divider pb-[17px]"><Avatar owner/><div className="flex flex-col gap-[3px]"><strong className="text-ui-xs text-muted-strong">{current.ownerName||t('rooms.me')}</strong><small className="text-ui-micro text-muted">{t('rooms.ownerTag')}</small></div><span className="ml-auto rounded-[5px] border border-divider-strong px-[5px] py-px text-ui-micro text-muted">{t('rooms.me')}</span></div><div className="min-h-0 flex-1 overflow-auto px-[18px] pb-[34px] [scroll-padding-bottom:34px]"><RoomSettings value={draft} onChange={updateDraft} agents={agents} providers={providers} disabled={saving}/>{saved&&<SavedMessage>{t('rooms.settingsSaved')}</SavedMessage>}<Button variant="ghost" className="mt-3 w-full !justify-start !text-xs" aria-label={tx('roomspg.collaborate.ed0b32')} aria-expanded={teamOpen} onClick={()=>{setTeamOpen(true);setInspector(false)}}><UsersRound size={14}/>{tx('roomspg.collaborate.ed0b32')}</Button><Button variant="ghost" className="mt-3 w-full !justify-start !text-xs" onClick={()=>void openKnowledge()}><BookOpenText size={14}/>{t('rooms.sharedKnowledge')}</Button><Folded className="mt-3" label={tx('roomspg.more.dcd42d')}><Button variant="ghost" className="mt-3 w-full !justify-start !text-xs" onClick={()=>void openPrompt()}><FileText size={14}/>{t('rooms.systemPrompt')}</Button><Button variant="ghost" className="mt-3 w-full !justify-start !text-xs" onClick={()=>{setShowActivity(true);setInspector(false)}} aria-expanded={showActivity}><Activity size={14}/>{t('rooms.activity')}{feed.jobs.length>0&&' '+feed.jobs.length}</Button>{(learningNotice||learningActive>0||memoryCount>0)&&<p className={noteCls}>{learningNotice}{learningActive>0&&` · ${t('rooms.learning')} ${learningActive}`}{memoryCount>0&&` · ${t('rooms.memory',{count:memoryCount})}`}</p>}<Button variant="bare" className="mt-3.5 flex items-center gap-[5px] border-0 bg-transparent p-0 text-ui-micro text-muted hover:text-status-success disabled:opacity-50" onClick={()=>void reset()} disabled={stopping}><RotateCcw size={13}/> {t('rooms.reset')}</Button><Button variant="bare" className="mt-[22px] flex items-center gap-[5px] border-0 bg-transparent p-0 text-ui-micro text-muted" onClick={()=>void remove()}><Trash2 size={13}/> {t('rooms.deleteRoom')}</Button></Folded></div><div className="shrink-0 border-t border-divider bg-surface-soft px-[18px] py-[13px] shadow-[0_-10px_22px_color-mix(in_srgb,var(--color-ink-soft)_7%,transparent)]"><Button variant="primary" className="w-full !border-ink !bg-ink !text-ui-tiny" disabled={!dirty||saving||!draft.name.trim()||!draft.agentIds.length} onClick={()=>void save()}>{saving?<LoaderCircle size={14} className="animate-spin"/>:<Check size={14}/>} {t('rooms.saveChanges')}</Button></div></aside></>}
  {promptOpen&&<DialogBackdrop onDismiss={closePrompt}><DialogPanel size="wide" aria-label={t('rooms.systemPrompt')}><DialogHeader eyebrow={t('rooms.systemPrompt')} title={t('rooms.systemPromptHint')} onClose={closePrompt} disabled={promptSaving}/><div className={dialogBodyCls}>{roster.length>1&&<FormField label={t('rooms.systemPromptAgent')}><SelectInput disabled={promptSaving||promptBusy} value={promptAgent} onChange={e=>void openPrompt(e.target.value)}>{roster.map(agent=><option key={agent.id} value={agent.id}>{agent.name}</option>)}</SelectInput></FormField>}{prompt&&!promptBusy&&<p className={noteCls}>{t('rooms.systemPromptStats',{chars:prompt.chars.toLocaleString(),tokens:prompt.tokens.toLocaleString(),personaChars:prompt.personaChars.toLocaleString(),personaTokens:prompt.personaTokens.toLocaleString()})}</p>}{promptBusy?<p className={noteCls}><LoaderCircle size={14} className="animate-spin"/> {t('rooms.systemPromptLoading')}</p>:prompt&&<><details className={promptPartCls} open><summary className={promptSummaryCls}>{t('rooms.systemPromptCommon')} · {tx('roomspg.v0.chars.v1.tokens.c8135d',{v0:prompt.commonChars.toLocaleString(),v1:prompt.commonTokens.toLocaleString()})}</summary><pre className={systemPromptCls}>{prompt.common}</pre></details><details className={promptPartCls}><summary className={promptSummaryCls}>{t('rooms.systemPromptPersona')} · {tx('roomspg.v0.chars.v1.tokens.c8135d',{v0:prompt.personaChars.toLocaleString(),v1:prompt.personaTokens.toLocaleString()})}</summary><TextArea aria-label={t('rooms.systemPromptPersona')} className={systemPromptCls} rows={10} disabled={promptSaving} value={personaDraft} onChange={e=>setPersonaDraft(e.target.value)}/></details><details className={promptPartCls}><summary className={promptSummaryCls}>{t('rooms.systemPromptCombined')} · {tx('roomspg.v0.chars.v1.tokens.c8135d',{v0:prompt.chars.toLocaleString(),v1:prompt.tokens.toLocaleString()})}</summary><pre className={systemPromptCls}>{prompt.prompt}</pre></details></>}<Notice message={promptError}/>{promptNotice&&<SavedMessage role="status">{promptNotice}</SavedMessage>}</div><div className={dialogFooterCls}><span className={dialogFooterNoteCls}>{t('rooms.systemPromptHint')}</span><Button variant="primary" className="!text-ui-tiny" disabled={promptSaving||promptBusy||!promptDirty} onClick={()=>void savePrompt()}>{promptSaving?<LoaderCircle size={14} className="animate-spin"/>:<Check size={14}/>} {t('rooms.saveChanges')}</Button><Button className="!text-ui-tiny" disabled={promptSaving} onClick={closePrompt}>{t('rooms.close')}</Button></div></DialogPanel></DialogBackdrop>}
{knowledgeOpen&&<DialogBackdrop onDismiss={()=>setKnowledgeOpen(false)}><DialogPanel size="wide" aria-label={t('rooms.sharedKnowledge')}><DialogHeader eyebrow={t('ui.label.sharedKnowledge')} title={t('rooms.knowledgeOf',{name:current.name})} onClose={()=>setKnowledgeOpen(false)}/><div className={dialogBodyCls}><p className={noteCls}>{t('rooms.knowledgeDesc')}</p><div className="mt-3.5 grid max-h-[55vh] gap-[9px] overflow-auto">{knowledgeBusy&&!knowledge.length&&<p className={noteCls}><LoaderCircle size={14} className="animate-spin"/> {t('rooms.knowledgeLoading')}</p>}{!knowledgeBusy&&!knowledge.length&&<p className={noteCls}>{t('rooms.knowledgeEmpty')}</p>}{knowledge.map(item=>{const sources=(item.sources||[]).map((source:any)=>[source.agentName||source.agentId||'?',source.model||t('rooms.modelUnrecorded')].filter(Boolean).join(' · ')).filter(Boolean).join(', ');return <div className={'rounded-[10px] border border-divider bg-surface-soft px-[13px] py-[11px]'+(item.status==='superseded'?' opacity-55':'')} key={item.id}><div className="flex flex-wrap items-center gap-1.5 text-ui-micro text-muted"><strong className="text-ui-micro text-brand-warm">{t('rooms.sharedKnowledge')}</strong><span className="rounded border border-divider-strong px-[5px] py-px">{item.verification==='verified'?t('st.verified'):t('st.answered_unverified')}</span><span className="rounded border border-divider-strong px-[5px] py-px">{item.status==='active'?t('rooms.knowledgeActive'):t('rooms.knowledgeSuperseded')}</span></div><p className="my-1.5 text-ui-xs !leading-[1.7] whitespace-pre-wrap text-ink-muted [overflow-wrap:anywhere]">{item.text}</p><small className="text-ui-micro text-muted [overflow-wrap:anywhere]">{t('rooms.source')}: {sources||t('rooms.noRecord')}</small></div>})}</div>{knowledgeNotice&&<SavedMessage>{knowledgeNotice}</SavedMessage>}</div><div className={dialogFooterCls}><span className={dialogFooterNoteCls}>{t('rooms.selectedKnowledge')}</span><div className="flex gap-2"><Button variant="secondary" disabled={knowledgeBusy} onClick={()=>void learnKnowledge()}>{knowledgeBusy?<LoaderCircle size={14} className="animate-spin"/>:<RefreshCw size={14}/>} {t('rooms.learnNow')}</Button><Button onClick={()=>setKnowledgeOpen(false)}>{t('rooms.close')}</Button></div></div></DialogPanel></DialogBackdrop>}
 </div>
}

