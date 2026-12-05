import {useEffect,useMemo,useState} from 'react'
import {Activity,RefreshCw,TerminalSquare} from 'lucide-react'
import {Button,TextInput} from '../../components/Primitives'
import {StatusPill,statusLabel} from '../../components/StatusPill'
import {Empty,Notice,Panel,Subheading,useRemote} from '../../components/UI'
import {formatDateTime,t,useLocale} from '../../i18n'

type Execution={id:string;status?:string;taskOutcome?:string;agentId?:string;request?:string;toolCalls?:number;tokens?:number;startedAt?:string}
type ToolOperation={id:string;tool?:string;status?:string;effectState?:string;arguments?:unknown;result?:unknown;error?:string}
type Filter='all'|'active'|'needs-attention'|'completed'
const ATTENTION=new Set(['failed','cancelled','interrupted','needs_review','error'])
const ACTIVE=new Set(['running','queued','waiting_approval','verifying','finalizing'])
const stateOf=(execution:Execution)=>String(execution.taskOutcome||execution.status||'unknown').toLowerCase()

/** Persisted execution/tool receipts are authoritative, never a model's claim. */
export function ExecutionTimeline(){
 const en=useLocale()==='en'
 const [page,setPage]=useState(0)
 const executions=useRemote<Execution[]>(`/api/executions?limit=100&offset=${page*100}&summary=true`,[])
 const [selectedId,setSelectedId]=useState('')
 const [filter,setFilter]=useState<Filter>('all'),[query,setQuery]=useState(''),[visibleLimit,setVisibleLimit]=useState(20)
 const details=useRemote<ToolOperation[]>(selectedId?'/api/executions/'+encodeURIComponent(selectedId)+'/operations':null,[])
 const selected=executions.value.find(item=>item.id===selectedId)
 const currentState=selected?stateOf(selected):''
 // Durable SSE refreshes promptly. Bounded polling recovers missed changes.
 useEffect(()=>{
  const timer=window.setInterval(()=>{
   if(document.visibilityState!=='visible')return
   void executions.reload()
   if(selectedId&&ACTIVE.has(currentState))void details.reload()
  },12000)
  return()=>window.clearInterval(timer)
 },[executions.reload,details.reload,selectedId,currentState])
 const filtered=useMemo(()=>{
  const needle=query.trim().toLocaleLowerCase()
  return executions.value.filter(row=>{
   const state=stateOf(row)
   if(filter==='active'&&!ACTIVE.has(state))return false
   if(filter==='needs-attention'&&!ATTENTION.has(state))return false
   if(filter==='completed'&&!['completed','succeeded','success'].includes(state))return false
   return !needle||[row.request,row.agentId,row.id].some(value=>String(value||'').toLocaleLowerCase().includes(needle))
  })
 },[executions.value,filter,query])
 const changeFilter=(next:Filter)=>{setFilter(next);setVisibleLimit(20);setSelectedId('')}
 const changePage=(next:number)=>{
  setPage(next);setVisibleLimit(20);setSelectedId('')
 }
 return <section aria-label={en?'Execution history':'실행 기록'} className="mt-10">
  <Subheading title={t('ops.timeline')} extra={<span className="text-[10px] font-bold uppercase tracking-widest text-ink-subtle">{executions.loading?t('ops.loading'):executions.error?'—':executions.value.length} EXECUTIONS</span>}/>
  <Panel className="min-w-0 p-4 sm:p-5">
   <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
    <div className="flex flex-wrap gap-1.5" role="group" aria-label={en?'Filter execution status':'실행 상태 필터'}>
     {([
      ['all',en?'All':'전체'],['active',en?'Running':'진행 중'],
      ['needs-attention',en?'Needs attention':'확인 필요'],['completed',en?'Completed':'완료']
     ] as const).map(([key,label])=><Button key={key} size="sm" type="button" variant={filter===key?'secondary':'ghost'} aria-pressed={filter===key} onClick={()=>changeFilter(key)}>{label}</Button>)}
    </div>
    <Button size="sm" variant="ghost" onClick={()=>void Promise.all([executions.reload(),...(selectedId?[details.reload()]:[])])}><RefreshCw size={14}/>{t('ops.refresh')}</Button>
   </div>
   <TextInput aria-label={en?'Search executions':'실행 기록 검색'} placeholder={en?'Search task, agent or run ID':'작업·에이전트·실행 ID 검색'} value={query} onChange={event=>{setQuery(event.target.value);setVisibleLimit(20)}} className="mb-4 w-full"/>
   <Notice message={executions.error} onRetry={()=>void executions.reload()} retrying={executions.loading}/>
   {executions.loading&&!executions.value.length?<p role="status" className="text-sm text-muted">{t('ops.loading')}</p>
    :filtered.length?<div className="grid gap-2">
     {filtered.slice(0,visibleLimit).map(execution=><button type="button" key={execution.id} aria-expanded={selectedId===execution.id} onClick={()=>setSelectedId(selectedId===execution.id?'':execution.id)} className={'flex min-w-0 flex-wrap items-center gap-2 rounded-xl border px-3 py-3 text-left text-[11px] transition-colors '+(selectedId===execution.id?'border-brand bg-brand-wash':'border-divider bg-surface hover:bg-surface-hover')}>
       <StatusPill status={execution.status||execution.taskOutcome||'unknown'}>{execution.taskOutcome?statusLabel(execution.taskOutcome):execution.status?statusLabel(execution.status):t('ops.record')}</StatusPill>
       <span className="text-muted">{execution.agentId||t('ops.noAgent')}</span>
       <strong className="min-w-0 flex-1 truncate">{execution.request||t('ops.recordFallback')}</strong>
       <span className="text-ink-subtle">{t('ops.toolTokens',{tools:execution.toolCalls||0,tokens:execution.tokens||0})}</span>
       <time className="text-ink-subtle">{execution.startedAt?formatDateTime(execution.startedAt):''}</time>
      </button>)}
     {filtered.length>visibleLimit&&<Button variant="secondary" onClick={()=>setVisibleLimit(limit=>limit+20)}>{en?'Show '+Math.min(20,filtered.length-visibleLimit)+' more':'추가 '+Math.min(20,filtered.length-visibleLimit)+'개 보기'}</Button>}
    </div>:<Empty icon={Activity} title={executions.error?t('ops.dataUnavailable'):query||filter!=='all'?(en?'No matching executions':'조건에 맞는 실행이 없습니다'):t('ops.noTimeline')} description={t('ops.noTimeline.desc')}/>}
   {selectedId&&<div role="region" className="mt-4 border-t border-divider pt-4" aria-label={en?'Execution evidence':'실행 증거'}>
    <div className="mb-2 flex items-center justify-between gap-2"><strong className="min-w-0 truncate text-xs">{selectedId}</strong><Button variant="ghost" size="sm" onClick={()=>void details.reload()}><RefreshCw size={13}/>{t('ops.refresh')}</Button></div>
    <Notice message={details.error} onRetry={()=>void details.reload()} retrying={details.loading}/>
    {details.loading?<p role="status" className="text-xs text-muted">{t('ops.loading')}</p>
    :details.error?<p className="text-xs text-muted">{t('ops.dataUnavailable')}</p>
    :details.value.length?details.value.map(operation=><details className="border-b border-divider py-3 text-xs" key={operation.id}>
      <summary className="flex cursor-pointer flex-wrap items-center gap-2"><TerminalSquare size={14}/><strong>{operation.tool||t('ops.tool')}</strong><span className="text-muted">{operation.status||t('ops.record')}</span>{operation.effectState&&<span className="rounded bg-brand-wash px-2 py-0.5 text-brand">{operation.effectState}</span>}{operation.error&&<span className="text-rose-600">{operation.error}</span>}</summary>
      <pre className="mt-2 max-h-60 overflow-auto whitespace-pre-wrap break-all rounded-lg bg-surface-soft p-3 text-[11px]">{JSON.stringify({arguments:operation.arguments,result:operation.result,error:operation.error},null,2)}</pre>
     </details>):<p className="text-sm text-muted">{t('ops.noOperations')}</p>}
   </div>}
   <div className="mt-4 flex flex-wrap items-center justify-between gap-2 border-t border-divider pt-3 text-[11px] text-ink-soft">
    <span>{en?`Page ${page+1} · search/filter this page`:`${page+1}페이지 · 현재 페이지 검색·필터`}</span>
    <div className="flex items-center gap-2">
     <Button size="sm" variant="secondary" disabled={page===0||executions.loading} onClick={()=>changePage(Math.max(0,page-1))}>{en?'Newer':'최신 기록'}</Button>
     <Button size="sm" variant="secondary" disabled={executions.loading||Boolean(executions.error)||executions.value.length<100} onClick={()=>changePage(page+1)}>{en?'Older':'이전 기록'}</Button>
    </div>
   </div>
  </Panel>
 </section>
}
