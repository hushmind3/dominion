import type {ReactNode} from 'react'
import {Check,UserRound,X} from 'lucide-react'
import type {Agent} from '../../api'
import {Button} from '../../components/Primitives'
import {useOwnerProfile} from '../../components/OwnerProfile'
import {t,getLocale,type LocaleKey} from '../../i18n'

export const MAX_ROOM_PARTICIPANTS=32

export type RoutingMode='discussion'|'round_robin'|'mentioned'
export type RoomModel={providerId:string;model:string;reasoningEffort?:string}
export type RoomConfig={id:string;name:string;topic?:string;description?:string;ownerName?:string;agentIds:string[];routingMode?:RoutingMode;rounds?:number;maxTurns?:number;tokenBudget?:number;contextBudgetTokens?:number;toolsEnabled?:boolean;autoLearning?:boolean;autoModels?:boolean;models?:RoomModel[];reasoningEffort?:string;sessionId?:string;status?:string;activeAgentId?:string;pauseReason?:string;updatedAt?:string}
export type RoomDraft={id?:string;name:string;topic:string;ownerName:string;agentIds:string[];routingMode:RoutingMode;rounds:number;maxTurns:number;tokenBudget:number;contextBudgetTokens:number;autoModels:boolean;toolsEnabled:boolean;autoLearning:boolean;models:RoomModel[];reasoningEffort:string}
export type Job={id:string;kind:string;status:string;stepIndex?:number;stepTotal?:number;error?:string;createdAt?:string;input?:{roomId?:string;sessionId?:string};result?:{memories?:number;status?:string};roomState?:{activeAgentId?:string;inFlight?:boolean;conflictResolution?:Record<string,any>}}
export type Execution={id:string;status:string;agentId?:string;sessionId?:string;toolCalls?:number;tokens?:number;reason?:string}
export type Operation={id:string;runId?:string;tool?:string;toolName?:string;name?:string;status?:string;result?:unknown;error?:string;arguments?:unknown}
export type Approval={id:string;tool:string;args?:unknown;status:string}
export type TokenUsage={promptTokens?:number;completionTokens?:number;totalTokens?:number;calls?:number;estimatedCalls?:number}
export type FeedState={room?:RoomConfig;sessionId?:string;jobs:Job[];executions:Execution[];learningJobs:Job[];operations:Operation[];approvals:Approval[];activeAgentId?:string;status?:string;queueDepth?:number;usage?:TokenUsage}
export type LiveDraft={turnId:string;agentId:string;text:string;reasoning:string;tool:string;error:string;done:boolean;messageId?:string}
export type RoomEvent={roomId:string;agentId:string;turnId?:string;event:{type:string;text?:string;name?:string;message?:string;messageId?:string;terminal?:boolean;memories?:number;skill?:boolean;inserted?:number;updated?:number;promoted?:number}}
export type PendingRoomImage={key:string;file:File;preview:string}
export const ROOM_ATTACH_ALLOWED=['image/png','image/jpeg','image/webp','image/gif']
export const ROOM_ATTACH_LIMIT=8
export const emptyLive=(turnId:string,agentId:string):LiveDraft=>({turnId,agentId,text:'',reasoning:'',tool:'',error:'',done:false})
export const initialFeed=():FeedState=>({jobs:[],executions:[],learningJobs:[],operations:[],approvals:[]})
export const labels:Record<string,LocaleKey>={queued:'rooms.st.waiting',running:'rooms.st.running',completed:'rooms.st.completed',idle:'rooms.st.idle',paused:'rooms.st.stopped',stopped:'rooms.st.stopped',cancelled:'rooms.st.stopped',failed:'rooms.st.failed',needs_review:'rooms.st.needsReview',interrupted:'rooms.st.interrupted'}
export const modes:Record<RoutingMode,{label:LocaleKey;description:LocaleKey}>={discussion:{label:'rooms.mode.discussion.label',description:'rooms.mode.discussion.desc'},round_robin:{label:'rooms.mode.round_robin.label',description:'rooms.mode.round_robin.desc'},mentioned:{label:'rooms.mode.mentioned.label',description:'rooms.mode.mentioned.desc'}}
export const palette=['var(--color-muted)','var(--color-caption)','var(--color-muted-faint)','var(--color-muted-faint)','var(--color-muted)','var(--color-muted-faint)','var(--color-muted-medium)','var(--color-muted)','var(--color-caption)']
export const active=(status?:string)=>status==='queued'||status==='running'
export const stamp=(value?:string)=>{if(!value)return '';const normalized=value.includes('T')?value:value.replace(' ','T')+'Z';const date=new Date(normalized);return Number.isNaN(date.getTime())?'':date.toLocaleTimeString(getLocale()==='en'?'en-US':'ko-KR',{hour:'2-digit',minute:'2-digit'})}
export const draftOf=(room?:RoomConfig):RoomDraft=>({id:room?.id,name:room?.name||'',topic:room?.topic||room?.description||'',ownerName:room?.ownerName||t('rooms.me'),agentIds:room?.agentIds||[],routingMode:room?.routingMode||'discussion',rounds:room?.rounds||1,maxTurns:room?.maxTurns??0,tokenBudget:room?.tokenBudget??50000,contextBudgetTokens:room?.contextBudgetTokens??2000,toolsEnabled:room?.toolsEnabled===true,autoLearning:room?.autoLearning===true,autoModels:room?.autoModels!==false,models:room?.models||[],reasoningEffort:room?.reasoningEffort||''})
export const agentColor=(agent?:Agent,index=0)=>/^#[0-9a-f]{3,8}$/i.test(agent?.color||'')?agent!.color!:palette[index%palette.length]

