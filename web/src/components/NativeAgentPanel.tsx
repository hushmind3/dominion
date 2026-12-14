import {useEffect, useRef, useState} from 'react'
import {Check, Play, RefreshCw, ShieldAlert, Square, Sparkles} from 'lucide-react'
import {get, post, resolveApproval, type Provider} from '../api'
import {useLocale} from '../i18n'
import {tx} from '../i18n/uiExtra'
import {ExecutionRecord} from './ExecutionInsights'
import {statusLabel} from './StatusPill'
import {Folded} from './UI'

type SdkState = {state: string; detail?: {call_id?: string; tool?: string}}
type SdkRun = {
 id: string; status: string; instruction: string; answer?: string; error?: string; createdAt?:string; model?:string; sessionId?:string; runRef?:{executionId:string}; readOnly?:boolean; failureClass?:string|null;
 checkpoint?: {
  state?: SdkState; rounds?: number; toolCalls?: number; answer?: string; executionId?:string;
  usage?: {prompt_tokens?:number|null; completion_tokens?:number|null; cached_prompt_tokens?:number|null; estimated?:boolean};
  pendingCall?: {id:string; name:string; arguments:unknown} | null;
  events?: {kind:string; detail:unknown}[];
 } | null
}
const fmtTokens=(value?:number|null)=>typeof value==='number'&&Number.isFinite(value)?value.toLocaleString():'—'
const running = new Set(['queued', 'running', 'awaiting_approval'])
const stopPolling = new Set(['completed','failed','cancelled','exhausted','denied','awaiting_approval','interrupted','in_doubt'])
const stateNames=(status:string)=>({ queued:tx('nativeagent.status.queued.6a5998'),running:tx('nativeagent.status.working.3b4dfc'),completed:tx('teamwf.completed.1798b3'),failed:tx('teamwf.failed.09fef5'),cancelled:tx('teamwf.stopped.51e911'),exhausted:tx('nativeagent.status.limit.reached.068bb7'),awaiting_approval:tx('nativeagent.status.needs.approval.a3b425'),in_doubt:tx('nativeagent.status.needs.manual.review.267e3d'),needs_review:tx('nativeagent.status.needs.evidence.review.b00dc1'),interrupted:tx('nativeagent.status.resume.required.0019a0'),denied:tx('nativeagent.status.denied.63b16b') } as Record<string,string>)[status]||status
export function NativeAgentPanel({providers}:{providers:Provider[]}){
 useLocale()
 const [instruction,setInstruction]=useState('')
 const [providerId,setProviderId]=useState('')
 const [verification,setVerification]=useState('')
 const [observation,setObservation]=useState('')
 const [run,setRun]=useState<SdkRun|null>(null)
 const [history,setHistory]=useState<SdkRun[]>([])
 const [historyOpen,setHistoryOpen]=useState(false)
 const [steering,setSteering]=useState('')
 const [notice,setNotice]=useState('')
 const selectionGeneration=useRef(0)
 const selectHistory=async(id:string)=>{
  const selected=++selectionGeneration.current
  setError('');setNotice('');setSteering('')
  try{
   const current=await get<SdkRun>(`/api/sdk/runs/${encodeURIComponent(id)}`)
   if(selected===selectionGeneration.current)setRun(current)
  }catch(e){
   if(selected===selectionGeneration.current)setError((e as Error).message)
  }
 }
 const [busy,setBusy]=useState(false)
 const [error,setError]=useState('')
 const refreshHistory=async()=>{const list=await get<SdkRun[]>('/api/sdk/runs')
  setHistory([...list].sort((a,b)=>(b.createdAt||'').localeCompare(a.createdAt||'')).slice(0,30))
  return list
 }
 useEffect(()=>{
  let alive=true
  get<SdkRun[]>('/api/sdk/runs').then(list=>{
   if(!alive)return
   const sorted=[...list].sort((a,b)=>(b.createdAt||'').localeCompare(a.createdAt||''))
   setHistory(sorted.slice(0,30))
   if(sorted.length)setRun(sorted[0])
  }).catch(e=>{if(alive)setError((e as Error).message)})
  return()=>{alive=false}
 },[])
 useEffect(()=>{
  if(!run?.id || stopPolling.has(run.status)) return
  let alive=true
  const timer=setInterval(()=>{
   get<SdkRun>(`/api/sdk/runs/${encodeURIComponent(run.id)}`)
    .then(next=>{if(alive)setRun(next)})
    .catch(e=>{if(alive)setError((e as Error).message)})
  },1500)
  return()=>{alive=false;clearInterval(timer)}
 },[run?.id,run?.status])
 const start=async()=>{
  if(!instruction.trim()||busy)return
  setBusy(true);setError('')
  try{
   const created=await post<SdkRun>('/api/sdk/runs',{
    instruction:instruction.trim(),providerId:providerId||undefined,
    verifyCommand:verification.trim()||undefined
   })
   ++selectionGeneration.current
   setRun(created);setHistoryOpen(false);setNotice('')
   void refreshHistory().catch(()=>{})
  }catch(e){setError((e as Error).message)}
  finally{setBusy(false)}
 }
 const action=async(kind:'approve'|'deny'|'cancel'|'resume')=>{
  if(!run||busy)return
  setBusy(true);setError('')
  try{
   const call=run.checkpoint?.pendingCall
   if((kind==='approve'||kind==='deny')&&!call?.id)throw Error(tx('nativeagent.missing.approval.details.b27d97'))
   if(kind==='deny'){
    await resolveApproval(call!.id,false)
   }else{
    await post(`/api/sdk/runs/${encodeURIComponent(run.id)}/${kind}`,
     kind==='approve'?{callId:call!.id}:{})
   }
   const refreshed=await get<SdkRun>(`/api/sdk/runs/${encodeURIComponent(run.id)}`)
   setRun(refreshed);void refreshHistory().catch(()=>{})
  }catch(e){setError((e as Error).message)}
  finally{setBusy(false)}
 }
 const reconcile=async(applied:boolean)=>{
  if(!run||busy||!observation.trim())return
  setBusy(true);setError('')
  try{
   const updated=await post<SdkRun>(`/api/sdk/runs/${encodeURIComponent(run.id)}/reconcile`,
    {applied,details:observation.trim()})
   setRun(updated);setObservation('');void refreshHistory().catch(()=>{})
  }catch(e){setError((e as Error).message)}
  finally{setBusy(false)}
 }
 const followUp=async()=>{
  if(!run||busy||!steering.trim())return
  setBusy(true);setError('');setNotice('')
  try{
   await post(`/api/sdk/runs/${encodeURIComponent(run.id)}/steer`,{instruction:steering.trim(),mode:'append'})
   setSteering('');setNotice(tx('nativeagent.instruction.queued.for.the.current.run.52f400'))
   setRun(await get<SdkRun>(`/api/sdk/runs/${encodeURIComponent(run.id)}`))
  }catch(e){setError((e as Error).message)}
  finally{setBusy(false)}
 }
 const status=run?.status||''
 const call=run?.checkpoint?.pendingCall
 const needsApproval=status==='awaiting_approval' && call
 const canRecheck=status==='needs_review'&&run?.failureClass==='completion_evidence_unavailable'
 const canResume=['interrupted','failed'].includes(status)||canRecheck
 const events=(run?.checkpoint?.events||[]).slice(-4)
 return <section className="mt-4 rounded-xl border border-divider bg-white">
  <div className="flex items-center gap-2 border-b border-divider-soft px-4 py-3">
   <Sparkles size={17} className="text-brand"/>
   <div><h2 className="text-ui-sm font-bold">{tx('nativeagent.autonomous.work.6357cb')}</h2>
    <p className="mt-0.5 text-ui-tiny text-muted">{tx('nativeagent.describe.what.you.need.dominion.s.44bb2d')}</p>
   </div>
  </div>
  <div className="border-b border-divider-soft px-4 py-2">
   <button type="button" onClick={()=>setHistoryOpen(v=>!v)} aria-expanded={historyOpen}
    className="flex w-full items-center justify-between text-ui-tiny text-muted-strong">
    <span>{tx('nativeagent.previous.sdk.runs.8fc2ea')} ({history.length})</span>
    {historyOpen?'▴':'▾'}
   </button>
   {historyOpen&&<div className="mt-2 max-h-44 space-y-1 overflow-y-auto">
    <button type="button" className="mb-1 text-ui-micro underline" onClick={()=>void refreshHistory().catch(e=>setError((e as Error).message))}>{tx('nativeagent.refresh.history.ebbc55')}</button>
    {history.map(item=><button type="button" key={item.id}
      aria-pressed={run?.id===item.id} onClick={()=>void selectHistory(item.id)}
      className={'flex w-full items-center justify-between gap-2 rounded-lg px-3 py-2 text-left text-ui-tiny '+(run?.id===item.id?'bg-brand-subtle':'bg-surface-soft hover:bg-surface-warm')}>
      <span className="min-w-0 flex-1 truncate">{item.instruction||item.id}</span>
      <span className="shrink-0 text-muted">{statusLabel(item.status)}</span>
     </button>)}
    {!history.length&&<p className="text-ui-tiny text-muted">{tx('nativeagent.no.previous.runs.191383')}</p>}
   </div>}
  </div>
  <div className="grid gap-3 p-4">
   <label className="text-ui-xs font-semibold" htmlFor="sdk-goal">{tx('nativeagent.what.would.you.like.done.161187')}</label>
   <textarea id="sdk-goal" value={instruction} onChange={e=>setInstruction(e.target.value)}
    rows={3} maxLength={64000}
    placeholder={tx('nativeagent.describe.a.task.such.as.inspecting.6961f2')}
    className="w-full resize-y rounded-xl border border-divider bg-surface-muted p-3 text-ui-xs outline-none focus:border-brand-warm focus:ring-4 focus:ring-brand/10"/>
   <div className="flex flex-wrap items-end gap-3">
    <label className="flex min-w-44 flex-1 flex-col gap-1 text-ui-tiny text-muted-placeholder">
     {tx('nativeagent.ai.model.6572e8')}
     <select value={providerId} onChange={e=>setProviderId(e.target.value)}
      className="h-9 rounded-lg border border-divider bg-white px-3 text-ui-xs">
      <option value="">{tx('nativeagent.automatic.selection.ef442c')}</option>
      {providers.filter(p=>p.enabled).map(p=><option key={p.id} value={p.id}>{p.name}{p.model?` · ${p.model}`:''}</option>)}
     </select>
    </label>
    <button type="button" onClick={()=>void start()} disabled={busy||!instruction.trim()}
     className="flex h-9 items-center gap-2 rounded-lg bg-brand-hover px-4 text-ui-xs font-semibold text-white disabled:opacity-40">
     <Play size={14}/>{busy?(tx('nativeagent.please.wait.5afeca')):(tx('nativeagent.start.task.348ae0'))}
    </button>
   </div>
   <Folded className="text-ui-tiny text-muted-placeholder" summaryClassName="cursor-pointer select-none" label={tx('nativeagent.optional.verify.the.result.with.a.dd5f4d')}>
    <label className="mt-2 block" htmlFor="sdk-verify">
     {tx('nativeagent.verification.command.runs.after.the.agent.6224b5')}
    </label>
    <input id="sdk-verify" value={verification} onChange={e=>setVerification(e.target.value)}
     maxLength={2048} placeholder="cargo test"
     className="mt-1 h-9 w-full rounded-lg border border-divider px-3 text-ui-xs"/>
   </Folded>
   {error&&<p role="alert" className="rounded-lg bg-status-danger-surface p-3 text-ui-tiny text-brand-hover">{error}</p>}
   {run&&<div className="rounded-xl border border-divider bg-surface-muted p-3">
    <div className="flex flex-wrap items-center justify-between gap-2">
     <strong className="text-ui-xs">{stateNames(status)}</strong>
     <span className="text-ui-tiny text-muted">{run.checkpoint?.rounds??0} {tx('nativeagent.rounds.75a7b3')} · {run.checkpoint?.toolCalls??0} {tx('nativeagent.actions.326b42')}</span>
    {run.checkpoint?.usage&&<p className="mt-2 text-ui-tiny text-muted">
     {run.checkpoint.usage.estimated?(tx('nativeagent.estimated.tokens.206b15')):(tx('nativeagent.token.usage.545c3d'))}: {fmtTokens(run.checkpoint.usage.prompt_tokens)} {tx('nativeagent.input.140f86')} · {fmtTokens(run.checkpoint.usage.completion_tokens)} {tx('nativeagent.output.1029d6')} · {fmtTokens(run.checkpoint.usage.cached_prompt_tokens)} {tx('nativeagent.cached.input.9ae075')}
    </p>}
    </div>
    <p className="mt-2 line-clamp-2 text-ui-tiny text-muted">{run.instruction}</p>
    {events.length>0&&<div className="mt-3 space-y-1 border-t border-divider pt-2">
     {events.map((event,i)=><p key={i} className="text-ui-tiny text-muted">
      {event.kind==='tool_started'?(tx('nativeagent.running.tool.3e6421')):
       event.kind==='model_started'?(tx('nativeagent.model.is.working.f661b5')):
       event.kind==='verified'?(tx('nativeagent.result.verification.5e2716')):event.kind}
     </p>)}
    </div>}
    {needsApproval&&<div className="mt-3 rounded-lg border border-divider-warm bg-white p-3">
     <div className="flex items-center gap-2 text-ui-xs font-semibold"><ShieldAlert size={16}/>
      {tx('nativeagent.review.before.allowing.this.action.f020a0')}
     </div>
     <div className="mt-2 text-ui-tiny font-semibold">{call.name}</div>
     <pre className="mt-2 max-h-56 overflow-auto whitespace-pre-wrap break-all rounded-lg bg-canvas p-3 text-ui-tiny">{JSON.stringify(call.arguments,null,2)}</pre>
     <button type="button" disabled={busy} onClick={()=>void action('approve')}
      className="mt-3 flex items-center gap-2 rounded-lg bg-brand-warm px-3 py-2 text-ui-tiny font-semibold text-white">
      <Check size={14}/>{tx('nativeagent.approve.this.action.only.40b91e')}
     </button>
     <button type="button" disabled={busy} onClick={()=>void action('deny')}
      className="ml-2 mt-3 rounded-lg border border-status-danger/30 px-3 py-2 text-ui-tiny font-semibold text-status-danger disabled:opacity-50">
      {tx('nativeagent.reject.this.action.8c25ac')}
     </button>
    </div>}
    {run.answer||run.checkpoint?.answer?<div className="mt-3 whitespace-pre-wrap break-words border-t border-divider pt-3 text-ui-xs">{run.answer||run.checkpoint?.answer}</div>:null}
    {run.error&&<p className="mt-2 text-ui-tiny text-brand-hover">{run.error}</p>}
    {notice&&<p role="status" className="mt-2 text-ui-tiny text-status-success">{notice}</p>}
    {(['queued','running'].includes(status))&&!run.readOnly&&<form onSubmit={event=>{event.preventDefault();void followUp()}} className="mt-3 flex flex-wrap gap-2">
     <input type="text" maxLength={4000} value={steering} disabled={busy} onChange={e=>setSteering(e.target.value)}
      aria-label={tx('nativeagent.steer.current.task.ccf6b0')} placeholder={tx('jobcard.add.a.follow.up.instruction.532753')}
      className="min-w-40 flex-1 rounded-lg border border-divider bg-white px-3 py-2 text-ui-tiny"/>
     <button type="submit" disabled={busy||!steering.trim()} className="rounded-lg border border-divider-warm px-3 py-2 text-ui-tiny text-brand-warm disabled:opacity-40">{tx('nativeagent.submit.2dacf6')}</button>
    </form>}
    {(run.runRef?.executionId||run.checkpoint?.executionId)&&<>
      <ExecutionRecord executionId={(run.runRef?.executionId||run.checkpoint?.executionId)!} compact/>
    </>}
    <div className="mt-3 flex gap-2">
     {running.has(status)&&<button type="button" disabled={busy} onClick={()=>void action('cancel')} className="flex items-center gap-1 rounded-lg border border-divider px-3 py-2 text-ui-tiny">
      <Square size={13}/>{tx('bgtray.stop.9e2534')}
     </button>}
     {canResume&&<button type="button" disabled={busy} onClick={()=>void action('resume')} className="flex items-center gap-1 rounded-lg border border-divider px-3 py-2 text-ui-tiny">
      <RefreshCw size={13}/>{canRecheck?(tx('nativeagent.recheck.completion.evidence.252086')):(tx('teamwf.resume.b3bd0b'))}
     </button>}
    </div>
    {status==='in_doubt'&&<div className="mt-3 rounded-lg border border-divider-warm bg-white p-3">
     <p className="text-ui-tiny text-brand-hover">
      {tx('nativeagent.the.interrupted.tool.may.have.changed.468bd8')}
     </p>
     <label htmlFor="sdk-observation" className="mt-3 block text-ui-tiny font-semibold">
      {tx('nativeagent.what.did.you.observe.8f3cfc')}
     </label>
     <textarea id="sdk-observation" rows={2} maxLength={8192}
      value={observation} onChange={e=>setObservation(e.target.value)}
      placeholder={tx('nativeagent.describe.the.files.or.outcomes.you.733883')}
      className="mt-1 w-full rounded-lg border border-divider p-2 text-ui-tiny" />
     <div className="mt-2 flex flex-wrap gap-2">
      <button type="button" disabled={busy||!observation.trim()} onClick={()=>void reconcile(true)}
       className="rounded-lg border border-divider px-3 py-2 text-ui-tiny disabled:opacity-40">
       {tx('nativeagent.effect.already.applied.652e98')}
      </button>
      <button type="button" disabled={busy||!observation.trim()} onClick={()=>void reconcile(false)}
       className="rounded-lg border border-divider px-3 py-2 text-ui-tiny disabled:opacity-40">
       {tx('nativeagent.effect.not.applied.a16d52')}
      </button>
     </div>
    </div>}
   </div>}
  </div>
 </section>
}
