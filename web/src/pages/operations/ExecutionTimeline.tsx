import {useEffect,useMemo,useState} from 'react'
import {Activity,RefreshCw,TerminalSquare} from 'lucide-react'
import {Button,TextInput} from '../../components/Primitives'
import {StatusPill} from '../../components/StatusPill'
import {Empty,Notice,Panel,Subheading,useRemote} from '../../components/UI'
import {formatDateTime,t,useLocale} from '../../i18n'
import {piJobRunning,piJobSession,type PiProductJob} from '../../features/piJobs'

type Filter='all'|'active'|'needs-attention'|'completed'
const ATTENTION=new Set(['failed','cancelled','interrupted','needs_review','error'])
/** UI projections are sourced from persisted product jobs, never a retired Rust /api/executions route. */
export function ExecutionTimeline(){
 const en=useLocale()==='en'
 const jobs=useRemote<PiProductJob[]>('/api/jobs',[])
 const [page,setPage]=useState(0),[selectedId,setSelectedId]=useState('')
 const [filter,setFilter]=useState<Filter>('all'),[query,setQuery]=useState(''),[visibleLimit,setVisibleLimit]=useState(20)
 useEffect(()=>{
  const timer=setInterval(()=>{if(document.visibilityState==='visible')void jobs.reload()},12000)
  return()=>clearInterval(timer)
 },[jobs.reload])
 const filtered=useMemo(()=>{
  const needle=query.trim().toLocaleLowerCase()
  return jobs.value.filter(job=>{
   if(filter==='active'&&!piJobRunning(job))return false
   if(filter==='needs-attention'&&!ATTENTION.has(job.status))return false
   if(filter==='completed'&&job.status!=='completed')return false
   return !needle||[job.input?.prompt,job.input?.agentId,job.id].some(value=>String(value||'').toLocaleLowerCase().includes(needle))
  })
 },[jobs.value,query,filter])
 const shown=filtered.slice(page*100,(page+1)*100)
 const selected=filtered.find(row=>row.id===selectedId)
 const changeFilter=(value:Filter)=>{setFilter(value);setPage(0);setVisibleLimit(20);setSelectedId('')}
 const changePage=(value:number)=>{setPage(value);setVisibleLimit(20);setSelectedId('')}
 return <section aria-label={en?'Execution history':'실행 기록'} className="mt-10">
  <Subheading title={t('ops.timeline')} extra={<span className="text-[10px] font-bold uppercase tracking-widest text-ink-subtle">{jobs.loading?t('ops.loading'):jobs.error?'—':filtered.length} PI JOBS</span>}/>
  <Panel className="min-w-0 p-4 sm:p-5">
   <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
    <div className="flex flex-wrap gap-1.5" role="group" aria-label={en?'Filter execution status':'실행 상태 필터'}>
     {([['all',en?'All':'전체'],['active',en?'Running':'진행 중'],['needs-attention',en?'Needs attention':'확인 필요'],['completed',en?'Completed':'완료']] as const).map(([key,label])=>
      <Button key={key} size="sm" type="button" variant={filter===key?'secondary':'ghost'} aria-pressed={filter===key} onClick={()=>changeFilter(key)}>{label}</Button>)}
    </div>
    <Button size="sm" variant="ghost" onClick={()=>void jobs.reload()}><RefreshCw size={14}/> {t('ops.refresh')}</Button>
   </div>
   <TextInput aria-label={en?'Search executions':'실행 기록 검색'} placeholder={en?'Search task, agent or ID':'작업·에이전트·실행 ID 검색'} value={query} onChange={e=>{setQuery(e.target.value);setPage(0);setVisibleLimit(20)}} className="mb-4 w-full"/>
   <Notice message={jobs.error} onRetry={()=>void jobs.reload()} retrying={jobs.loading}/>
   {jobs.loading&&!jobs.value.length?<p role="status" className="text-sm text-muted">{t('ops.loading')}</p>:
    shown.length?<div className="grid gap-2">
     {shown.slice(0,visibleLimit).map(job=><button type="button" key={job.id} aria-expanded={selectedId===job.id} onClick={()=>setSelectedId(selectedId===job.id?'':job.id)}
      className={'flex min-w-0 flex-wrap items-center gap-2 rounded-xl border px-3 py-3 text-left text-[11px] transition-colors '+(selectedId===job.id?'border-brand bg-brand-wash':'border-divider bg-surface hover:bg-surface-hover')}>
      <StatusPill status={job.status}/>
      <span className="text-muted">{job.input?.agentId||job.kind}</span>
      <strong className="min-w-0 flex-1 truncate">{job.input?.prompt||job.id}</strong>
      <span className="text-ink-subtle">{typeof job.result?.tokens==='number'?job.result.tokens.toLocaleString()+' tokens':'—'}</span>
      <time className="text-ink-subtle">{job.createdAt?formatDateTime(job.createdAt):''}</time>
     </button>)}
     {shown.length>visibleLimit&&<Button variant="secondary" onClick={()=>setVisibleLimit(n=>n+20)}>{en?'Show more':'추가 보기'}</Button>}
    </div>:<Empty icon={Activity} title={jobs.error?t('ops.dataUnavailable'):query||filter!=='all'?(en?'No matches':'조건에 맞는 실행이 없습니다'):t('ops.noTimeline')} description={t('ops.noTimeline.desc')}/>}
   {selected&&<div role="region" className="mt-4 border-t border-divider pt-4" aria-label={en?'Native Pi execution evidence':'Pi 실행 원본'}>
    <div className="mb-2 flex items-center justify-between gap-2"><strong className="min-w-0 truncate text-xs">{selected.id}</strong><StatusPill status={selected.status}/></div>
    {selected.result?.text&&<pre className="max-h-52 overflow-auto whitespace-pre-wrap break-words rounded-lg bg-surface-soft p-3 text-xs">{selected.result.text}</pre>}
    {selected.result?.taskOutcome&&<p className="mt-2 text-xs">{selected.result.taskOutcome==='succeeded'?'완료 조건 충족':selected.result.taskOutcome==='failed'?'완료 조건 실패':'독립 검증 근거 없음'}</p>}
    {selected.error&&<p role="alert" className="mt-2 text-xs text-rose-600">{selected.error}</p>}
    {selected.executions?.map(execution=><div key={execution.id} className="mt-2 flex flex-wrap items-center gap-2 border-b border-divider py-2 text-xs">
     <TerminalSquare size={14}/><span>{execution.agentId||(en?'Pi agent':'Pi 에이전트')}</span><StatusPill status={execution.status||'unknown'}/>
     {execution.sessionId&&<a className="underline" href={'#/chat?session='+encodeURIComponent(execution.sessionId)}>{en?'Open native Pi session':'Pi 원본 대화 열기'}</a>}
    </div>)}
    {piJobSession(selected)&&<a href={'#/chat?session='+encodeURIComponent(piJobSession(selected)!)} className="mt-3 inline-block text-xs underline">{en?'Inspect native session and tool receipts':'원본 Pi 세션 및 도구 기록 확인'}</a>}
   </div>}
   <div className="mt-4 flex flex-wrap items-center justify-between gap-2 border-t border-divider pt-3 text-[11px] text-ink-soft">
    <span>{en?'Page '+(page+1):'현재 '+(page+1)+'페이지'}</span>
    <div className="flex gap-2"><Button size="sm" variant="secondary" disabled={page===0||jobs.loading} onClick={()=>changePage(Math.max(0,page-1))}>{en?'Newer':'최신 기록'}</Button>
     <Button size="sm" variant="secondary" disabled={jobs.loading||(page+1)*100>=filtered.length} onClick={()=>changePage(page+1)}>{en?'Older':'이전 기록'}</Button></div>
   </div>
  </Panel>
 </section>
}
