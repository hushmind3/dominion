import {useEffect,useMemo,useState} from 'react'
import {Check,ChevronDown,ChevronRight,GitBranch,Layers3,MessageSquare,RefreshCw,ShieldCheck} from 'lucide-react'
import {get,post} from '../api'
import {useLocale} from '../i18n'
import {tx} from '../i18n/uiExtra'
import {Panel,useRemote} from './UI'
import {statusLabel} from './StatusPill'
import {classifyTeamReview} from './teamOutcome'
import {dependencyLevels} from '../utils/intelligenceView'

type Job={
 id:string;kind?:string;status?:string;error?:string;result?:Record<string,unknown>|null;
 createdAt?:string;queuedAt?:string;
 delegationPatchSha256?:string;integrationStatus?:string;integratedAt?:string;
 input?:{
  goal?:string;prompt?:string;sessionId?:string;parentSessionId?:string;agentId?:string;
  teamJobId?:string;teamStepId?:string;delegation?:boolean;delegationProfile?:string;externalRuntime?:string|null;
  dependsOnJobIds?:string[];resumeFromJobId?:string|null;remoteWorker?:boolean;
  maxParallel?:number;plan?:Step[];childJobIds?:string[];
 }
}
type Step={id:string;jobId:string;agentId?:string;profile?:string;dependsOn?:string[];remoteWorker?:boolean}
type TeamSteps={teamId:string;jobs:Job[];missing:string[]}
const compact=(value:unknown)=>typeof value==='string'?value:'—'
const humanStatus=(status:string|undefined)=>({queued:tx('teamwf.waiting.33d306'),running:tx('teamwf.working.3b4dfc'),completed:tx('teamwf.finished.355bcc'),failed:tx('teamwf.failed.09fef5'),cancelled:tx('teamwf.stopped.51e911'),needs_review:tx('teamwf.review.needed.8a9370'),interrupted:tx('teamwf.interrupted.50be3a')} as Record<string,string>)[status||'']||(tx('teamwf.checking.820d60'))
const humanRole=(role:string|undefined)=>({general:tx('teamwf.general.9239ee'),inspection:tx('teamwf.research.be601d'),implementation:tx('teamwf.code.changes.b396b1'),verification:tx('teamwf.verification.03128b')} as Record<string,string>)[role||'']||role||''
function workerTask(job:Job|undefined,step:Step){
 const raw=job?.input?.prompt
 const marker='\nTask '+step.id+': '
 const start=raw?.indexOf(marker)??-1
 return start>=0?raw!.slice(start+marker.length).split('\nReturn actual evidence')[0].trim():step.id
}
const stateClass=(state?:string)=>state==='completed'?'border-status-success/30 bg-status-success-surface text-status-success':
 state==='failed'||state==='cancelled'?'border-status-danger/30 bg-status-danger-surface text-status-danger':
 state==='running'?'border-divider-warm bg-brand-subtle text-brand-deep':
 state==='needs_review'?'border-status-warning/40 bg-status-warning-surface text-status-warning-ink':
 'border-divider bg-surface-soft text-muted'
