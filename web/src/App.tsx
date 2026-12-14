import {OwnerProfileProvider} from './components/OwnerProfile'
import {Component,lazy,Suspense,useCallback,useEffect,useLayoutEffect,useState,type ReactNode} from 'react'
import {get} from './api'
import {classifyRefreshEvent,emptyRefreshScope,mergeRefreshScopes} from './refreshEvents'
import {subscribeDominionEvents} from './eventStream'
import {WorkspaceSidebar,allPages,legacyRoutes,type PageId} from './components/WorkspaceShell'
import {Menu} from 'lucide-react'
import {Button} from './components/Primitives'
import {useLocale} from './i18n'
import {tx} from './i18n/uiExtra'
const HomePage=lazy(()=>import('./pages/Home').then(module=>({default:module.HomePage})))
const MemoryPage=lazy(()=>import('./pages/Memory').then(module=>({default:module.MemoryPage})))
const ChatPage=lazy(()=>import('./pages/Chat').then(module=>({default:module.ChatPage})))
const ModelHub=lazy(()=>import('./pages/Models').then(module=>({default:module.ModelHub})))
const AgentsPage=lazy(()=>import('./pages/Agents').then(module=>({default:module.AgentsPage})))
const RoomsPage=lazy(()=>import('./pages/Rooms').then(module=>({default:module.RoomsPage})))
const MarketPage=lazy(()=>import('./pages/Market').then(module=>({default:module.MarketPage})))
const OperationsPage=lazy(()=>import('./pages/Operations').then(module=>({default:module.OperationsPage})))
// Right-click menu is invisible until invoked; keep it out of the entry chunk.
const ContextMenu=lazy(()=>import('./components/ContextMenu').then(module=>({default:module.ContextMenu})))


// A running tab retains the entry bundle from the moment it was opened.
// After "npm run build", lazy-loaded page chunks have new hashed URLs, while
// this tab still points at the removed ones. React.lazy alone cannot recover.
const loadedEntry = document.querySelector<HTMLScriptElement>('script[type="module"][src]')?.getAttribute('src') || ''
const loadedBundle = /\/assets\/[^/?]+\.js(?:\?|$)/.test(loadedEntry)
 ? new URL(loadedEntry, document.baseURI).pathname : ''
let reloadScheduled = false
let lastVersionCheck = 0
let versionCheck: Promise<void> | undefined

function reloadUpdatedUi() {
 if (reloadScheduled) return
 // If a new bundle is itself broken, show the recovery button instead of
 // trapping the browser in an endless reload loop.
 const key = 'dominion.ui.autoreload'
 try {
  const last = JSON.parse(sessionStorage.getItem(key) || 'null') as {entry:string;at:number}|null
  if (last?.entry === loadedBundle && Date.now()-last.at < 15000) return
  sessionStorage.setItem(key,JSON.stringify({entry:loadedBundle,at:Date.now()}))
 } catch {}
 reloadScheduled = true
 window.location.reload()
}

function checkForUpdatedUi() {
 if (!loadedBundle || reloadScheduled) return Promise.resolve()
 if (versionCheck) return versionCheck
 if (Date.now() - lastVersionCheck < 1500) return Promise.resolve()
 lastVersionCheck=Date.now()
 versionCheck=(async()=>{
  try{
   // The Rust server already sends no-cache. Check the actual HTML entry,
   // not an API status flag or a timestamp that changes on every request.
   const response=await fetch('/',{cache:'no-store',headers:{Accept:'text/html'},signal:AbortSignal.timeout(2500)})
   if (!response.ok || !response.headers.get('content-type')?.includes('text/html')) return
   const next=new DOMParser().parseFromString(await response.text(),'text/html')
   const nextEntry=next.querySelector<HTMLScriptElement>('script[type="module"][src]')?.getAttribute('src')
   if (!nextEntry || !/\/assets\/[^/?]+\.js(?:\?|$)/.test(nextEntry)) return
   const nextBundle=new URL(nextEntry,window.location.origin).pathname
   if (nextBundle!==loadedBundle) reloadUpdatedUi()
  }catch{
   // The API or frontend may be restarting; navigation must remain usable.
  }
 })().finally(()=>{versionCheck=undefined})
 return versionCheck
}

