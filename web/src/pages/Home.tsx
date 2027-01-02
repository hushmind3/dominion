import {Activity,ArrowRight,Bot,CheckCircle2,Cpu,FolderOpen,MessageSquare,Play,RadioTower,Sparkles,Workflow} from 'lucide-react'
import {Button,PageContainer} from '../components/Primitives'
import {ExecutionMonitor} from '../components/ExecutionMonitor'
import {NativeAgentPanel} from '../components/NativeAgentPanel'
import {useRemote} from '../components/UI'
import {useOwnerProfile} from '../components/OwnerProfile'
import {StatusPill} from '../components/StatusPill'
import {t,useLocale,formatDateTime,jobKindLabel} from '../i18n'
import type {Agent,ChatSession,Provider} from '../api'
type Destination='chat'|'agents'|'rooms'|'connections'|'memory'|'activity'
export function HomePage({navigate,pendingApprovals=0}:{navigate:(page:Destination,sessionId?:string)=>void;pendingApprovals?:number}){
 const en=useLocale()==='en'
 const {profile:ownerProfile}=useOwnerProfile()
 const sessions=useRemote<ChatSession[]>('/api/sessions',[])
 const providers=useRemote<Provider[]>('/api/providers',[])
 const agents=useRemote<Agent[]>('/api/agents',[])
 const jobs=useRemote<any[]>('/api/jobs?overview=1&limit=256',[])
 const channels=useRemote<any[]>('/api/channels',[])
 const runtime=useRemote<any>('/api/model-library/runtime',{status:'idle'})
 const enabledProviders=providers.value.filter(p=>p.enabled!==false)
 const authenticatedProviders=enabledProviders.filter((p:any)=>p.hasKey||p.local).length
 const recentChats=[...sessions.value].filter(s=>!s.roomId)
  .sort((a,b)=>String(b.updatedAt||b.createdAt||'').localeCompare(String(a.updatedAt||a.createdAt||''))).slice(0,6)
 const dashboardError=[sessions.error,providers.error,agents.error,jobs.error,channels.error,runtime.error].find(Boolean)
 const dashboardLoading=[sessions,providers,agents,jobs,channels,runtime].some(item=>item.loading)
 const reloadDashboard=()=>void Promise.all([sessions.reload(),providers.reload(),agents.reload(),jobs.reload(),channels.reload(),runtime.reload()]);
 const recent=[...jobs.value].sort((a,b)=>String(b.createdAt||'').localeCompare(String(a.createdAt||''))).slice(0,6)
 const busy=jobs.value.filter(j=>['queued','running','planning','reviewing','repairing'].includes(j.status)).length
 const metrics=[
  {name:'dashboard.metric.chat',value:sessions.value.length,icon:MessageSquare,page:'chat' as const},
  {name:'dashboard.metric.providers',value:enabledProviders.length,icon:Cpu,page:'connections' as const},
  {name:'dashboard.metric.agents',value:agents.value.length,icon:Bot,page:'agents' as const},
  {name:'dashboard.metric.jobs',value:busy,icon:Activity,page:'activity' as const}
 ]
 const shortcuts=[
  {title:'dashboard.shortcut.chat',desc:'dashboard.shortcut.chat.desc',icon:MessageSquare,page:'chat' as const},
  {title:'dashboard.shortcut.models',desc:'dashboard.shortcut.models.desc',icon:Cpu,page:'connections' as const},
  {title:'dashboard.shortcut.agents',desc:'dashboard.shortcut.agents.desc',icon:Bot,page:'agents' as const}
 ]
 const hello=ownerProfile.name&&ownerProfile.name!=='나'?(en?`Hi, ${ownerProfile.name}`:`${ownerProfile.name}님, 안녕하세요`):(en?'Hi, I am DOMINION':'안녕하세요, DOMINION입니다')
 return <PageContainer className="!max-w-[1080px] !py-6">
  {pendingApprovals>0&&<div role="status" className="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-divider-warm bg-surface px-4 py-3 text-ui-xs">
   <span className="inline-flex items-center gap-2 font-semibold text-ink"><Activity size={16} aria-hidden="true"/>{t('dashboard.pendingApprovals',{count:pendingApprovals})}</span>
   <Button type="button" onClick={()=>navigate('activity')} className="inline-flex items-center gap-1 text-ui-xs font-semibold text-brand">
    {t('dashboard.reviewApprovals')} <ArrowRight size={14}/>
   </Button>
  </div>}
  {dashboardError&&<div role="alert" className="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-rose-200 bg-rose-50 px-4 py-3 text-ui-xs text-rose-700"><span>{t('dashboard.loadError')} {dashboardError}</span><Button type="button" onClick={reloadDashboard} className="rounded-lg border border-rose-200 px-3 py-1.5 text-ui-xs font-semibold hover:bg-white">{t('dashboard.reload')}</Button></div>}
  {dashboardLoading&&!dashboardError&&<p role="status" className="mb-3 text-ui-tiny text-muted">{t('dashboard.loading')}</p>}
  <section className="home-hero" data-assistant-hero>
   <div className="flex flex-col gap-5 sm:flex-row sm:items-center">
    <div className="assistant-orb" aria-hidden="true"><Sparkles size={34}/></div>
    <div className="min-w-0 flex-1">
     <span className="assistant-hero-badge"><Sparkles size={11}/> DOMINION · {en?'Personal AI assistant':'개인 AI 비서'}</span>
     <h1 className="mt-3 !text-ui-heading font-bold tracking-[-.03em] text-ink">{hello}</h1>
     <p className="mt-2 max-w-2xl text-ui-sm leading-6 text-muted">{en?'Chat, ask for work, or just talk. Your conversations, memory and settings continue across PC and phone.':'수다도 떨고 일도 맡기세요. 대화·기억·설정이 PC와 휴대폰에서 그대로 이어집니다.'}</p>
     <div className="home-hero-actions">
      <Button type="button" variant="primary" onClick={()=>navigate('chat')} className="flex h-10 items-center gap-2 rounded-full px-5 text-ui-xs font-semibold"><MessageSquare size={15}/> {en?'Talk to DOMINION':'DOMINION과 대화하기'} <ArrowRight size={14}/></Button>
      <Button type="button" variant="secondary" onClick={()=>navigate('connections')} className="flex h-10 items-center gap-2 rounded-full px-4 text-ui-xs font-semibold"><Cpu size={15}/> {en?'Models & local AI':'모델·로컬 AI 설정'}</Button>
     </div>
    </div>
   </div>
  </section>
  {recentChats.length>0&&<section className="mt-6">
   <div className="mb-3 flex items-center justify-between gap-3 px-1"><div><h2 className="text-ui-sm font-bold text-ink">{t('dashboard.recentChats')}</h2><p className="mt-0.5 text-ui-tiny text-muted">{t('dashboard.recentChats.desc')}</p></div><Button type="button" variant="ghost" size="sm" onClick={()=>navigate('chat')}>{en?'Open chat':'채팅 열기'} <ArrowRight size={13}/></Button></div>
   <div className="grid gap-2 sm:grid-cols-2">{recentChats.map(chat=><Button key={chat.id} type="button" onClick={()=>navigate('chat',chat.id)} className="assistant-recent-card flex min-w-0 items-center gap-3 px-4 py-3 text-left transition-colors hover:border-divider-warm hover:bg-surface"><span className="grid size-9 shrink-0 place-items-center rounded-xl bg-brand-subtle text-brand-hover"><MessageSquare size={16}/></span><span className="min-w-0 flex-1 truncate text-ui-xs font-semibold text-ink-soft">{chat.title||t('chat.sessionTitle')}</span><ArrowRight size={14} className="shrink-0 text-muted"/></Button>)}</div>
  </section>}
  <details className="assistant-advanced mt-6" data-advanced-workspace>
   <summary>{en?'Advanced · workspace':'고급 · 작업 공간'}</summary>
   <div className="assistant-advanced-body">
    <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">{metrics.map(m=>{const Icon=m.icon;return <Button type="button" key={m.name} onClick={()=>navigate(m.page)} className="flex min-h-24 flex-col items-start rounded-xl border border-divider bg-white p-4 text-left transition-colors hover:border-divider-warm"><span className="flex w-full items-center justify-between text-ui-tiny text-muted">{t(m.name as any)}<Icon size={16} className="text-muted"/></span><strong className="mt-4 text-ui-heading font-bold leading-none tabular-nums text-ink">{m.value}</strong></Button>})}</div>
    <div className="mt-5 grid gap-4 lg:grid-cols-[minmax(0,1fr)_minmax(270px,.72fr)]">
     <section className="rounded-xl border border-divider bg-white">
      <div className="border-b border-divider-soft px-4 py-3"><h2 className="text-ui-sm font-bold">{t('dashboard.runNow')}</h2><p className="mt-1 text-ui-tiny text-muted">{t('dashboard.runNow.desc')}</p></div>
      <div className="grid grid-cols-1 gap-0 sm:grid-cols-2">{shortcuts.map(s=>{const Icon=s.icon;return <Button type="button" key={s.title} onClick={()=>navigate(s.page)} className="group flex items-center gap-3 border-b border-surface-cool px-4 py-4 text-left hover:bg-surface-soft sm:odd:border-r"><span className="grid size-9 place-items-center rounded-lg bg-surface-soft text-brand-hover"><Icon size={17}/></span><span className="min-w-0 flex-1"><span className="block text-ui-xs font-semibold">{t(s.title as any)}</span><small className="mt-1 block text-ui-tiny text-muted">{t(s.desc as any)}</small></span><ArrowRight size={14} className="text-divider-warm group-hover:text-brand"/></Button>})}</div>
     </section>
     <section className="rounded-xl border border-divider bg-white">
      <div className="border-b border-divider-soft px-4 py-3"><h2 className="text-ui-sm font-bold">{t('dashboard.connections')}</h2></div>
      <div className="divide-y divide-surface-cool px-4">
       <Button onClick={()=>navigate('connections')} className="flex w-full items-center gap-3 py-3 text-left text-ui-xs"><Cpu size={16} className="text-muted"/><span className="flex-1">{t('dashboard.providers')}</span><span className="text-ui-tiny text-muted">{t('dashboard.providers.count',{count:enabledProviders.length,ready:authenticatedProviders})}</span><ArrowRight size={13}/></Button>
       <Button onClick={()=>navigate('connections')} className="flex w-full items-center gap-3 py-3 text-left text-ui-xs"><Cpu size={16} className="text-muted"/><span className="flex-1">{t('dashboard.local')}</span><span className="text-ui-tiny text-muted">{runtime.value.status==='ready'?t('dashboard.local.ready',{engine:runtime.value.engine||'ready'}):t('dashboard.local.idle')}</span><ArrowRight size={13}/></Button>
       <Button onClick={()=>navigate('connections')} className="flex w-full items-center gap-3 py-3 text-left text-ui-xs"><RadioTower size={16} className="text-muted"/><span className="flex-1">{t('dashboard.channels')}</span><span className="text-ui-tiny text-muted">{t('dashboard.channels.count',{count:channels.value.length})}</span><ArrowRight size={13}/></Button>
       <Button onClick={()=>navigate('agents')} className="flex w-full items-center gap-3 py-3 text-left text-ui-xs"><Bot size={16} className="text-muted"/><span className="flex-1">{t('dashboard.agents')}</span><span className="text-ui-tiny text-muted">{t('dashboard.agents.count',{count:agents.value.length})}</span><ArrowRight size={13}/></Button>
      </div>
      <div className="m-4 mt-2 flex items-center gap-2 rounded-lg bg-surface-hover px-3 py-2 text-ui-tiny text-muted"><CheckCircle2 size={14}/> {t('dashboard.note')}</div>
     </section>
    </div>
    <NativeAgentPanel providers={providers.value}/>
    <section className="mt-4 rounded-xl border border-divider bg-white">
     <div className="flex items-center justify-between border-b border-divider-soft px-4 py-3"><h2 className="text-ui-sm font-bold">{t('dashboard.recent')}</h2><Button type="button" onClick={()=>navigate('activity')} className="flex items-center gap-1 text-ui-tiny font-medium text-brand">{t('dashboard.recent.all')} <ArrowRight size={13}/></Button></div>
     {recent.length?<div className="divide-y divide-divider-soft">{recent.map(job=><div key={job.id} className="flex items-center gap-3 px-4 py-3"><Workflow size={15} className="text-muted"/><div className="min-w-0 flex-1"><div className="truncate text-ui-xs font-semibold">{job.input?.goal||job.input?.prompt||job.kind||t('dashboard.jobFallback')}</div><div className="mt-1 text-ui-micro text-muted">{jobKindLabel(job.kind)} · {job.createdAt?formatDateTime(job.createdAt):''}</div></div><StatusPill status={job.status} /></div>)}</div>:<div className="flex h-32 items-center justify-center text-ui-xs text-muted">{t('dashboard.recent.empty')}</div>}
    </section>
    <div className="mt-4"><ExecutionMonitor/></div>
   </div>
  </details>
 </PageContainer>
}
