import {RoomWelcome, RoomFirstMessage} from '../components/rooms/RoomWelcome'
import {useChatDraft} from '../hooks/useChatDraft'
import {ConversationComposer, ComposerSendButton} from '../components/chat/ConversationComposer'
import {ExecutionPermissionsSetting} from '../components/ExecutionPermissions'
import {RoomActions} from '../components/rooms/RoomActions'
import {RoomAvatar as Avatar} from '../components/rooms/RoomAvatar'
import {RoomMessage as TranscriptMessage, RoomMessageBody as MessageBody, RoomMessageFrame, RoomTyping} from '../components/rooms/RoomMessage'
import {ConversationSettings} from '../components/ConversationSettings'
import {usePersistentConversationToggle, usePersistentReasoningEffort, usePersistentKoreanReasoning} from '../hooks/usePersistentConversationPreference'
import {matchesRoomRefresh, type RefreshScope} from '../refreshEvents'
import {createPortal} from 'react-dom'
import {useAnchoredPanel} from '../hooks/useAnchoredPanel'
import {TeamWorkflowPanel} from '../components/TeamWorkflowPanel'
import {RoomTeamLauncher} from '../components/RoomTeamLauncher'
import {RunEventTimeline} from '../components/RunEventTimeline'
import {useTranscriptScroll} from '../hooks/useTranscriptScroll'
import {useCallback, useEffect, useMemo, useRef, useState, type ChangeEvent, type FormEvent} from 'react'
import {Activity, ArrowDown, ArrowRight, ArrowUp, Workflow, BookOpenText, Check, ChevronDown, LoaderCircle, Menu, Paperclip, Plus, RefreshCw, RotateCcw, ShieldCheck, Square, TerminalSquare, Trash2, UsersRound, X} from 'lucide-react'
import {get, post, del, resolveApproval, uploadAttachment, type Agent, type ChatMessage, type ModelOption, type Provider} from '../api'
import {Button, TextArea, TextInput, SelectInput} from '../components/Primitives'
import {DialogBackdrop, DialogPanel} from '../components/Dialog'
import {FormField, Notice, refresh, useRemote} from '../components/UI'
import {ReasoningSelect} from '../components/ReasoningSelect'
import './Rooms.css'
import '../styles/group-workspace.css'
import {t, useLocale, getLocale, type LocaleKey} from '../i18n'
import {translateError} from '../i18n/errors'

import {MAX_ROOM_PARTICIPANTS,RoutingMode,RoomModel,RoomConfig,RoomDraft,Job,Execution,Operation,Approval,TokenUsage,FeedState,LiveDraft,RoomEvent,PendingRoomImage,ROOM_ATTACH_ALLOWED,ROOM_ATTACH_LIMIT,emptyLive,initialFeed,labels,modes,active,stamp,draftOf} from './rooms/shared'
import {RoomSettings} from './rooms/RoomSettings'
import {RoomConversation} from './rooms/RoomConversation'

export function RoomsPage({openSession,settingsTarget,active:visibleView=true,onOpenNavigation,selectedRoom,onSelectRoom,newRoomRevision=0}:{openSession:(id:string)=>void;settingsTarget?:HTMLElement|null;active?:boolean;onOpenNavigation?:()=>void;selectedRoom?:string;onSelectRoom?:(id:string)=>void;newRoomRevision?:number}){
 useLocale()
 const rooms=useRemote<RoomConfig[]>('/api/rooms',[],visibleView)
 const agents=useRemote<Agent[]>('/api/agents',[],visibleView)
 const providers=useRemote<Provider[]>('/api/providers',[],visibleView)
 const selected=selectedRoom||''
 const setSelected=(id:string)=>onSelectRoom?.(id)
 const [creating,setCreating]=useState<RoomDraft|null>(null)
 const lastNewRoom=useRef(0)
 useEffect(()=>{if(newRoomRevision!==lastNewRoom.current){lastNewRoom.current=newRoomRevision;setCreating(draftOf())}},[newRoomRevision])
 const [saving,setSaving]=useState(false),[error,setError]=useState('')
 const current=rooms.value.find(room=>room.id===selected)
 useEffect(()=>{if(rooms.loading)return;if(!rooms.value.some(room=>room.id===selected))setSelected(rooms.value[0]?.id||'')},[rooms.value,rooms.loading,selected])
 useEffect(()=>{try{if(selected)localStorage.setItem('dominion.room.selected',selected)}catch{}},[selected])
 const createRoom=async()=>{
  if(!creating||saving)return;setSaving(true);setError('')
  try{const created=await post<RoomConfig>('/api/rooms',{...creating,name:creating.name.trim()||t('rooms.defaultName')});await rooms.reload();setSelected(created.id);setCreating(null);refresh()}
  catch(e){setError((e as Error).message)}finally{setSaving(false)}
 }
 return <div className="rooms-app room-workspace">
  {current?<RoomConversation settingsTarget={settingsTarget} key={current.id} room={current} visibleView={visibleView} agents={agents.value} providers={providers.value} openList={()=>onOpenNavigation?.()} openSession={openSession} onSaved={async()=>{await rooms.reload();refresh()}} onRemoved={async()=>{setSelected('');await rooms.reload()}}/>:rooms.loading?<div className="room-feed-loading" role="status"><LoaderCircle size={20} className="animate-spin"/>{t('rooms.loading')}</div>:<RoomWelcome hasAgents={agents.value.length>0} onCreate={()=>{setCreating(draftOf());setError('')}} onOpenNavigation={onOpenNavigation}/>}
  {(error||rooms.error||agents.error)&&!creating&&<div className="room-global-error"><Notice message={error||rooms.error||agents.error||providers.error} retrying={rooms.refreshing||agents.refreshing||providers.refreshing} onRetry={!error?()=>{void Promise.all([rooms.reload(),agents.reload(),providers.reload()])}:undefined}/></div>}
  {visibleView&&creating&&<DialogBackdrop onDismiss={()=>{if(!saving)setCreating(null)}}><DialogPanel size="wide" className="room-settings-dialog" aria-label={t('rooms.newTitle')}><div className="room-dialog-header"><div><span className="room-eyebrow">{t('ui.label.startConversation')}</span><h2>{t('rooms.who')}</h2></div><Button size="icon" variant="ghost" aria-label={t('rooms.close')} onClick={()=>setCreating(null)} disabled={saving}><X size={18}/></Button></div><div className="room-dialog-body">{!agents.loading&&!agents.value.length&&<div className="room-setup-next-step"><strong>{t('rooms.setupAssistants')}</strong><p>{t('rooms.setupAssistantsDescription')}</p><Button variant="primary" onClick={()=>{window.location.hash='#/agents'}}><Plus size={15}/>{t('rooms.setupAssistantsAction')}</Button></div>}<RoomSettings value={creating} onChange={setCreating} agents={agents.value} providers={providers.value} disabled={saving}/><Notice message={error}/></div><div className="room-dialog-footer"><span>{t('rooms.createHint')}</span><Button variant="primary" onClick={()=>void createRoom()} disabled={saving||!creating.agentIds.length}>{saving?<LoaderCircle size={15} className="animate-spin"/>:<Plus size={15}/>} {t('rooms.create')}</Button></div></DialogPanel></DialogBackdrop>}
 </div>
}

