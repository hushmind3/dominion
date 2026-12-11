import {useState} from 'react'
import {BrainCircuit,ChevronRight,Copy,Sparkles} from 'lucide-react'
import type {Attachment,ChatMessage} from '../../api'
import {ChatRichText} from '../ChatRichText'
import {ExecutionInsights,ToolActivity} from '../ExecutionInsights'
import {SpeakButton} from '../SpeakButton'
import {Button} from '../Primitives'
import {t} from '../../i18n'

type ChatMessageViewProps={message:ChatMessage;agentName?:string;showReasoning?:boolean;active?:boolean;steps?:ChatMessage[]}
export function ChatMessageView({message,agentName,showReasoning,steps}:ChatMessageViewProps){
 const [open,setOpen]=useState(false)
 const human=message.role==='user'
 const calls=steps?.flatMap(step=>step.tool_calls||[])||message.tool_calls||[]
 const progress=steps?.filter(step=>step.content.trim()).map(step=>step.content)||[]
 const executionId=typeof message.metadata?.executionId==='string'?message.metadata.executionId:undefined
 const attachments=Array.isArray(message.metadata?.attachments)?message.metadata.attachments as Attachment[]:[]
 if(!human&&message.tool_calls?.length&&steps){
  return <div className="pl-12" data-message data-message-role="activity"><ToolActivity calls={calls} progress={progress} executionId={executionId}/></div>
 }
 return <div className={'chat-message flex min-w-0 items-start gap-3 '+(human?'chat-message--user justify-end':'chat-message--assistant justify-start')} data-message data-message-role={human?'user':'assistant'}>
  {!human&&<div className="grid size-9 shrink-0 place-items-center rounded-xl bg-brand-subtle text-brand-hover"><Sparkles size={17}/></div>}
  <div className={'chat-message-body relative min-w-0 '+(human?'':'flex-1')}>
   <div className={'chat-message-author mb-2 flex items-center gap-2 text-xs font-bold text-ink-warm '+(human?'justify-end':'')}>{human?t('ui.you'):agentName||'DOMINION'}</div>
   {showReasoning&&message.reasoning&&<details className="mb-3 max-h-56 overflow-y-auto rounded-xl border border-divider bg-surface-soft p-3 text-ui-tiny leading-5 text-muted" open={open}><summary className="cursor-pointer select-none" onClick={e=>{e.preventDefault();setOpen(v=>!v)}}><BrainCircuit size={14} className="inline"/> {t('chat.reasoningProcess',{count:message.reasoning.length.toLocaleString()})} <ChevronRight size={13} className="inline"/></summary><div className="mt-2 whitespace-pre-wrap">{message.reasoning}</div></details>}
   <div className={'chat-message-content min-w-0 break-words text-ink-soft [&_p]:my-2 [&_pre]:overflow-x-auto [&_pre]:rounded-xl [&_pre]:bg-slate-950 [&_pre]:p-4 [&_pre]:text-slate-100 [&_code]:break-words [&_ul]:list-disc [&_ul]:pl-6 '+(human?'chat-message-content--user':'chat-message-content--assistant')}>{human?message.content:<ChatRichText text={message.content||''}/>}</div>
   {!human&&calls.length>0&&<ToolActivity calls={calls} progress={progress}/>}
   {human&&attachments.length>0&&<div className="mt-2 flex flex-wrap gap-2">{attachments.map(item=>item.isImage
    ?<a key={item.id} href={item.url} target="_blank" rel="noreferrer" title={item.name} className="block overflow-hidden rounded-lg border border-divider"><img src={item.url} alt={item.name} className="h-24 w-24 object-cover"/></a>
    :<a key={item.id} href={item.url} target="_blank" rel="noreferrer" className="rounded-lg border border-divider bg-surface px-2 py-1 text-ui-tiny text-ink-muted hover:bg-surface-soft">{item.name}</a>)}</div>}
   {!human&&<div className="mt-3 flex flex-wrap items-center gap-1">
    {message.content&&<SpeakButton text={message.content}/>}
    {message.content&&<Button variant="ghost" size="icon" className="text-muted" aria-label={t('chat.copy')} onClick={()=>void navigator.clipboard.writeText(message.content)} title={t('chat.copy')}><Copy size={14}/></Button>}
    {executionId&&<ExecutionInsights executionId={executionId} compact/>}
   </div>}
  </div>
 </div>
}
