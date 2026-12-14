import {toolLabel} from '../toolPresentation'
import {ConversationSettings} from '../components/ConversationSettings'
import {usePersistentConversationToggle,usePersistentReasoningEffort,usePersistentKoreanReasoning} from '../hooks/usePersistentConversationPreference'
import {matchesRoomRefresh,type RefreshScope} from '../refreshEvents'
import {ExecutionPermissions} from '../components/ExecutionPermissions'
import {createPortal} from 'react-dom'
import {useAnchoredPanel} from '../hooks/useAnchoredPanel'
import {ConversationSwitch} from '../components/WorkspaceShell'
import {groupChatTurns,chatTurnText} from '../utils/chatTurns'
import {conversationThinking,resetConversationThinking} from '../conversationPreferences'
import {TeamWorkflowPanel} from '../components/TeamWorkflowPanel'
import {RoomTeamLauncher} from '../components/RoomTeamLauncher'
import {RunEventTimeline} from '../components/RunEventTimeline'
import {formatRunEventDetail} from '../runEventPresentation'
import {ExecutionInsights,ToolActivity} from '../components/ExecutionInsights'
import {RoomConflictSummary} from '../components/RoomConflictSummary'
import {useOwnerProfile} from '../components/OwnerProfile'
import {useTranscriptScroll} from '../hooks/useTranscriptScroll'
import {clipboardImageFiles} from '../utils/clipboardImages'
import {useCallback,useEffect,useMemo,useRef,useState,type ChangeEvent,type ClipboardEvent,type FormEvent,type ReactNode} from 'react'
import {Activity,ArrowDown,ArrowRight,ArrowUp,AtSign,BookOpenText,Bot,Check,ChevronDown,ChevronLeft,ChevronRight,Clock3,Copy,FileText,Hash,LoaderCircle,MessageCircle,MoreHorizontal,Menu,PanelLeft,Paperclip,Settings,Plus,RefreshCw,RotateCcw,Settings2,ShieldCheck,Square,TerminalSquare,Trash2,UserRound,UsersRound,X} from 'lucide-react'
import {get,post,del,resolveApproval,uploadAttachment,type Agent,type Attachment,type ChatMessage,type ModelOption,type Provider} from '../api'
import {Button,TextArea,TextInput,SelectInput} from '../components/Primitives'
import {DialogBackdrop,DialogPanel} from '../components/Dialog'
import {FormField,Notice,refresh,useRemote} from '../components/UI'
import {ReasoningSelect} from '../components/ReasoningSelect'
import {composerClass,composerControlsClass,composerInputClass,composerOptionsClass,composerSendClass,composerWrapClass} from '../components/chat/uiClasses'
import {t,useLocale,getLocale,type LocaleKey} from '../i18n'
import {translateError} from '../i18n/errors'

const MAX_ROOM_PARTICIPANTS=32

type RoutingMode='discussion'|'round_robin'|'mentioned'
type RoomModel={providerId:string;model:string;reasoningEffort?:string}
type RoomConfig={id:string;name:string;topic?:string;description?:string;ownerName?:string;agentIds:string[];routingMode?:RoutingMode;rounds?:number;maxTurns?:number;tokenBudget?:number;contextBudgetTokens?:number;toolsEnabled?:boolean;autoLearning?:boolean;autoModels?:boolean;models?:RoomModel[];reasoningEffort?:string;sessionId?:string;status?:string;activeAgentId?:string;pauseReason?:string;updatedAt?:string}
type RoomDraft={id?:string;name:string;topic:string;ownerName:string;agentIds:string[];routingMode:RoutingMode;rounds:number;maxTurns:number;tokenBudget:number;contextBudgetTokens:number;autoModels:boolean;toolsEnabled:boolean;autoLearning:boolean;models:RoomModel[];reasoningEffort:string}
type Job={id:string;kind:string;status:string;stepIndex?:number;stepTotal?:number;error?:string;createdAt?:string;input?:{roomId?:string;sessionId?:string};result?:{memories?:number;status?:string};roomState?:{activeAgentId?:string;inFlight?:boolean;conflictResolution?:Record<string,any>}}
type Execution={id:string;status:string;agentId?:string;sessionId?:string;toolCalls?:number;tokens?:number;reason?:string}
type Operation={id:string;runId?:string;tool?:string;toolName?:string;name?:string;status?:string;result?:unknown;error?:string;arguments?:unknown}
type Approval={id:string;tool:string;args?:unknown;status:string}
type TokenUsage={promptTokens?:number;completionTokens?:number;totalTokens?:number;calls?:number;estimatedCalls?:number}
type FeedState={room?:RoomConfig;sessionId?:string;jobs:Job[];executions:Execution[];learningJobs:Job[];operations:Operation[];approvals:Approval[];activeAgentId?:string;status?:string;queueDepth?:number;usage?:TokenUsage}
type LiveDraft={turnId:string;agentId:string;text:string;reasoning:string;tool:string;error:string;done:boolean;messageId?:string}
type RoomEvent={roomId:string;agentId:string;turnId?:string;event:{type:string;text?:string;name?:string;message?:string;messageId?:string;terminal?:boolean;memories?:number;skill?:boolean;inserted?:number;updated?:number;promoted?:number}}
type PendingRoomImage={key:string;file:File;preview:string}
const ROOM_ATTACH_ALLOWED=['image/png','image/jpeg','image/webp','image/gif']
const ROOM_ATTACH_LIMIT=8
const emptyLive=(turnId:string,agentId:string):LiveDraft=>({turnId,agentId,text:'',reasoning:'',tool:'',error:'',done:false})
const initialFeed=():FeedState=>({jobs:[],executions:[],learningJobs:[],operations:[],approvals:[]})
const labels:Record<string,LocaleKey>={queued:'rooms.st.waiting',running:'rooms.st.running',completed:'rooms.st.completed',idle:'rooms.st.idle',paused:'rooms.st.stopped',stopped:'rooms.st.stopped',cancelled:'rooms.st.stopped',failed:'rooms.st.failed',needs_review:'rooms.st.needsReview',interrupted:'rooms.st.interrupted'}
const modes:Record<RoutingMode,{label:LocaleKey;description:LocaleKey}>={discussion:{label:'rooms.mode.discussion.label',description:'rooms.mode.discussion.desc'},round_robin:{label:'rooms.mode.round_robin.label',description:'rooms.mode.round_robin.desc'},mentioned:{label:'rooms.mode.mentioned.label',description:'rooms.mode.mentioned.desc'}}
const palette=['var(--color-muted)','var(--color-caption)','var(--color-feature-sky)','var(--color-muted-faint)','var(--color-feature-gold)','var(--color-feature-sky)','var(--color-muted-medium)','var(--color-muted)','var(--color-caption)']
const active=(status?:string)=>status==='queued'||status==='running'
const stamp=(value?:string)=>{if(!value)return '';const normalized=value.includes('T')?value:value.replace(' ','T')+'Z';const date=new Date(normalized);return Number.isNaN(date.getTime())?'':date.toLocaleTimeString(getLocale()==='en'?'en-US':'ko-KR',{hour:'2-digit',minute:'2-digit'})}
const draftOf=(room?:RoomConfig):RoomDraft=>({id:room?.id,name:room?.name||'',topic:room?.topic||room?.description||'',ownerName:room?.ownerName||t('rooms.me'),agentIds:room?.agentIds||[],routingMode:room?.routingMode||'discussion',rounds:room?.rounds||1,maxTurns:room?.maxTurns??0,tokenBudget:room?.tokenBudget??50000,contextBudgetTokens:room?.contextBudgetTokens??2000,toolsEnabled:room?.toolsEnabled===true,autoLearning:room?.autoLearning===true,autoModels:room?.autoModels!==false,models:room?.models||[],reasoningEffort:room?.reasoningEffort||''})
const agentColor=(agent?:Agent,index=0)=>/^#[0-9a-f]{3,8}$/i.test(agent?.color||'')?agent!.color!:palette[index%palette.length]

/* Shared Rooms class strings (formerly Rooms.css). Tailwind max-* variants are
 * exclusive (width < N), so each breakpoint is the old max-width value + 1px:
 * 840/1041/1450 for the viewport, 801/1101/1301 for the room container. */
const eyebrowCls='block text-ui-micro font-bold tracking-[0.16em] text-muted mb-1.5'
const noteCls='text-ui-xs leading-[1.65] text-muted font-normal'
const dialogBodyCls='px-[27px] py-6'
const dialogFooterCls='flex items-center justify-between gap-[15px] px-[27px] py-5 border-t border-divider-quiet bg-surface-soft max-[840px]:justify-end'
const dialogFooterNoteCls='text-ui-micro text-muted max-[840px]:hidden'
const rosterToggleCls='!text-muted shrink-0 !min-h-[30px] !px-[7px] !py-[5px] @max-[801px]/room:!p-1 @max-[801px]/room:!min-w-6'
const rosterToggleLabelCls='@max-[1301px]/room:hidden'
const headerSettingsCls='!w-7 !h-8 shrink-0 !text-ink-muted'
const avatarStackCls='flex shrink-0 [&>*]:border-2 [&>*]:border-surface [&>*+*]:-ml-1.5'
const messageAvatarCls='max-[840px]:h-[30px] max-[840px]:w-[30px] max-[840px]:basis-[30px] max-[840px]:rounded-[10px]'
const messageCls='group flex gap-[13px] mb-[27px] relative max-[840px]:gap-2.5 max-[840px]:mb-[25px]'
const messageMainCls='min-w-0 flex-1'
const bylineCls='flex items-center gap-[7px] min-h-[22px] mb-[5px]'
const bylineNameCls='text-ui-xs text-ink-muted font-[750] max-[840px]:text-ui-tiny'
const tagCls='text-ui-micro rounded px-1 font-semibold'
const liveLabelCls='inline-flex items-center gap-[5px] text-muted text-ui-micro'
const pulseDotCls='size-1 rounded-full animate-pulse motion-reduce:animate-none'
const savedCls='flex items-center gap-[5px] text-ui-micro text-muted mt-3.5'
const systemPromptCls='whitespace-pre-wrap break-words max-h-[55vh] overflow-auto bg-surface border border-divider-strong !rounded-lg !p-3 !text-ui-tiny leading-[1.65] text-ink-muted mt-2 mb-0'
const promptPartCls='mt-2.5'
const promptSummaryCls='cursor-pointer text-ui-tiny text-muted-strong font-semibold py-1'
/* Settings fields keep their compact sizing wherever the form is mounted
 * (inspector stack or create-dialog grid); labels come from FormField. */
