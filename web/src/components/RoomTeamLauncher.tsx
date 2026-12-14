import {useEffect,useRef,useState,type FormEvent} from 'react'
import {AlertCircle,ArrowRight,Clock3,LoaderCircle,RefreshCw,Settings2,ShieldCheck,UsersRound} from 'lucide-react'
import {post} from '../api'
import {Button,SelectInput,TextArea} from './Primitives'
import {Notice,refresh,useRemote} from './UI'
import {TeamWorkflowPanel} from './TeamWorkflowPanel'
import {useLocale} from '../i18n'
import {tx} from '../i18n/uiExtra'

type Launch={id:string;roomId:string;sessionId:string;status:'planning'|'queued'|'failed'|'uncertain';goal:string;maxParallel:number;jobId?:string|null;error?:string|null}
type PendingLaunch={goal:string;maxParallel:number;requestId:string}
const sectionNumberCls='inline-grid size-9 shrink-0 place-items-center rounded-xl bg-divider-quiet text-ui-body font-[750] text-brand-warm'
const storageKey=(roomId:string)=>'dominion.room.team.launch.'+roomId
const pendingKey=(roomId:string)=>'dominion.room.team.pending.'+roomId
function readPending(roomId:string):PendingLaunch|null{
 try{
  const p=JSON.parse(localStorage.getItem(pendingKey(roomId))||'null') as Partial<PendingLaunch>|null
  if(p&&typeof p.goal==='string'&&p.goal.length>0&&p.goal.length<=4000&&
   typeof p.requestId==='string'&&/^[\da-f-]{36}$/i.test(p.requestId)&&
   typeof p.maxParallel==='number'&&p.maxParallel>=1&&p.maxParallel<=4)
   return {goal:p.goal,maxParallel:p.maxParallel,requestId:p.requestId}
 }catch{}
 return null
}

/** Room-native Team composer. Always an explicit user action; not a new agent
 * executor. Server persists the nonce before paid planning and owns the DAG. */
