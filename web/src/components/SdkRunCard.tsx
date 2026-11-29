import {ArrowUpRight,CheckCircle2,ShieldAlert,Workflow} from 'lucide-react'
import {Button} from './Primitives'
import {StatusPill} from './StatusPill'
import {formatDateTime,useLocale} from '../i18n'

export type SdkRunSummary={
 id:string
 instruction:string
 status:string
 createdAt?:string
 answer?:string
 error?:string
 verified?:boolean
 taskOutcome?:string
 sessionId?:string
}

export type SdkRunCategory='active'|'attention'|'complete'|'stopped'|'other'
export function sdkRunCategory(status:string):SdkRunCategory{
 if(['queued','running','planning'].includes(status))return 'active'
 if(['awaiting_approval','needs_review','interrupted','in_doubt','failed','exhausted'].includes(status))return 'attention'
 if(status==='completed')return 'complete'
 if(status==='cancelled'||status==='denied')return 'stopped'
 return 'other'
}

/** Native SDK work uses sdk_run records, not job records.
 * Keeping these separate avoids mislabeling an unverified answer as a completed job. */
export function SdkRunCard({run,onOpen}:{run:SdkRunSummary;onOpen:()=>void}){
 const en=useLocale()==='en'
 const special:Record<string,[string,string]>={
  awaiting_approval:['승인 필요','Needs approval'],
  in_doubt:['수동 확인 필요','Needs manual review'],
  interrupted:['실행 중단','Interrupted'],
  exhausted:['실행 한도 도달','Limit reached'],
  denied:['승인 거부','Denied'],
 }
 const status=special[run.status]
 return <article className="min-w-0 rounded-xl border border-divider bg-white p-4">
  <div className="flex min-w-0 items-start gap-3">
   <span className="grid size-9 shrink-0 place-items-center rounded-xl bg-[#F7E8E1] text-brand"><Workflow size={18}/></span>
   <div className="min-w-0 flex-1">
    <div className="flex flex-wrap items-center justify-between gap-2">
     <strong className="text-xs">{en?'Autonomous SDK task':'자동 실행 작업'}</strong>
     <StatusPill status={run.status}>{status?status[en?1:0]:undefined}</StatusPill>
    </div>
    <p className="mt-2 whitespace-pre-wrap break-words text-xs leading-5">{run.instruction||run.id}</p>
    {run.createdAt&&<time className="mt-1 block text-[10px] text-muted">{formatDateTime(run.createdAt)}</time>}
    {(run.verified===true||run.taskOutcome)&&<p className="mt-2 flex flex-wrap items-center gap-1 text-[11px] text-muted">
     {run.verified===true?<CheckCircle2 size={13} className="text-emerald-700"/>:<ShieldAlert size={13} className="text-amber-700"/>}
     {run.verified===true?(en?'Result verified':'결과 검증됨'):(en?'Result not verified':'결과 미검증')}
     {run.taskOutcome&&' · '+run.taskOutcome}
    </p>}
    {run.error&&<p role="alert" className="mt-2 whitespace-pre-wrap break-words text-xs text-rose-700">{run.error}</p>}
    {run.answer&&<details className="mt-3 rounded-lg bg-[#FCFAF6] px-3 py-2 text-[11px]">
     <summary className="cursor-pointer font-semibold">{en?'View response':'응답 보기'}</summary>
     <pre className="mt-2 max-h-64 overflow-auto whitespace-pre-wrap break-words">{run.answer.slice(0,20000)}{run.answer.length>20000?'\n…':''}</pre>
    </details>}
    <Button type="button" variant="secondary" size="sm" className="mt-3" onClick={onOpen}>
     {en?'Open task controls':'작업 상세·제어'}<ArrowUpRight size={13}/>
    </Button>
   </div>
  </div>
 </article>
}