const settingsFieldCls=[
 '[&_:is(input:not([type=checkbox]),textarea,select)]:!min-h-[38px]',
 '[&_:is(input:not([type=checkbox]),textarea,select)]:px-3',
 '[&_:is(input:not([type=checkbox]),textarea,select)]:py-2.5',
 '[&_:is(input:not([type=checkbox]),textarea,select)]:!text-ui-sm',
 '[&_:is(input:not([type=checkbox]),textarea,select)]:leading-[1.45]',
 '[&_:is(input:not([type=checkbox]),textarea,select)]:border-divider-strong',
 '[&_:is(input:not([type=checkbox]),textarea,select)]:bg-surface',
 '[&_textarea]:!min-h-[65px]',
 '[&_label>span:first-child]:text-ui-sm',
 '[&_label>span:first-child]:text-muted',
].join(' ')

function Avatar({agent,name,owner=false,size='normal',index=0,className=''}:{agent?:Agent;name?:string;owner?:boolean;size?:'small'|'normal';index?:number;className?:string}){
 const {profile}=useOwnerProfile()
 const source=owner?profile.avatar:String(agent?.avatar||agent?.avatarUrl||'')
 const sizeCls=size==='small'?'h-6 w-6 basis-6 rounded-lg text-ui-micro':'h-9 w-9 basis-9 rounded-xl text-ui-sm'
 return <span title={owner?profile.name:agent?.name||name} className={'inline-flex shrink-0 items-center justify-center overflow-hidden font-[650] '+sizeCls+(owner?' !bg-divider text-muted-placeholder':' text-white')+(className?' '+className:'')} style={owner?undefined:{backgroundColor:agentColor(agent,index)}}>
  {source?<img src={source} alt="" className="h-full w-full object-cover"/>:owner?<UserRound size={size==='small'?14:18}/>:<span>{(agent?.name||name||'?').slice(0,1)}</span>}
 </span>
}

function DialogHeader({eyebrow,title,onClose,disabled=false}:{eyebrow:string;title:string;onClose:()=>void;disabled?:boolean}){
 return <div className="flex items-center justify-between border-b border-divider-quiet px-[27px] py-6"><div><span className={eyebrowCls}>{eyebrow}</span><h2 className="m-0 text-muted-placeholder">{title}</h2></div><Button size="icon" variant="ghost" aria-label={t('rooms.close')} onClick={onClose} disabled={disabled}><X size={18}/></Button></div>
}
function RosterHeading({title,meta,className=''}:{title:string;meta:string;className?:string}){
 return <div className={'flex items-center justify-between pt-1 text-ui-sm text-muted'+(className?' '+className:'')}><strong>{title}</strong><span className="text-ui-xs text-muted">{meta}</span></div>
}
function SettingCheck({checked,onChange,disabled,title,description}:{checked:boolean;onChange:(checked:boolean)=>void;disabled?:boolean;title:string;description:string}){
 return <label className="flex items-start gap-2"><input type="checkbox" className="mt-[3px] accent-feature-gold" checked={checked} onChange={e=>onChange(e.target.checked)} disabled={disabled}/><span className="flex flex-col gap-1"><strong className="text-ui-micro font-semibold text-muted">{title}</strong><small className="text-ui-micro leading-[1.7] text-muted">{description}</small></span></label>
}
function SavedMessage({children,role}:{children:ReactNode;role?:'status'}){
 return <p role={role} className={savedCls}><Check size={13}/>{children}</p>
}
function ReasoningBlock({text}:{text:string}){
 return <details className="mt-1.5 mb-2.5 text-ui-micro text-muted"><summary className="cursor-pointer">{t('rooms.live.showReasoning')}</summary><pre className="max-h-[220px] overflow-auto whitespace-pre-wrap border-l-2 border-divider-strong pl-[13px] text-ui-tiny leading-[1.8] text-muted [font-family:inherit]">{text}</pre></details>
}
function TypingDots(){
 return <span className="inline-flex h-6 items-center gap-1"><i className={pulseDotCls+' bg-muted-faint'}/><i className={pulseDotCls+' bg-muted-faint [animation-delay:.2s]'}/><i className={pulseDotCls+' bg-muted-faint [animation-delay:.4s]'}/></span>
}


export function RoomsPage({openSession,openSettings,switchMode,active:visibleView=true}:{openSession:(id:string)=>void;openSettings:()=>void;switchMode:(mode:'chat'|'rooms')=>void;active?:boolean}){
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
  <aside className={'z-20 min-h-0 w-[228px] shrink-0 basis-[228px] flex-col border-r border-divider bg-surface-warm max-[1041px]:w-[205px] max-[1041px]:basis-[205px] max-[840px]:absolute max-[840px]:inset-y-0 max-[840px]:left-0 max-[840px]:z-[35] max-[840px]:w-[245px] max-[840px]:shadow-[10px_0_30px_color-mix(in_srgb,var(--color-feature-gold-ink)_7.1%,transparent)] '+(showList?'flex':'hidden')} aria-label={t('rooms.listAria')}>
   <div className="flex items-center justify-between px-[18px] pt-[26px] pb-5 max-[1041px]:pr-3 max-[1041px]:pl-[15px]"><div><span className={eyebrowCls}>{t('ui.label.yourCircle')}</span><h2 className="m-0 !text-ui-emphasis font-[750] max-[1041px]:!text-ui-body">{t('rooms.listTitle')}</h2></div><Button size="icon" variant="ghost" className="!text-muted" title={t('rooms.new')} aria-label={t('rooms.newAria')} onClick={()=>{setCreating(draftOf());setError('')}}><Plus size={19}/></Button></div>
   <div className="px-3.5 pb-[15px]"><TextInput className="!border-divider !bg-surface-soft !px-[11px] !py-[9px] !text-ui-xs" aria-label={t('rooms.searchAria')} placeholder={t('rooms.search')} value={query} onChange={e=>setQuery(e.target.value)}/></div>
   <div className="min-h-0 flex-1 overflow-y-auto px-[9px]">{filtered.map(room=><Button variant="bare" key={room.id} className={'group mb-[5px] flex w-full items-start gap-2.5 rounded-xl border px-2.5 py-3.5 text-left text-muted transition duration-150 '+(selected===room.id?'border-divider-strong bg-surface shadow-[0_3px_12px_color-mix(in_srgb,var(--color-feature-gold-ink)_3.1%,transparent)] hover:bg-surface':'border-transparent bg-transparent hover:bg-divider-quiet')} onClick={()=>selectRoom(room.id)} aria-current={selected===room.id?'true':undefined}><span className="grid h-[34px] w-[31px] shrink-0 basis-[31px] place-items-center rounded-[10px] bg-divider text-muted group-aria-[current=true]:bg-brand-subtle group-aria-[current=true]:text-brand"><Hash size={18}/></span><span className="flex min-w-0 flex-col gap-1"><strong className="truncate text-ui-sm text-ink-stone">{room.name}</strong><small className="line-clamp-1 text-ui-tiny text-muted">{room.topic||t('rooms.space')}</small><span className="mt-[3px] flex items-center gap-1.5 text-ui-micro text-muted">{t('rooms.me')} + {room.agentIds?.length||0}{t('rooms.people')}{room.status==='running'&&<i className="size-[5px] rounded-full bg-muted-medium" title={t('rooms.st.running')}/>}</span></span></Button>)}
    {!rooms.loading&&!filtered.length&&<div className="px-2.5 py-3 text-center text-ui-xs text-muted">{query?t('rooms.noSearch'):t('rooms.empty')}</div>}
   </div>
   <div className="flex shrink-0 items-center gap-[9px] border-t border-divider px-2.5 py-1.5 text-ui-micro leading-[1.8] text-muted"><Button variant="ghost" onClick={openSettings} className="w-full !justify-start gap-2 !text-xs" aria-label={t('nav.settings')}><Settings size={17}/>{t('nav.settings')}</Button></div>
  </aside>
  {current?<RoomConversation key={current.id} room={current} openSettings={openSettings} visibleView={visibleView} switchMode={switchMode} agents={agents.value} providers={providers.value} openList={()=>setShowList(v=>!v)} showList={showList} openSession={openSession} onSaved={async()=>{await rooms.reload();refresh()}} onRemoved={async()=>{setSelected('');await rooms.reload()}}/>:<div className="flex min-w-0 flex-1 flex-col items-center justify-center p-4 text-center"><header className="absolute inset-x-0 top-0 flex h-14 items-center justify-between gap-2 border-b border-divider-soft px-3"><Button variant="ghost" size="icon" aria-label={t('rooms.listExpand')} onClick={()=>setShowList(value=>!value)}><Menu size={18}/></Button><ConversationSwitch mode="rooms" onChange={switchMode}/><Button variant="ghost" size="icon" className={headerSettingsCls+' ml-auto'} aria-label={t('nav.settings')} onClick={openSettings}><Settings size={18}/></Button></header><div className="mb-[27px] grid size-10 -rotate-6 place-items-center rounded-[28px] border border-divider-strong bg-divider text-muted"><UsersRound size={40}/></div><span className={eyebrowCls}>{t('ui.label.teamPlace')}</span><h1 className="mt-2.5 mb-[18px] !text-ui-display text-muted-strong">{t('rooms.welcome.title')}</h1><p className="m-0 mb-[18px] text-ui-sm !leading-[2] text-muted">{t('rooms.welcome.line1')}<br/>{t('rooms.welcome.line2')}<br/>{t('rooms.welcome.line3')}</p><p className="m-0 mb-3 text-ui-xs text-muted">{t('rooms.welcome.say')}</p><div className="mb-5 flex flex-wrap items-center justify-center gap-2"><Button variant="primary" className="!border-feature-gold !bg-feature-gold !text-ui-xs" disabled={saving} onClick={()=>void saySetup(t('rooms.welcome.exampleRoom'))}>“{t('rooms.welcome.exampleRoom')}”</Button><Button variant="ghost" className="!text-ui-xs" disabled={saving} onClick={()=>void saySetup(t('rooms.welcome.exampleAgent'))}>“{t('rooms.welcome.exampleAgent')}”</Button></div><Button variant="bare" className="!border-0 !bg-transparent !text-ui-tiny !text-muted" onClick={()=>{setCreating(draftOf());setError('')}}>{t('rooms.welcome.orManual')}</Button><Button variant="bare" className="mt-4 hidden !border-0 !bg-transparent !text-ui-tiny !text-muted max-[840px]:block" onClick={()=>setShowList(true)}>{t('rooms.viewSaved')}</Button></div>}
  {(error||rooms.error||agents.error)&&!creating&&<div className="absolute right-5 bottom-2.5 left-[240px] z-40 max-[840px]:right-[15px] max-[840px]:left-[15px]"><Notice message={error||rooms.error||agents.error}/></div>}
  {creating&&<DialogBackdrop onDismiss={()=>{if(!saving)setCreating(null)}}><DialogPanel size="wide" aria-label={t('rooms.newTitle')}><DialogHeader eyebrow={t('ui.label.startConversation')} title={t('rooms.who')} onClose={()=>setCreating(null)} disabled={saving}/><div className={dialogBodyCls}><RoomSettings layout="grid" value={creating} onChange={setCreating} agents={agents.value} providers={providers.value} disabled={saving}/><Notice message={error}/></div><div className={dialogFooterCls}><span className={dialogFooterNoteCls}>{t('rooms.createHint')}</span><Button variant="primary" className="!text-ui-tiny" onClick={()=>void createRoom()} disabled={saving||!creating.name.trim()||!creating.agentIds.length}>{saving?<LoaderCircle size={15} className="animate-spin"/>:<Plus size={15}/>} {t('rooms.create')}</Button></div></DialogPanel></DialogBackdrop>}
 </div>
}