function ExternalContinuation({job,onCreated}:{job:Job;onCreated:()=>void}){
 useLocale()
 const [open,setOpen]=useState(false)
 const [prompt,setPrompt]=useState('')
 const [busy,setBusy]=useState(false)
 const [error,setError]=useState('')
 const [result,setResult]=useState<{jobId?:string;sessionId?:string}|null>(null)
 const runtime=job.input?.externalRuntime
 const finished=job.status==='completed'&&typeof job.result?.externalRunId==='string'
 const parent=job.input?.parentSessionId
 return <div className="mt-2 min-w-0">
  <div className="flex flex-wrap items-center gap-2 text-ui-micro text-muted">
   <span className="rounded-md bg-surface-warm px-2 py-0.5">{runtime}</span>
   <span>{tx('teamwf.external.receipt.218ce8')}: {compact(job.result?.externalRunId)}</span>
   {job.input?.resumeFromJobId&&<span>{tx('teamwf.continued.from.f350e0')}: {job.input.resumeFromJobId}</span>}
   {parent&&<a href={'#/chat?session='+encodeURIComponent(parent)} className="underline">{tx('teamwf.parent.conversation.c56123')}</a>}
  </div>
  {finished&&<button type="button" aria-expanded={open} onClick={()=>setOpen(v=>!v)}
   className="mt-2 inline-flex items-center gap-1 rounded-lg border border-divider px-2.5 py-1.5 text-ui-tiny text-ink-muted hover:bg-surface-soft">
   <RefreshCw size={12}/>{tx('teamwf.continue.verified.inspection.session.1df0bf')} {open?'▴':'▾'}
  </button>}
  {open&&finished&&<form className="mt-2 flex flex-wrap gap-2" onSubmit={event=>{
   event.preventDefault();if(busy||!prompt.trim())return
   setBusy(true);setError('');setResult(null)
   void post<{jobId?:string;sessionId?:string}>('/api/jobs/'+encodeURIComponent(job.id)+'/resume-external',{prompt:prompt.trim()})
    .then(value=>{setResult(value);setPrompt('');onCreated()})
    .catch(e=>setError((e as Error).message))
    .finally(()=>setBusy(false))
  }}>
   <input className="min-w-40 flex-1 rounded-lg border border-divider px-3 py-2 text-ui-tiny"
    value={prompt} onChange={e=>setPrompt(e.target.value)} maxLength={3000}
    aria-label={tx('teamwf.follow.up.inspection.instructions.9245dc')}
    placeholder={tx('teamwf.what.should.the.same.inspector.check.54be1c')}/>
   <button type="submit" disabled={busy||!prompt.trim()} className="rounded-lg border border-divider-warm px-3 py-2 text-ui-tiny font-semibold text-brand-deep disabled:opacity-50">{busy?(tx('teamwf.submitting.25170d')):(tx('teamwf.resume.b3bd0b'))}</button>
  </form>}
  {error&&<p role="alert" className="mt-2 break-words text-ui-tiny text-status-danger">{error}</p>}
  {result&&<p role="status" className="mt-2 flex flex-wrap items-center gap-1 text-ui-tiny text-status-success"><Check size={12}/>{tx('teamwf.child.inspection.queued.463cf7')}: {result.jobId}{result.sessionId&&<a href={'#/chat?session='+encodeURIComponent(result.sessionId)} className="underline">{tx('teamwf.open.session.777092')}</a>}</p>}
 </div>
}
function WorkerStep({step,job,ids,onCreated,index=0,agentNames}:{step:Step;job?:Job;ids:Record<string,string>;onCreated:()=>void;index?:number;agentNames?:Record<string,string>}){
 useLocale()
 const [showResult,setShowResult]=useState(false)
 const done=job?.status==='completed'
 const fileHash=job?.delegationPatchSha256
 const deps=(step.dependsOn||[])
 const receipt=job?.result
 return <div className="relative rounded-xl border border-divider bg-white p-3">
  <div className="flex min-w-0 flex-wrap items-center justify-between gap-2">
   <div className="flex min-w-0 items-center gap-2">
    <span className="grid size-8 shrink-0 place-items-center rounded-full bg-brand-subtle text-ui-xs font-bold text-brand-warm">{index+1}</span>
    <div className="min-w-0">
     <strong className="block break-words text-ui-sm leading-5">{workerTask(job,step)}</strong>
     <small className="text-ui-xs text-muted">{humanRole(step.profile)}</small>
    </div>
   </div>
   <span className={'shrink-0 rounded-md border px-2.5 py-1 text-ui-xs font-semibold '+stateClass(job?.status)}>{humanStatus(job?.status)}</span>
  </div>
  <p className="mt-2 break-words text-ui-sm font-medium text-ink-stone">
   {tx('teamwf.assigned.ai.5f8d31')}: {agentNames?.[step.agentId||'']||step.agentId||job?.input?.agentId||'—'}
   {step.remoteWorker&&<span className="ml-2 rounded bg-surface-warm px-2 py-0.5 text-ui-tiny font-normal">{tx('teamwf.remote.c93f65')}</span>}
  </p>
  <div className="mt-2 flex flex-wrap items-center gap-1.5 text-ui-xs text-muted">
   {deps.length?<>{tx('teamwf.after.79ba5e')}: {deps.map((dep,index)=><span key={dep} className="inline-flex items-center gap-1 rounded bg-surface-soft px-1.5 py-1">
     {index>0?', ':''}{dep}<span className={'size-1.5 rounded-full '+(Object.keys(ids).includes(dep)&&ids[dep]==='completed'?'bg-status-success':'bg-status-warning')}/>
    </span>)}</>:<span>{tx('teamwf.no.prerequisites.f5d5aa')}</span>}
  </div>
  {job?.error&&<p role="alert" className="mt-2 break-words text-ui-tiny text-status-danger">{job.error}</p>}
  {fileHash&&<p className="mt-2 break-all text-ui-micro text-muted">{tx('teamwf.frozen.patch.sha256.bc4015')}: {fileHash}</p>}
  {job?.input?.externalRuntime&&<ExternalContinuation job={job} onCreated={onCreated}/>}
  {job?.result&&<button type="button" aria-expanded={showResult} onClick={()=>setShowResult(v=>!v)}
   className="mt-2 inline-flex min-h-9 items-center gap-1.5 rounded-lg px-2 text-ui-xs font-semibold text-brand-warm hover:bg-brand-subtle focus-visible:outline-2 focus-visible:outline-offset-2">
   <ShieldCheck size={16}/>{tx('teamwf.technical.receipt.d39eb0')} {showResult?'▴':'▾'}
  </button>}
  {job?.input?.sessionId&&<a href={'#/chat?session='+encodeURIComponent(job.input.sessionId)}
   className="ml-2 mt-2 inline-flex min-h-9 items-center gap-1.5 rounded-lg border border-divider px-3 py-1 text-ui-xs font-medium text-ink-muted hover:bg-surface-soft focus-visible:outline-2 focus-visible:outline-offset-2">
   <MessageSquare size={16}/>{tx('teamwf.open.agent.conversation.70daec')}
  </a>}
  {showResult&&job?.result&&<pre aria-label={tx('teamwf.raw.native.job.receipt.7a2980')} className="mt-2 max-h-60 overflow-auto whitespace-pre-wrap break-all rounded-lg bg-surface-soft p-3 text-ui-xs leading-5">{JSON.stringify(job.result,null,2)}</pre>}
  {job&&<details className="mt-2 text-ui-tiny text-muted"><summary className="cursor-pointer py-1 focus-visible:outline-2">{tx('teamwf.technical.job.id.67a187')}</summary><code className="break-all text-ui-tiny">{job.id}</code></details>}
  {done&&<span className="sr-only">{tx('teamwf.completed.1798b3')}</span>}
 </div>
}
function TeamCard({team,summary,onCreated,initiallyOpen=false,agentNames}:{team:Job;summary:Map<string,Job>;onCreated:()=>void;initiallyOpen?:boolean;agentNames?:Record<string,string>}){
 useLocale()
 const [open,setOpen]=useState(initiallyOpen)
 const [showAllReports,setShowAllReports]=useState(false)
 const details=useRemote<TeamSteps>(open?'/api/jobs/'+encodeURIComponent(team.id)+'/team-steps':null,
  {teamId:team.id,jobs:[],missing:[]})
 const plan=team.input?.plan||[]
 const graph=dependencyLevels(plan)
 const fresh=open&&!details.loading&&!details.error&&details.value.teamId===team.id
 const records=fresh?new Map(details.value.jobs.map(j=>[j.id,j])):summary
 const statuses=Object.fromEntries(plan.map(step=>[step.id,records.get(step.jobId)?.status||'unknown']))
 const complete=plan.filter(step=>records.get(step.jobId)?.status==='completed').length
 const unknown=plan.filter(step=>!records.has(step.jobId)).length
 const review=classifyTeamReview(team)
 const reports=Array.isArray(team.result?.nodes)?team.result.nodes.filter(
  (node):node is Record<string,unknown>=>Boolean(node)&&typeof node==='object'&&!Array.isArray(node)
 ).filter(node=>typeof node.answer==='string'&&node.answer.length>0):[]
 useEffect(()=>{
  if(!open||!['queued','running'].includes(team.status||''))return
  const timer=setInterval(()=>{if(!document.hidden)void details.reload()},5000)
  return()=>clearInterval(timer)
 },[open,team.status,details.reload])
 return <div className="rounded-xl border border-divider bg-surface-muted p-4">
  <button type="button" aria-expanded={open} onClick={()=>setOpen(v=>!v)} className="flex w-full min-w-0 justify-between gap-2 text-left">
   <span className="min-w-0"><strong className="block break-words text-ui-base leading-6">{team.input?.goal||team.id}</strong>
    <span className="mt-1 block text-ui-xs text-muted">{tx('teamwf.steps.finished.16afe9')} {complete}/{plan.length}
     {unknown>0&&<> · {tx('teamwf.checking.97876b')} {unknown}</>}</span></span>
   <span className={'shrink-0 self-start rounded-lg border px-3 py-1.5 text-ui-xs font-semibold '+stateClass(team.status)}>{humanStatus(team.status)}</span>
  </button>
  <progress className="mt-3 block h-2 w-full accent-brand-warm" value={complete} max={Math.max(1,plan.length)}
   aria-label={tx('teamwf.team.steps.completed.b77756')}/>
  {reports.length>0&&<section className="mt-4 rounded-xl border border-divider-warm bg-white p-4" aria-label={tx('teamwf.verified.worker.answers.c0a4d5')}>
   <div className="flex flex-wrap items-center justify-between gap-2">
    <h4 className="text-ui-base font-bold text-ink-soft">{tx('teamwf.what.the.agents.found.019898')}</h4>
    <span className="text-ui-xs text-muted">{reports.length}{tx('teamwf.reports.81844a')}</span>
   </div>
   <p className="mt-1 text-ui-xs !leading-5 text-muted">{tx('teamwf.these.are.saved.worker.answers.the.0b925b')}</p>
   <div className="mt-3 space-y-3">
    {(showAllReports?reports:reports.slice(0,2)).map((report,index)=><article key={String(report.jobId||index)} className="rounded-lg border border-divider-quiet bg-surface-muted p-3">
     <strong className="block text-ui-xs text-muted-strong">{agentNames?.[String(report.agentId||'')]||String(report.agentId|| (tx('teamwf.agent.5ce2e6')))}
      {report.stepId?' · '+String(report.stepId):''}</strong>
     <p className="mt-2 whitespace-pre-wrap break-words text-ui-sm !leading-6 text-ink-stone">{String(report.answer)}</p>
    </article>)}
   </div>
   {reports.length>2&&<button type="button" onClick={()=>setShowAllReports(v=>!v)}
    className="mt-3 inline-flex min-h-9 items-center rounded-lg px-3 text-ui-xs font-semibold text-brand-warm hover:bg-brand-subtle focus-visible:outline-2 focus-visible:outline-offset-2">
    {showAllReports?(tx('teamwf.show.fewer.d94dfb')):tx('teamwf.show.all.v0.reports.df8119', {v0: reports.length})}
   </button>}
  </section>}
  {review.kind==='integrated'&&<p role="status" className="mt-2 flex items-center gap-1 text-ui-tiny text-status-success">
   <Check size={12}/>{tx('teamwf.team.patches.integrated.3b0f06')}
  </p>}
  {review.kind==='pending'&&<p role="status" className="mt-2 text-ui-tiny text-status-warning-ink">
   {tx('teamwf.integration.still.requires.owner.review.for.2c053c')} {review.count}{tx('teamwf.patch.jobs.ed6578')}
   {team.input?.sessionId&&<a href={'#/chat?session='+encodeURIComponent(team.input.sessionId)}
    className="ml-2 underline">{tx('teamwf.open.owner.conversation.373e55')}</a>}
  </p>}
  {review.kind==='gaps'&&<p role="alert" className="mt-2 text-ui-tiny text-status-danger">
   {tx('teamwf.worker.verification.gaps.block.integration.52c4c2')}: {review.count}
  </p>}
  {review.kind==='review'&&<p role="status" className="mt-2 text-ui-tiny text-status-warning-ink">
   {tx('teamwf.team.needs.owner.review.bb7298')}
   {typeof team.result?.reason==='string'&&<>: {team.result.reason}</>}
  </p>}
  {open&&<div className="mt-3 space-y-2">
   {details.loading&&<p role="status" className="text-ui-tiny text-muted">{tx('teamwf.loading.durable.worker.records.1a782d')}</p>}
   {details.error&&<p role="alert" className="text-ui-tiny text-status-danger">{tx('teamwf.detailed.worker.status.could.not.be.143e12')}: {details.error}
    <button type="button" onClick={()=>void details.reload()} className="ml-2 underline">{tx('teamwf.retry.9f5cd8')}</button></p>}
   {fresh&&details.value.missing.length>0&&<p role="alert" className="text-ui-tiny text-status-danger">{tx('teamwf.missing.or.mismatched.worker.records.bbd8fb')}: {details.value.missing.length}</p>}
   {plan.length>0&&<section className="rounded-lg border border-divider bg-white p-3 text-xs">
    <strong>{tx('teamwf.dependency.map.306199')}</strong>
    <div className="mt-2 space-y-2">{graph.levels.map((level,i)=><div key={i}>
     {i>0&&<div className="mb-1 text-center text-muted">↓</div>}
     <div className="flex flex-wrap gap-2">{level.map(step=><div key={step.id} className={'min-w-28 flex-1 rounded-lg border p-2 '+stateClass(statuses[step.id])}>
      <strong className="block break-all">{step.id} · {humanRole(step.profile)}</strong><span>{humanStatus(statuses[step.id])}</span><p className="break-all text-ui-micro">{(step.dependsOn||[]).join(', ')||'—'}</p></div>)}</div></div>)}</div>
    {graph.unresolved.length>0&&<p role="alert" className="mt-2 text-status-warning-ink">{tx('teamwf.unresolved.dependency.records.1559bf')}: {graph.unresolved.map(s=>s.id).join(', ')}</p>}
   </section>}
   {plan.map((step,index)=><WorkerStep key={step.id} index={index} agentNames={agentNames} step={step} job={records.get(step.jobId)} ids={statuses} onCreated={onCreated}/>)}
   <p className="mt-2 text-ui-micro text-muted">{tx('teamwf.states.come.from.persisted.worker.jobs.488071')}</p>
   {team.error&&<p role="alert" className="text-ui-tiny text-status-danger">{team.error}</p>}
   <span className="block break-all font-mono text-ui-micro text-muted">{team.id}</span>
  </div>}
 </div>
}
/** Reads existing team job plan and the child job journal. No new planner,
 * no second DAG state and no mutation of the engine's dependency graph. */
