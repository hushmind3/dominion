import {useState} from 'react'
import {Check, X} from 'lucide-react'
import {post} from '../../api'
import {Button} from '../../components/Primitives'
import {Notice, Panel, Subheading, useRemote} from '../../components/UI'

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

const loopLabels:Record<string,string>={fact:'사실',pattern:'패턴',procedure:'절차(스킬)',failure_reflection:'실패 반성',self_improvement:'자기개선'}
const stageLabels:Record<string,string>={candidate:'후보',provisional:'잠정',confirmed:'확정',core:'핵심'}
const percent=(value:number|null|undefined)=>value===null||value===undefined?'기록 없음':`${Math.round(value*100)}%`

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
   setNotice(decision==='approve'?`${promoted}개를 활성화했습니다.`:`${selected.length}개를 거절했습니다.`)
   setSelected([])
   await overview.reload()
  }catch(e){setError((e as Error).message)}finally{setBusy(false)}
 }
 return <Panel className="mt-6 min-w-0 p-5">
  <Subheading title="학습 검토"/>
  <Notice message={error||overview.error}/>
  {notice&&<p role="status" className="mb-3 text-sm text-status-success">{notice}</p>}
  <p className="text-sm text-muted">
   에이전트가 스스로 만든 스킬은 검증 전에는 꺼져 있습니다. 아래에서 몰아서 승인하거나 거절하세요.
   {review&&review.reviewed>0&&<> 지금까지 {review.reviewed}건 검토, 승격률 {percent(review.promotionRate)} — {review.health}</>}
  </p>
  {queue.length===0
   ?<p className="mt-3 text-sm text-muted">검토를 기다리는 학습 후보가 없습니다.</p>
   :<div className="mt-3 flex flex-col gap-2">
     {queue.map(item=><label key={item.id} className="flex min-w-0 cursor-pointer items-start gap-3 rounded-xl bg-surface-active p-3">
      <input type="checkbox" className="mt-1" checked={selected.includes(item.id)} onChange={()=>toggle(item.id)} aria-label={`${item.name} 선택`}/>
      <span className="min-w-0">
       <strong className="block truncate">{item.name}</strong>
       <span className="text-xs text-muted">
        {loopLabels[item.loop??'procedure']??'절차(스킬)'} · {stageLabels[item.stage??'candidate']??'후보'}
        {item.trajectoryIds?.length?` · 출처 궤적 ${item.trajectoryIds.length}건`:''}
       </span>
       {item.description&&<span className="mt-1 block text-sm text-ink-muted">{item.description}</span>}
       {!!item.blockedReasons?.length&&<span className="mt-1 block text-xs text-muted">아직 부족한 증거: {item.blockedReasons.join(' ')}</span>}
      </span>
     </label>)}
     <div className="flex flex-wrap gap-2">
      <Button type="button" variant="primary" disabled={busy||!selected.length} onClick={()=>void decide('approve')}><Check size={14}/> 선택한 {selected.length}개 승인</Button>
      <Button type="button" variant="ghost" disabled={busy||!selected.length} onClick={()=>void decide('reject')}><X size={14}/> 거절</Button>
     </div>
    </div>}
  <div className="mt-5 grid gap-2 sm:grid-cols-2">
   <div className="rounded-xl bg-surface-active p-3">
    <strong className="text-sm">실행 단계별 성공률</strong>
    <ul className="mt-2 grid gap-1 text-sm text-ink-muted">
     {ladder.map(step=><li key={step.step} className="flex justify-between gap-2">
      <span>{step.label}</span>
      <span>{step.attempts?`${percent(step.successRate)} (${step.attempts}회${step.takeovers?`, 사람 인수 ${step.takeovers}회`:''}${step.unverified?`, 미검증 ${step.unverified}회`:''})`:'기록 없음'}</span>
     </li>)}
    </ul>
   </div>
   <div className="rounded-xl bg-surface-active p-3">
    <strong className="text-sm">학습 성과</strong>
    <p className="mt-2 text-sm text-ink-muted">
     {metrics&&metrics.samples>0
      ?<>같은 지시에 필요한 길이가 {percent(metrics.lengthReductionRatio)} 줄었고, 교정은 {metrics.correctionsBefore}회에서 {metrics.correctionsAfter}회로 바뀌었습니다.</>
      :'아직 지시 길이 측정 기록이 없습니다.'}
    </p>
    {!!overview.value.learning?.byLoop&&<p className="mt-2 text-sm text-ink-muted">
     {Object.entries(overview.value.learning.byLoop).map(([loop,count])=>`${loopLabels[loop]??loop} ${count}`).join(' · ')}
    </p>}
   </div>
  </div>
 </Panel>
}