function RoomSettings({value,onChange,agents,providers,disabled=false,layout='stack'}:{value:RoomDraft;onChange:(value:RoomDraft)=>void;agents:Agent[];providers:Provider[];disabled?:boolean;layout?:'stack'|'grid'}){
 useLocale()
 const toggle=(id:string)=>onChange({...value,agentIds:value.agentIds.includes(id)?value.agentIds.filter(item=>item!==id):[...value.agentIds,id]})
 // Speakers sharing one route hit that provider's rate limit together, which
 // looks like "the group stopped answering". Name it before the first message.
 const routes=new Set(
  (value.models.length
   ?value.models
   :agents.filter(agent=>value.agentIds.includes(agent.id)).map(agent=>({providerId:agent.providerId,model:agent.model}))
  ).filter(entry=>entry.providerId&&entry.model).map(entry=>entry.providerId+'|'+entry.model)
 )
 const sharesOneRoute=value.agentIds.length>1&&routes.size===1
 return <div className={(layout==='grid'?'grid grid-cols-2 gap-5 max-[840px]:grid-cols-1':'flex flex-col gap-[15px]')+' '+settingsFieldCls}>
  <FormField label={t('rooms.name')}><TextInput value={value.name} onChange={e=>onChange({...value,name:e.target.value})} placeholder={t('rooms.namePlaceholder')} disabled={disabled}/></FormField>
  <FormField label={t('rooms.topic')}><TextArea rows={2} value={value.topic} onChange={e=>onChange({...value,topic:e.target.value})} placeholder={t('rooms.topicPlaceholder')} disabled={disabled}/></FormField>
  <FormField label={t('rooms.ownerName')}><TextInput value={value.ownerName} onChange={e=>onChange({...value,ownerName:e.target.value})} placeholder={t('rooms.me')} disabled={disabled}/></FormField>
  <RosterHeading title={t('rooms.roster')} meta={t('rooms.rosterCount',{count:value.agentIds.length,max:MAX_ROOM_PARTICIPANTS})} className={layout==='grid'?'col-span-full':''}/>
  <div className={'-mt-2 grid gap-[5px] overflow-auto '+(layout==='grid'?'col-span-full max-h-[220px] grid-cols-3 max-[840px]:grid-cols-2':'max-h-[255px]')}>{agents.map((agent,index)=>{const checked=value.agentIds.includes(agent.id);const unavailable=disabled||(!checked&&value.agentIds.length>=MAX_ROOM_PARTICIPANTS);return <label key={agent.id} className={'flex min-h-11 cursor-pointer flex-row items-center gap-[9px] rounded-[9px] border px-2.5 py-2 '+(checked?'border-divider-warm bg-surface-active':'border-divider bg-surface')}><input type="checkbox" className="size-4 shrink-0 accent-feature-gold" checked={checked} disabled={unavailable} onChange={()=>toggle(agent.id)}/><Avatar agent={agent} size="small" index={index}/><span className="flex min-w-0 flex-1 flex-col gap-px"><strong className="text-ui-xs font-semibold text-muted-strong">{agent.name}</strong><small className={'truncate text-ui-tiny text-muted '+(layout==='grid'?'max-w-[170px]':'max-w-[185px]')}>{[providers.find(provider=>provider.id===agent.providerId)?.name||agent.providerId,agent.model].filter(Boolean).join(' · ')||t('rooms.defaultModel')}</small></span>{checked&&<Check size={14} className="text-muted"/>}</label>})}{!agents.length&&<p className={noteCls}>{t('rooms.noAgents')}</p>}</div>
  <FormField label={t('rooms.mode')}><SelectInput value={value.routingMode} onChange={e=>onChange({...value,routingMode:e.target.value as RoutingMode})} disabled={disabled}>{Object.entries(modes).map(([key,item])=><option key={key} value={key}>{t(item.label)}</option>)}</SelectInput><small className={noteCls}>{t(modes[value.routingMode].description)}</small></FormField>
  <FormField label={t('rooms.reasoning')} hint={t('rooms.reasoningHint')}><ReasoningSelect value={value.reasoningEffort} onChange={reasoningEffort=>onChange({...value,reasoningEffort})} defaultLabel={t('rooms.reasoningDefault')} disabled={disabled}/></FormField>
  <SettingCheck checked={value.autoLearning} onChange={autoLearning=>onChange({...value,autoLearning})} disabled={disabled} title={t('rooms.autoLearn')} description={t('rooms.autoLearnDesc')}/>
  <RoomModelPicker value={value.models} onChange={models=>onChange({...value,models})} providers={providers} disabled={disabled}/>
  <SettingCheck checked={value.autoModels} onChange={autoModels=>onChange({...value,autoModels})} disabled={disabled} title={t('rooms.autoModels')} description={value.models.length?t('rooms.autoModelsOverridden'):t('rooms.autoModelsDesc')}/>
  {sharesOneRoute&&<p className="-mt-1.5 mb-0 text-ui-micro leading-[1.65] text-brand-warm">{t('rooms.modelsShareOne',{count:value.agentIds.length})}</p>}
  <SettingCheck checked={value.toolsEnabled} onChange={toolsEnabled=>onChange({...value,toolsEnabled})} disabled={disabled} title={t('rooms.tools')} description={t('rooms.toolsDesc')}/>
 </div>
}


