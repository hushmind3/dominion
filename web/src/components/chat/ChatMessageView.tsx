import {useState} from 'react'
import {BrainCircuit,ChevronRight,Copy,Sparkles} from 'lucide-react'
import type {Attachment,ChatMessage} from '../../api'
import {ChatRichText} from '../ChatRichText'
import {ExecutionInsights,ToolActivity} from '../ExecutionInsights'
import {SpeakButton} from '../SpeakButton'
import {Button} from '../Primitives'
import {t} from '../../i18n'
import {chatTurnText} from '../../utils/chatTurns'
import {messageContentAssistantClass,messageContentClass,messageContentUserClass} from './uiClasses'

type ChatMessageViewProps={message:ChatMessage;agentName?:string;showReasoning?:boolean;active?:boolean;steps?:ChatMessage[]}
export function ChatMessageView({message,agentName,showReasoning,steps}:ChatMessageViewProps){
 const [open,setOpen]=useState(false)
 const human=message.role==='user'
 const calls=steps?.flatMap(step=>step.tool_calls||[])||message.tool_calls||[]
 const content=chatTurnText(message,steps)
 const reasoning=showReasoning?chatTurnText(message,steps,'reasoning'):''
 const executionId=typeof message.metadata?.executionId==='string'?message.metadata.executionId:undefined
 const attachments=Array.isArray(message.metadata?.attachments)?message.metadata.attachments as Attachment[]:[]
 if(!human&&!content&&message.tool_calls?.length&&steps){
  return <div className="pl-12" data-message data-message-role="activity"><ToolActivity calls={calls} executionId={executionId}/></div>
 }
 return <div className={'flex w-full min-w-0 items-start gap-3 '+(human?'justify-end [&_a]:self-end':'justify-start')} data-message data-message-role={human?'user':'assistant'}>
  {!human&&<div className="grid size-9 shrink-0 place-items-center rounded-xl bg-brand-subtle text-brand-hover"><Sparkles size={17}/></div>}
  <div className={'relative min-w-0 '+(human?'flex w-fit max-w-[min(78%,680px)] flex-col items-end max-[767px]:max-w-[88%]':'max-w-[760px] flex-1')}>
   <div className={'mb-2 flex items-center gap-2 text-xs font-bold text-ink-warm '+(human?'justify-end text-right':'')}>{human?t('ui.you'):agentName||'DOMINION'}</div>
   {showReasoning&&reasoning&&<details className="mb-3 max-h-56 overflow-y-auto rounded-xl border border-divider bg-surface-soft p-3 text-ui-tiny leading-5 text-muted" open={open}><summary className="cursor-pointer select-none" onClick={e=>{e.preventDefault();setOpen(v=>!v)}}><BrainCircuit size={14} className="inline"/> {t('chat.reasoningProcess',{count:reasoning.length.toLocaleString()})} <ChevronRight size={13} className="inline"/></summary><div className="mt-2 whitespace-pre-wrap">{reasoning}</div></details>}
   <div className={messageContentClass+' '+(human?messageContentUserClass:messageContentAssistantClass)}>{human?message.content:<ChatRichText text={content}/>}</div>
   {!human&&calls.length>0&&<ToolActivity calls={calls}/>}
   {human&&attachments.length>0&&<div className="mt-2 flex flex-wrap gap-2">{attachments.map(item=>item.isImage
    ?<a key={item.id} href={item.url} target="_blank" rel="noreferrer" title={item.name} className="block overflow-hidden rounded-lg border border-divider"><img src={item.url} alt={item.name} className="h-24 w-24 object-cover"/></a>
    :<a key={item.id} href={item.url} target="_blank" rel="noreferrer" className="rounded-lg border border-divider bg-surface px-2 py-1 text-ui-tiny text-ink-muted hover:bg-surface-soft">{item.name}</a>)}</div>}
   {!human&&<div className="mt-3 flex flex-wrap items-center gap-1">
    {content&&<SpeakButton text={content}/>}
    {content&&<Button variant="ghost" size="icon" className="text-muted" aria-label={t('chat.copy')} onClick={()=>void navigator.clipboard.writeText(content)} title={t('chat.copy')}><Copy size={14}/></Button>}
    {executionId&&<ExecutionInsights executionId={executionId} compact/>}
   </div>}
  </div>
 </div>
}
