import {useCallback,useEffect,useRef,useState} from 'react'
import {Check,ChevronDown,Hand,LoaderCircle,TriangleAlert} from 'lucide-react'
import {get} from '../api'
import {useLocale} from '../i18n'
import {Button} from './Primitives'

type TrayJob={
 id:string
 status?:string
 createdAt?:string
 updatedAt?:string
 sessionId?:string
 input?:{goal?:string;prompt?:string;sessionId?:string}
}
const ACTIVE=new Set(['queued','running','planning','reviewing','repairing'])
// Needs-you first: failures outrank running work, done comes last.
const rank=(job:TrayJob)=>job.status==='failed'?0:ACTIVE.has(job.status||'')?1:2
const stamp=(job:TrayJob)=>job.updatedAt||job.createdAt||''

/**
 * Quiet background tray: chat stays usable while work runs elsewhere.
 * Nothing renders when idle; one line while active; expanding shows
 * active work first, then failures, then recent completions. Detail and
 * steering stay in operations — this surface only answers "what is
 * happening right now" at a glance.
 */
export function BackgroundTray({running,pending,collapsed,onOpenSession,onOpenOperations}:{
 running:number;pending:number;collapsed:boolean
 onOpenSession:(id:string)=>void;onOpenOperations:()=>void
}){
 const en=useLocale()==='en'
 const [open,setOpen]=useState(false)
 const [jobs,setJobs]=useState<TrayJob[]>([])
 // Completion must not vanish the instant work ends: a quiet done line
 // lingers briefly so the user sees the outcome without asking, then
 // the tray returns to rendering nothing. Failure is different: it
 // needs the user, so it stays until they look, and never wears the
 // done label. No setting, no numbers to type.
 const [outcome,setOutcome]=useState<'done'|'failed'|null>(null)
 const wasRunning=useRef(running)
 const load=useCallback(async():Promise<TrayJob[]>=>{
  try{
   const rows=await get<TrayJob[]>('/api/jobs?overview=1&limit=32')
   const list=Array.isArray(rows)?rows:[]
   setJobs(list)
   return list
  }catch{/* status line already covers liveness; keep last rows */ return []}
 },[])
 useEffect(()=>{if(open)void load()},[open,running,pending,load])
 useEffect(()=>{
  if(wasRunning.current>0&&running===0&&pending===0){
   // A parallel sibling may have failed while another finished last;
   // any failure stamped in the last two minutes wins the label.
   void load().then(rows=>{
    const recent=Date.now()-120000
    const failed=rows.some(job=>job.status==='failed'
     &&Date.parse(stamp(job)||'')>=recent)
    setOutcome(failed?'failed':'done')
   })
  }
  if(running>0||pending>0)setOutcome(null)
  wasRunning.current=running
 },[running,pending,load])
 useEffect(()=>{
  if(outcome!=='done')return
  const timer=window.setTimeout(()=>setOutcome(null),60000)
  return()=>window.clearTimeout(timer)
 },[outcome])
 useEffect(()=>{
  if(!open||running===0)return
  const timer=window.setInterval(()=>void load(),5000)
  return()=>window.clearInterval(timer)
 },[open,running,load])
 if(running===0&&pending===0&&!outcome)return null
 const label=[
  pending>0?(en?`Needs approval ${pending}`:`승인 대기 ${pending}`):'',
  running>0?(en?`Working ${running}`:`작업 중 ${running}`):'',
  outcome==='done'&&running===0&&pending===0?(en?'Done':'완료됐어요'):'',
  outcome==='failed'&&running===0&&pending===0?(en?'Needs a look':'확인이 필요해요'):'',
 ].filter(Boolean).join(' · ')
 const rows=[...jobs]
  .sort((a,b)=>rank(a)-rank(b)||stamp(b).localeCompare(stamp(a)))
  .slice(0,5)
 const statusWord=(status?:string)=>({
  queued:en?'Waiting':'대기 중',running:en?'Working':'작업 중',
  planning:en?'Planning':'계획 중',reviewing:en?'Checking':'확인 중',
  repairing:en?'Fixing':'고치는 중',completed:en?'Done':'완료',
  failed:en?'Failed':'실패',cancelled:en?'Stopped':'중단됨',
 } as Record<string,string>)[status||'']||(en?'Recorded':'기록됨')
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
   {outcome==='failed'&&running===0&&pending===0
    ?<TriangleAlert size={15} className="shrink-0"/>
    :outcome==='done'&&running===0
    ?<Check size={15} className="shrink-0"/>
    :pending>0
    ?<Hand size={15} className="shrink-0"/>
    :<LoaderCircle size={15} className={'shrink-0 '+(running>0?'animate-spin':'')}/>}
   <span className={'min-w-0 flex-1 truncate '+(collapsed?'md:hidden':'')}>{label}</span>
   <ChevronDown size={14} className={'shrink-0 transition-transform '+(open?'rotate-180 ':'')+(collapsed?'md:hidden':'')}/>
  </Button>
  {open&&<div className={'mx-1 mb-1 divide-y divide-divider-soft border-t border-divider-soft '+(collapsed?'md:hidden':'')}>
   {rows.map(job=>{
    const session=job.sessionId||job.input?.sessionId
    const title=job.input?.goal||job.input?.prompt||(en?'Agent task':'에이전트 작업')
    return <button key={job.id} type="button"
     onClick={()=>session?onOpenSession(session):onOpenOperations()}
     className="block w-full py-2 text-left">
     <span className="block truncate text-ui-xs text-ink-muted">{title}</span>
     <span className="mt-0.5 block text-ui-micro text-muted">{statusWord(job.status)}</span>
    </button>
   })}
   {!rows.length&&<p className="py-2 text-ui-xs text-muted">{en?'Loading…':'불러오는 중…'}</p>}
   <button type="button" onClick={onOpenOperations}
    className="block w-full py-2 text-left text-ui-xs font-semibold text-muted-strong hover:text-ink">
    {en?'See all work':'작업 전체 보기'}
   </button>
  </div>}
 </div>
}