function RoomModelPicker({value,onChange,providers,disabled=false}:{value:RoomModel[];onChange:(models:RoomModel[])=>void;providers:Provider[];disabled?:boolean}){
 useLocale()
 const available=providers.filter(provider=>provider.enabled!==false)
 // Open on the provider the room already uses, so an old selection is visible
 // instead of an unrelated provider's unchecked list.
 const [providerId,setProviderId]=useState(()=>value[0]?.providerId||available[0]?.id||'')
 const [catalog,setCatalog]=useState<Record<string,ModelOption[]>>({})
 const [loading,setLoading]=useState<Record<string,boolean>>({})
 const [offerError,setOfferError]=useState<Record<string,string>>({})
 const requested=useRef(new Set<string>())
 const loadCatalog=useCallback((id:string)=>{
  if(!id||requested.current.has(id))return
  requested.current.add(id)
  setLoading(previous=>({...previous,[id]:true}))
  setOfferError(previous=>({...previous,[id]:''}))
  get<ModelOption[]>('/api/providers/'+encodeURIComponent(id)+'/models')
   .then(models=>setCatalog(previous=>({...previous,[id]:models})))
   .catch(reason=>{
    // A failed read must stay retryable.
    requested.current.delete(id)
    setOfferError(previous=>({...previous,[id]:(reason as Error).message}))
   })
   .finally(()=>setLoading(previous=>({...previous,[id]:false})))
 },[])
 // Selected models keep their provider name even when another provider is open.
 const needed=useMemo(()=>Array.from(new Set([providerId,...value.map(item=>item.providerId)].filter(Boolean))),[providerId,value])
 useEffect(()=>{needed.forEach(loadCatalog)},[needed,loadCatalog])
 const providerName=(id:string)=>providers.find(provider=>provider.id===id)?.name||id
 const modelName=(provider:string,model:string)=>catalog[provider]?.find(item=>item.id===model)?.name||model
 const has=(provider:string,model:string)=>value.some(item=>item.providerId===provider&&item.model===model)
 const effortOf=(model:string)=>value.find(item=>item.providerId===providerId&&item.model===model)?.reasoningEffort||''
 const setEffort=(model:string,effort:string)=>onChange(value.map(item=>item.providerId===providerId&&item.model===model?{...item,reasoningEffort:effort||undefined}:item))
 const toggle=(model:string)=>onChange(has(providerId,model)?value.filter(item=>!(item.providerId===providerId&&item.model===model)):[...value,{providerId,model}])
 const remove=(provider:string,model:string)=>onChange(value.filter(item=>!(item.providerId===provider&&item.model===model)))
 const models=(catalog[providerId]||[]).filter(item=>item.id)
 const picked=value.filter(item=>item.providerId===providerId).length
 const currentProvider=available.find(provider=>provider.id===providerId)
 return <div className="col-span-full flex flex-col gap-2">
  <RosterHeading title={t('rooms.models')} meta={t('rooms.modelsSelected',{count:value.length})}/>
  <small className={noteCls}>{t('rooms.modelsDesc')}</small>
  {value.length
   ? <div className="flex max-h-[132px] flex-wrap gap-1 overflow-auto p-px" role="list" aria-label={t('rooms.modelsActive')}>
     {value.map(item=>{
      const known=catalog[item.providerId]?.find(model=>model.id===item.model)
      // A check whose provider no longer offers the model must still be visible
      // and removable; otherwise the room keeps routing to a dead route.
      // A device relay names its own models; only a hosted catalogue proves absence.
      const stale=Array.isArray(catalog[item.providerId])&&!known&&!item.model.toLowerCase().startsWith('device/')
      const label=known?.name||item.model
      const provider=providerName(item.providerId)
      return <span key={item.providerId+'|'+item.model} role="listitem" className={'inline-flex max-w-full min-w-0 items-center gap-1 rounded-full border bg-surface py-[3px] pr-1 pl-2 '+(stale?'border-dashed border-brand-warm':'border-divider-strong')} title={stale?t('rooms.modelsStale'):provider+' · '+label}>
       <small className={'max-w-24 truncate text-ui-micro '+(stale?'text-brand-warm':'text-muted')}>{provider}</small><strong className={'max-w-[150px] truncate text-ui-micro font-semibold '+(stale?'text-brand-warm':'text-muted-strong')}>{label}</strong>
       <button type="button" className="grid size-[18px] shrink-0 place-items-center rounded-full border-0 bg-divider-quiet text-muted hover:bg-surface-warm hover:text-ink-muted disabled:opacity-40" disabled={disabled} aria-label={t('rooms.modelsRemove',{name:label})} title={t('rooms.modelsRemove',{name:label})} onClick={()=>remove(item.providerId,item.model)}><X size={11}/></button>
      </span>
     })}
    </div>
   : <p className="m-0 flex items-center gap-[5px] text-ui-micro !leading-[1.6] text-muted"><Check size={12} className="shrink-0 text-feature-positive"/> {t('rooms.modelsFromAgents')}</p>}
  <div className="flex items-center gap-1.5">
   <SelectInput className="min-w-0 flex-1" aria-label={t('rooms.modelsProvider')} value={providerId} onChange={e=>setProviderId(e.target.value)} disabled={disabled||!available.length}>{available.map(provider=><option key={provider.id} value={provider.id}>{provider.name}</option>)}</SelectInput>
   <Button size="sm" variant="ghost" onClick={()=>onChange([...value,...models.filter(item=>!has(providerId,item.id)).map(item=>({providerId,model:item.id}))])} disabled={disabled||!models.length}>{t('rooms.modelsAll')}</Button>
   <Button size="sm" variant="ghost" onClick={()=>onChange(value.filter(item=>item.providerId!==providerId))} disabled={disabled||!picked}>{t('rooms.modelsNone')}</Button>
  </div>
  {loading[providerId]&&<p className={noteCls}>{t('rooms.modelsLoading')}</p>}
  {!loading[providerId]&&offerError[providerId]&&<p className="text-ui-tiny text-brand-warm">{translateError(offerError[providerId])}</p>}
  {!loading[providerId]&&!offerError[providerId]&&<div className="grid max-h-[260px] grid-cols-1 gap-1 overflow-auto p-0.5">
   {models.map(item=>{const checked=has(providerId,item.id);return <div key={item.id} className={'flex min-w-0 flex-row items-center gap-1.5 rounded-lg border px-2 py-1.5 '+(checked?'border-divider-warm bg-surface-active':'border-divider bg-surface')}>
    <label className="flex min-w-0 flex-1 cursor-pointer flex-row items-center gap-1.5"><input type="checkbox" className="size-[11px] shrink-0 accent-feature-gold" checked={checked} onChange={()=>toggle(item.id)} disabled={disabled}/><span className="min-w-0 flex-1 truncate text-ui-micro text-muted-strong" title={item.id}>{item.name||item.id}</span></label>
    {checked&&<ReasoningSelect className="shrink-0 !w-auto !rounded-md border border-divider-strong bg-surface !px-1 !py-0.5 !text-ui-micro text-muted-strong" value={effortOf(item.id)} onChange={effort=>setEffort(item.id,effort)} model={item} requireCatalog={currentProvider?.kind==='codex'} defaultLabel={t('rooms.models.effortDefault')} disabled={disabled}/>}
    {checked&&<Check size={13} className="shrink-0 text-muted"/>}
   </div>})}
   {!models.length&&<p className={noteCls}>{t('rooms.modelsEmpty')}</p>}
  </div>}
  {value.length>0&&<Button size="sm" variant="ghost" className="!justify-start !p-0 !text-ui-micro !text-muted" onClick={()=>onChange([])} disabled={disabled}>{t('rooms.modelsClear')}</Button>}
  <small className={noteCls}>{t('rooms.modelsHint')}</small>
 </div>
}

