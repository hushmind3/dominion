import {useCallback,useEffect,useRef,useState} from 'react'
import {Check,ChevronDown,Hand,LoaderCircle,Square,TriangleAlert} from 'lucide-react'
import {get,post,resolveApproval,type Approval} from '../api'
import {useLocale} from '../i18n'
import {tx} from '../i18n/uiExtra'
import {translateError} from '../i18n/errors'
import {redactInlineCredentials} from '../runEventPresentation'
import {Button} from './Primitives'

type TrayJob={
 id:string
 status?:string
 createdAt?:string
 updatedAt?:string
 sessionId?:string
 stepIndex?:number
 stepTotal?:number
 error?:string
 input?:{goal?:string;prompt?:string;sessionId?:string}
 result?:{summary?:string;answer?:string;synthesis?:string;report?:string}
}
// Handback, not a silent done: a completed row carries one plain
// line of what came out, redacted like the failure reason.
const resultGist=(job:TrayJob)=>{
 if(job.status!=='completed')return ''
 const raw=job.result?.summary||job.result?.answer
  ||job.result?.synthesis||job.result?.report||''
 return redactInlineCredentials(raw.split('\n')[0].trim())
}
const ACTIVE=new Set(['queued','running','planning','reviewing','repairing'])
// Halted for a person, not finished: evidence review, resume,
// uncertain outcome, approval. Needs-you outranks quiet and fresh
// work, and is never just "recorded" in the glance.
const NEEDS_YOU=new Set(['needs_review','interrupted','in_doubt','awaiting_approval'])
const ageMin=(at?:string)=>{
 const ms=at?Date.now()-Date.parse(at):NaN
 return Number.isFinite(ms)?Math.floor(ms/60000):NaN
}
// A run with no job-record news for ten minutes is the one most
// likely to need a look, so it outranks fresh active work in the
// glance — running is a state, not proof of progress. It is never
// labelled stalled: quiet is all the record proves.
const quiet=(job:TrayJob)=>ACTIVE.has(job.status||'')&&ageMin(job.updatedAt)>=10
// Needs-you first: failures, then quiet runs, then running work,
// done comes last.
// A failed row also says why in one plain line — redacted and
// translated, never the raw error — so the user need not open
// operations just to learn what broke. No blind retry is offered:
// repeating a step with side effects can do it twice.
const rank=(job:TrayJob)=>job.status==='failed'?0:NEEDS_YOU.has(job.status||'')?1:quiet(job)?2:ACTIVE.has(job.status||'')?3:4
const stamp=(job:TrayJob)=>job.updatedAt||job.createdAt||''
type TrayApproval=Approval&{requestedAt?:string}
// Waiting time is the cost of ignoring the tray; say it in plain words.
const waited=(at?:string)=>{
 const ms=at?Date.now()-Date.parse(at):NaN
 if(!Number.isFinite(ms)||ms<60000)return ''
 const min=Math.floor(ms/60000)
 if(min<60)return tx('bgtray.waiting.v0.m.86d092', {v0: min})
 const hr=Math.floor(min/60)
 return tx('bgtray.waiting.v0.h.e43992', {v0: hr})
}
// A long-quiet run does not feel autonomous: active rows say how long
// they have been going, and ten minutes without a job-record update
// is said plainly — never a fake stall verdict.
const runningSpan=(job:TrayJob)=>{
 if(!ACTIVE.has(job.status||''))return ''
 const parts:string[]=[]
 // Step progress only when the plan size is recorded — state,
 // progress and needs-you at a glance, never a fake percentage.
 const total=job.stepTotal||0
 if(total>0){
  const done=Math.min(job.stepIndex||0,total)
  parts.push(tx('bgtray.v0.of.v1.steps.done.f37239', {v0: done, v1: total}))
 }
 const elapsed=ageMin(job.createdAt)
 if(elapsed>=1)parts.push(elapsed<60
  ?(tx('bgtray.v0.m.in.ac321e', {v0: elapsed}))
  :(tx('bgtray.v0.h.in.0e1a03', {v0: Math.floor(elapsed/60)})))
 if(job.status==='queued'){if(elapsed>=1)parts.push(tx('bgtray.waiting.to.start.831d63'))}
 else if(ageMin(job.updatedAt)>=10)parts.push(tx('bgtray.no.news.for.a.while.a480e6'))
 return parts.length?' · '+parts.join(' · '):''
}
// Halted-for-a-person rows say their own wait, like approval rows:
// the head names only the oldest, so each row must carry its cost.
const haltedSpan=(job:TrayJob)=>{
 if(!NEEDS_YOU.has(job.status||''))return ''
 const wait=waited(job.updatedAt||job.createdAt)
 return wait?' · '+wait:''
}
// A finished run shows its fixed duration, not a clock still
// counting: start and end stamps only, under a minute stays silent.
const finishedSpan=(job:TrayJob)=>{
 if(!['completed','failed','cancelled'].includes(job.status||''))return ''
 const start=Date.parse(job.createdAt||''),end=Date.parse(job.updatedAt||'')
 const min=Math.floor((end-start)/60000)
 const took=!Number.isFinite(min)||min<1?''
  :' · '+(min<60?(tx('bgtray.took.v0.m.455f5e', {v0: min}))
   :(tx('bgtray.took.v0.h.b41682', {v0: Math.floor(min/60)})))
 // A failed row also says how long ago it stopped: an hour-old
 // failure nobody looked at costs more than a fresh one.
 if(job.status!=='failed')return took
 const ago=ageMin(job.updatedAt||job.createdAt)
 if(!(ago>=1))return took
 return took+' · '+(ago<60?(tx('bgtray.v0.m.ago.d9297c', {v0: ago}))
  :(tx('bgtray.v0.h.ago.b684e3', {v0: Math.floor(ago/60)})))
}

