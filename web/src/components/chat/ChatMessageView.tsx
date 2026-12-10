import {useState} from 'react'
import {BrainCircuit,ChevronRight,Copy,Sparkles} from 'lucide-react'
import type {Attachment,ChatMessage} from '../../api'
import {ChatRichText} from '../ChatRichText'
import {ExecutionInsights} from '../ExecutionInsights'
import {TokenUsage} from '../TokenUsage'
import {SpeakButton} from '../SpeakButton'
import {Button} from '../Primitives'
import {t} from '../../i18n'
import {toolLabel,toolDescription} from '../../toolPresentation'

type ChatMessageViewProps={message:ChatMessage;agentName?:string;showReasoning?:boolean;active?:boolean}

export function ChatMessageView({message,agentName,showReasoning,active=true}:ChatMessageViewProps){
 const [open,setOpen]=useState(true)
 const human=message.role==='user'
 const attachments=Array.isArray(message.metadata?.attachments)?message.metadata.attachments as Attachment[]:[]
 return <div className={'chat-message flex min-w-0 items-start gap-3 '+(human?'chat-message--user justify-end':'chat-message--assistant justify-start')} data-message data-message-role={human?'user':'assistant'}>
  {!human&&<div className="grid size-9 shrink-0 place-items-center rounded-xl bg-brand-subtle text-brand-hover"><Sparkles size={17}/></div>}
  <div className={'chat-message-body relative min-w-0 '+(human?'':'flex-1')}>
   <div className={'chat-message-author mb-2 flex items-center gap-2 text-xs font-bold text-ink-warm '+(human?'justify-end':'')}>{human?t('ui.you'):agentName||'DOMINION'}{!human&&<TokenUsage usage={message.metadata?.usage} className="ml-auto rounded border border-divider-strong bg-surface-active px-1.5 py-0.5 text-ui-micro font-medium text-muted"/>}</div>
   {showReasoning&&message.reasoning&&<details className="mb-3 max-h-56 overflow-y-auto rounded-xl border border-divider bg-surface-soft p-3 text-ui-tiny leading-5 text-muted" open={open}><summary className="cursor-pointer select-none" onClick={e=>{e.preventDefault();setOpen(v=>!v)}}><BrainCircuit size={14} className="inline"/> {t('chat.reasoningProcess',{count:message.reasoning.length.toLocaleString()})} <ChevronRight size={13} className="inline"/></summary><div className="mt-2 whitespace-pre-wrap">{message.reasoning}</div></details>}
   <div className={'chat-message-content min-w-0 break-words text-ink-soft [&_p]:my-2 [&_pre]:overflow-x-auto [&_pre]:rounded-xl [&_pre]:bg-slate-950 [&_pre]:p-4 [&_pre]:text-slate-100 [&_code]:break-words [&_ul]:list-disc [&_ul]:pl-6 '+(human?'chat-message-content--user':'chat-message-content--assistant')}>{human?message.content:<ChatRichText text={message.content||''}/>}</div>
   {!human&&message.tool_calls?.map((call,index)=><div key={call.id||index} className="my-2 rounded-xl border border-divider bg-surface-soft p-3 text-ui-xs text-ink-soft">
    <span className="text-muted">{t('chat.toolRequest')} · </span><strong>{toolLabel(call.function?.name||call.name)}</strong>
    <p className="mt-1 text-muted">{toolDescription(call.function?.name||call.name)}</p>
   </div>)}
   {human&&attachments.length>0&&<div className="mt-2 flex flex-wrap gap-2">
    {attachments.map(item=>item.isImage
     ?<a key={item.id} href={item.url} target="_blank" rel="noreferrer" title={item.name} className="block overflow-hidden rounded-lg border border-divider"><img src={item.url} alt={item.name} className="h-24 w-24 object-cover"/></a>
     :<a key={item.id} href={item.url} target="_blank" rel="noreferrer" className="rounded-lg border border-divider bg-white px-2 py-1 text-ui-tiny text-ink-muted hover:bg-surface-soft">{item.name}</a>)}
   </div>}
   {!human&&message.content&&<SpeakButton text={message.content}/>}
   {!human&&message.content&&<Button className="inline-flex items-center gap-1.5 rounded-lg px-2 py-1 text-ui-tiny text-muted hover:bg-surface-warm" onClick={()=>navigator.clipboard.writeText(message.content)} title={t('chat.copy')}><Copy size={14}/></Button>}
   {!human&&typeof message.metadata?.executionId==='string'&&<ExecutionInsights executionId={message.metadata.executionId} compact/>}
  </div>
 </div>
}