function RoomConversation({room,agents,providers,openList,showList,openSession,onSaved,onRemoved,switchMode,visibleView,openSettings}:{openSettings:()=>void;switchMode:(mode:'chat'|'rooms')=>void;visibleView:boolean;room:RoomConfig;agents:Agent[];providers:Provider[];openList:()=>void;showList:boolean;openSession:(id:string)=>void;onSaved:()=>Promise<void>;onRemoved:()=>Promise<void>}){
 useLocale()
 const [messages,setMessages]=useState<ChatMessage[]>([]),[feed,setFeed]=useState<FeedState>(initialFeed)
 const messageUsageTotal=useMemo(()=>messages.reduce((sum,message)=>sum+(Number(message.metadata?.usage?.totalTokens)||0),0),[messages])
 const usageTotal=feed.usage?.totalTokens||messageUsageTotal
 const [loading,setLoading]=useState(true),[loadError,setLoadError]=useState(''),[error,setError]=useState('')
 const [showSettings,setShowSettings]=useState(false),[optionsBusy,setOptionsBusy]=useState(false)
 const [reasoningKo,setReasoningKo]=usePersistentKoreanReasoning()
 const [showReasoning,setShowReasoning]=usePersistentConversationToggle('showReasoning')
 const [thinkingEnabled,setThinkingEnabled]=usePersistentConversationToggle('thinkingEnabled')
 const [reasoningEffort,setReasoningEffort]=usePersistentReasoningEffort()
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
 const inputRef=useRef<HTMLTextAreaElement>(null),approvalRef=useRef<HTMLDivElement>(null),requestInFlight=useRef(false),reloadRequested=useRef(false),dataVersion=useRef(0),mounted=useRef(true),sendAttempt=useRef<{input:string;targets:string[];attachmentIds:string[];id:string;reasoningLanguage:'ko'|'default';reasoningEffort?:string;thinking?:boolean}|null>(null)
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
 const latestJob=feed.jobs[0]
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
  if(/(그룹방|대화방|에이전트).*(만들어|생성)|이름.*(바꿔|변경)|(아이콘|아바타).*(이걸로|적용)|페르소나.*(설정|바꿔)/.test(contents)){
   try{const setup=await post<{handled:boolean;message?:string;error?:string}>('/api/setup/command',{text:contents,attachmentIds})
    if(setup.handled){setInput('');if(setup.error)setError(setup.error);await load();await onSaved();setSending(false);return}
   }catch{/* fall through to normal chat */}
  }
  if(!sendAttempt.current||sendAttempt.current.input!==contents||JSON.stringify(sendAttempt.current.targets)!==JSON.stringify(recipients)||JSON.stringify(sendAttempt.current.attachmentIds)!==JSON.stringify(attachmentIds)||sendAttempt.current.reasoningEffort!==(reasoningEffort||undefined)||sendAttempt.current.thinking!==conversationThinking(reasoningEffort,thinkingEnabled)||sendAttempt.current.reasoningLanguage!==(reasoningKo?'ko':'default'))sendAttempt.current={input:contents,targets:recipients,attachmentIds,id:crypto.randomUUID(),reasoningLanguage:reasoningKo?'ko':'default',reasoningEffort:reasoningEffort||undefined,thinking:conversationThinking(reasoningEffort,thinkingEnabled)}
  try{const result=await post<{room:RoomConfig;message:ChatMessage;job:Job;sessionId:string}>('/api/rooms/'+room.id+'/messages',{input:contents,...(attachmentIds.length?{attachmentIds}:{}),...(recipients.length?{agentIds:recipients}:{}),clientMessageId:sendAttempt.current.id,reasoningLanguage:sendAttempt.current.reasoningLanguage,reasoningEffort:sendAttempt.current.reasoningEffort,thinking:sendAttempt.current.thinking});dataVersion.current+=1;setMessages(previous=>previous.some(message=>message.id===result.message.id)?previous:[...previous,result.message]);setFeed(previous=>({...previous,room:result.room,sessionId:result.sessionId,jobs:[result.job,...previous.jobs.filter(job=>job.id!==result.job.id)]}));setInput('');if(inputRef.current)inputRef.current.style.height='';setTargets([]);setRecipientsOpen(false);sendAttempt.current=null;await load();await onSaved();inputRef.current?.focus({preventScroll:true})}
  catch(e){setError((e as Error).message)}finally{setSending(false)}
 }
 const approve=async(id:string,allow:boolean)=>{if(approvalBusy)return;setApprovalBusy(id);setError('');try{await resolveApproval(id,allow);dataVersion.current+=1;setFeed(previous=>({...previous,approvals:previous.approvals.filter(approval=>approval.id!==id)}));refresh()}catch(e){setError((e as Error).message)}finally{await load();setApprovalBusy('')}}
 const stop=async()=>{if(stopping)return;setStopping(true);setError('');try{await post('/api/rooms/'+room.id+'/stop',{});dataVersion.current+=1;if(activeTurnId.current)terminalTurnIds.current.add(activeTurnId.current);setLive(null);await load();await onSaved()}catch(e){setError((e as Error).message)}finally{setStopping(false)}}
 const mention=(agent:Agent)=>setTargets(previous=>previous.includes(agent.id)?previous.filter(id=>id!==agent.id):[...previous,agent.id])
 const status=running?'running':feed.status||current.status||'idle'
 return <div className="relative flex min-h-0 min-w-0 flex-1">
  <section className="@container/room relative flex min-h-0 min-w-0 flex-1 flex-col bg-surface" aria-label={t('rooms.headerAria',{name:current.name})}>
   <header className="flex h-14 min-h-14 min-w-0 shrink-0 items-center gap-1.5 overflow-x-auto border-b border-divider-soft px-3 [scrollbar-width:thin] [&>[data-conversation-switch]]:sticky [&>[data-conversation-switch]]:left-0 [&>[data-conversation-switch]]:z-[2] [&>[data-conversation-switch]]:bg-surface @max-[801px]/room:gap-[3px] @max-[801px]/room:px-2 @max-[801px]/room:[&_[data-conversation-switch]]:gap-0 @max-[801px]/room:[&_[data-conversation-switch]_button]:gap-[3px] @max-[801px]/room:[&_[data-conversation-switch]_button]:px-[5px] @max-[801px]/room:[&_[data-conversation-switch]_button]:py-1 @max-[801px]/room:[&_[data-conversation-switch]_button]:text-ui-micro @max-[801px]/room:[&_[data-conversation-switch]_svg]:size-[14px]"><Button variant="bare" className="inline-flex shrink-0 border-0 bg-transparent p-[5px] text-muted" aria-label={showList?t('rooms.listCollapse'):t('rooms.listExpand')} onClick={openList}><Menu size={18}/></Button><ConversationSwitch mode="rooms" onChange={switchMode}/><div className="grid h-9 w-8 shrink-0 basis-8 place-items-center rounded-[11px] border border-divider bg-status-danger-surface text-muted @max-[801px]/room:hidden" title={current.name}><Hash size={22}/></div><div className="min-w-[70px] max-w-[180px] flex-[1_1_150px] @max-[1101px]/room:max-w-[130px] @max-[801px]/room:min-w-[28px] @max-[801px]/room:max-w-[80px]"><h1 className="m-0 truncate !text-ui-body font-[750]">{current.name}</h1></div><Button size="sm" variant={teamOpen?'secondary':'ghost'} className="shrink-0 !min-h-9 !gap-1.5 !border-divider-strong !bg-surface-active !px-3 !text-ui-xs !font-bold !text-brand-deep hover:!bg-brand-wash aria-expanded:!bg-brand-wash focus-visible:outline-2 focus-visible:outline-offset-[3px] focus-visible:outline-brand-warm" aria-label="협업 작업" title="그룹 AI에게 협업 작업 맡기기" aria-haspopup="dialog" aria-expanded={teamOpen} onClick={()=>{setTeamOpen(v=>!v);setInspector(false);setShowSettings(false)}}><UsersRound size={17}/><span>{getLocale()==="en"?"Collaborate":"협업 작업"}</span></Button><div className="flex min-w-0 flex-[1_0_auto] flex-nowrap items-center gap-[7px] whitespace-nowrap text-ui-micro text-muted @max-[801px]/room:gap-0"><div className={avatarStackCls}><Avatar owner size="small"/>{roster.map((agent,index)=><Avatar key={agent.id} agent={agent} size="small" index={index}/>)}</div><span className="shrink-0 @max-[1101px]/room:hidden"><strong className="font-semibold text-muted-placeholder">{current.ownerName||t('rooms.me')}</strong>{t('rooms.withAgents',{count:roster.length})}</span><span className="shrink-0 text-muted @max-[1101px]/room:hidden">·</span><span className="shrink-0 @max-[1101px]/room:hidden">{t(modes[mode].label)}</span><span className="ml-auto flex shrink-0 items-center gap-[5px] text-muted @max-[801px]/room:hidden">{running&&<i className="size-[5px] rounded-full bg-muted-medium animate-pulse motion-reduce:animate-none"/>}{labels[status]?t(labels[status]):t('st.unknown')}</span></div><span className="ml-auto inline-flex shrink-0 rounded-[7px] border border-divider-strong bg-surface-active px-2 py-1 text-ui-micro whitespace-nowrap text-muted @max-[801px]/room:p-1" aria-label={t('usage.sessionTotal',{count:usageTotal.toLocaleString()})}>{t('usage.sessionTotal',{count:usageTotal.toLocaleString()})}</span><Button size="sm" variant="ghost" className={rosterToggleCls} title={t('rooms.sharedKnowledge')} aria-label={t('rooms.sharedKnowledge')} onClick={()=>void openKnowledge()} aria-haspopup="dialog"><BookOpenText size={16}/><span className={rosterToggleLabelCls}>{t('rooms.sharedKnowledge')}</span><b className="rounded-[5px] bg-divider-quiet px-[5px] py-px text-ui-micro @max-[801px]/room:hidden">{knowledge.length||0}</b></Button><Button size="sm" variant="ghost" className={rosterToggleCls} title={t('rooms.systemPromptHint')} aria-label={t('rooms.systemPrompt')} onClick={()=>void openPrompt()}><FileText size={16}/><span className={rosterToggleLabelCls}>{t('rooms.systemPrompt')}</span></Button><Button size="sm" variant="ghost" className={rosterToggleCls} title={t('rooms.resetHint')} aria-label={t('rooms.reset')} onClick={()=>void reset()} disabled={stopping}><RotateCcw size={16}/><span className={rosterToggleLabelCls}>{t('rooms.reset')}</span></Button><Button size="icon" variant="ghost" className={headerSettingsCls} title={t('nav.settings')}  aria-label={t('nav.settings')} onClick={openSettings}><Settings size={18}/></Button></header>


   <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-7 pt-[22px] pb-3 [scrollbar-gutter:stable] max-[1450px]:px-[22px] max-[840px]:px-[17px] max-[840px]:pt-5 max-[840px]:pb-2.5" ref={scrollRef} onScroll={onScroll} role="log" aria-label={t('rooms.logAria')} aria-busy={loading}>
    {loading?<div className="flex h-full items-center justify-center gap-2.5 text-ui-xs text-muted"><LoaderCircle size={20} className="animate-spin"/> {t('rooms.loading')}</div>:!visible.length?<div className="flex h-full min-h-0 flex-col items-center justify-center px-2.5 py-4 text-center [@media(max-height:760px)]:py-3"><div className="mb-[22px] flex [@media(max-height:760px)]:mb-3.5 [&>*]:!h-[43px] [&>*]:!w-[43px] [&>*]:basis-[43px] [&>*]:rounded-2xl [&>*]:border-[3px] [&>*]:border-surface [&>*+*]:-ml-[7px]"><Avatar owner/>{roster.slice(0,3).map((agent,index)=><Avatar key={agent.id} agent={agent} index={index}/>)}</div><h2 className="m-0 mb-3 !text-ui-title font-[650] text-ink-muted max-[840px]:!text-ui-xl">{t('rooms.firstTitle')}</h2><p className="m-0 text-ui-xs !leading-[1.95] text-muted max-[840px]:text-ui-tiny">{t('rooms.firstDesc')}<br/>{t('rooms.firstDesc2')}</p><div className="mt-[25px] flex flex-wrap justify-center gap-4 text-ui-micro text-muted max-[840px]:gap-2 [@media(max-height:760px)]:hidden"><span className="inline-flex items-center gap-[5px]"><AtSign size={14}/> {t('rooms.mentionOne')}</span><span className="inline-flex items-center gap-[5px]"><BookOpenText size={14}/> {t('rooms.roomContinues')}</span></div></div>:<><div className="mb-[27px] flex items-center gap-[15px] text-ui-micro text-muted before:h-px before:flex-1 before:bg-divider-quiet before:content-[''] after:h-px after:flex-1 after:bg-divider-quiet after:content-['']"><span>{t('rooms.records')}</span></div>{visibleTurns.map(({id:turnId,message,steps})=>{const owner=message.role==='user';const shared=message.metadata?.kind==='learning_report'&&(message.metadata?.learningScope==='room'||message.metadata?.source==='knowledge');const agent=shared?undefined:agents.find(item=>item.id===message.agent_id);return <TranscriptMessage key={turnId} message={message} steps={steps} showReasoning={showReasoning} agent={agent} name={shared?t('rooms.sharedKnowledge'):owner?(current.ownerName||t('rooms.me')):(agent?.name||message.agent_id||t('rooms.agentFallback'))} owner={owner} index={Math.max(0,current.agentIds.indexOf(message.agent_id||''))}/>})}</>}
    {live&&<div className={messageCls+' opacity-95'}><Avatar agent={agents.find(agent=>agent.id===live.agentId)} className={messageAvatarCls}/><div className={messageMainCls}><div className={bylineCls}><strong className={bylineNameCls}>{agents.find(agent=>agent.id===live.agentId)?.name||live.agentId}</strong><span className={liveLabelCls}>{!live.done&&<i className={pulseDotCls+' bg-feature-gold'}/>}{live.error?t('rooms.live.stopped'):live.done?t('rooms.live.saving'):t('rooms.live.responding')}</span></div>{showReasoning&&live.reasoning&&<ReasoningBlock text={live.reasoning}/>}{live.text?<MessageBody text={live.text}/>:!live.error&&<TypingDots/>}{live.tool&&<div className="mt-[7px] flex items-center gap-[5px] text-ui-micro text-muted"><TerminalSquare size={13}/>{t('rooms.live.toolRunning',{tool:toolLabel(live.tool)})}</div>}{live.error&&<p className="text-ui-tiny text-brand-warm">{translateError(live.error)}</p>}</div></div>}
    {running&&!live&&<div className={messageCls+' opacity-95'}><Avatar agent={speaker} className={messageAvatarCls}/><div className={messageMainCls}><div className={bylineCls}><strong className={bylineNameCls}>{speaker?.name||t('rooms.waitingSpeaker')}</strong><span className={liveLabelCls}>{speaker?t('rooms.preparing'):t('rooms.queuedWait')}</span></div>{speaker&&<TypingDots/>}</div></div>}
    {loadError&&<Notice message={loadError}/>}
   </div>
   {moreBelow&&<Button variant="bare" className="absolute bottom-[208px] left-1/2 z-[5] flex -translate-x-1/2 items-center gap-[5px] rounded-full border border-divider-warm bg-surface-muted px-3 py-[7px] text-ui-micro whitespace-nowrap text-muted-placeholder shadow-[0_4px_15px_color-mix(in_srgb,var(--color-ink-soft)_8.6%,transparent)]" onClick={jumpDown}><ArrowDown size={14}/> {t('rooms.newMessages')}</Button>}
   <div className={composerWrapClass}>
    {pendingImages.length>0&&<div className="mb-2 flex flex-wrap items-center gap-2">
     {pendingImages.map(item=><div key={item.key} className="relative h-16 w-16 overflow-hidden rounded-lg border border-divider bg-surface-soft">
      <img src={item.preview} alt={item.file.name} className="h-full w-full object-cover"/>
      <button type="button" onClick={()=>removeImage(item.key)} aria-label={t('chat.attachRemove')} title={t('chat.attachRemove')} className="absolute right-0.5 top-0.5 grid size-5 place-items-center rounded-full bg-black/60 text-white hover:bg-black/80"><X size={12}/></button>
     </div>)}
    </div>}

    {pendingApprovals.length>0&&<div className="mb-2 max-h-[32vh] overflow-auto [&>*:last-child]:mb-0" ref={approvalRef} tabIndex={-1}>{pendingApprovals.map(approval=><div key={approval.id} className="mb-2.5 rounded-[11px] border border-divider-strong bg-surface-active px-[13px] py-[11px] text-muted" data-room-approval><div className="flex items-center gap-[7px] text-ui-tiny"><ShieldCheck size={15}/><strong>{toolLabel(approval.tool)}</strong><span className="ml-auto text-ui-micro">{t('rooms.approvalRequest')}</span></div><details className="mt-[7px] text-ui-micro"><summary className="cursor-pointer">{t('rooms.approvalShow')}</summary><pre className="max-h-[150px] overflow-auto rounded-md bg-divider-quiet p-[9px] text-ui-micro whitespace-pre-wrap">{formatRunEventDetail(approval.args)}</pre></details><div className="mt-[7px] flex justify-end gap-[5px]"><Button size="sm" variant="ghost" className="!text-ui-micro" disabled={Boolean(approvalBusy)} onClick={()=>void approve(approval.id,false)}>{t('rooms.deny')}</Button><Button size="sm" variant="primary" className="!text-ui-micro" disabled={Boolean(approvalBusy)} onClick={()=>void approve(approval.id,true)}>{approvalBusy===approval.id?t('rooms.processing'):t('rooms.approveOnce')}</Button></div></div>)}</div>}
    {error&&<Notice message={error}/>}
    <form className={composerClass} onSubmit={send}>
     <TextArea ref={inputRef} data-composer-input className={composerInputClass} aria-label={t('rooms.messageAria')} placeholder={mode==='mentioned'?t('rooms.mentionPlaceholder'):t('chat.inputPlaceholder')} value={input} onChange={e=>{setInput(e.target.value);e.currentTarget.style.height='auto';e.currentTarget.style.height=Math.min(e.currentTarget.scrollHeight,180)+'px'}} onKeyDown={e=>{if(e.key==='Enter'&&!e.shiftKey&&!e.nativeEvent.isComposing){e.preventDefault();void send()}}} onPaste={onPasteImages} rows={1} disabled={sending}/>
     <div className={composerControlsClass}>
      <div className={composerOptionsClass}>
       <Button type="button" variant="ghost" size="icon" className="!h-7 !w-7 !border-0 !bg-transparent !text-ink-muted" title={t('chat.attach')} aria-label={t('chat.attach')} onClick={()=>imageInputRef.current?.click()} disabled={sending||uploading}>{uploading?<LoaderCircle size={16} className="animate-spin"/>:<Paperclip size={16}/>}</Button>
       <input ref={imageInputRef} type="file" accept={ROOM_ATTACH_ALLOWED.join(',')} multiple className="sr-only" aria-label={t('chat.attach')} onChange={onPickImages}/>
       <ExecutionPermissions active={visibleView} open={permissionOpen} onOpenChange={open=>{setPermissionOpen(open);if(open){setRecipientsOpen(false);setShowSettings(false)}}} onError={setError}/>
       <ReasoningSelect value={reasoningEffort} onChange={effort=>{setReasoningEffort(effort);if(effort)setThinkingEnabled(effort!=='none');else resetConversationThinking()}} defaultLabel={current.reasoningEffort?`${t('rooms.reasoningDefault')} (${current.reasoningEffort})`:t('chat.reasoningAuto')} className="!h-7 !w-auto !border-0 !bg-transparent !py-1 !pl-1.5 !pr-6 !text-ui-tiny !font-semibold !text-ink-muted max-[767px]:!max-w-20"/>
       <div className="relative">
        <Button variant="ghost" ref={recipientsPanel.trigger} onClick={()=>{setRecipientsOpen(value=>!value);setPermissionOpen(false);setShowSettings(false)}} className="max-w-[140px] min-w-0 !h-7 !min-h-0 !border-0 !px-2 !py-1 !text-ui-tiny max-[767px]:!max-w-20" aria-label={t('rooms.mentionOptions')} aria-expanded={recipientsOpen} aria-haspopup="dialog"><UsersRound size={13}/><span className="truncate">{targets.length?t('rooms.responders',{count:targets.length}):t('rooms.participants')}</span><ChevronDown size={11}/></Button>
        {recipientsOpen&&recipientsPanel.position&&createPortal(<div ref={recipientsPanel.panel} style={recipientsPanel.position} role="dialog" aria-label={t('rooms.mentionOptions')} className="z-[80] overflow-y-auto rounded-xl border border-divider bg-surface p-2 shadow-xl">
         <Button variant="ghost" className="mb-1 w-full !justify-start !text-xs" aria-pressed={!targets.length} onClick={()=>setTargets([])}>{t('rooms.autoResponders')}{!targets.length&&<Check size={13}/>}</Button>
         {roster.map((agent,index)=><Button variant="ghost" key={agent.id} className="flex w-full !justify-start gap-2 !text-xs" aria-pressed={targets.includes(agent.id)} onClick={()=>mention(agent)}><Avatar agent={agent} size="small" index={index}/><span className="min-w-0 flex-1 truncate text-left">{agent.name}</span>{targets.includes(agent.id)&&<Check size={13}/>}</Button>)}
        </div>,document.body)}
       </div>
       <ConversationSettings open={showSettings} onOpenChange={open=>{setShowSettings(open);if(open){setPermissionOpen(false);setRecipientsOpen(false)}}} showReasoning={showReasoning} setShowReasoning={setShowReasoning} reasoningKo={reasoningKo} setReasoningKo={setReasoningKo} thinkingEnabled={thinkingEnabled} setThinkingEnabled={setThinkingEnabled} reasoningEffort={reasoningEffort} setReasoningEffort={setReasoningEffort} toolsEnabled={current.toolsEnabled===true} setToolsEnabled={value=>void changeRoomOption('toolsEnabled',value)} autoLearn={current.autoLearning===true} setAutoLearn={value=>void changeRoomOption('autoLearning',value)} optionsBusy={optionsBusy} learning={knowledgeBusy} learnDisabled={!sessionId||running} onLearn={learnKnowledge} notice={knowledgeNotice}/>
       <Button variant="ghost" className="shrink-0 !min-h-9 !gap-2 !rounded-lg !border-0 !px-2.5 !text-ui-xs !font-semibold text-muted-strong" title={t('rooms.groupSettings')} aria-label={t('rooms.groupSettings')} aria-expanded={inspector} onClick={()=>{setInspector(value=>!value);setRecipientsOpen(false);setPermissionOpen(false);setShowSettings(false)}}><Settings2 size={16}/><span className="hidden sm:inline">{t('rooms.groupSettings')}</span></Button>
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
   <DialogPanel size="wide" className="!max-w-[860px] !bg-surface max-[640px]:h-auto max-[640px]:!max-h-[calc(100dvh-32px)] max-[640px]:!max-w-full max-[640px]:!rounded-[14px] [&_a:focus-visible]:outline-2 [&_a:focus-visible]:outline-offset-[3px] [&_a:focus-visible]:outline-brand-warm [&_button:focus-visible]:outline-2 [&_button:focus-visible]:outline-offset-[3px] [&_button:focus-visible]:outline-brand-warm [&_summary:focus-visible]:outline-2 [&_summary:focus-visible]:outline-offset-[3px] [&_summary:focus-visible]:outline-brand-warm" aria-label={getLocale()==='en'?'AI collaboration':'AI 협업 작업'}>
    <header className="sticky top-0 z-[3] flex items-start justify-between gap-4 border-b border-divider bg-surface px-[26px] pt-[23px] pb-[19px] max-[640px]:px-[17px] max-[640px]:pt-[18px] max-[640px]:pb-[15px]">
     <div className="min-w-0"><span className="text-ui-tiny font-[750] tracking-[0.09em] text-brand-warm">{getLocale()==='en'?'GROUP COLLABORATION':'그룹 협업'}</span>
      <h2 className="mt-[5px] mb-1.5 !text-ui-title-lg leading-[1.35] font-[750] text-ink-soft max-[640px]:!text-ui-subtitle">{getLocale()==='en'?'Assign a team task':'AI에게 협업 작업 맡기기'}</h2>
      <p className="m-0 max-w-[620px] text-ui-sm leading-[1.65] text-muted">{getLocale()==='en'?'Keep chatting normally. Plan, progress and outcomes are tracked here.':'그룹 대화는 그대로 두고, 작업 계획과 진행 결과는 이곳에서 확인합니다.'}</p>
     </div>
     <Button size="icon" variant="ghost" className="!size-10" aria-label={getLocale()==='en'?'Close collaboration':'협업 창 닫기'} onClick={()=>setTeamOpen(false)}><X size={20}/></Button>
    </header>
    <div className="px-[26px] pt-6 pb-[30px] max-[640px]:px-4 max-[640px]:pt-[18px] max-[640px]:pb-7">
     <RoomTeamLauncher roomId={room.id} sessionId={sessionId} participantCount={roster.length} agents={roster.map(agent=>({id:agent.id,name:agent.name}))} toolsEnabled={current.toolsEnabled===true}
      onEnableTools={()=>changeRoomOption('toolsEnabled',true)} active={visibleView}/>
    </div>
   </DialogPanel>
  </DialogBackdrop>}
  {inspector&&<><Button variant="bare" className="absolute inset-0 z-24 hidden border-0 bg-[color-mix(in_srgb,var(--color-ink-soft)_14.5%,transparent)] max-[1450px]:block" aria-label={t('rooms.inspectorClose')} onClick={()=>setInspector(false)}/><aside className="z-25 flex min-h-0 w-[332px] shrink-0 basis-[332px] flex-col border-l border-divider bg-surface-soft max-[1450px]:absolute max-[1450px]:top-0 max-[1450px]:right-0 max-[1450px]:bottom-0 max-[1450px]:shadow-[-10px_0_35px_color-mix(in_srgb,var(--color-ink-soft)_8.2%,transparent)] max-[840px]:w-[min(332px,94%)] max-[840px]:basis-auto" aria-label={t('rooms.groupSettings')}><div className="flex items-center justify-between px-[19px] pt-6 pb-[18px]"><div><span className={eyebrowCls}>{t('ui.label.inThisRoom')}</span><h2 className="m-0 !text-ui-emphasis text-ink-muted">{t('rooms.groupSettings')}</h2></div><Button size="icon" variant="ghost" aria-label={t('rooms.settingsClose')} onClick={()=>setInspector(false)}><X size={17}/></Button></div><div className="mx-4 mb-[17px] flex items-center gap-2.5 border-b border-divider pb-[17px]"><Avatar owner/><div className="flex flex-col gap-[3px]"><strong className="text-ui-xs text-muted-strong">{current.ownerName||t('rooms.me')}</strong><small className="text-ui-micro text-muted">{t('rooms.ownerTag')}</small></div><span className="ml-auto rounded-[5px] border border-divider-strong px-[5px] py-px text-ui-micro text-muted">{t('rooms.me')}</span></div><div className="min-h-0 flex-1 overflow-auto px-[18px] pb-[34px] [scroll-padding-bottom:34px]"><RoomSettings value={draft} onChange={updateDraft} agents={agents} providers={providers} disabled={saving}/>{saved&&<SavedMessage>{t('rooms.settingsSaved')}</SavedMessage>}<Button variant="ghost" className="mt-3 w-full !justify-start !text-xs" onClick={()=>{setShowActivity(true);setInspector(false)}} aria-expanded={showActivity}><Activity size={14}/>{t('rooms.activity')}{feed.jobs.length>0&&' '+feed.jobs.length}</Button>{(learningNotice||learningActive>0||memoryCount>0)&&<p className={noteCls}>{learningNotice}{learningActive>0&&` · ${t('rooms.learning')} ${learningActive}`}{memoryCount>0&&` · ${t('rooms.memory',{count:memoryCount})}`}</p>}<Button variant="bare" className="mt-3.5 flex items-center gap-[5px] border-0 bg-transparent p-0 text-ui-micro text-muted hover:text-feature-positive disabled:opacity-50" onClick={()=>void reset()} disabled={stopping}><RotateCcw size={13}/> {t('rooms.reset')}</Button><Button variant="bare" className="mt-[22px] flex items-center gap-[5px] border-0 bg-transparent p-0 text-ui-micro text-muted" onClick={()=>void remove()}><Trash2 size={13}/> {t('rooms.deleteRoom')}</Button></div><div className="shrink-0 border-t border-divider bg-surface-soft px-[18px] py-[13px] shadow-[0_-10px_22px_color-mix(in_srgb,var(--color-ink-soft)_7%,transparent)]"><Button variant="primary" className="w-full !border-feature-gold !bg-feature-gold !text-ui-tiny" disabled={!dirty||saving||!draft.name.trim()||!draft.agentIds.length} onClick={()=>void save()}>{saving?<LoaderCircle size={14} className="animate-spin"/>:<Check size={14}/>} {t('rooms.saveChanges')}</Button></div></aside></>}
  {promptOpen&&<DialogBackdrop onDismiss={closePrompt}><DialogPanel size="wide" aria-label={t('rooms.systemPrompt')}><DialogHeader eyebrow={t('rooms.systemPrompt')} title={t('rooms.systemPromptHint')} onClose={closePrompt} disabled={promptSaving}/><div className={dialogBodyCls}>{roster.length>1&&<FormField label={t('rooms.systemPromptAgent')}><SelectInput disabled={promptSaving||promptBusy} value={promptAgent} onChange={e=>void openPrompt(e.target.value)}>{roster.map(agent=><option key={agent.id} value={agent.id}>{agent.name}</option>)}</SelectInput></FormField>}{prompt&&!promptBusy&&<p className={noteCls}>{t('rooms.systemPromptStats',{chars:prompt.chars.toLocaleString(),tokens:prompt.tokens.toLocaleString(),personaChars:prompt.personaChars.toLocaleString(),personaTokens:prompt.personaTokens.toLocaleString()})}</p>}{promptBusy?<p className={noteCls}><LoaderCircle size={14} className="animate-spin"/> {t('rooms.systemPromptLoading')}</p>:prompt&&<><details className={promptPartCls} open><summary className={promptSummaryCls}>{t('rooms.systemPromptCommon')} · {prompt.commonChars.toLocaleString()}자 / {prompt.commonTokens.toLocaleString()}토큰</summary><pre className={systemPromptCls}>{prompt.common}</pre></details><details className={promptPartCls}><summary className={promptSummaryCls}>{t('rooms.systemPromptPersona')} · {prompt.personaChars.toLocaleString()}자 / {prompt.personaTokens.toLocaleString()}토큰</summary><TextArea aria-label={t('rooms.systemPromptPersona')} className={systemPromptCls} rows={10} disabled={promptSaving} value={personaDraft} onChange={e=>setPersonaDraft(e.target.value)}/></details><details className={promptPartCls}><summary className={promptSummaryCls}>{t('rooms.systemPromptCombined')} · {prompt.chars.toLocaleString()}자 / {prompt.tokens.toLocaleString()}토큰</summary><pre className={systemPromptCls}>{prompt.prompt}</pre></details></>}<Notice message={promptError}/>{promptNotice&&<SavedMessage role="status">{promptNotice}</SavedMessage>}</div><div className={dialogFooterCls}><span className={dialogFooterNoteCls}>{t('rooms.systemPromptHint')}</span><Button variant="primary" className="!text-ui-tiny" disabled={promptSaving||promptBusy||!promptDirty} onClick={()=>void savePrompt()}>{promptSaving?<LoaderCircle size={14} className="animate-spin"/>:<Check size={14}/>} {t('rooms.saveChanges')}</Button><Button className="!text-ui-tiny" disabled={promptSaving} onClick={closePrompt}>{t('rooms.close')}</Button></div></DialogPanel></DialogBackdrop>}
{knowledgeOpen&&<DialogBackdrop onDismiss={()=>setKnowledgeOpen(false)}><DialogPanel size="wide" aria-label={t('rooms.sharedKnowledge')}><DialogHeader eyebrow={t('ui.label.sharedKnowledge')} title={t('rooms.knowledgeOf',{name:current.name})} onClose={()=>setKnowledgeOpen(false)}/><div className={dialogBodyCls}><p className={noteCls}>{t('rooms.knowledgeDesc')}</p><div className="mt-3.5 grid max-h-[55vh] gap-[9px] overflow-auto">{knowledgeBusy&&!knowledge.length&&<p className={noteCls}><LoaderCircle size={14} className="animate-spin"/> {t('rooms.knowledgeLoading')}</p>}{!knowledgeBusy&&!knowledge.length&&<p className={noteCls}>{t('rooms.knowledgeEmpty')}</p>}{knowledge.map(item=>{const sources=(item.sources||[]).map((source:any)=>[source.agentName||source.agentId||'?',source.model||t('rooms.modelUnrecorded')].filter(Boolean).join(' · ')).filter(Boolean).join(', ');return <div className={'rounded-[10px] border border-divider bg-surface-soft px-[13px] py-[11px]'+(item.status==='superseded'?' opacity-55':'')} key={item.id}><div className="flex flex-wrap items-center gap-1.5 text-ui-micro text-muted"><strong className="text-ui-micro text-brand-warm">{t('rooms.sharedKnowledge')}</strong><span className="rounded border border-divider-strong px-[5px] py-px">{item.verification==='verified'?t('st.verified'):t('st.answered_unverified')}</span><span className="rounded border border-divider-strong px-[5px] py-px">{item.status==='active'?t('rooms.knowledgeActive'):t('rooms.knowledgeSuperseded')}</span></div><p className="my-1.5 text-ui-xs !leading-[1.7] whitespace-pre-wrap text-ink-muted [overflow-wrap:anywhere]">{item.text}</p><small className="text-ui-micro text-muted [overflow-wrap:anywhere]">{t('rooms.source')}: {sources||t('rooms.noRecord')}</small></div>})}</div>{knowledgeNotice&&<SavedMessage>{knowledgeNotice}</SavedMessage>}</div><div className={dialogFooterCls}><span className={dialogFooterNoteCls}>{t('rooms.selectedKnowledge')}</span><div className="flex gap-2"><Button variant="secondary" disabled={knowledgeBusy} onClick={()=>void learnKnowledge()}>{knowledgeBusy?<LoaderCircle size={14} className="animate-spin"/>:<RefreshCw size={14}/>} {t('rooms.learnNow')}</Button><Button onClick={()=>setKnowledgeOpen(false)}>{t('rooms.close')}</Button></div></div></DialogPanel></DialogBackdrop>}
 </div>
}

