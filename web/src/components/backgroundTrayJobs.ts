import type {Approval} from '../api'
import {tx} from '../i18n/uiExtra'
import {redactInlineCredentials} from '../runEventPresentation'

export type TrayJob={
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
export const resultGist=(job:TrayJob)=>{
 if(job.status!=='completed')return ''
 const raw=job.result?.summary||job.result?.answer
  ||job.result?.synthesis||job.result?.report||''
 return redactInlineCredentials(raw.split('\n')[0].trim())
}
export const ACTIVE=new Set(['queued','running','planning','reviewing','repairing'])
// Halted for a person, not finished: evidence review, resume,
// uncertain outcome, approval. Needs-you outranks quiet and fresh
// work, and is never just "recorded" in the glance.
export const NEEDS_YOU=new Set(['needs_review','interrupted','in_doubt','awaiting_approval'])
export const ageMin=(at?:string)=>{
 const ms=at?Date.now()-Date.parse(at):NaN
 return Number.isFinite(ms)?Math.floor(ms/60000):NaN
}
// A run with no job-record news for ten minutes is the one most
// likely to need a look, so it outranks fresh active work in the
// glance — running is a state, not proof of progress. It is never
// labelled stalled: quiet is all the record proves.
export const quiet=(job:TrayJob)=>ACTIVE.has(job.status||'')&&ageMin(job.updatedAt)>=10
// Needs-you first: failures, then quiet runs, then running work,
// done comes last.
// A failed row also says why in one plain line — redacted and
// translated, never the raw error — so the user need not open
// operations just to learn what broke. No blind retry is offered:
// repeating a step with side effects can do it twice.
export const rank=(job:TrayJob)=>job.status==='failed'?0:NEEDS_YOU.has(job.status||'')?1:quiet(job)?2:ACTIVE.has(job.status||'')?3:4
export const stamp=(job:TrayJob)=>job.updatedAt||job.createdAt||''
export type TrayApproval=Approval&{requestedAt?:string}
// Waiting time is the cost of ignoring the tray; say it in plain words.
export const waited=(at?:string)=>{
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
export const runningSpan=(job:TrayJob)=>{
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
export const haltedSpan=(job:TrayJob)=>{
 if(!NEEDS_YOU.has(job.status||''))return ''
 const wait=waited(job.updatedAt||job.createdAt)
 return wait?' · '+wait:''
}
// A finished run shows its fixed duration, not a clock still
// counting: start and end stamps only, under a minute stays silent.
export const finishedSpan=(job:TrayJob)=>{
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

