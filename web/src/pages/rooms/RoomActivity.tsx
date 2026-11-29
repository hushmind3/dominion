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

export function RoomActivity({jobs,executions,learningJobs,recordedOperations,sessionId,openSession,onClose}:{jobs:Job[];executions:Execution[];learningJobs:Job[];recordedOperations:Operation[];sessionId?:string;openSession:(id:string)=>void;onClose:()=>void}){
 useLocale()
 const [selected,setSelected]=useState(''),[operations,setOperations]=useState<Operation[]>([]),[error,setError]=useState(''),[loading,setLoading]=useState(false)
 useEffect(()=>{let valid=true;setOperations([]);setError('');if(!selected)return;setLoading(true);get<Operation[]>('/api/executions/'+selected+'/operations').then(rows=>{if(valid)setOperations(rows)}).catch(e=>{if(valid)setError(e.message)}).finally(()=>{if(valid)setLoading(false)});return()=>{valid=false}},[selected])
 return <div className="room-activity"><div className="room-activity-title"><span><Activity size={15}/> {t('rooms.activityTitle')}</span><div>{sessionId&&<Button size="sm" variant="ghost" onClick={()=>openSession(sessionId)}>{t('rooms.originalSession')} <ArrowRight size={12}/></Button>}<Button size="icon" variant="ghost" aria-label={t('rooms.activityClose')} onClick={onClose}><X size={15}/></Button></div></div><div className="room-activity-scroll">{!jobs.length&&!executions.length&&<p className="room-note">{t('rooms.noActivity')}</p>}{jobs.slice(0,8).map(job=><div key={job.id} className="room-job-row"><span className={'room-job-status '+(active(job.status)?'is-running':'')}>{labels[job.status]?t(labels[job.status]):job.status}</span><span>{t('rooms.turns',{current:job.stepIndex||0,total:job.stepTotal||0})}</span><time>{stamp(job.createdAt)}</time>{job.error&&<p>{translateError(job.error)}</p>}</div>)}{executions.length>0&&<div className="room-execution-buttons">{executions.slice(0,12).map(execution=><Button variant="bare" key={execution.id} className={selected===execution.id?'is-selected':''} onClick={()=>setSelected(selected===execution.id?'':execution.id)}><TerminalSquare size={12}/>{t('rooms.executionButton',{status:labels[execution.status]?t(labels[execution.status]):execution.status,tools:execution.toolCalls||0,tokens:execution.tokens||0})}</Button>)}</div>}{loading&&<span className="room-note">{t('rooms.loadingEvidence')}</span>}{selected&&!loading&&!operations.length&&!error&&<p className="room-note">{t('rooms.noToolCalls')}</p>}{(selected?operations:recordedOperations.slice(0,10)).map(operation=><details className="room-operation" key={operation.id}><summary><TerminalSquare size={12}/>{operation.tool||operation.toolName||operation.name||t('rooms.toolFallback')}<span>{operation.status?t(labels[operation.status]||'rooms.recordFallback'):t('rooms.recordFallback')}</span></summary><pre>{JSON.stringify(operation,null,2)}</pre></details>)}{learningJobs.length>0&&<div className="room-learning-log"><BookOpenText size={13}/><span>{t('rooms.learningJobs',{total:learningJobs.length,done:learningJobs.filter(job=>job.status==='completed').length})}</span></div>}{selected&&<RunEventTimeline executionId={selected}/>}<TeamWorkflowPanel filterSessionId={sessionId}/><Notice message={error}/></div></div>
}
