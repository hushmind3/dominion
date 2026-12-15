import {useState} from 'react'
import {Button,TextInput} from './Primitives'
import {KeyRound,LogIn,RotateCcw,X} from 'lucide-react'
import {useLocale} from '../i18n'
import {tx} from '../i18n/uiExtra'

export type CliAuthStatus={
 source:string
 status:string
 message:string
 url?:string|null
 requiresInput?:boolean
}
type Props={
 session:CliAuthStatus
 onInput:(value:string)=>Promise<void>
 onCancel:()=>Promise<void>
}

/** Browser authorization progress stays inside DOMINION, even when CLI asks for a code/menu. */
export function CliAuthProgress({session,onInput,onCancel}:Props){
 useLocale()
 const [code,setCode]=useState('')
 const active=!['completed','failed','cancelled'].includes(session.status)
 const title:Record<string,string>={claude:'Claude Code',gemini:'Gemini CLI',opencode:'OpenCode'}
 return <section className="mt-4 min-w-0 rounded-xl border border-surface-warm bg-surface-muted p-4" aria-live="polite">
  <div className="flex flex-wrap items-start justify-between gap-2">
   <div className="min-w-0">
    <strong className="block text-ui-sm text-ink-warm">{tx('cliauth.v0.sign.in.in.progress.d1f686',{v0:title[session.source]||tx('cliauth.account.615212')})}</strong>
    <p className="mt-1 text-ui-xs leading-5 text-muted-strong">{session.message}</p>
   </div>
   {active&&<Button size="sm" variant="ghost" onClick={()=>void onCancel()}><X size={13}/> {tx('cliauth.cancel.19b2d1')}</Button>}
  </div>
  {session.url&&<a href={session.url} target="_blank" rel="noopener noreferrer"
    className="mt-3 inline-flex min-h-9 items-center gap-2 rounded-lg bg-brand px-3 text-ui-xs font-semibold text-white hover:bg-brand-hover"><LogIn size={14}/> {tx('cliauth.open.official.sign.in.page.281ec8')}</a>}
  {active&&<div className="mt-3 flex flex-wrap items-center gap-2 border-t border-surface-warm pt-3">
   <Button size="sm" variant="secondary" onClick={()=>void onInput('enter')}><RotateCcw size={13}/> {tx('cliauth.select.continue.74e98c')}</Button>
   <Button size="sm" variant="ghost" onClick={()=>void onInput('down')}>{tx('cliauth.next.item.bed66c')}</Button>
   <div className="flex min-w-[180px] flex-1 items-center gap-2">
    <TextInput aria-label={tx('cliauth.enter.authentication.code.04cf9f')} value={code} onChange={e=>setCode(e.target.value)} placeholder={tx('cliauth.enter.if.an.authentication.code.is.reque.43afc9')} className="!py-1.5 !text-ui-xs"/>
    <Button size="sm" variant="secondary" disabled={!code.trim()} onClick={()=>{void onInput(code.trim());setCode('')}}><KeyRound size={13}/> {tx('cliauth.submit.75e189')}</Button>
   </div>
  </div>}
  <p className="mt-2 text-ui-tiny leading-5 text-muted">{tx('cliauth.the.official.cli.handles.browser.authent.d4be32')}</p>
 </section>
}