function TranscriptMessage({message,agent,name,owner,index,showReasoning=true,steps}:{steps?:ChatMessage[];showReasoning?:boolean;message:ChatMessage;agent?:Agent;name:string;owner:boolean;index:number}){
 useLocale()
 const [copied,setCopied]=useState(false)
 const calls=steps?.flatMap(step=>step.tool_calls||[])||message.tool_calls||[]
 const content=chatTurnText(message,steps)
 const reasoning=showReasoning?chatTurnText(message,steps,'reasoning'):''
 const attachments=Array.isArray(message.metadata?.attachments)?message.metadata.attachments as Attachment[]:[]
 if(!owner&&!content&&message.tool_calls?.length&&steps){
  return <div className="my-1 px-4 pl-12"><ToolActivity actor={name} calls={calls} executionId={typeof message.metadata?.executionId==='string'?message.metadata.executionId:undefined}/></div>
 }
 const review=message.metadata?.kind==='learning_report'
 return <article className={messageCls+(review?' -mx-1.5 rounded-xl bg-feature-positive-surface px-1.5 py-1':'')}><Avatar agent={agent} owner={owner} index={index} className={messageAvatarCls}/><div className={messageMainCls}><div className={bylineCls}><strong className={bylineNameCls}>{name}</strong>{review?<span className={tagCls+' bg-surface-hover text-muted max-[840px]:hidden'}>{t(message.metadata?.learningScope==='room'||message.metadata?.source==='knowledge'?'rooms.sharedLearning':'rooms.selfReview')}</span>:owner?<span className={tagCls+' bg-divider-soft text-muted'}>{t('rooms.authorMe')}</span>:<span className={tagCls+' bg-surface-hover text-muted max-[840px]:hidden'}>{t('rooms.authorAgent')}</span>}<time className="ml-0.5 text-ui-micro text-muted">{stamp(message.created_at)}</time><Button variant="bare" className="ml-auto hidden border-0 bg-transparent p-[3px] text-muted group-hover:flex focus-visible:flex max-[840px]:flex" aria-label={t('rooms.copyAria')} title={t('rooms.copyAria')} onClick={()=>{void navigator.clipboard.writeText(content).then(()=>{setCopied(true);setTimeout(()=>setCopied(false),1600)})}}>{copied?<Check size={12}/>:<Copy size={12}/>}</Button></div>{showReasoning&&reasoning&&<ReasoningBlock text={reasoning}/>}<MessageBody text={content} tone={review?'review':owner?'owner':'default'}/>{owner&&attachments.length>0&&<div className="mt-2 flex flex-wrap gap-2">{attachments.map(item=>item.isImage?<a key={item.id} href={item.url} target="_blank" rel="noreferrer" title={item.name} className="block overflow-hidden rounded-lg border border-divider"><img src={item.url} alt={item.name} className="h-24 w-24 object-cover"/></a>:<a key={item.id} href={item.url} target="_blank" rel="noreferrer" className="rounded-lg border border-divider bg-white px-2 py-1 text-ui-tiny text-ink-muted">{item.name}</a>)}</div>}{calls.length>0?<ToolActivity actor={name} calls={calls}/>:null}{!owner&&typeof message.metadata?.executionId==='string'&&<ExecutionInsights executionId={message.metadata.executionId} compact/>}</div></article>
}
function MessageBody({text,tone='default'}:{text:string;tone?:'default'|'owner'|'review'}){
 const blocks=text.split(/```(?:[^\n]*)\n([\s\S]*?)```/g)
 const toneCls=tone==='owner'?' inline-block min-w-20 rounded-[3px_14px_14px_14px] border border-divider bg-surface-warm px-4 py-[11px] text-ink-muted':tone==='review'?' text-feature-positive':' text-ink-muted'
 return <div className={'text-ui-sm leading-[1.95] whitespace-pre-wrap [overflow-wrap:anywhere] max-[840px]:text-ui-xs'+toneCls}>{blocks.map((block,index)=>index%2===1?<pre key={index} className="my-3 overflow-auto rounded-[10px] border border-divider bg-canvas px-[15px] py-[13px] text-ui-tiny leading-[1.8] whitespace-pre"><code>{block}</code></pre>:<span key={index}>{block}</span>)}</div>
}

