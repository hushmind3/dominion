import {RoomWelcome, RoomFirstMessage} from '../../components/rooms/RoomWelcome'
import {useChatDraft} from '../../hooks/useChatDraft'
import {ConversationComposer, ComposerSendButton} from '../../components/chat/ConversationComposer'
import {ExecutionPermissionsSetting} from '../../components/ExecutionPermissions'
import {RoomActions} from '../../components/rooms/RoomActions'
import {RoomAvatar as Avatar} from '../../components/rooms/RoomAvatar'
import {RoomMessage as TranscriptMessage, RoomMessageBody as MessageBody, RoomMessageFrame, RoomTyping} from '../../components/rooms/RoomMessage'
import {ConversationSettings} from '../../components/ConversationSettings'
import {usePersistentConversationToggle, usePersistentReasoningEffort, usePersistentKoreanReasoning} from '../../hooks/usePersistentConversationPreference'
import {matchesRoomRefresh, type RefreshScope} from '../../refreshEvents'
import {createPortal} from 'react-dom'
import {useAnchoredPanel} from '../../hooks/useAnchoredPanel'
import {TeamWorkflowPanel} from '../../components/TeamWorkflowPanel'
import {RoomTeamLauncher} from '../../components/RoomTeamLauncher'
import {RunEventTimeline} from '../../components/RunEventTimeline'
import {useTranscriptScroll} from '../../hooks/useTranscriptScroll'
import {useCallback, useEffect, useMemo, useRef, useState, type ChangeEvent, type FormEvent} from 'react'
import {Activity, ArrowDown, ArrowRight, ArrowUp, Workflow, BookOpenText, Check, ChevronDown, LoaderCircle, Menu, Paperclip, Plus, RefreshCw, RotateCcw, ShieldCheck, Square, TerminalSquare, Trash2, UsersRound, X} from 'lucide-react'
import {get, post, del, resolveApproval, uploadAttachment, type Agent, type ChatMessage, type ModelOption, type Provider} from '../../api'
import {Button, TextArea, TextInput, SelectInput} from '../../components/Primitives'
import {DialogBackdrop, DialogPanel} from '../../components/Dialog'
import {FormField, Notice, refresh, useRemote} from '../../components/UI'
import {ReasoningSelect} from '../../components/ReasoningSelect'
import {t, useLocale, getLocale, type LocaleKey} from '../../i18n'
import {translateError} from '../../i18n/errors'


import {MAX_ROOM_PARTICIPANTS,RoutingMode,RoomModel,RoomConfig,RoomDraft,Job,Execution,Operation,Approval,TokenUsage,FeedState,LiveDraft,RoomEvent,PendingRoomImage,ROOM_ATTACH_ALLOWED,ROOM_ATTACH_LIMIT,emptyLive,initialFeed,labels,modes,active,stamp,draftOf} from './shared'

export function RoomModelPicker({value,onChange,providers,disabled=false}:{value:RoomModel[];onChange:(models:RoomModel[])=>void;providers:Provider[];disabled?:boolean}){
 useLocale()
 const available=providers.filter(provider=>provider.enabled!==false)
 const [providerId,setProviderId]=useState(()=>available[0]?.id||'')
 const [catalog,setCatalog]=useState<Record<string,ModelOption[]>>({})
 const [loading,setLoading]=useState(false),[error,setError]=useState('')
 useEffect(()=>{
  if(!providerId||catalog[providerId])return
  let alive=true
  setLoading(true);setError('')
  get<ModelOption[]>('/api/providers/'+providerId+'/models')
   .then(models=>{if(alive)setCatalog(previous=>({...previous,[providerId]:models}))})
   .catch(reason=>{if(alive)setError((reason as Error).message)})
   .finally(()=>{if(alive)setLoading(false)})
  return()=>{alive=false}
 },[providerId,catalog])
 const has=(provider:string,model:string)=>value.some(item=>item.providerId===provider&&item.model===model)
 const effortOf=(model:string)=>value.find(item=>item.providerId===providerId&&item.model===model)?.reasoningEffort||''
 const setEffort=(model:string,effort:string)=>onChange(value.map(item=>item.providerId===providerId&&item.model===model?{...item,reasoningEffort:effort||undefined}:item))
 const toggle=(model:string)=>onChange(has(providerId,model)?value.filter(item=>!(item.providerId===providerId&&item.model===model)):[...value,{providerId,model}])
 const models=(catalog[providerId]||[]).filter(item=>item.id)
 const picked=value.filter(item=>item.providerId===providerId).length
 return <div className="room-model-picker">
  <div className="room-roster-heading"><strong>{t('rooms.models')}</strong><span>{t('rooms.modelsSelected',{count:value.length})}</span></div>
  <small className="room-note">{t('rooms.modelsDesc')}</small>
  <div className="room-model-picker-controls">
   <SelectInput value={providerId} onChange={e=>setProviderId(e.target.value)} disabled={disabled||!available.length}>{available.map(provider=><option key={provider.id} value={provider.id}>{provider.name}</option>)}</SelectInput>
   <Button size="sm" variant="ghost" onClick={()=>onChange([...value,...models.filter(item=>!has(providerId,item.id)).map(item=>({providerId,model:item.id}))])} disabled={disabled||!models.length}>{t('rooms.modelsAll')}</Button>
   <Button size="sm" variant="ghost" onClick={()=>onChange(value.filter(item=>item.providerId!==providerId))} disabled={disabled||!picked}>{t('rooms.modelsNone')}</Button>
  </div>
  {loading&&<p className="room-note">{t('rooms.modelsLoading')}</p>}
  {error&&<p className="room-message-error">{translateError(error)}</p>}
  {!loading&&!error&&<div className="room-model-list">{models.map(item=>{const checked=has(providerId,item.id);return <div key={item.id} className={'room-model-option '+(checked?'checked':'')}><label className="room-model-check"><input type="checkbox" checked={checked} onChange={()=>toggle(item.id)} disabled={disabled}/><span>{item.name||item.id}</span></label>{checked&&<ReasoningSelect className="room-model-effort" value={effortOf(item.id)} onChange={effort=>setEffort(item.id,effort)} model={item} requireCatalog={available.find(provider=>provider.id===providerId)?.kind==='codex'} defaultLabel={t('rooms.models.effortDefault')} disabled={disabled}/>}{checked&&<Check size={13}/>}</div>})}{!models.length&&<p className="room-note">{t('rooms.modelsEmpty')}</p>}</div>}
  <small className="room-note">{t('rooms.modelsHint')}</small>
 </div>
}
