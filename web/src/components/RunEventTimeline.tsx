import {useEffect,useRef,useState} from 'react'
import {Activity,ChevronDown,ChevronRight,LoaderCircle,RefreshCw} from 'lucide-react'
import {get} from '../api'
import {useLocale} from '../i18n'
import {matchesRefreshTarget,type RefreshScope} from '../refreshEvents'
import {formatRunEventDetail} from '../runEventPresentation'
import {mergeRunEventRows,runPageWasRestored} from '../runEventPages'
import {tx} from '../i18n/uiExtra'

type RunRef={executionId:string;sessionId?:string;agentId?:string;taskId?:string;jobId?:string;parentExecutionId?:string;externalRunId?:string;lifecycle?:string}
type EventRow={seq:number;type:string;runRef:RunRef;kind?:string;record?:Record<string,unknown>;value?:Record<string,unknown>;[key:string]:unknown}
type EventPage={executionId:string;events:EventRow[];nextAfter:number;hasMore:boolean;historyTruncated:boolean;earliestAvailableSeq?:number|null}
const friendly=(event:EventRow)=>{
 const kind=typeof event.kind==='string'?event.kind:''
 if(event.type==='record')return kind?kind+(tx('runevent.updated.5b9a4e')):(tx('runevent.record.updated.4c6a39'))
 return event.type.replaceAll('_',' ')
}
/** Read-only, cursor-safe native event replay. A run ID is never inferred
 * from a room, SDK or job ID. Each page uses the execution's global cursor. */
export function RunEventTimeline({executionId}:{executionId:string}){
 const en=useLocale()==='en'
 const [open,setOpen]=useState(false)
 const [rows,setRows]=useState<EventRow[]>([])
 const [cursor,setCursor]=useState(0)
 const [more,setMore]=useState(false)
 const [truncated,setTruncated]=useState(false)
 const [loading,setLoading]=useState(false)
 const [error,setError]=useState('')
 const epoch=useRef(0)
 const inFlight=useRef<AbortController|null>(null)
 useEffect(()=>{
  ++epoch.current
  inFlight.current?.abort()
  inFlight.current=null
  setOpen(false);setRows([]);setCursor(0);setMore(false);setTruncated(false);setError('');setLoading(false)
  return ()=>{++epoch.current;inFlight.current?.abort();inFlight.current=null}
 },[executionId])
 const load=async(reset=false)=>{
  if(inFlight.current){
   if(!reset)return
   inFlight.current.abort()
   inFlight.current=null
  }
  const token=epoch.current
  const controller=new AbortController()
  inFlight.current=controller
  setLoading(true);setError('')
  if(reset){setRows([]);setCursor(0);setMore(false);setTruncated(false)}
  try{
   const page=await get<EventPage>(
    '/api/executions/'+encodeURIComponent(executionId)+'/events?limit=80&after='+(reset?0:cursor),
    controller.signal
   )
   if(controller.signal.aborted||token!==epoch.current)return
   const restored=!reset&&runPageWasRestored(cursor,page.nextAfter)
   setRows(previous=>mergeRunEventRows(previous,page.events,reset||restored))
   setCursor(page.nextAfter)
   setMore(page.hasMore)
   setTruncated(previous=>reset?page.historyTruncated:previous||page.historyTruncated)
  }catch(e){
   if(!controller.signal.aborted&&token===epoch.current)setError((e as Error).message)
  }finally{
   if(inFlight.current===controller){
    inFlight.current=null
    if(token===epoch.current)setLoading(false)
   }
  }
 }
 useEffect(()=>{
  if(!open)return
  const target='/api/executions/'+encodeURIComponent(executionId)+'/events'
  const onChange=(event:Event)=>{
   const targets=(event as CustomEvent<RefreshScope>).detail?.targets||[]
   if(matchesRefreshTarget(target,targets))void load(false)
  }
  const onGlobalRefresh=()=>{void load(true)}
  window.addEventListener('dominion-refresh',onGlobalRefresh)
  window.addEventListener('dominion-data-change',onChange)
  // Fallback if a browser missed SSE during sleep or service restart.
  const timer=window.setInterval(()=>{void load(false)},15_000)
  return()=>{
   window.clearInterval(timer)
   window.removeEventListener('dominion-data-change',onChange)
   window.removeEventListener('dominion-refresh',onGlobalRefresh)
  }
 },[open,cursor,loading,executionId])
 return <section className="mt-3 rounded-xl border border-divider bg-white">
  <button type="button" aria-expanded={open} onClick={()=>{if(!open&&!rows.length)void load(true);setOpen(!open)}}
   className="flex w-full items-center justify-between gap-2 px-3 py-2.5 text-left text-ui-tiny font-semibold text-ink-stone hover:bg-surface-soft">
   <span className="inline-flex items-center gap-2"><Activity size={14}/>{tx('runevent.durable.execution.events.d692a5')} {rows.length>0?'('+rows.length+')':''}</span>
   {open?<ChevronDown size={14}/>:<ChevronRight size={14}/>}
  </button>
  {open&&<div className="border-t border-divider-soft px-3 py-2">
   <div className="flex justify-end">
    <button type="button" disabled={loading} onClick={()=>void load(true)}
     className="inline-flex items-center gap-1 text-ui-micro text-muted disabled:opacity-50"><RefreshCw size={11}/>{tx('sdkreg.refresh.0aca6b')}</button>
   </div>
   {truncated&&<p className="my-2 text-ui-tiny text-status-warning-ink">{tx('runevent.old.events.were.truncated.by.7cb547')}</p>}
   <div className="mt-1 max-h-72 space-y-1 overflow-y-auto">
    {rows.map(event=><details key={event.seq} className="rounded-lg border border-divider-soft bg-surface-muted px-2.5 py-2">
     <summary className="flex cursor-pointer flex-wrap items-center gap-2 text-ui-tiny text-ink-stone">
      <span className="font-mono text-ui-micro text-muted">#{event.seq}</span>
      <strong>{friendly(event)}</strong>
      {event.runRef.lifecycle&&<span className="rounded bg-divider-soft px-1.5 py-0.5 text-ui-micro">{event.runRef.lifecycle}</span>}
     </summary>
     <div className="mt-2 text-ui-micro text-muted">
      {event.runRef.agentId&&<p>Agent: {event.runRef.agentId}</p>}
      {event.runRef.taskId&&<p>Task: {event.runRef.taskId}</p>}
      {event.runRef.externalRunId&&<p>External: {event.runRef.externalRunId}</p>}
      <pre className="mt-1 max-h-40 overflow-auto whitespace-pre-wrap break-all rounded bg-white p-2 text-ui-micro">{formatRunEventDetail(event)}</pre>
     </div>
    </details>)}
    {!rows.length&&!loading&&!error&&<p className="py-4 text-center text-ui-tiny text-muted">{tx('runevent.no.recorded.events.6e0680')}</p>}
   </div>
   {loading&&<p role="status" className="mt-2 flex items-center gap-1 text-ui-tiny text-muted"><LoaderCircle size={12} className="animate-spin"/>{tx('runevent.loading.f4f838')}</p>}
   {error&&<p role="alert" className="mt-2 text-ui-tiny text-status-danger">{error}</p>}
   {more&&<button type="button" disabled={loading} onClick={()=>void load()} className="mt-2 rounded-lg border border-divider px-3 py-1.5 text-ui-tiny text-ink-stone disabled:opacity-50">{tx('runevent.load.more.4127d4')}</button>}
  </div>}
 </section>
}
