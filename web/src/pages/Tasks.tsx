import {useEffect,useState} from 'react'
import {Activity,Plus,RefreshCw,X} from 'lucide-react'
import {Button,PageContainer,TextInput} from '../components/Primitives'
import {Notice} from '../components/UI'
import {JobWorkflowCard,type WorkflowJob} from '../components/JobWorkflowCard'
import {TeamWorkflowPanel} from '../components/TeamWorkflowPanel'
import {useRemote} from '../hooks/useRemote'
import {NativeAgentPanel} from '../components/NativeAgentPanel'
import {SdkRunCard,type SdkRunSummary} from '../components/SdkRunCard'
import {sdkRunCategory} from '../utils/sdkRunStatus'
import {newestFirst} from '../utils/taskHistory'
import type {Provider} from '../api'
import {useLocale} from '../i18n'

const active=new Set(['queued','running','planning','waiting','pending'])
const needsAttention=new Set(['needs_review','failed','interrupted','uncertain','waiting_for_approval','budget_exceeded','answered_unverified','exhausted','awaiting_approval'])
function category(job:WorkflowJob){return active.has(job.status||'')?'active':needsAttention.has(job.status||'')?'attention':job.status==='completed'||job.status==='answered_verified'?'complete':(job.status==='cancelled'||job.status==='denied')?'stopped':'other'}

export function TasksPage(){
 const english=useLocale()==='en',tr=(ko:string,en:string)=>english?en:ko
 const jobs=useRemote<WorkflowJob[]>('/api/jobs',[])
 const sdkRuns=useRemote<SdkRunSummary[]>('/api/sdk/runs',[])
 const [selectedSdkRun,setSelectedSdkRun]=useState('')
 const [composerOpen,setComposerOpen]=useState(false)
 const providers=useRemote<Provider[]>(composerOpen?'/api/providers':null,[])
 const [filter,setFilter]=useState('all'),[query,setQuery]=useState(''),[limit,setLimit]=useState(60)
 const filters=[['all',tr('전체','All')],['active',tr('진행 중','In progress')],['attention',tr('확인 필요','Needs attention')],['complete',tr('완료','Completed')],['stopped',tr('중단','Stopped')]]
 const needle=query.trim().toLocaleLowerCase()
 const matching=newestFirst(jobs.value.filter(job=>(filter==='all'||category(job)===filter)&&String(job.input?.goal||job.input?.prompt||'').toLocaleLowerCase().includes(needle)))
 const sdkMatching=[...sdkRuns.value].filter(run=>(filter==='all'||sdkRunCategory(run.status)===filter)&&String(run.instruction||'').toLocaleLowerCase().includes(needle))
  .sort((a,b)=>String(b.createdAt||'').localeCompare(String(a.createdAt||'')))
 // SDK records already stream through the application's scoped SSE bridge.
 // Polling here doubles requests, races with event refreshes and continues
 // spending resources on a screen that already has durable notifications.
 useEffect(()=>{
  if(composerOpen&&selectedSdkRun)document.getElementById('tasks-new-task')?.scrollIntoView({block:'start',behavior:'smooth'})
 },[composerOpen,selectedSdkRun])
 const openSdkRun=(id:string)=>{setSelectedSdkRun(id);setComposerOpen(true)}
 return <PageContainer>
  <header className="mb-5 flex flex-wrap items-start justify-between gap-3"><div><h1 className="text-2xl font-semibold text-ink">{tr('맡긴 작업','Your tasks')}</h1><p className="mt-1 text-sm text-muted">{tr('진행 상태와 완료된 결과를 확인하세요.','Follow task progress and review completed results.')}</p></div><div className="flex flex-wrap items-center gap-2"><Button type="button" variant="primary" aria-expanded={composerOpen} aria-controls="tasks-new-task" onClick={()=>{if(!composerOpen)setSelectedSdkRun('');setComposerOpen(open=>!open)}}>{composerOpen?<X size={15}/>:<Plus size={15}/>} {composerOpen?tr('닫기','Close'):tr('새 작업','New task')}</Button><Button onClick={()=>void jobs.reload()} disabled={jobs.refreshing}><RefreshCw size={15}/>{tr('새로고침','Refresh')}</Button></div></header>
  {composerOpen&&<section id="tasks-new-task" aria-label={tr('자동 작업 상세','Autonomous task details')} className="mb-6"><Notice message={providers.error} onRetry={()=>void providers.reload()} retrying={providers.refreshing}/><NativeAgentPanel providers={providers.value} openRunId={selectedSdkRun||undefined} onRunChanged={()=>void Promise.all([sdkRuns.reload(),jobs.reload()])}/></section>}
  <nav aria-label={tr('작업 상태','Task status')} className="mb-4 flex flex-wrap gap-2">{filters.map(([id,label])=><Button key={id} variant={filter===id?'primary':'secondary'} onClick={()=>{setFilter(id);setLimit(60)}}>{label}{id==='all'?` (${jobs.value.length+sdkRuns.value.length})`:''}</Button>)}</nav>
  <div className="mb-5 max-w-xl"><TextInput aria-label={tr('작업 검색','Search tasks')} placeholder={tr('맡긴 내용으로 검색','Search task descriptions')} value={query} onChange={event=>{setQuery(event.target.value);setLimit(60)}}/></div>
  <Notice message={jobs.error} onRetry={()=>void jobs.reload()}/>
  <section aria-label={tr('자동 실행 기록','Autonomous task history')} className="mb-6">
   <div className="mb-3 flex flex-wrap items-center justify-between gap-2"><h2 className="text-sm font-semibold">{tr('자동 실행 기록','Autonomous task history')} ({sdkMatching.length})</h2><Button type="button" variant="ghost" size="sm" onClick={()=>void sdkRuns.reload()} disabled={sdkRuns.refreshing}><RefreshCw size={13}/>{tr('기록 새로고침','Refresh runs')}</Button></div>
   <Notice message={sdkRuns.error} onRetry={()=>void sdkRuns.reload()} retrying={sdkRuns.refreshing}/>
   {sdkRuns.loading&&<p role="status" className="my-3 text-xs text-muted">{tr('실행 기록을 불러오는 중…','Loading run history…')}</p>}
   <div className="grid gap-3">{sdkMatching.slice(0,limit).map(run=><SdkRunCard key={run.id} run={run} onOpen={()=>openSdkRun(run.id)}/>)}</div>
  </section>
  <div className="grid gap-4">{matching.slice(0,limit).map(job=><JobWorkflowCard key={job.id} job={job} onChanged={()=>void jobs.reload()}/>)}</div>
  {!jobs.loading&&!sdkRuns.loading&&!jobs.error&&!sdkRuns.error&&!matching.length&&!sdkMatching.length&&<section className="rounded-2xl border border-divider bg-surface p-8 text-center"><Activity className="mx-auto mb-3 text-muted"/><h2 className="font-semibold">{tr('표시할 작업이 없습니다.','No tasks to show.')}</h2><p className="mt-1 text-sm text-muted">{tr('대화나 그룹에서 작업을 맡기면 여기에 표시됩니다.','Tasks started from a conversation or group appear here.')}</p></section>}
  {(matching.length>limit||sdkMatching.length>limit)&&<Button className="mt-4" onClick={()=>setLimit(n=>n+60)}>{tr('더 보기','Load more')}</Button>}
  <TeamWorkflowPanel/>
 </PageContainer>
}
