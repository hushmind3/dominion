import {Activity,ArrowRight,Bot,CheckCircle2,Cpu,FolderOpen,MessageSquare,Play,RadioTower,Workflow} from 'lucide-react'
import {Button,PageContainer} from '../components/Primitives'
import {ExecutionMonitor} from '../components/ExecutionMonitor'
import {NativeAgentPanel} from '../components/NativeAgentPanel'
import {useRemote} from '../components/UI'
import {StatusPill} from '../components/StatusPill'
import {t,useLocale,formatDateTime,jobKindLabel} from '../i18n'
import type {Agent,ChatSession,Provider} from '../api'
type Destination='chat'|'models'|'agents'|'rooms'|'connections'|'memory'|'activity'
export function HomePage({navigate,pendingApprovals=0}:{navigate:(page:Destination,sessionId?:string)=>void;pendingApprovals?:number}){
 useLocale()
 const sessions=useRemote<ChatSession[]>('/api/sessions',[])
 const providers=useRemote<Provider[]>('/api/providers',[])
 const agents=useRemote<Agent[]>('/api/agents',[])
 const jobs=useRemote<any[]>('/api/jobs?overview=1&limit=256',[])
 const channels=useRemote<any[]>('/api/channels',[])
 const runtime=useRemote<any>('/api/model-library/runtime',{status:'idle'})
 const enabledProviders=providers.value.filter(p=>p.enabled!==false)
 const authenticatedProviders=enabledProviders.filter((p:any)=>p.hasKey||p.local).length
 const recentChats=[...sessions.value].filter(s=>!s.roomId)
  .sort((a,b)=>String(b.updatedAt||b.createdAt||'').localeCompare(String(a.updatedAt||a.createdAt||''))).slice(0,4)
 const dashboardError=[sessions.error,providers.error,agents.error,jobs.error,channels.error,runtime.error].find(Boolean)
 const dashboardLoading=[sessions,providers,agents,jobs,channels,runtime].some(item=>item.loading)
 const reloadDashboard=()=>void Promise.all([sessions.reload(),providers.reload(),agents.reload(),jobs.reload(),channels.reload(),runtime.reload()]);
 const recent=[...jobs.value].sort((a,b)=>String(b.createdAt||'').localeCompare(String(a.createdAt||''))).slice(0,6)
 const busy=jobs.value.filter(j=>['queued','running','planning','reviewing','repairing'].includes(j.status)).length
 const metrics=[
  {name:'dashboard.metric.chat',value:sessions.value.length,icon:MessageSquare,page:'chat' as const},
  {name:'dashboard.metric.providers',value:enabledProviders.length,icon:Cpu,page:'models' as const},
  {name:'dashboard.metric.agents',value:agents.value.length,icon:Bot,page:'agents' as const},
  {name:'dashboard.metric.jobs',value:busy,icon:Activity,page:'activity' as const}
 ]
 const shortcuts=[
  {title:'dashboard.shortcut.chat',desc:'dashboard.shortcut.chat.desc',icon:MessageSquare,page:'chat' as const},
  {title:'dashboard.shortcut.models',desc:'dashboard.shortcut.models.desc',icon:Cpu,page:'models' as const},
  {title:'dashboard.shortcut.agents',desc:'dashboard.shortcut.agents.desc',icon:Bot,page:'agents' as const}
 ]
 return <PageContainer className="!max-w-[1200px] !py-5">
  <div className="mb-5 flex flex-wrap items-end justify-between gap-3"><div><h1 className="m-0 text-ui-subtitle font-bold tracking-tight">{t('dashboard.title')}</h1><p className="mt-1 text-ui-xs text-muted">{t('dashboard.subtitle')}</p></div><Button type="button" variant="primary" onClick={()=>navigate('chat')} className="flex h-8 items-center gap-2 rounded-lg px-3 text-ui-tiny font-semibold"><MessageSquare size={14}/> {t('dashboard.openChat')} <ArrowRight size={13}/></Button></div>
  {pendingApprovals>0&&<div role="status" className="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-divider-warm bg-surface px-4 py-3 text-ui-xs">
   <span className="inline-flex items-center gap-2 font-semibold text-ink"><Activity size={16} aria-hidden="true"/>{t('dashboard.pendingApprovals',{count:pendingApprovals})}</span>
   <Button type="button" onClick={()=>navigate('activity')} className="inline-flex items-center gap-1 text-ui-xs font-semibold text-brand">
    {t('dashboard.reviewApprovals')} <ArrowRight size={14}/>
   </Button>
  </div>}
  {dashboardError&&<div role="alert" className="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-rose-200 bg-rose-50 px-4 py-3 text-ui-xs text-rose-700"><span>{t('dashboard.loadError')} {dashboardError}</span><Button type="button" onClick={reloadDashboard} className="rounded-lg border border-rose-200 px-3 py-1.5 text-ui-xs font-semibold hover:bg-white">{t('dashboard.reload')}</Button></div>}
  {dashboardLoading&&!dashboardError&&<p role="status" className="mb-3 text-ui-tiny text-muted">{t('dashboard.loading')}</p>}
  <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">{metrics.map(m=>{const Icon=m.icon;return <Button type="button" key={m.name} onClick={()=>navigate(m.page)} className="flex min-h-24 flex-col items-start rounded-xl border border-divider bg-white p-4 text-left transition-colors hover:border-divider-warm"><span className="flex w-full items-center justify-between text-ui-tiny text-muted">{t(m.name as any)}<Icon size={16} className="text-muted"/></span><strong className="mt-4 text-ui-heading font-bold leading-none tabular-nums text-ink">{m.value}</strong></Button>})}</div>
  <div className="mt-5 grid gap-4 lg:grid-cols-[minmax(0,1fr)_minmax(270px,.72fr)]">
   <section className="rounded-xl border border-divider bg-white">
    <div className="border-b border-divider-soft px-4 py-3"><h2 className="text-ui-sm font-bold">{t('dashboard.runNow')}</h2><p className="mt-1 text-ui-tiny text-muted">{t('dashboard.runNow.desc')}</p></div>
    <div className="grid grid-cols-1 gap-0 sm:grid-cols-2">{shortcuts.map(s=>{const Icon=s.icon;return <Button type="button" key={s.title} onClick={()=>navigate(s.page)} className="group flex items-center gap-3 border-b border-surface-cool px-4 py-4 text-left hover:bg-surface-soft sm:odd:border-r"><span className="grid size-9 place-items-center rounded-lg bg-surface-soft text-brand-hover"><Icon size={17}/></span><span className="min-w-0 flex-1"><span className="block text-ui-xs font-semibold">{t(s.title as any)}</span><small className="mt-1 block text-ui-tiny text-muted">{t(s.desc as any)}</small></span><ArrowRight size={14} className="text-divider-warm group-hover:text-brand"/></Button>})}</div>
   </section>
   <section className="rounded-xl border border-divider bg-white">
    <div className="border-b border-divider-soft px-4 py-3"><h2 className="text-ui-sm font-bold">{t('dashboard.connections')}</h2></div>
    <div className="divide-y divide-surface-cool px-4">
     <Button onClick={()=>navigate('models')} className="flex w-full items-center gap-3 py-3 text-left text-ui-xs"><Cpu size={16} className="text-muted"/><span className="flex-1">{t('dashboard.providers')}</span><span className="text-ui-tiny text-muted">{t('dashboard.providers.count',{count:enabledProviders.length,ready:authenticatedProviders})}</span><ArrowRight size={13}/></Button>
     <Button onClick={()=>navigate('models')} className="flex w-full items-center gap-3 py-3 text-left text-ui-xs"><Cpu size={16} className="text-muted"/><span className="flex-1">{t('dashboard.local')}</span><span className="text-ui-tiny text-muted">{runtime.value.status==='ready'?t('dashboard.local.ready',{engine:runtime.value.engine||'ready'}):t('dashboard.local.idle')}</span><ArrowRight size={13}/></Button>
     <Button onClick={()=>navigate('connections')} className="flex w-full items-center gap-3 py-3 text-left text-ui-xs"><RadioTower size={16} className="text-muted"/><span className="flex-1">{t('dashboard.channels')}</span><span className="text-ui-tiny text-muted">{t('dashboard.channels.count',{count:channels.value.length})}</span><ArrowRight size={13}/></Button>
     <Button onClick={()=>navigate('agents')} className="flex w-full items-center gap-3 py-3 text-left text-ui-xs"><Bot size={16} className="text-muted"/><span className="flex-1">{t('dashboard.agents')}</span><span className="text-ui-tiny text-muted">{t('dashboard.agents.count',{count:agents.value.length})}</span><ArrowRight size={13}/></Button>
    </div>
    <div className="m-4 mt-2 flex items-center gap-2 rounded-lg bg-surface-hover px-3 py-2 text-ui-tiny text-muted"><CheckCircle2 size={14}/> {t('dashboard.note')}</div>
   </section>
  </div>
  {recentChats.length>0&&<section className="mt-4 rounded-xl border border-divider bg-white"><div className="border-b border-divider-soft px-4 py-3"><h2 className="text-ui-sm font-bold">{t('dashboard.recentChats')}</h2><p className="mt-1 text-ui-tiny text-muted">{t('dashboard.recentChats.desc')}</p></div><div className="grid gap-1 p-2 sm:grid-cols-2">{recentChats.map(chat=><Button key={chat.id} type="button" onClick={()=>navigate('chat',chat.id)} className="flex min-w-0 items-center gap-3 rounded-lg px-3 py-3 text-left hover:bg-surface-soft"><MessageSquare size={16} className="shrink-0 text-brand-hover"/><span className="min-w-0 flex-1 truncate text-ui-xs font-semibold">{chat.title||t('chat.sessionTitle')}</span><ArrowRight size={14} className="shrink-0 text-muted"/></Button>)}</div></section>}
  <NativeAgentPanel providers={providers.value}/>
  <section className="mt-4 rounded-xl border border-divider bg-white">
   <div className="flex items-center justify-between border-b border-divider-soft px-4 py-3"><h2 className="text-ui-sm font-bold">{t('dashboard.recent')}</h2><Button type="button" onClick={()=>navigate('activity')} className="flex items-center gap-1 text-ui-tiny font-medium text-brand">{t('dashboard.recent.all')} <ArrowRight size={13}/></Button></div>
   {recent.length?<div className="divide-y divide-divider-soft">{recent.map(job=><div key={job.id} className="flex items-center gap-3 px-4 py-3"><Workflow size={15} className="text-muted"/><div className="min-w-0 flex-1"><div className="truncate text-ui-xs font-semibold">{job.input?.goal||job.input?.prompt||job.kind||t('dashboard.jobFallback')}</div><div className="mt-1 text-ui-micro text-muted">{jobKindLabel(job.kind)} · {job.createdAt?formatDateTime(job.createdAt):''}</div></div><StatusPill status={job.status} /></div>)}</div>:<div className="flex h-32 items-center justify-center text-ui-xs text-muted">{t('dashboard.recent.empty')}</div>}
  </section>
  <div className="mt-4"><ExecutionMonitor/></div>
 </PageContainer>
}