function RoomActivity({jobs,executions,learningJobs,recordedOperations,sessionId,openSession,onClose}:{jobs:Job[];executions:Execution[];learningJobs:Job[];recordedOperations:Operation[];sessionId?:string;openSession:(id:string)=>void;onClose:()=>void}){
 useLocale()
 const [selected,setSelected]=useState(''),[operations,setOperations]=useState<Operation[]>([]),[error,setError]=useState(''),[loading,setLoading]=useState(false)
 useEffect(()=>{let valid=true;setOperations([]);setError('');if(!selected)return;setLoading(true);get<Operation[]>('/api/executions/'+selected+'/operations').then(rows=>{if(valid)setOperations(rows)}).catch(e=>{if(valid)setError(e.message)}).finally(()=>{if(valid)setLoading(false)});return()=>{valid=false}},[selected])
 return <div className="absolute right-4 bottom-3 left-4 z-[15] flex max-h-[min(420px,65%)] flex-col overflow-hidden rounded-[15px] border border-divider-warm bg-surface shadow-[0_10px_55px_color-mix(in_srgb,var(--color-feature-gold-ink)_14.5%,transparent)]"><div className="flex items-center justify-between border-b border-divider bg-surface-hover px-[15px] py-3"><span className="flex items-center gap-[7px] text-ui-xs font-semibold text-muted"><Activity size={15}/> {t('rooms.activityTitle')}</span><div className="flex gap-[5px]">{sessionId&&<Button size="sm" variant="ghost" className="!text-ui-micro" onClick={()=>openSession(sessionId)}>{t('rooms.originalSession')} <ArrowRight size={12}/></Button>}<Button size="icon" variant="ghost" aria-label={t('rooms.activityClose')} onClick={onClose}><X size={15}/></Button></div></div><div className="min-h-0 overflow-auto px-[15px] py-3">{!jobs.length&&!executions.length&&<p className={noteCls}>{t('rooms.noActivity')}</p>}{jobs.slice(0,8).map(job=><div key={job.id} className="flex flex-wrap items-center gap-2.5 border-b border-divider-quiet py-[9px] text-ui-micro text-muted"><span className={'rounded-[5px] px-1.5 py-0.5 text-ui-micro text-muted '+(active(job.status)?'bg-surface-warm':'bg-divider-soft')}>{labels[job.status]?t(labels[job.status]):t('st.unknown')}</span><span>{t('rooms.turns',{current:job.stepIndex||0,total:job.stepTotal||0})}</span><time className="ml-auto text-ui-micro text-muted">{stamp(job.createdAt)}</time>{job.error&&<p className="m-0 w-full text-ui-micro text-muted">{translateError(job.error)}</p>}</div>)}{executions.length>0&&<div className="mt-[11px] flex flex-wrap gap-1.5">{executions.slice(0,12).map(execution=><Button variant="bare" key={execution.id} className={'flex items-center gap-[5px] rounded-[7px] border px-[7px] py-[5px] text-ui-micro '+(selected===execution.id?'border-muted-faint bg-divider-quiet text-brand-warm':'border-divider bg-surface-soft text-muted')} onClick={()=>setSelected(selected===execution.id?'':execution.id)}><TerminalSquare size={12}/>{t('rooms.executionButton',{status:labels[execution.status]?t(labels[execution.status]):t('st.unknown'),tools:execution.toolCalls||0,tokens:execution.tokens||0})}</Button>)}</div>}{loading&&<span className={noteCls}>{t('rooms.loadingEvidence')}</span>}{selected&&!loading&&!operations.length&&!error&&<p className={noteCls}>{t('rooms.noToolCalls')}</p>}{(selected?operations:recordedOperations.slice(0,10)).map(operation=><details className="border-b border-divider-quiet py-2.5 text-ui-micro text-muted" key={operation.id}><summary className="flex cursor-pointer items-center gap-1.5"><TerminalSquare size={12}/>{operation.tool||operation.toolName||operation.name||t('rooms.toolFallback')}<span className="ml-auto text-ui-micro">{operation.status?t(labels[operation.status]||'rooms.recordFallback'):t('rooms.recordFallback')}</span></summary><pre className="max-h-[190px] overflow-auto rounded-[7px] bg-surface-active p-2.5 text-ui-micro whitespace-pre-wrap">{formatRunEventDetail({arguments:operation.arguments,result:operation.result,error:operation.error})}</pre></details>)}{learningJobs.length>0&&<div className="mt-3.5 flex items-center gap-1.5 text-ui-micro text-muted"><BookOpenText size={13}/><span>{t('rooms.learningJobs',{total:learningJobs.length,done:learningJobs.filter(job=>job.status==='completed').length})}</span></div>}{selected&&<><ExecutionInsights key={selected} executionId={selected}/><RunEventTimeline executionId={selected}/></>}{jobs.map(job=>job.roomState?.conflictResolution?.conflict===true?<RoomConflictSummary key={job.id} resolution={job.roomState.conflictResolution}/>:null)}<TeamWorkflowPanel filterSessionId={sessionId}/><Notice message={error}/></div></div>
}