/* Shared Rooms class strings (formerly Rooms.css). Tailwind max-* variants are
 * exclusive (width < N), so each breakpoint is the old max-width value + 1px:
 * 840/1041/1450 for the viewport, 801/1101/1301 for the room container. */
export const eyebrowCls='block text-ui-micro font-bold tracking-[0.16em] text-muted mb-1.5'
export const noteCls='text-ui-xs leading-[1.65] text-muted font-normal'
export const dialogBodyCls='px-[27px] py-6'
export const dialogFooterCls='flex items-center justify-between gap-[15px] px-[27px] py-5 border-t border-divider-quiet bg-surface-soft max-[840px]:justify-end'
export const dialogFooterNoteCls='text-ui-micro text-muted max-[840px]:hidden'
export const headerSettingsCls='!w-9 !h-9 shrink-0 !text-ink-muted'
export const avatarStackCls='flex shrink-0 [&>*]:border-2 [&>*]:border-surface [&>*+*]:-ml-1.5'
export const messageAvatarCls='max-[840px]:h-[30px] max-[840px]:w-[30px] max-[840px]:basis-[30px] max-[840px]:rounded-[10px]'
export const messageCls='group flex gap-[13px] mb-[27px] relative max-[840px]:gap-2.5 max-[840px]:mb-[25px]'
export const messageMainCls='min-w-0 flex-1'
export const bylineCls='flex items-center gap-[7px] min-h-[22px] mb-[5px]'
export const bylineNameCls='text-ui-xs text-ink-muted font-[750] max-[840px]:text-ui-tiny'
export const tagCls='text-ui-micro rounded px-1 font-semibold'
export const liveLabelCls='inline-flex items-center gap-[5px] text-muted text-ui-micro'
export const pulseDotCls='size-1 rounded-full animate-pulse motion-reduce:animate-none'
export const savedCls='flex items-center gap-[5px] text-ui-micro text-muted mt-3.5'
export const systemPromptCls='whitespace-pre-wrap break-words max-h-[55vh] overflow-auto bg-surface border border-divider-strong !rounded-lg !p-3 !text-ui-tiny leading-[1.65] text-ink-muted mt-2 mb-0'
export const promptPartCls='mt-2.5'
export const promptSummaryCls='cursor-pointer text-ui-tiny text-muted-strong font-semibold py-1'
/* Settings fields keep their compact sizing wherever the form is mounted
 * (inspector stack or create-dialog grid); labels come from FormField. */
export const settingsFieldCls=[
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

export function Avatar({agent,owner=false,size='normal',index=0,className=''}:{agent?:Agent;owner?:boolean;size?:'small'|'normal';index?:number;className?:string}){
 const {profile}=useOwnerProfile()
 const source=owner?profile.avatar:String(agent?.avatar||agent?.avatarUrl||'')
 const sizeCls=size==='small'?'h-6 w-6 basis-6 rounded-lg text-ui-micro':'h-9 w-9 basis-9 rounded-xl text-ui-sm'
 return <span title={owner?profile.name:agent?.name} className={'inline-flex shrink-0 items-center justify-center overflow-hidden font-[650] '+sizeCls+(owner?' !bg-divider text-muted-placeholder':' text-white')+(className?' '+className:'')} style={owner?undefined:{backgroundColor:agentColor(agent,index)}}>
  {source?<img src={source} alt="" className="h-full w-full object-cover"/>:owner?<UserRound size={size==='small'?14:18}/>:<span>{(agent?.name||'?').slice(0,1)}</span>}
 </span>
}

export function DialogHeader({eyebrow,title,onClose,disabled=false}:{eyebrow:string;title:string;onClose:()=>void;disabled?:boolean}){
 return <div className="flex items-center justify-between border-b border-divider-quiet px-[27px] py-6"><div><span className={eyebrowCls}>{eyebrow}</span><h2 className="m-0 text-muted-placeholder">{title}</h2></div><Button size="icon" variant="ghost" aria-label={t('rooms.close')} onClick={onClose} disabled={disabled}><X size={18}/></Button></div>
}
export function RosterHeading({title,meta,className=''}:{title:string;meta?:string;className?:string}){
 return <div className={'flex items-center justify-between pt-1 text-ui-sm text-muted'+(className?' '+className:'')}><strong>{title}</strong>{meta&&<span className="text-ui-xs text-muted">{meta}</span>}</div>
}
export function SettingCheck({checked,onChange,disabled,title,description}:{checked:boolean;onChange:(checked:boolean)=>void;disabled?:boolean;title:string;description:string}){
 return <label className="flex items-start gap-2"><input type="checkbox" className="mt-[3px] accent-brand" checked={checked} onChange={e=>onChange(e.target.checked)} disabled={disabled}/><span className="flex flex-col gap-1"><strong className="text-ui-micro font-semibold text-muted">{title}</strong><small className="text-ui-micro leading-[1.7] text-muted">{description}</small></span></label>
}
export function SavedMessage({children,role}:{children:ReactNode;role?:'status'}){
 return <p role={role} className={savedCls}><Check size={13}/>{children}</p>
}
export function ReasoningBlock({text}:{text:string}){
 return <details className="mt-1.5 mb-2.5 text-ui-micro text-muted"><summary className="cursor-pointer">{t('rooms.live.showReasoning')}</summary><pre className="max-h-[220px] overflow-auto whitespace-pre-wrap border-l-2 border-divider-strong pl-[13px] text-ui-tiny leading-[1.8] text-muted [font-family:inherit]">{text}</pre></details>
}
export function TypingDots(){
 return <span className="inline-flex h-6 items-center gap-1"><i className={pulseDotCls+' bg-muted-faint'}/><i className={pulseDotCls+' bg-muted-faint [animation-delay:.2s]'}/><i className={pulseDotCls+' bg-muted-faint [animation-delay:.4s]'}/></span>
}