/**
 * Quiet background tray: chat stays usable while work runs elsewhere.
 * Nothing renders when idle; one line while active; expanding shows
 * active work first, then failures, then recent completions. Detail and
 * steering stay in operations — this surface only answers "what is
 * happening right now" at a glance.
 */
export function BackgroundTray({running,pending,needsYou,needsYouOldest,recentDone,recentFailed,queued,collapsed,onOpenSession,onOpenOperations}:{
 running:number;pending:number;needsYou:number;needsYouOldest:number;recentDone:number;recentFailed:number;queued:number;collapsed:boolean
 onOpenSession:(id:string)=>void;onOpenOperations:()=>void
}){
 useLocale()
 const [open,setOpen]=useState(false)
 const [jobs,setJobs]=useState<TrayJob[]>([])
 const [approvals,setApprovals]=useState<TrayApproval[]>([])
 const [busyId,setBusyId]=useState('')
 const [error,setError]=useState('')
 const [steerId,setSteerId]=useState('')
 const [steerText,setSteerText]=useState('')
 const [steeredId,setSteeredId]=useState('')
 // Completion must not vanish the instant work ends: a quiet done line
 // lingers briefly so the user sees the outcome without asking, then
 // the tray returns to rendering nothing. Failure is different: it
 // needs the user, so it stays until they look, and never wears the
 // done label. No setting, no numbers to type.
 const [outcome,setOutcome]=useState<'done'|'failed'|'stopped'|null>(null)
 const wasRunning=useRef(running)
 const load=useCallback(async():Promise<TrayJob[]>=>{
  try{
   const rows=await get<TrayJob[]>('/api/jobs?overview=1&limit=32')
   const list=Array.isArray(rows)?rows:[]
   setJobs(list)
   return list
  }catch{/* status line already covers liveness; keep last rows */ return []}
 },[])
 const loadApprovals=useCallback(async()=>{
  try{
   const rows=await get<TrayApproval[]>('/api/approvals')
   setApprovals(Array.isArray(rows)?rows.filter(row=>row.status==='pending'):[]
   )
  }catch{/* count line already says approvals wait; keep last rows */}
 },[])
 useEffect(()=>{if(open){void load();if(pending>0)void loadApprovals()}},[open,running,pending,load,loadApprovals])
 // Needs-you is decided where it is seen: routine approvals resolve
 // inline from the tray row; individual-only ones (deletion, sending,
 // payment) open the full effect card instead. Server is authoritative,
 // no optimistic removal.
 const decide=async(id:string,allow:boolean)=>{
  if(busyId)return
  setBusyId(id);setError('')
  try{await resolveApproval(id,allow)}
  catch(err){setError((err as Error).message)}
  finally{await loadApprovals();setBusyId('')}
 }
 // Parallel work must not mean parallel clicking: routine approvals
 // (batchable, never individual-only) can be allowed as one group.
 // Sequential and server-authoritative — the first failure stops the
 // group and the rest stay pending, nothing is optimistically removed.
 // Longest-waiting first: the visible three must be the approvals
 // that have waited longest, not whichever the server listed first.
 // A missing timestamp never jumps the queue.
 const sortedApprovals=[...approvals].sort((a,b)=>
  (a.requestedAt||'9999').localeCompare(b.requestedAt||'9999'))
 const routineApprovals=sortedApprovals.filter(item=>item.card?.batchable&&!item.card?.individualOnly)
 const decideRoutineGroup=async()=>{
  if(busyId||routineApprovals.length<2)return
  if(!window.confirm(tx('bgtray.allow.v0.routine.approvals.at.once.6f6cf2', {v0: routineApprovals.length})))return
  setBusyId('routine-group');setError('')
  try{
   for(const item of routineApprovals)await resolveApproval(item.id,true)
  }catch(err){setError((err as Error).message)}
  finally{await loadApprovals();setBusyId('')}
 }
 // Stopping is offered where the work is seen: a quiet long run can be
 // halted from its tray row without hunting through operations. Every
 // active status (queued, running, planning, reviewing, repairing) is
 // stoppable — the server follows the same rule; confirm first, server
 // is authoritative, no optimistic removal, and a stopped job is never
 // reported as a failure.
 const stop=async(job:TrayJob)=>{
  if(busyId)return
  if(!window.confirm(tx('jobcard.stop.this.task.80cf4e')))return
  setBusyId(job.id);setError('')
  try{await post('/api/jobs/'+encodeURIComponent(job.id)+'/cancel',{})}
  catch(err){setError((err as Error).message)}
  finally{await load();setBusyId('')}
 }
 // Steering where the work is seen: a running job can be redirected
 // from its tray row without stopping it or discarding its context.
 // The note is queued for the next step boundary, so the ack says
 // exactly that — never that the current step already changed.
 const steer=async(job:TrayJob)=>{
  const instruction=steerText.trim()
  if(busyId||!instruction)return
  setBusyId(job.id);setError('')
  try{
   await post('/api/jobs/'+encodeURIComponent(job.id)+'/steer',
    {instruction,mode:'append'})
   setSteerId('');setSteerText('');setSteeredId(job.id)
  }catch(err){setError((err as Error).message)}
  finally{setBusyId('')}
 }
 useEffect(()=>{
  if(wasRunning.current>0&&running===0&&pending===0){
   // A parallel sibling may have failed while another finished last;
   // any failure stamped in the last two minutes wins the label.
   void load().then(rows=>{
    const recent=Date.now()-120000
    const fresh=(status:string)=>rows.some(job=>job.status===status
     &&Date.parse(stamp(job)||'')>=recent)
    // A job the user just stopped is neither done nor failed.
    setOutcome(fresh('failed')||[...NEEDS_YOU].some(fresh)?'failed':fresh('cancelled')?'stopped':'done')
   })
  }
  if(running>0||pending>0)setOutcome(null)
  wasRunning.current=running
 },[running,pending,load])
 useEffect(()=>{
  if(outcome!=='done'&&outcome!=='stopped')return
  const timer=window.setTimeout(()=>setOutcome(null),60000)
  return()=>window.clearTimeout(timer)
 },[outcome])
 useEffect(()=>{
  if(!open||running===0)return
  const timer=window.setInterval(()=>{void load();void loadApprovals()},5000)
  return()=>window.clearInterval(timer)
 },[open,running,load,loadApprovals])
 // Halted-for-a-person work persists until resolved, not for two
 // minutes: needsYou comes from the server count, so an old review
 // or uncertain outcome never vanishes from the glance while the
 // spoken status still names it.
 // A completion from the last hour stays in the glance even if
 // the user was away or reloaded when it ended (server count);
 // the sixty-second done line alone would lose the handback.
 // Failure follows the same one-hour rule: it is news the user
 // must handle, so away-or-reloaded must not erase it either.
 if(running===0&&pending===0&&needsYou===0&&recentDone===0&&recentFailed===0&&!outcome)return null
 const label=[
  pending>0?(tx('bgtray.needs.approval.v0.a42ed1', {v0: pending})):'',
  // Oldest wait, not just the count: an hour-old halt is a blocked
  // queue; a fresh one stays quiet about age (ten-minute rule).
  needsYou>0?(tx('bgtray.needs.a.look.v0.ad55b7', {v0: needsYou}))
   +(needsYouOldest>=10?(needsYouOldest<60?tx('bgtray.oldest.v0.m.3052af', {v0: needsYouOldest}):tx('bgtray.oldest.v0.h.f796c4', {v0: Math.floor(needsYouOldest/60)})):''):'',
  running-queued>0?(tx('bgtray.working.v0.3e6f5b', {v0: running-queued})):'',
  // Accepted but not started is not working: a queue that never
  // starts must not wear the working label or the spinner.
  queued>0?(tx('bgtray.waiting.to.start.v0.2f620f', {v0: queued})):'',
  recentFailed>0?(tx('bgtray.v0.failed.needs.a.look.0ddf93', {v0: recentFailed})):'',
  recentDone>0?(tx('bgtray.v0.done.results.ready.857551', {v0: recentDone})):'',
  outcome==='done'&&running===0&&pending===0&&recentDone===0?(tx('bgtray.done.e9b450')):'',
  outcome==='stopped'&&running===0&&pending===0?(tx('bgtray.stopped.51e911')):'',
  outcome==='failed'&&running===0&&pending===0&&recentFailed===0?(tx('bgtray.needs.a.look.ddb0e5')):'',
 ].filter(Boolean).join(' · ')
 // Failed, halted and quiet rows are an attention queue, like
 // approvals: longest-waiting / longest-silent first, so the oldest
 // halt or the run with the stalest news is visible, not buried
 // past the five rows behind fresh ones. A missing timestamp sorts
 // last but is never dropped. Fresh active and done stay newest.
 const sortedJobs=[...jobs]
  .sort((a,b)=>rank(a)-rank(b)||(rank(a)<=2
   ?(stamp(a)||'9999').localeCompare(stamp(b)||'9999')
   :stamp(b).localeCompare(stamp(a))))
 const rows=sortedJobs.slice(0,5)
 // Parallel work past the visible five is counted, not hidden: the
 // label already says how many run, and the overflow line says how
 // many rows this glance is not showing.
 const hiddenJobs=sortedJobs.length-rows.length
 const statusWord=(status?:string)=>({
  queued:tx('teamwf.waiting.33d306'),running:tx('teamwf.working.3b4dfc'),
  planning:tx('bgtray.planning.000502'),reviewing:tx('teamwf.checking.97876b'),
  repairing:tx('bgtray.fixing.61853e'),completed:tx('bgtray.done.e9b450x'),
  failed:tx('teamwf.failed.09fef5'),cancelled:tx('teamwf.stopped.51e911'),
  needs_review:tx('bgtray.needs.a.look.ddb0e5x'),interrupted:tx('bgtray.resume.needed.b95e00'),
  in_doubt:tx('bgtray.check.the.result.b28a1c'),awaiting_approval:tx('bgtray.needs.approval.a3b425'),
 } as Record<string,string>)[status||'']||(tx('bgtray.recorded.d5383e'))
 return <div className={'px-2.5 pb-1 '+(collapsed?'md:px-2':'')}>
  <Button variant="bare" type="button" aria-expanded={open}
   aria-label={collapsed?label:undefined} title={collapsed?label:undefined}
   onClick={()=>{
    // Closing after looking is the acknowledgement for a failure;
    // until then the line stays, unlike the self-clearing done line.
    if(open&&outcome==='failed')setOutcome(null)
    setOpen(!open)
   }}
   className={'flex h-9 w-full items-center gap-2 rounded-xl px-3 text-left text-ui-sm text-muted-strong transition-colors hover:bg-surface-hover hover:text-ink '+(collapsed?'md:justify-center md:gap-0 md:px-0':'')}>
   {(outcome==='failed'||needsYou>0||recentFailed>0)&&running===0&&pending===0
    ?<TriangleAlert size={15} className="shrink-0"/>
    :outcome==='done'&&running===0
    ?<Check size={15} className="shrink-0"/>
    :outcome==='stopped'&&running===0
    ?<Square size={15} className="shrink-0"/>
    :pending>0
    ?<Hand size={15} className="shrink-0"/>
    :<LoaderCircle size={15} className={'shrink-0 '+(running-queued>0?'animate-spin':'')}/>}
   <span className={'min-w-0 flex-1 truncate '+(collapsed?'md:hidden':'')}>{label}</span>
   <ChevronDown size={14} className={'shrink-0 transition-transform '+(open?'rotate-180 ':'')+(collapsed?'md:hidden':'')}/>
  </Button>
  {open&&<div className={'mx-1 mb-1 divide-y divide-divider-soft border-t border-divider-soft '+(collapsed?'md:hidden':'')}>
   {error&&<p role="alert" className="py-2 text-ui-xs text-status-danger">{error}</p>}
   {routineApprovals.length>=2&&<div className="py-2">
    <Button variant="primary" size="sm" type="button" disabled={!!busyId}
     onClick={()=>void decideRoutineGroup()}>
     {tx('bgtray.allow.v0.routine.approvals.496b7c', {v0: routineApprovals.length})}
    </Button>
   </div>}
   {sortedApprovals.slice(0,3).map(item=>{
    const routine=!!item.card?.batchable&&!item.card?.individualOnly
    const wait=waited(item.requestedAt)
    return <div key={item.id} className="py-2">
     <span className="block truncate text-ui-xs text-ink-muted">
      {item.card?.effect||(tx('bgtray.please.confirm.3a799c'))}
     </span>
     <span className="mt-0.5 block text-ui-micro text-muted">
      {(tx('bgtray.needs.approval.a3b425'))+(wait?' · '+wait:'')}
     </span>
     {routine
      ?<span className="mt-1.5 flex gap-1.5">
        <Button variant="secondary" size="sm" type="button" disabled={!!busyId}
         onClick={()=>void decide(item.id,false)}>{tx('bgtray.deny.53577b')}</Button>
        <Button variant="primary" size="sm" type="button" disabled={!!busyId}
         onClick={()=>void decide(item.id,true)}>{tx('plugconf.allow.e085ee')}</Button>
       </span>
      :<button type="button" onClick={onOpenOperations}
        className="mt-1 block text-ui-xs font-semibold text-muted-strong hover:text-ink">
        {tx('bgtray.look.closely.then.decide.3ce8bf')}
       </button>}
    </div>
   })}
   {approvals.length>3&&<button type="button" onClick={onOpenOperations}
    className="block w-full py-2 text-left text-ui-xs text-muted hover:text-ink">
    {tx('bgtray.v0.more.approvals.bfadc6', {v0: approvals.length-3})}
   </button>}
   {rows.map(job=>{
    const session=job.sessionId||job.input?.sessionId
    const title=job.input?.goal||job.input?.prompt||(tx('jobcard.agent.task.2481c3'))
    const stoppable=ACTIVE.has(job.status||'')
    const steerable=ACTIVE.has(job.status||'')
    return <div key={job.id} className="py-2"><div className="flex items-start gap-2">
     <button type="button"
      onClick={()=>session?onOpenSession(session):onOpenOperations()}
      className="min-w-0 flex-1 text-left">
      <span className="block truncate text-ui-xs text-ink-muted">{title}</span>
      <span className="mt-0.5 block text-ui-micro text-muted">{statusWord(job.status)+haltedSpan(job)+runningSpan(job)+finishedSpan(job)}</span>
      {job.status==='failed'&&job.error&&<span className="mt-0.5 block truncate text-ui-micro text-status-danger">
       {redactInlineCredentials(translateError(job.error))}
      </span>}
      {resultGist(job)&&<span className="mt-0.5 block truncate text-ui-micro text-muted">
       {resultGist(job)}
      </span>}
     </button>
     {steerable&&<Button variant="secondary" size="sm" type="button"
       disabled={!!busyId}
       onClick={()=>{setSteerId(steerId===job.id?'':job.id);setSteerText('');setSteeredId('')}}>
       {tx('bgtray.redirect.58cfcd')}</Button>}
     {stoppable&&<Button variant="secondary" size="sm" type="button"
       disabled={!!busyId} onClick={()=>void stop(job)}>
       {tx('bgtray.stop.9e2534')}</Button>}
    </div>
    {steeredId===job.id&&<p className="mt-1 text-ui-micro text-muted">
     {tx('bgtray.sent.applies.from.the.next.step.821185')}</p>}
    {steerId===job.id&&<div className="mt-1.5 flex gap-1.5">
     <input type="text" value={steerText} maxLength={4000} autoFocus
      disabled={!!busyId} aria-label={tx('bgtray.new.direction.d9e012')}
      placeholder={tx('bgtray.e.g.focus.on.cost.only.6c8cae')}
      onChange={event=>setSteerText(event.target.value)}
      onKeyDown={event=>{if(event.key==='Enter')void steer(job)}}
      className="min-w-0 flex-1 rounded-lg border border-divider-soft bg-surface px-2.5 py-1.5 text-ui-xs text-ink outline-none focus:border-brand focus:ring-4 focus:ring-brand/10"/>
     <Button variant="primary" size="sm" type="button"
      disabled={!!busyId||!steerText.trim()} onClick={()=>void steer(job)}>
      {tx('bgtray.send.9bc257')}</Button>
    </div>}
    </div>
   })}
   {!rows.length&&<p className="py-2 text-ui-xs text-muted">{tx('runevent.loading.f4f838')}</p>}
   <button type="button" onClick={onOpenOperations}
    className="block w-full py-2 text-left text-ui-xs font-semibold text-muted-strong hover:text-ink">
    {hiddenJobs>0
     ?(tx('bgtray.v0.more.tasks.see.all.work.ebf2d2', {v0: hiddenJobs}))
     :(tx('bgtray.see.all.work.ddb6a7'))}
   </button>
  </div>}
 </div>
}
