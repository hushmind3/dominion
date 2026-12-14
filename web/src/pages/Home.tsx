import {Activity,ArrowRight,MessageSquare,Workflow} from 'lucide-react'
import {Button,PageContainer} from '../components/Primitives'
import {NativeAgentPanel} from '../components/NativeAgentPanel'
import {ControlInboxPanel} from '../components/StageHijPanels'
import {useRemote} from '../components/UI'
import {StatusPill} from '../components/StatusPill'
import {t,useLocale,formatDateTime,jobKindLabel} from '../i18n'
import {tx} from '../i18n/uiExtra'
import type {Agent,ChatSession,Provider} from '../api'
type Destination='chat'|'models'|'agents'|'rooms'|'memory'|'operations'
export function HomePage({navigate,pendingApprovals=0}:{navigate:(page:Destination,sessionId?:string)=>void;pendingApprovals?:number}){
 useLocale()
 const sessions=useRemote<ChatSession[]>('/api/sessions',[])
 const providers=useRemote<Provider[]>('/api/providers',[])
 const agents=useRemote<Agent[]>('/api/agents',[])
 const jobs=useRemote<any[]>('/api/jobs?overview=1&limit=256',[])
 const recentChats=[...sessions.value].filter(s=>!s.roomId)
  .sort((a,b)=>String(b.updatedAt||b.createdAt||'').localeCompare(String(a.updatedAt||a.createdAt||''))).slice(0,4)
 const dashboardError=[sessions.error,providers.error,agents.error,jobs.error].find(Boolean)
 const dashboardLoading=[sessions,providers,agents,jobs].some(item=>item.loading)
 const reloadDashboard=()=>void Promise.all([sessions.reload(),providers.reload(),agents.reload(),jobs.reload()]);
 const recent=[...jobs.value].sort((a,b)=>String(b.createdAt||'').localeCompare(String(a.createdAt||''))).slice(0,6)
 return <PageContainer className="!py-5">
  <div className="mb-4 flex flex-nowrap items-center justify-between gap-3"><h1 className="m-0 text-ui-subtitle font-bold tracking-tight">{t('dashboard.title')}</h1><Button type="button" variant="primary" onClick={()=>navigate('chat')} className="flex h-8 items-center gap-2 rounded-lg px-3 text-ui-tiny font-semibold"><MessageSquare size={14}/> {t('dashboard.openChat')} <ArrowRight size={13}/></Button></div>
  {pendingApprovals>0&&<div role="status" className="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-divider-warm bg-surface px-4 py-3 text-ui-xs">
   <span className="inline-flex items-center gap-2 font-semibold text-ink"><Activity size={16} aria-hidden="true"/>{t('dashboard.pendingApprovals',{count:pendingApprovals})}</span>
   <Button type="button" onClick={()=>navigate('operations')} className="inline-flex items-center gap-1 text-ui-xs font-semibold text-brand">
    {t('dashboard.reviewApprovals')} <ArrowRight size={14}/>
   </Button>
  </div>}
  {dashboardError&&<div role="alert" className="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-divider bg-status-danger-surface px-4 py-3 text-ui-xs text-status-danger"><span>{t('dashboard.loadError')}</span><Button type="button" onClick={reloadDashboard} className="rounded-lg border border-divider px-3 py-1.5 text-ui-xs font-semibold hover:bg-white">{t('dashboard.reload')}</Button></div>}
  {dashboardLoading&&!dashboardError&&<p role="status" className="mb-3 text-ui-tiny text-muted">{t('dashboard.loading')}</p>}
  {recentChats.length>0&&<section className="mt-4 rounded-xl border border-divider bg-white"><div className="border-b border-divider-soft px-4 py-3"><h2 className="text-ui-sm font-bold">{t('dashboard.recentChats')}</h2><p className="mt-1 text-ui-tiny text-muted">{t('dashboard.recentChats.desc')}</p></div><div className="grid gap-1 p-2 sm:grid-cols-2">{recentChats.map(chat=><Button key={chat.id} type="button" onClick={()=>navigate('chat',chat.id)} className="flex min-w-0 items-center gap-3 rounded-lg px-3 py-3 text-left hover:bg-surface-soft"><MessageSquare size={16} className="shrink-0 text-brand-hover"/><span className="min-w-0 flex-1 truncate text-ui-xs font-semibold">{chat.title||t('chat.sessionTitle')}</span><ArrowRight size={14} className="shrink-0 text-muted"/></Button>)}</div></section>}
  <ControlInboxPanel/>
  <details className="mt-4 rounded-xl border border-divider bg-white px-4 py-3"><summary className="cursor-pointer text-ui-sm font-bold">{tx('common.more')}</summary><NativeAgentPanel providers={providers.value}/></details>
  <section className="mt-4 rounded-xl border border-divider bg-white">
   <div className="flex items-center justify-between border-b border-divider-soft px-4 py-3"><h2 className="text-ui-sm font-bold">{t('dashboard.recent')}</h2><Button type="button" onClick={()=>navigate('operations')} className="flex items-center gap-1 text-ui-tiny font-medium text-brand">{t('dashboard.recent.all')} <ArrowRight size={13}/></Button></div>
   {recent.length?<div className="divide-y divide-divider-soft">{recent.map(job=><div key={job.id} className="flex items-center gap-3 px-4 py-3"><Workflow size={15} className="text-muted"/><div className="min-w-0 flex-1"><div className="truncate text-ui-xs font-semibold">{job.input?.goal||job.input?.prompt||t('dashboard.jobFallback')}</div><div className="mt-1 text-ui-micro text-muted">{jobKindLabel(job.kind)} · {job.createdAt?formatDateTime(job.createdAt):''}</div></div><StatusPill status={job.status} /></div>)}</div>:<div className="flex items-center justify-center px-4 py-4 text-ui-xs text-muted">{t('dashboard.recent.empty')}</div>}
  </section>
 </PageContainer>
}
