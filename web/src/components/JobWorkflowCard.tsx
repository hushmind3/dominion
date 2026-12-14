import {useState} from 'react'
import {Check,MessageSquare,Square,Send,Workflow} from 'lucide-react'
import {post} from '../api'
import {useLocale,t,formatDateTime} from '../i18n'
import {translateError} from '../i18n/errors'
import {StatusPill} from './StatusPill'
import {Panel,useRemote} from './UI'
import {ExecutionRecord} from './ExecutionInsights'
import {completionEvidence} from '../executionStatus'
import {nativeExecutionIdFromJob,safeJobResult,jobStatusIsNotProof} from '../jobEvidence'
import {redactInlineCredentials} from '../runEventPresentation'
import {tx} from '../i18n/uiExtra'

export type WorkflowJob={
 id:string;
 kind?:string;
 status?:string;
 createdAt?:string;
 error?:string;
 result?:unknown;
 promptState?:{result?:unknown}|null;
 input?:{
  prompt?:string;
  goal?:string;
  sessionId?:string;
  externalRuntime?:string;
  dependsOnJobIds?:string[];
 };
}
function NativeJobEvidence({executionId}:{executionId:string}){
 const en=useLocale()==='en'
 const [open,setOpen]=useState(false)
 const run=useRemote<{status:string;taskOutcome?:string|null;verified?:boolean|null;acceptancePassed?:boolean|null}|null>(
  open?'/api/executions/'+encodeURIComponent(executionId):null,null)
 const proof=run.value?completionEvidence(run.value,en?'en':'ko'):null
 return <section className="mt-3 rounded-lg border border-divider-soft bg-surface-muted p-3 text-ui-tiny">
  <button type="button" aria-expanded={open} onClick={()=>setOpen(!open)}
   className="text-left font-semibold text-ink-muted">
   {tx('jobcard.native.execution.proof.d7bcdf')}
  </button>
  {open&&<>
   <p className="mt-2 text-ui-tiny text-muted">Execution: {executionId}</p>
   {run.loading&&<p role="status" className="mt-2 text-muted">{tx('jobcard.loading.evidence.0ab84b')}</p>}
   {run.error&&<p role="alert" className="mt-2 text-status-danger">{redactInlineCredentials(run.error)}</p>}
   {run.value&&<p role="status" className="mt-2 font-semibold text-ink">
    {proof?.label||(tx('jobcard.execution.status.72b4fd'))+(run.value.status||'unknown')}
   </p>}
   <ExecutionRecord key={executionId} executionId={executionId} compact/>
  </>}
 </section>
}

