import {useState} from 'react'
import {Check, X} from 'lucide-react'
import {post} from '../../api'
import {Button} from '../../components/Primitives'
import {Notice, Panel, Subheading, useRemote} from '../../components/UI'
import {tx} from '../../i18n/uiExtra'

type QueueItem={
 id:string;name:string;description?:string;loop?:string;stage?:string;
 blockedReasons?:string[];trajectoryIds?:string[];moduleCount?:number
}
type LadderStep={step:string;label:string;attempts:number;successRate:number|null;takeovers:number;unverified:number}
type Overview={
 executionLadder?:LadderStep[]
 learning?:{
  byLoop?:Record<string,number>;byStage?:Record<string,number>
  review?:{reviewed:number;approved:number;promotionRate:number|null;health:string}
  promotionQueue?:QueueItem[]
  instructionMetrics?:{samples:number;lengthReductionRatio:number;correctionsBefore:number;correctionsAfter:number}
  residentTokens?:number
 }
}

const loopLabel=(loop:string)=>({fact:tx('learnrev.fact.ad65a3'),pattern:tx('learnrev.pattern.f4329b'),procedure:tx('learnrev.procedure.skill.3ec14e'),failure_reflection:tx('learnrev.failure.reflection.259b58'),self_improvement:tx('learnrev.self.improvement.dca9b7')} as Record<string,string>)[loop]
const stageLabel=(stage:string)=>({candidate:tx('learnrev.candidate.4b9481'),provisional:tx('learnrev.provisional.e1e51c'),confirmed:tx('learnrev.confirmed.555361'),core:tx('learnrev.core.f5cc9c')} as Record<string,string>)[stage]
const percent=(value:number|null|undefined)=>value===null||value===undefined?tx('learnrev.no.record.2de280'):`${Math.round(value*100)}%`

export function LearningReview(){
 const overview=useRemote<Overview>('/api/memory/overview',{})
 const [selected,setSelected]=useState<string[]>([])
 const [busy,setBusy]=useState(false)
 const [error,setError]=useState('')
 const [notice,setNotice]=useState('')
 const queue=overview.value.learning?.promotionQueue??[]
 const ladder=overview.value.executionLadder??[]
 const review=overview.value.learning?.review
 const metrics=overview.value.learning?.instructionMetrics
 const toggle=(id:string)=>setSelected(current=>current.includes(id)?current.filter(item=>item!==id):[...current,id])
 const decide=async(decision:'approve'|'reject')=>{
  if(!selected.length||busy)return
  setBusy(true);setError('');setNotice('')
  try{
   const result=await post<{results:{promoted:boolean}[]}>('/api/memory/learning/review',{ids:selected,decision})
   const promoted=result.results.filter(item=>item.promoted).length
   setNotice(decision==='approve'?tx('learnrev.activated.v0.c1bc15',{v0:promoted}):tx('learnrev.rejected.v0.ac1e9e',{v0:selected.length}))
   setSelected([])
   await overview.reload()
  }catch(e){setError((e as Error).message)}finally{setBusy(false)}
 }
 return <Panel className="mt-6 min-w-0 p-5">
  <Subheading title={tx('learnrev.learning.review.376097')}/>
  <Notice message={error||overview.error}/>
  {notice&&<p role="status" className="mb-3 text-sm text-status-success">{notice}</p>}
  <p className="text-sm text-muted">
   {tx('learnrev.skills.the.agent.created.on.its.own.stay.off.a74256')}
   {review&&review.reviewed>0&&<>{tx('learnrev.reviewed.v0.so.far.promotion.rate.v1.v2.eadf6c',{v0:review.reviewed,v1:percent(review.promotionRate),v2:review.health})}</>}
  </p>
  {queue.length===0
   ?<p className="mt-3 text-sm text-muted">{tx('learnrev.no.learning.candidates.are.waiting.for.revie.a87d82')}</p>
   :<div className="mt-3 flex flex-col gap-2">
     {queue.map(item=><label key={item.id} className="flex min-w-0 cursor-pointer items-start gap-3 rounded-xl bg-surface-active p-3">
      <input type="checkbox" className="mt-1" checked={selected.includes(item.id)} onChange={()=>toggle(item.id)} aria-label={tx('learnrev.select.v0.f8ac0b',{v0:item.name})}/>
      <span className="min-w-0">
       <strong className="block truncate">{item.name}</strong>
       <span className="text-xs text-muted">
        {loopLabel(item.loop??'procedure')??tx('learnrev.procedure.skill.3ec14e')} · {stageLabel(item.stage??'candidate')??tx('learnrev.candidate.4b9481')}
        {item.trajectoryIds?.length?tx('learnrev.v0.source.trajectories.951470',{v0:item.trajectoryIds.length}):''}
       </span>
       {item.description&&<span className="mt-1 block text-sm text-ink-muted">{item.description}</span>}
       {!!item.blockedReasons?.length&&<span className="mt-1 block text-xs text-muted">{tx('learnrev.evidence.still.missing.v0.ab1119',{v0:item.blockedReasons.join(' ')})}</span>}
      </span>
     </label>)}
     <div className="flex flex-wrap gap-2">
      <Button type="button" variant="primary" disabled={busy||!selected.length} onClick={()=>void decide('approve')}><Check size={14}/> {tx('learnrev.approve.v0.selected.42576c',{v0:selected.length})}</Button>
      <Button type="button" variant="ghost" disabled={busy||!selected.length} onClick={()=>void decide('reject')}><X size={14}/> {tx('learnrev.reject.09797e')}</Button>
     </div>
    </div>}
  <div className="mt-5 grid gap-2 sm:grid-cols-2">
   <div className="rounded-xl bg-surface-active p-3">
    <strong className="text-sm">{tx('learnrev.success.rate.by.execution.step.eb998a')}</strong>
    <ul className="mt-2 grid gap-1 text-sm text-ink-muted">
     {ladder.map(step=><li key={step.step} className="flex justify-between gap-2">
      <span>{step.label}</span>
      <span>{step.attempts?tx('learnrev.v0.v1.attempts.v2.v3.654882',{v0:percent(step.successRate),v1:step.attempts,v2:step.takeovers?tx('learnrev.v0.human.takeovers.eb8a61',{v0:step.takeovers}):'',v3:step.unverified?tx('learnrev.v0.unverified.3cbf4f',{v0:step.unverified}):''}):tx('learnrev.no.record.2de280')}</span>
     </li>)}
    </ul>
   </div>
   <div className="rounded-xl bg-surface-active p-3">
    <strong className="text-sm">{tx('learnrev.learning.outcomes.2d369d')}</strong>
    <p className="mt-2 text-sm text-ink-muted">
     {metrics&&metrics.samples>0
      ?<>{tx('learnrev.the.length.needed.for.the.same.instruction.s.6f35c4',{v0:percent(metrics.lengthReductionRatio),v1:metrics.correctionsBefore,v2:metrics.correctionsAfter})}</>
      :tx('learnrev.no.instruction.length.measurements.yet.bf198e')}
    </p>
    {!!overview.value.learning?.byLoop&&<p className="mt-2 text-sm text-ink-muted">
     {Object.entries(overview.value.learning.byLoop).map(([loop,count])=>`${loopLabel(loop)??loop} ${count}`).join(' · ')}
    </p>}
   </div>
  </div>
 </Panel>
}
