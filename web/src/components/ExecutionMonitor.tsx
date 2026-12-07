import {useEffect,useState} from 'react'
import {Activity,Clock3,Play,RefreshCw,Square} from 'lucide-react'
import {post,type Agent} from '../api'
import {piWorkspace} from '../pi-web'
import {Button,SelectInput,TextArea} from './Primitives'
import {Panel,useRemote,refresh} from './UI'
import {StatusPill} from './StatusPill'
import {t,useLocale,formatDateTime} from '../i18n'
import {translateError} from '../i18n/errors'
import {piJobRunning,piJobSession,type PiProductJob} from '../features/piJobs'

export function ExecutionMonitor(){
 const en=useLocale()==='en'
 const jobs=useRemote<PiProductJob[]>('/api/jobs',[])
 const agents=useRemote<Agent[]>('/api/agents',[])
 const [prompt,setPrompt]=useState(''),[agentChoice,setAgentChoice]=useState(''),[info,setInfo]=useState('')
 const [selected,setSelected]=useState<string|null>(null),[busy,setBusy]=useState(false),[error,setError]=useState('')
 const runs=jobs.value.filter(job=>job.kind==='prompt'||job.kind==='team')
 const current=runs.find(job=>job.id===selected)||runs[0]
 const availableAgents=agents.value.filter(agent=>agent.id)
 const count=runs.filter(piJobRunning).length

 useEffect(()=>{
  const timer=setInterval(()=>{if(document.visibilityState==='visible')void jobs.reload()},3500)
  return()=>clearInterval(timer)
 },[jobs.reload])
 const execute=async()=>{
  if(!prompt.trim()||busy)return
  setBusy(true);setError('');setInfo('')
  try{
   const workspaceDir=await piWorkspace()
   const created=await post<PiProductJob>('/api/jobs',{kind:'prompt',input:{
    prompt:prompt.trim(),workspaceDir,toolsEnabled:true,
    ...(agentChoice?{agentId:agentChoice}:{}),
   }})
   setSelected(created.id)
   setPrompt('')
   setInfo(en?'Queued in the native Pi runtime':'순정 Pi 작업으로 등록했습니다.')
   await jobs.reload()
   refresh('/api/jobs')
  }catch(e){setError((e as Error).message)}
  finally{setBusy(false)}
 }
 const cancel=async()=>{
  if(!current||!piJobRunning(current)||busy)return
  setBusy(true);setError('')
  try{
   await post('/api/jobs/'+encodeURIComponent(current.id)+'/cancel',{})
   await jobs.reload()
   refresh('/api/jobs')
  }catch(e){setError((e as Error).message)}
  finally{setBusy(false)}
 }
 const session=current?piJobSession(current):undefined
 return <Panel className="mb-8 overflow-hidden">
  <div className="flex flex-wrap items-center justify-between gap-3 border-b border-divider px-5 py-4">
   <div className="flex items-center gap-3">
    <span className="grid size-10 place-items-center rounded-xl bg-ink text-white"><Activity size={20}/></span>
    <div><h2 className="m-0 text-lg font-bold text-ink">{t('em.title')}</h2><p className="m-0 text-xs text-muted">{en?'Actual Pi product job states':'실제 Pi 작업과 세션 실행 기록'}</p></div>
   </div>
   <div className="flex items-center gap-3"><span className="text-xs font-semibold text-[#5C544A]">{jobs.loading||jobs.error?'—':t('em.count',{count})}</span>
    <Button size="sm" variant="ghost" onClick={()=>void jobs.reload()}><RefreshCw size={14}/> {t('em.refresh')}</Button>
   </div>
  </div>
  <div className="border-b border-divider p-5">
   <label className="mb-2 block text-sm font-semibold text-ink-strong" htmlFor="pi-monitor-prompt">{t('em.instruction')}</label>
   <TextArea id="pi-monitor-prompt" rows={3} value={prompt} onChange={e=>setPrompt(e.target.value)} placeholder={t('em.placeholder')}/>
   <div className="mt-3 flex flex-wrap items-center gap-2">
    <SelectInput value={agentChoice} onChange={e=>setAgentChoice(e.target.value)} aria-label={t('em.agentAria')}>
     <option value="">{en?'Pi default agent':'Pi 기본 에이전트'}</option>
     {availableAgents.map(agent=><option key={agent.id} value={agent.id}>{agent.name}</option>)}
    </SelectInput>
    <Button variant="primary" disabled={busy||!prompt.trim()} onClick={()=>void execute()}><Play size={15}/> {t('em.run')}</Button>
   </div>
   {info&&<p role="status" className="mt-2 text-xs text-emerald-700">{info}</p>}
  </div>
  <div className="grid min-w-0 gap-4 p-5 lg:grid-cols-2">
   <div className="max-h-64 space-y-2 overflow-y-auto">
    {runs.map(job=><Button key={job.id} variant="ghost" onClick={()=>setSelected(job.id)}
     className={'!flex !w-full !items-center !justify-between !gap-2 !rounded-lg !border !px-3 !py-3 !text-left '+(current?.id===job.id?'!border-blue-300 !bg-brand-wash':'!border-divider')}>
      <span className="min-w-0">
       <strong className="block truncate text-xs text-ink-strong">{job.input?.prompt||job.id}</strong>
       <small className="block truncate text-[11px] text-muted">{piJobSession(job)||job.id}</small>
      </span>
      <StatusPill status={job.status}/>
     </Button>)}
    {jobs.loading&&<p role="status" className="py-8 text-center text-sm text-muted">{t('ops.loading')}</p>}
    {jobs.error&&<p role="status" className="py-8 text-center text-sm text-muted">{t('ops.dataUnavailable')}</p>}
    {!jobs.loading&&!jobs.error&&!runs.length&&<p className="py-8 text-center text-sm text-muted">{t('em.empty')}</p>}
   </div>
   <div className="min-w-0 border-t border-divider pt-4 lg:border-l lg:border-t-0 lg:pl-5 lg:pt-0">
    {jobs.loading&&!runs.length?<p role="status">{t('ops.loading')}</p>:jobs.error&&!runs.length?<p role="alert">{t('ops.dataUnavailable')}</p>:current?<>
     <div className="flex items-center justify-between gap-2"><h3 className="m-0 text-sm font-bold text-ink-strong">{t('em.detail')}</h3><StatusPill status={current.status}/></div>
     <div className="mt-3 grid grid-cols-2 gap-2 rounded-lg bg-surface-soft p-3 text-center">
      <div><strong className="block text-lg">{current.result?.calls??'—'}</strong><small className="text-[10px]">{en?'Pi response turns':'Pi 응답 턴'}</small></div>
      <div><strong className="block text-lg">{typeof current.result?.tokens==='number'?current.result.tokens.toLocaleString():'—'}</strong><small className="text-[10px]">{t('em.tokens')}</small></div>
     </div>
     <p className="mt-3 flex items-center gap-2 text-xs text-muted"><Clock3 size={13}/>{current.createdAt?formatDateTime(current.createdAt):'—'}</p>
     {current.result?.taskOutcome&&<p className="mt-2 text-xs text-muted">{current.result.taskOutcome==='succeeded'?'완료 조건 충족':current.result.taskOutcome==='failed'?'완료 조건 미충족':'독립 검증되지 않은 실행 결과'}</p>}
     {current.result?.text&&<p className="mt-3 whitespace-pre-wrap break-words text-xs">{current.result.text}</p>}
     {current.error&&<p role="alert" className="mt-2 break-words rounded-lg bg-amber-50 p-3 text-xs text-amber-800">{translateError(current.error)}</p>}
     <div className="mt-3 flex flex-wrap gap-2">
      {piJobRunning(current)&&<Button variant="danger" disabled={busy} onClick={()=>void cancel()}><Square size={14}/> {t('em.cancel')}</Button>}
      {session&&<a className="rounded-lg border border-divider px-3 py-2 text-xs underline" href={'#/chat?session='+encodeURIComponent(session)}>{en?'Open original Pi transcript':'실제 Pi 대화·도구 기록 열기'}</a>}
     </div>
    </>:<p className="text-sm text-muted">{t('em.idle')}</p>}
   </div>
  </div>
  {error&&<p role="alert" className="px-5 pb-4 text-xs text-rose-600">{translateError(error)}</p>}
 </Panel>
}