// Vite emits this for missing lazy page assets after a rebuild.
window.addEventListener('vite:preloadError',event=>{
 event.preventDefault()
 reloadUpdatedUi()
})

class PageLoadBoundary extends Component<{children:ReactNode},{failed:boolean}>{
 state={failed:false}
 static getDerivedStateFromError(){return {failed:true}}
 componentDidCatch(error:Error){
  if (/dynamically imported module|importing a module script|loading chunk|failed to fetch.*module|module script/i.test(error.message)) {
   reloadUpdatedUi()
  }
 }
 render(){
  if (!this.state.failed) return this.props.children
  return <div role="alert" className="m-6 max-w-lg rounded-xl border border-divider-strong bg-white p-6 text-sm text-ink-muted">
   <p className="mb-3 font-semibold">{tx('appshell.could.not.load.the.screen.an.update.may.91b35b')}</p>
   <button type="button" className="rounded-lg bg-brand px-4 py-2 font-semibold text-white" onClick={()=>window.location.reload()}>{tx('appshell.reopen.with.the.latest.screen.b1d90d')}</button>
  </div>
 }
}

function locationState(){
 const raw=window.location.hash.replace(/^#\/?/,'')
 const [name,query]=raw.split('?')
 const params=new URLSearchParams(query)
 // Retired screens redirect to the menu that absorbed them (no hidden pages).
 const page=(allPages.includes(name as PageId)?name:legacyRoutes[name]||'chat') as PageId
 return {page,session:params.get('session')||undefined,
  agent:params.get('agent')||undefined,provider:params.get('provider')||undefined,model:params.get('model')||undefined}
}
export default function App(){
 useLocale()
 const [{page,session,agent,provider,model},setRoute]=useState(locationState)
 const [chatRoute,setChatRoute]=useState(()=>{const route=locationState();return route.page==='chat'?route:{page:'chat' as PageId,session:undefined,agent:undefined,provider:undefined,model:undefined}})
 const [visited,setVisited]=useState(()=>({chat:locationState().page!=='rooms',rooms:locationState().page==='rooms'}))
 const [chatDraft,setChatDraft]=useState(0)
 const [navCollapsed,setNavCollapsed]=useState(()=>{try{return localStorage.getItem('dominion.nav.collapsed')==='1'}catch{return false}})
 const toggleNavCollapsed=useCallback(()=>setNavCollapsed(open=>{const next=!open;try{localStorage.setItem('dominion.nav.collapsed',next?'1':'0')}catch{}return next}),[])
 const [navOpen,setNavOpen]=useState(false)
 const [online,setOnline]=useState(false)
 const [running,setRunning]=useState(0)
 const [pending,setPending]=useState(0)
 const [needsYou,setNeedsYou]=useState(0)
 const [needsYouOldest,setNeedsYouOldest]=useState(0)
 const [recentDone,setRecentDone]=useState(0)
 const [recentFailed,setRecentFailed]=useState(0)
 const [queued,setQueued]=useState(0)
 useEffect(()=>{
  let live=true
  const load=()=>{void get<{branch:string;commit:string}>('/api/health')
   .then(()=>{if(live)setOnline(true)}).catch(()=>{})}
  load()
  const focus=()=>{if(document.visibilityState==='visible')load()}
  window.addEventListener('focus',focus)
  return()=>{live=false;window.removeEventListener('focus',focus)}
 },[])
 const navigate=useCallback((target:PageId,sessionId?:string)=>{
  const next='#/'+target+(sessionId?'?session='+encodeURIComponent(sessionId):'')
  if(window.location.hash!==next)window.history.pushState(null,'',next)
  setRoute(locationState())
  // Hash navigation stays immediate. Reload only when the server's built
  // entry changed; never block menu clicks on a network request.
  void checkForUpdatedUi()
 },[])
 useEffect(()=>{
  const sync=()=>setRoute(locationState())
  window.addEventListener('hashchange',sync)
  window.addEventListener('popstate',sync)
  return()=>{window.removeEventListener('hashchange',sync);window.removeEventListener('popstate',sync)}
 },[])
 useLayoutEffect(()=>{
  if(page==='chat'){setChatRoute({page,session,agent,provider,model});setVisited(previous=>previous.chat?previous:{...previous,chat:true})}
  if(page==='rooms'){setVisited(previous=>previous.rooms?previous:{...previous,rooms:true})}
 },[page,session,agent,provider,model])
 const returnToChat=useCallback(()=>{
  const params=new URLSearchParams()
  for(const key of ['session','agent','provider','model'] as const)if(chatRoute[key])params.set(key,chatRoute[key]!)
  const next='#/chat'+(params.size?'?'+params.toString():'')
  if(window.location.hash!==next)window.history.pushState(null,'',next)
  setRoute(locationState())
  void checkForUpdatedUi()
 },[chatRoute])
 const switchMode=useCallback((next:'chat'|'rooms')=>{if(next==='chat')returnToChat();else navigate('rooms')},[returnToChat,navigate])
 useEffect(()=>{
  const check=()=>{if(document.visibilityState==='visible')void checkForUpdatedUi()}
  window.addEventListener('focus',check)
  document.addEventListener('visibilitychange',check)
  return()=>{window.removeEventListener('focus',check);document.removeEventListener('visibilitychange',check)}
 },[])
 useEffect(()=>{
  let mounted=true
  const check=async()=>{
   try{
    const status=await get<{jobs?:number;queued?:number;needsYou?:number;needsYouOldestMinutes?:number|null;recentDone?:number;recentFailed?:number}>('/api/status')
    if(mounted){setOnline(true);setRunning(Number(status.jobs)||0);setNeedsYou(Number(status.needsYou)||0);setNeedsYouOldest(Number(status.needsYouOldestMinutes)||0);setRecentDone(Number(status.recentDone)||0);setRecentFailed(Number(status.recentFailed)||0);setQueued(Number(status.queued)||0)}
   }catch{if(mounted){setOnline(false);setRunning(0)}}
  }
  const approvals=async()=>{
   try{const data=await get<unknown[]>('/api/approvals');if(mounted)setPending(Array.isArray(data)?data.length:0)}
   catch{if(mounted)setPending(0)}
  }
  void check();void approvals()
  const poll=setInterval(()=>{void check()},12000)
  let refreshTimer:ReturnType<typeof setTimeout>|undefined
  let statusTimer:ReturnType<typeof setTimeout>|undefined
  let approvalsTimer:ReturnType<typeof setTimeout>|undefined
  let pendingRefresh=emptyRefreshScope()
  const scheduleStatus=()=>{
   if(statusTimer)return
   statusTimer=setTimeout(()=>{statusTimer=undefined;void check()},250)
  }
  const scheduleApprovals=()=>{
   if(approvalsTimer)return
   approvalsTimer=setTimeout(()=>{approvalsTimer=undefined;void approvals()},250)
  }
  const stopStream=subscribeDominionEvents(item=>{
   try{
    if(item.type==='stream_synced'||item.type==='stream_resync'){
     // Initial tail snapshot, restored DB or retention gap:
     // refresh all currently mounted HTTP views exactly once.
     window.dispatchEvent(new Event('dominion-refresh'))
     scheduleStatus()
     scheduleApprovals()
     return
    }
    if(item.type==='room_event'){
     window.dispatchEvent(new CustomEvent('dominion-room-event',{detail:item}))
     return
    }
    // Keep SSE records scoped to their consumers. A busy tool journal should
    // not re-fetch agents, providers or account connections on every receipt.
    const next=classifyRefreshEvent(item)
    if(next.targets.length||next.rooms.length||next.sessions.length){
     pendingRefresh=mergeRefreshScopes(pendingRefresh,next)
     refreshTimer ??= setTimeout(()=>{
      refreshTimer=undefined
      const batch=pendingRefresh
      pendingRefresh=emptyRefreshScope()
      window.dispatchEvent(new CustomEvent('dominion-data-change',{detail:batch}))
     },100)
    }
    if(item.type==='approval')scheduleApprovals()
    if(item.type==='job_event'||item.type==='goal_event'||item.type==='execution_event'
      ||(item.type==='record'&&item.kind==='job'))scheduleStatus()
   }catch{}
  })
  const shortcuts=(e:KeyboardEvent)=>{
   if((e.metaKey||e.ctrlKey)&&e.key===','){e.preventDefault();navigate('settings')}
   if(e.key==='Escape')setNavOpen(false)
  }
  window.addEventListener('keydown',shortcuts)
  return()=>{mounted=false;clearInterval(poll);clearTimeout(refreshTimer);clearTimeout(statusTimer);clearTimeout(approvalsTimer);stopStream();window.removeEventListener('keydown',shortcuts)}
 },[navigate])
 const go=useCallback((target:PageId,sessionId?:string)=>{setNavOpen(false);navigate(target,sessionId)},[navigate])
 return <OwnerProfileProvider><div className="flex h-dvh overflow-hidden bg-surface font-sans text-ink">
  <Suspense fallback={null}><ContextMenu/></Suspense>
  <WorkspaceSidebar page={page} open={navOpen} collapsed={navCollapsed} online={online}
   running={running} pending={pending} needsYou={needsYou} needsYouOldest={needsYouOldest} recentDone={recentDone} recentFailed={recentFailed} queued={queued} onNavigate={go}
   onNewChat={()=>{setChatDraft(draft=>draft+1);go('chat')}}
   onClose={()=>setNavOpen(false)} onToggleCollapsed={toggleNavCollapsed}
   onOpenSession={id=>navigate('chat',id)}/>
  <main className="flex h-dvh min-w-0 flex-1 flex-col [&_:where(h1)]:text-ui-heading [&_:where(h1)]:leading-[1.25] [&_:where(h1)]:tracking-[-.03em] [&_:where(h2)]:text-ui-xl [&_:where(h2)]:leading-[1.35] [&_:where(h2)]:tracking-[-.02em] [&_:where(h3)]:text-ui-body [&_:where(h3)]:leading-[1.45] [&_:where(p)]:leading-[1.65]">
   <div className="flex h-12 shrink-0 items-center gap-2 border-b border-divider bg-surface px-3 min-[520px]:hidden">
    <Button variant="ghost" size="icon" className="!size-11" aria-label={tx('appshell.open.menu.195da6')} aria-expanded={navOpen} aria-controls="dominion-sidebar" onClick={()=>setNavOpen(true)}><Menu size={18}/></Button>
    <span className="text-ui-sm font-bold">DOMINION</span>
    {pending>0&&<span className="ml-auto text-ui-micro font-semibold text-brand">{tx('appshell.v0.awaiting.approval.f5a4aa',{v0:pending})}</span>}
   </div>
   {visited.chat&&<div hidden={page!=='chat'} className="min-h-0 flex-1"><PageLoadBoundary><Suspense fallback={<div role="status" className="p-8 text-sm text-muted">{tx('appshell.loading.conversation.7f4f5f')}</div>}>
    <ChatPage key={chatDraft} active={page==='chat'} sessionId={chatRoute.session} initialAgent={chatRoute.agent} initialProvider={chatRoute.provider} initialModel={chatRoute.model} onSession={id=>{
     setChatRoute(previous=>({...previous,session:id}))
     if(locationState().page==='chat')navigate('chat',id)
    }} openModels={()=>navigate('models')} openSettings={()=>navigate('settings')} switchMode={switchMode}/>
   </Suspense></PageLoadBoundary></div>}
   {visited.rooms&&<div hidden={page!=='rooms'} className="min-h-0 flex-1 page-rooms"><PageLoadBoundary><Suspense fallback={<div role="status" className="p-8 text-sm text-muted">{tx('appshell.loading.conversation.7f4f5f')}</div>}><RoomsPage active={page==='rooms'} openSession={id=>navigate('chat',id)} openSettings={()=>navigate('settings')} switchMode={switchMode}/></Suspense></PageLoadBoundary></div>}
   {page!=='chat'&&page!=='rooms'&&<div className={'min-h-0 flex-1 overflow-y-auto bg-canvas '+(page==='market'?'flex flex-col overflow-hidden':'')} data-page={page}>
    <PageLoadBoundary key={page}><Suspense fallback={<div role="status" className="p-8 text-sm text-muted">{tx('appshell.loading.screen.95cd17')}</div>}>
     {page==='home'&&<HomePage navigate={navigate} pendingApprovals={pending}/>}
     {page==='memory'&&<MemoryPage/>}
     {page==='models'&&<ModelHub/>}
     {page==='agents'&&<AgentsPage/>}
     {page==='market'&&<MarketPage/>}
     {(page==='operations'||page==='settings')&&<OperationsPage section={page}/>}
    </Suspense></PageLoadBoundary>
   </div>}
  </main>
 </div></OwnerProfileProvider>
}
