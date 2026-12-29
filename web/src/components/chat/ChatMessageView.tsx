import {useEffect,useRef,useState} from 'react'
import {BrainCircuit,Check,ChevronRight,Copy,Sparkles} from 'lucide-react'
import type {Attachment,ChatMessage} from '../../api'
import {ChatRichText} from '../ChatRichText'
import {ExecutionInsights,ToolActivity} from '../ExecutionInsights'
import {SpeakButton} from '../SpeakButton'
import {Button} from '../Primitives'
import {DialogBackdrop,DialogPanel} from '../Dialog'
import {t} from '../../i18n'
import {chatTurnText} from '../../utils/chatTurns'
import {copyText} from '../../utils/clipboard'

type ChatMessageViewProps={message:ChatMessage;agentName?:string;showReasoning?:boolean;active?:boolean;steps?:ChatMessage[]}
export function ChatMessageView({message,agentName,showReasoning,steps}:ChatMessageViewProps){
 const [open,setOpen]=useState(false)
 const [copyState,setCopyState]=useState<'idle'|'ok'|'fail'>('idle')
 const [manualCopy,setManualCopy]=useState(false)
 const manualRef=useRef<HTMLTextAreaElement>(null)
 useEffect(()=>{if(manualCopy){manualRef.current?.focus();manualRef.current?.select()}},[manualCopy])
 const human=message.role==='user'
 const calls=steps?.flatMap(step=>step.tool_calls||[])||message.tool_calls||[]
 const content=chatTurnText(message,steps)
 const reasoning=showReasoning?chatTurnText(message,steps,'reasoning'):''
 const executionId=typeof message.metadata?.executionId==='string'?message.metadata.executionId:undefined
 const attachments=Array.isArray(message.metadata?.attachments)?message.metadata.attachments as Attachment[]:[]
 const copyAnswer=async()=>{
  const copied=await copyText(content)
  setCopyState(copied?'ok':'fail')
  if(copied)window.setTimeout(()=>setCopyState('idle'),1600)
  else setManualCopy(true)
 }
 if(!human&&!content&&message.tool_calls?.length&&steps){
  return <div className="pl-12" data-message data-message-role="activity"><ToolActivity calls={calls} executionId={executionId}/></div>
 }
 return <div className={'chat-message flex min-w-0 items-start gap-3 '+(human?'chat-message--user justify-end':'chat-message--assistant justify-start')} data-message data-message-role={human?'user':'assistant'}>
  {!human&&<div className="grid size-9 shrink-0 place-items-center rounded-xl bg-brand-subtle text-brand-hover"><Sparkles size={17}/></div>}
  <div className={'chat-message-body relative min-w-0 '+(human?'':'flex-1')}>
   <div className={'chat-message-author mb-2 flex items-center gap-2 text-xs font-bold text-ink-warm '+(human?'justify-end':'')}>{human?t('ui.you'):agentName||'DOMINION'}</div>
   {showReasoning&&reasoning&&<details className="mb-3 max-h-56 overflow-y-auto rounded-xl border border-divider bg-surface-soft p-3 text-ui-tiny leading-5 text-muted" open={open}><summary className="cursor-pointer select-none" onClick={e=>{e.preventDefault();setOpen(v=>!v)}}><BrainCircuit size={14} className="inline"/> {t('chat.reasoningProcess',{count:reasoning.length.toLocaleString()})} <ChevronRight size={13} className="inline"/></summary><div className="mt-2 whitespace-pre-wrap">{reasoning}</div></details>}
   <div className={'chat-message-content min-w-0 break-words text-ink-soft [&_p]:my-2 [&_pre]:overflow-x-auto [&_pre]:rounded-xl [&_pre]:bg-slate-950 [&_pre]:p-4 [&_pre]:text-slate-100 [&_code]:break-words [&_ul]:list-disc [&_ul]:pl-6 '+(human?'chat-message-content--user':'chat-message-content--assistant')}>{human?message.content:<ChatRichText text={content}/>}</div>
   {!human&&calls.length>0&&<ToolActivity calls={calls}/>}
   {human&&attachments.length>0&&<div className="mt-2 flex flex-wrap gap-2">{attachments.map(item=>item.isImage
    ?<a key={item.id} href={item.url} target="_blank" rel="noreferrer" title={item.name} className="block overflow-hidden rounded-lg border border-divider"><img src={item.url} alt={item.name} className="h-24 w-24 object-cover"/></a>
    :<a key={item.id} href={item.url} target="_blank" rel="noreferrer" className="rounded-lg border border-divider bg-surface px-2 py-1 text-ui-tiny text-ink-muted hover:bg-surface-soft">{item.name}</a>)}</div>}
   {!human&&<div className="mt-3 flex flex-wrap items-center gap-1">
    {content&&<SpeakButton text={content}/>}
    {content&&<Button variant="ghost" size="icon" className={copyState==='ok'?'text-emerald-600':copyState==='fail'?'text-rose-600':'text-muted'} aria-label={copyState==='ok'?t('chat.copied'):copyState==='fail'?t('chat.copyFailed'):t('chat.copy')} onClick={()=>void copyAnswer()} title={copyState==='ok'?t('chat.copied'):copyState==='fail'?t('chat.copyFailed'):t('chat.copy')}>{copyState==='ok'?<Check size={14}/>:<Copy size={14}/>}</Button>}
    {copyState==='ok'&&<span role="status" className="text-ui-tiny font-medium text-emerald-700">{t('chat.copied')}</span>}
    {copyState==='fail'&&<span role="alert" className="text-ui-tiny font-medium text-rose-700">{t('chat.copyFailed')}</span>}
    {executionId&&<ExecutionInsights executionId={executionId} compact/>}
   </div>}
  </div>
  {manualCopy&&<DialogBackdrop onDismiss={()=>setManualCopy(false)}>
   <DialogPanel aria-label={t('chat.copyManualTitle')} className="p-4">
    <header className="mb-2 flex items-center justify-between gap-3">
     <strong>{t('chat.copyManualTitle')}</strong>
     <Button type="button" onClick={()=>setManualCopy(false)}>{t('chat.copyManualClose')}</Button>
    </header>
    <p className="mb-2 text-ui-tiny text-muted">{t('chat.copyManualHint')}</p>
    <textarea ref={manualRef} readOnly value={content} onFocus={e=>e.currentTarget.select()} className="h-48 w-full resize-none rounded-lg border border-divider bg-surface-soft p-2 text-ui-tiny"/>
   </DialogPanel>
  </DialogBackdrop>}
 </div>
}