export function RoomTeamLauncher({roomId,sessionId,participantCount,agents,toolsEnabled,onEnableTools,active}:{
 roomId:string;sessionId?:string;participantCount:number;agents:{id:string;name:string}[];toolsEnabled:boolean;
 onEnableTools:()=>Promise<void>;active:boolean
}){
 useLocale()
 const restored=useRef(readPending(roomId))
 const [goal,setGoal]=useState(restored.current?.goal||'')
 const [parallel,setParallel]=useState(restored.current?.maxParallel||3)
 const [requestId,setRequestId]=useState<string|null>(restored.current?.requestId||null)
 const [recovered,setRecovered]=useState(Boolean(restored.current))
 const [launchId,setLaunchId]=useState<string|null>(()=>{
  try{return localStorage.getItem(storageKey(roomId))}catch{return null}
 })
 const [busy,setBusy]=useState(false)
 const inFlight=useRef(false)
 const [error,setError]=useState('')
 const endpoint=launchId?'/api/rooms/'+encodeURIComponent(roomId)+'/team-launches/'+encodeURIComponent(launchId):null
 const launch=useRemote<Launch>(endpoint,{id:'',roomId,sessionId:sessionId||'',status:'planning',goal:'',maxParallel:3})
 useEffect(()=>{
  if(!active||!launchId||launch.value.status!=='planning'||launch.error)return
  const timer=setInterval(()=>void launch.reload(),2000)
  return()=>clearInterval(timer)
 },[active,launchId,launch.value.status,launch.error,launch.reload])
 useEffect(()=>{
  if(launch.value.status==='queued'&&launch.value.jobId)refresh('/api/jobs')
 },[launch.value.status,launch.value.jobId])
 const start=async(event:FormEvent)=>{
  event.preventDefault()
  const trimmed=goal.trim()
  if(!trimmed||!toolsEnabled||inFlight.current)return
  inFlight.current=true;setBusy(true);setError('')
  const id=requestId||crypto.randomUUID()
  setRequestId(id)
  try{localStorage.setItem(pendingKey(roomId),JSON.stringify({
   goal:trimmed,maxParallel:parallel,requestId:id
  }))}catch{}
  try{
   const result=await post<Launch>('/api/rooms/'+encodeURIComponent(roomId)+'/team-launches',{
    goal:trimmed,maxParallel:parallel,clientRequestId:id,
   })
   setLaunchId(result.id)
   try{
    localStorage.setItem(storageKey(roomId),result.id)
    localStorage.removeItem(pendingKey(roomId))
   }catch{}
   setRecovered(false);setRequestId(null);setGoal('')
   refresh('/api/jobs')
  }catch(e){setError((e as Error).message)}
  finally{inFlight.current=false;setBusy(false)}
 }
 const failed=launch.value.status==='failed'||launch.value.status==='uncertain'
 const clearPending=()=>{
  try{localStorage.removeItem(pendingKey(roomId))}catch{}
  setRequestId(null);setRecovered(false)
 }
 const lastLaunchReady=Boolean(launchId&&!launch.loading&&!launch.error)
 return <div className="flex min-w-0 flex-col gap-6 text-ink-soft max-[640px]:gap-5">
  <section className="rounded-2xl border border-divider-strong bg-surface-hover px-[19px] py-[17px] max-[640px]:p-[15px]" aria-label={tx('roomteam.room.team.members.498c0d')}>
   <div className="flex items-center justify-between gap-3">
    <div className="flex items-center gap-2"><UsersRound size={18} className="text-brand-warm"/>
     <strong className="text-ui-base">{tx('roomteam.available.room.agents.02c774')}</strong>
    </div>
    <span className="rounded-full bg-white px-3 py-1 text-ui-xs font-semibold text-muted-strong">
     {tx('roomteam.v0.members.e1611e', {v0: participantCount})}
    </span>
   </div>
   <p className="mt-1 text-ui-xs !leading-5 text-muted">{tx('roomteam.the.lead.picks.suitable.agents.from.8a792b')}</p>
   <div className="mt-3.5 flex flex-wrap gap-[7px]">
    {agents.map(agent=><span className="inline-flex min-h-[31px] max-w-full items-center truncate rounded-full border border-divider-strong bg-surface px-[11px] py-[5px] text-ui-xs font-semibold text-ink-muted" key={agent.id} title={agent.name}>{agent.name}</span>)}
   </div>
  </section>
  <section className="space-y-4" aria-label={tx('roomteam.assign.work.0e1ffb')}>
   <div className="flex items-center gap-3">
    <span className={sectionNumberCls}>1</span>
    <div><h3 className="text-ui-body font-bold">{tx('roomteam.describe.the.result.you.want.2e6bfd')}</h3>
     <p className="text-ui-xs text-muted">{tx('roomteam.say.what.should.be.done.and.dfc949')}</p>
    </div>
   </div>
   {!toolsEnabled&&<div className="flex flex-wrap items-center gap-[13px] rounded-[13px] border border-brand-wash bg-surface-soft p-3.5 text-brand-deep max-[640px]:items-start" role="status">
    <ShieldCheck size={20} className="shrink-0 text-status-warning-ink"/>
    <div className="min-w-0 flex-1">
     <strong className="text-ui-sm">{tx('roomteam.tool.access.is.off.5e60f8')}</strong>
     <p className="mt-1 text-ui-xs !leading-5">{tx('roomteam.allow.this.room.to.use.its.9cc948')}</p>
    </div>
    <Button size="sm" variant="secondary" className="!min-h-10 shrink-0" onClick={()=>void onEnableTools()}>
     {tx('roomteam.enable.tools.39efa4')}
    </Button>
   </div>}
   {recovered&&requestId&&<p role="status" className="rounded-lg bg-status-warning-surface px-3 py-2 text-ui-xs !leading-5 text-status-warning-ink">
    {tx('roomteam.a.previous.attempt.may.have.reached.49ac08')}
   </p>}
   <form className="space-y-3" onSubmit={event=>void start(event)}>
    <label className="block text-ui-sm font-semibold" htmlFor={'team-goal-'+roomId}>
     {tx('roomteam.task.description.dc7ba8')}
    </label>
    <TextArea id={'team-goal-'+roomId} rows={4} maxLength={4000} value={goal} autoFocus
     onChange={e=>{setGoal(e.target.value);clearPending()}} disabled={busy}
     placeholder={tx('roomteam.example.find.the.cause.of.these.3f8461')}
     className="!min-h-28 !rounded-xl !bg-white !px-4 !py-3 !text-ui-base !leading-6"/>
    <details className="group rounded-xl border border-divider-strong bg-surface-soft px-[15px] py-3">
     <summary className="flex min-h-7 cursor-pointer list-none items-center gap-2 text-ui-sm font-semibold text-muted-strong after:ml-1.5 after:text-ui-emphasis after:leading-none after:transition-transform after:duration-150 after:content-['⌄'] group-open:after:rotate-180 motion-reduce:after:transition-none focus-visible:outline-2 focus-visible:outline-offset-2 [&::-webkit-details-marker]:hidden">
      <Settings2 size={16}/>{tx('roomteam.execution.settings.291042')}
      <span className="ml-auto text-ui-xs font-normal">{tx('roomteam.v0.concurrent.tasks.f8ada9', {v0: parallel})}</span>
     </summary>
     <div className="mt-3 border-t border-divider pt-3">
      <label className="flex flex-wrap items-center justify-between gap-3 text-ui-sm text-ink-stone">
       <span><strong>{tx('roomteam.concurrent.tasks.6cc81e')}</strong>
        <small className="mt-1 block text-ui-xs text-muted">
         {tx('roomteam.1.4.tasks.at.once.the.708f59')}</small>
       </span>
       <SelectInput aria-label={tx('roomteam.concurrent.tasks.6cc81e')} className="!w-24 !py-2 !text-ui-sm"
        value={parallel} disabled={busy} onChange={e=>{setParallel(Number(e.target.value));clearPending()}}>
        {[1,2,3,4].map(n=><option key={n} value={n}>{n}</option>)}
       </SelectInput>
      </label>
     </div>
    </details>
    <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
     <p className="text-ui-xs !leading-5 text-muted">
      {tx('roomteam.up.to.8.steps.existing.budget.cbd4b8')}
     </p>
     <Button variant="primary" type="submit" className="!min-h-11 !px-5 !text-ui-base"
      disabled={busy||!toolsEnabled||!sessionId||!goal.trim()}>
      {busy?<LoaderCircle size={17} className="animate-spin"/>:<ArrowRight size={18}/>}
      {busy?(tx('roomteam.starting.task.098a36')):(tx('roomteam.start.collaboration.89aefe'))}
     </Button>
    </div>
   </form>
  </section>
  <section className="border-t border-divider pt-6" aria-label={tx('roomteam.tasks.and.outcomes.249796')}>
   <header className="flex flex-wrap items-center justify-between gap-3">
    <div className="flex items-center gap-3">
     <span className={sectionNumberCls}>2</span>
     <div><h3 className="text-ui-body font-bold">{tx('roomteam.progress.and.results.dd28c1')}</h3>
      <p className="text-ui-xs text-muted">{tx('roomteam.each.agent.s.work.appears.below.a3a77a')}</p>
     </div>
    </div>
    {launchId&&<Button size="sm" variant="secondary" className="!min-h-9 !text-ui-xs" onClick={()=>void launch.reload()} disabled={launch.loading}>
     <RefreshCw size={15}/>{tx('sdkreg.refresh.0aca6b')}
    </Button>}
   </header>
   <Notice message={error||launch.error}/>
   {lastLaunchReady&&<div role="status" className={'mt-4 flex items-start gap-3 rounded-xl border p-3.5 '+(failed?'border-brand-wash bg-surface-muted text-brand-deep':'border-divider-strong bg-surface-soft text-brand-warm')}>
    {launch.value.status==='planning'?<LoaderCircle size={19} className="shrink-0 animate-spin"/>:
     failed?<AlertCircle size={19} className="shrink-0"/>:<Clock3 size={19} className="shrink-0"/>}
    <div className="min-w-0">
     <strong className="block text-ui-sm">{launch.value.status==='planning'?(tx('roomteam.making.the.task.plan.0fc2e6')):
      launch.value.status==='uncertain'?(tx('roomteam.planning.status.is.uncertain.19d7d7')):
      failed?(tx('roomteam.could.not.start.the.task.f01900')):(tx('roomteam.work.has.been.queued.16c4ae'))}</strong>
     {failed?<p role="alert" className="mt-1 text-ui-xs !leading-5">{launch.value.error||tx('roomteam.could.not.create.the.work.plan.56f288')}</p>:
      <p className="mt-1 text-ui-xs !leading-5">{launch.value.status==='planning'
       ?(tx('roomteam.planning.may.use.the.selected.model.bd4b5b'))
       :(tx('roomteam.queued.is.not.the.same.as.cce58e'))}</p>}
     {launch.value.status==='uncertain'&&<p className="mt-1 text-ui-xs">{tx('roomteam.review.the.previous.call.before.trying.e22a6b')}</p>}
    </div>
   </div>}
   {launchId&&launch.loading&&<p role="status" className="flex items-center gap-2 text-ui-xs text-muted">
    <LoaderCircle size={15} className="animate-spin"/>{tx('roomteam.loading.saved.task.218919')}
   </p>}
   <TeamWorkflowPanel filterSessionId={sessionId} agentNames={Object.fromEntries(agents.map(a=>[a.id,a.name]))}/>
  </section>
 </div>
}