export function JobWorkflowCard({job,onChanged}:{job:WorkflowJob;onChanged:()=>void}){
 const locale=useLocale()
 const en=locale==='en'
 const [steering,setSteering]=useState('')
 const [busy,setBusy]=useState(false)
 const [error,setError]=useState('')
 const [info,setInfo]=useState('')
 const title=job.input?.goal||job.input?.prompt||(tx('jobcard.agent.task.2481c3'))
 const active=job.status==='queued'||job.status==='running'
 const isPrompt=job.kind==='prompt'
 const session=job.input?.sessionId
 const result=safeJobResult(job.result)
 const nativeExecutionId=nativeExecutionIdFromJob(job)
 const run=async(action:'cancel'|'steer')=>{
  if(busy)return
  if(action==='steer'&&!steering.trim())return
  if(action==='cancel'&&!window.confirm(tx('jobcard.stop.this.task.80cf4e')))return
  setBusy(true);setError('');setInfo('')
  try{
   await post('/api/jobs/'+encodeURIComponent(job.id)+'/'+action,
    action==='steer'?{instruction:steering.trim(),mode:'append'}:{})
   if(action==='steer')setSteering('')
   setInfo(action==='steer'?(tx('jobcard.instruction.submitted.cfba5b')):(tx('jobcard.stop.requested.ab356b')))
   onChanged()
  }catch(err){setError(translateError((err as Error).message))}
  finally{setBusy(false)}
 }
 return <Panel className="min-w-0 rounded-xl bg-white p-4">
  <div className="flex min-w-0 items-start gap-3">
   <span className="grid size-9 shrink-0 place-items-center rounded-xl bg-brand-subtle text-brand"><Workflow size={18}/></span>
   <div className="min-w-0 flex-1">
    <div className="flex flex-wrap items-center justify-between gap-2">
     <strong className="text-ui-xs text-ink-soft">{job.kind==='meeting'?t('ops.meeting'):t('ops.agentJob')}</strong>
     <StatusPill status={job.status||'unknown'}/>
    </div>
    <p className="mt-1 whitespace-pre-wrap break-words text-ui-xs leading-5 text-ink-muted">{title}</p>
    {job.createdAt&&<time className="mt-1 block text-ui-micro text-muted">{formatDateTime(job.createdAt)}</time>}
    {job.input?.externalRuntime&&<span className="mt-1 inline-block rounded-md bg-surface-warm px-2 py-0.5 text-ui-micro text-ink-muted">{job.input.externalRuntime}</span>}
    {job.error&&<p role="alert" className="mt-2 break-words text-ui-tiny text-status-danger">{redactInlineCredentials(translateError(job.error))}</p>}
    <div className="mt-2 flex flex-wrap items-center gap-2">
     {session&&<a href={'#/chat?session='+encodeURIComponent(session)}
      className="inline-flex items-center gap-1 rounded-lg border border-divider px-2.5 py-1.5 text-ui-tiny font-medium text-ink-muted hover:bg-surface-soft">
      <MessageSquare size={13}/>{tx('jobcard.open.session.c3ae4a')}
     </a>}
     {active&&isPrompt&&<button type="button" disabled={busy} onClick={()=>void run('cancel')}
      className="inline-flex items-center gap-1 rounded-lg border border-divider px-2.5 py-1.5 text-ui-tiny text-status-danger hover:bg-status-danger-surface disabled:opacity-50">
      <Square size={13}/>{tx('jobcard.stop.task.d9123c')}
     </button>}
    </div>
    {active&&isPrompt&&<form className="mt-3 flex flex-wrap gap-2" onSubmit={event=>{event.preventDefault();void run('steer')}}>
     <input type="text" value={steering} maxLength={4000} disabled={busy}
      onChange={event=>setSteering(event.target.value)}
      aria-label={tx('jobcard.additional.instruction.ee255c')}
      placeholder={tx('jobcard.add.a.follow.up.instruction.532753')}
      className="min-w-40 flex-1 rounded-lg border border-divider bg-white px-3 py-2 text-ui-tiny outline-none focus:border-brand-warm focus:ring-4 focus:ring-brand/10"/>
     <button type="submit" disabled={!steering.trim()||busy}
      className="inline-flex items-center gap-1 rounded-lg border border-divider-warm px-3 py-2 text-ui-tiny font-semibold text-brand-deep hover:bg-brand-subtle disabled:opacity-50">
      <Send size={13}/>{tx('jobcard.send.a7c71e')}
     </button>
    </form>}
    {jobStatusIsNotProof(job)&&<p className="mt-2 text-ui-tiny text-muted">
     {tx('jobcard.job.completed.independent.task.verificat.f13d67')}
    </p>}
    {nativeExecutionId&&<NativeJobEvidence key={nativeExecutionId} executionId={nativeExecutionId}/>}
    {result&&<details className="mt-3 rounded-lg border border-divider-soft bg-surface-muted px-3 py-2 text-ui-tiny">
     <summary className="cursor-pointer font-semibold text-ink-muted">{tx('jobcard.view.completed.result.bec78c')}</summary>
     <pre className="mt-2 max-h-64 overflow-auto whitespace-pre-wrap break-words text-ui-tiny leading-5 text-ink-muted">{result}</pre>
    </details>}
    {info&&<p role="status" className="mt-2 flex items-center gap-1 text-ui-tiny text-status-success"><Check size={13}/>{info}</p>}
    {error&&<p role="alert" className="mt-2 break-words text-ui-tiny text-status-danger">{error}</p>}
   </div>
  </div>
 </Panel>
}
