import {useState} from 'react'
import {Check,MessageSquare,Square,Send,Workflow} from 'lucide-react'
import {post} from '../api'
import {useLocale,t,formatDateTime} from '../i18n'
import {translateError} from '../i18n/errors'
import {StatusPill} from './StatusPill'
import {Panel,useRemote} from './UI'
import {ExecutionInsights} from './ExecutionInsights'
import {RunEventTimeline} from './RunEventTimeline'
import {completionEvidence} from '../executionStatus'
import {nativeExecutionIdFromJob,safeJobResult,jobStatusIsNotProof} from '../jobEvidence'
import {redactInlineCredentials} from '../runEventPresentation'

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
   {en?'Native execution proof':'네이티브 실행 검증 기록'}
  </button>
  {open&&<>
   <p className="mt-2 text-ui-tiny text-muted">Execution: {executionId}</p>
   {run.loading&&<p role="status" className="mt-2 text-muted">{en?'Loading evidence…':'검증 기록 불러오는 중…'}</p>}
   {run.error&&<p role="alert" className="mt-2 text-rose-700">{redactInlineCredentials(run.error)}</p>}
   {run.value&&<p role="status" className="mt-2 font-semibold text-ink">
    {proof?.label||(en?'Execution status: ':'실행 상태: ')+(run.value.status||'unknown')}
   </p>}
   <RunEventTimeline key={executionId} executionId={executionId}/>
   <ExecutionInsights key={executionId} executionId={executionId} compact/>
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
 const title=job.input?.goal||job.input?.prompt||(en?'Agent task':'에이전트 작업')
 const active=job.status==='queued'||job.status==='running'
 const isPrompt=job.kind==='prompt'
 const session=job.input?.sessionId
 const result=safeJobResult(job.result)
 const nativeExecutionId=nativeExecutionIdFromJob(job)
 const run=async(action:'cancel'|'steer')=>{
  if(busy)return
  if(action==='steer'&&!steering.trim())return
  if(action==='cancel'&&!window.confirm(en?'Stop this task?':'이 작업을 중단하시겠습니까?'))return
  setBusy(true);setError('');setInfo('')
  try{
   await post('/api/jobs/'+encodeURIComponent(job.id)+'/'+action,
    action==='steer'?{instruction:steering.trim(),mode:'append'}:{})
   if(action==='steer')setSteering('')
   setInfo(action==='steer'?(en?'Instruction submitted.':'추가 지시를 전달했습니다.'):(en?'Stop requested.':'중단을 요청했습니다.'))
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
    {job.error&&<p role="alert" className="mt-2 break-words text-ui-tiny text-rose-700">{redactInlineCredentials(translateError(job.error))}</p>}
    <div className="mt-2 flex flex-wrap items-center gap-2">
     {session&&<a href={'#/chat?session='+encodeURIComponent(session)}
      className="inline-flex items-center gap-1 rounded-lg border border-divider px-2.5 py-1.5 text-ui-tiny font-medium text-ink-muted hover:bg-surface-soft">
      <MessageSquare size={13}/>{en?'Open session':'관련 대화 열기'}
     </a>}
     {active&&isPrompt&&<button type="button" disabled={busy} onClick={()=>void run('cancel')}
      className="inline-flex items-center gap-1 rounded-lg border border-divider px-2.5 py-1.5 text-ui-tiny text-rose-700 hover:bg-rose-50 disabled:opacity-50">
      <Square size={13}/>{en?'Stop task':'작업 중단'}
     </button>}
    </div>
    {active&&isPrompt&&<form className="mt-3 flex flex-wrap gap-2" onSubmit={event=>{event.preventDefault();void run('steer')}}>
     <input type="text" value={steering} maxLength={4000} disabled={busy}
      onChange={event=>setSteering(event.target.value)}
      aria-label={en?'Additional instruction':'작업 추가 지시'}
      placeholder={en?'Add a follow-up instruction…':'진행 중인 작업에 추가 지시…'}
      className="min-w-40 flex-1 rounded-lg border border-divider bg-white px-3 py-2 text-ui-tiny outline-none focus:border-brand-warm"/>
     <button type="submit" disabled={!steering.trim()||busy}
      className="inline-flex items-center gap-1 rounded-lg border border-divider-warm px-3 py-2 text-ui-tiny font-semibold text-brand-deep hover:bg-brand-subtle disabled:opacity-50">
      <Send size={13}/>{en?'Send':'추가 지시'}
     </button>
    </form>}
    {jobStatusIsNotProof(job)&&<p className="mt-2 text-ui-tiny text-muted">
     {en?'Job completed; independent task verification is shown in the native execution record.':
      '작업 접수·실행 종료와 실제 산출물 검증은 구분됩니다. 아래 네이티브 기록을 확인하세요.'}
    </p>}
    {nativeExecutionId&&<NativeJobEvidence key={nativeExecutionId} executionId={nativeExecutionId}/>}
    {result&&<details className="mt-3 rounded-lg border border-divider-soft bg-surface-muted px-3 py-2 text-ui-tiny">
     <summary className="cursor-pointer font-semibold text-ink-muted">{en?'View completed result':'작업 결과 펼치기'}</summary>
     <pre className="mt-2 max-h-64 overflow-auto whitespace-pre-wrap break-words text-ui-tiny leading-5 text-ink-muted">{result}</pre>
    </details>}
    {info&&<p role="status" className="mt-2 flex items-center gap-1 text-ui-tiny text-emerald-700"><Check size={13}/>{info}</p>}
    {error&&<p role="alert" className="mt-2 break-words text-ui-tiny text-rose-700">{error}</p>}
   </div>
  </div>
 </Panel>
}