export function TeamWorkflowPanel({jobs,filterSessionId,agentNames}:{jobs?:Job[];filterSessionId?:string;agentNames?:Record<string,string>}){
 useLocale()
 const [expanded,setExpanded]=useState(Boolean(filterSessionId))
 // Room panels own the job subscription when no parent supplies one.
 // Native job record events refresh worker status without a manual reload.
 const endpoint=jobs===undefined?(filterSessionId
  ?'/api/jobs?sessionId='+encodeURIComponent(filterSessionId)+'&limit=128'
  :'/api/jobs'):null
 const remote=useRemote<Job[]>(endpoint,[])
 const rows=jobs??remote.value
 const parentTeams=useMemo(()=>rows.filter(j=>j.kind==='team'&&Array.isArray(j.input?.plan)
  &&(!filterSessionId||j.input?.sessionId===filterSessionId)).sort((a,b)=>(b.queuedAt||'').localeCompare(a.queuedAt||'')).slice(0,8),[rows,filterSessionId])
 const standaloneExternal=useMemo(()=>rows.filter(j=>Boolean(j.input?.externalRuntime)&&!j.input?.teamJobId
  &&(!filterSessionId||j.input?.parentSessionId===filterSessionId)).slice(0,10),[rows,filterSessionId])
 const dependentJobs=useMemo(()=>rows.filter(j=>j.input?.delegation===true&&!j.input?.teamJobId
  &&(j.input?.dependsOnJobIds?.length||0)>0
  &&(!filterSessionId||j.input?.parentSessionId===filterSessionId)).slice(0,18),[rows,filterSessionId])
 const independentStates=useMemo(()=>Object.fromEntries(rows.map(j=>[j.id,j.status||'queued'])),[rows])
 const jobMap=useMemo(()=>new Map(rows.map(j=>[j.id,j])),[rows])
 const refresh=()=>{if(jobs===undefined)void remote.reload()}
 const hasActiveTeam=parentTeams.length===0||parentTeams.some(team=>['queued','running'].includes(team.status||''))
 useEffect(()=>{
  if(!filterSessionId||jobs!==undefined||!hasActiveTeam)return
  const timer=setInterval(()=>{if(!document.hidden)void remote.reload()},5000)
  return()=>clearInterval(timer)
 },[filterSessionId,jobs,hasActiveTeam,remote.reload])
 if(!parentTeams.length&&!standaloneExternal.length&&!dependentJobs.length&&!remote.loading){
  return filterSessionId?<div className="mt-4 rounded-xl border border-dashed border-divider-warm bg-surface-soft p-5 text-center">
   <p className="text-ui-sm font-semibold text-ink-muted">{tx('teamwf.no.collaboration.runs.yet.53204a')}</p>
   <p className="mt-1 text-ui-xs text-muted">{tx('teamwf.start.a.task.above.its.agent.1beb55')}</p>
  </div>:null
 }
 return <Panel className="mt-4 min-w-0 overflow-hidden">
  <button type="button" aria-expanded={expanded} onClick={()=>setExpanded(x=>!x)}
   className="flex w-full flex-wrap items-center justify-between gap-2 p-4 text-left hover:bg-surface-soft">
   <span className="flex items-center gap-2"><GitBranch size={17} className="text-brand-warm"/><span><strong className="block text-ui-sm">{filterSessionId?(tx('teamwf.collaboration.history.882677')):(tx('teamwf.team.dependency.graph.external.agents.325b4c'))}</strong>
     <small className="text-ui-tiny text-muted">{filterSessionId?(tx('teamwf.progress.responsible.agents.and.verified.results.9b05a9')):(tx('teamwf.recorded.native.steps.dependencies.actual.worker.34f08e'))}</small></span></span>
   {expanded?<ChevronDown size={15}/>:<ChevronRight size={15}/>}
  </button>
  {expanded&&<div className="space-y-3 border-t border-divider p-4">
   {jobs===undefined&&<button type="button" onClick={refresh} className="text-ui-tiny text-muted underline">{tx('teamwf.refresh.native.jobs.ecae54')}</button>}
   {parentTeams.map((team,index)=><TeamCard key={team.id} team={team} summary={jobMap} onCreated={refresh} agentNames={agentNames} initiallyOpen={Boolean(filterSessionId)&&index===0}/>)}
   {dependentJobs.length>0&&<section className="rounded-xl border border-divider bg-surface-muted p-3">
    <h3 className="mb-2 flex items-center gap-2 !text-ui-xs font-bold"><GitBranch size={14}/>{tx('teamwf.dependent.delegated.jobs.639406')}</h3>
    <p className="mb-2 text-ui-micro text-muted">{tx('teamwf.the.arrows.below.represent.durable.sibling.9fed00')}</p>
    <div className="space-y-2">{dependentJobs.map(job=><WorkerStep key={job.id} job={job} ids={independentStates} onCreated={refresh}
      step={{id:job.input?.teamStepId||job.id.slice(0,8),jobId:job.id,agentId:job.input?.agentId,
       profile:job.input?.delegationProfile,dependsOn:job.input?.dependsOnJobIds}}/>)}</div>
   </section>}
   {standaloneExternal.length>0&&<section className="rounded-xl border border-divider bg-surface-muted p-3">
    <h3 className="mb-2 flex items-center gap-2 !text-ui-xs font-bold"><Layers3 size={14}/>{tx('teamwf.standalone.external.inspections.145447')}</h3>
    <div className="space-y-2">{standaloneExternal.map(job=><div key={job.id} className="rounded-lg border border-divider-soft bg-white p-3">
     <div className="flex flex-wrap justify-between gap-2 text-ui-tiny"><strong className="min-w-0 break-words">{job.input?.prompt||job.id}</strong>
      <span className={'shrink-0 rounded border px-2 py-0.5 '+stateClass(job.status)}>{statusLabel(job.status)}</span></div>
     <ExternalContinuation job={job} onCreated={refresh}/>
     {job.error&&<p className="mt-1 text-ui-tiny text-status-danger">{job.error}</p>}
    </div>)}</div>
   </section>}
  </div>}
 </Panel>
}
