import {OwnerProfileEditor} from './OwnerProfile'
import {Compass,LibraryBig,MessageSquare,Settings2,UsersRound,Plus,Menu} from 'lucide-react'
import {Button} from './Primitives'
import {t,type LocaleKey,useLocale} from '../i18n'
import {conversationSwitchClass} from './chat/uiClasses'
import {lazy,Suspense} from 'react'
// The tray is status chrome below the nav; load it after first paint so the
// chat surface is not blocked on its code.
const BackgroundTray=lazy(()=>import('./BackgroundTray').then(module=>({default:module.BackgroundTray})))

export type PageId='home'|'chat'|'rooms'|'agents'|'models'|'market'|'memory'|'operations'|'settings'
type NavItem={id:PageId;label:LocaleKey;icon:typeof MessageSquare}
// Consumer IA (pickle/Muse pattern): chat first, group tab visible,
// explore + library, settings behind. Management screens (home, agents,
// models, operations) stay routable and are linked from inside settings,
// never competing with the chat on the main surface.
export const navigation:NavItem[]=[
 {id:'chat',label:'nav.chat',icon:MessageSquare},
 {id:'rooms',label:'nav.rooms',icon:UsersRound},
 {id:'market',label:'nav.market',icon:Compass},
 {id:'memory',label:'nav.memory',icon:LibraryBig},
]
export const bottomNavigation:NavItem[]=[
 {id:'settings',label:'nav.settings',icon:Settings2},
]
export const managementPages:PageId[]=['home','agents','models','operations']
export const allPages:PageId[]=[...navigation,...bottomNavigation].map(item=>item.id).concat(managementPages)
// Retired routes keep working as redirects to the screen that absorbed
// them; they are not pages of their own anymore.
export const legacyRoutes:Record<string,PageId>={
 extensions:'market',
 capabilities:'agents',
 connections:'models',
 activity:'operations',
}
export function WorkspaceSidebar({page,open,collapsed,online,running,pending,needsYou,needsYouOldest,recentDone,recentFailed,queued,onNavigate,onNewChat,onClose,onToggleCollapsed,onOpenSession}:{
 page:PageId;open:boolean;collapsed:boolean;online:boolean;running:number;pending:number;needsYou:number;needsYouOldest:number;recentDone:number;recentFailed:number;queued:number;
 onNavigate:(id:PageId)=>void;onNewChat:()=>void;onClose:()=>void;onToggleCollapsed:()=>void;
 onOpenSession:(id:string)=>void}){
 useLocale()
 void online
 const item=(entry:NavItem)=>{
  const Icon=entry.icon
  // Running work lives in the background tray; settings only badges
  // approvals waiting on the owner, so counts never double up.
  const count=entry.id==='settings'?pending:0
  const label=t(entry.label)
  return <Button variant="bare" key={entry.id} type="button"
   title={collapsed?label:undefined}
   aria-label={collapsed?label:undefined}
   aria-current={page===entry.id?'page':undefined}
   onClick={()=>onNavigate(entry.id)}
   className={[
    'group relative flex h-11 w-full items-center gap-3 rounded-xl px-3 text-left text-ui-sm transition-colors min-[520px]:h-9',
    collapsed?'md:justify-center md:gap-0 md:px-0':'',
    page===entry.id?'bg-surface-active font-semibold text-ink shadow-nav-active':'text-muted-strong hover:bg-surface-hover hover:text-ink',
   ].join(' ')}>
   <Icon size={15} strokeWidth={1.8} className="shrink-0"/>
   <span className={'min-w-0 flex-1 '+(collapsed?'md:hidden':'')}>{label}</span>
   {count>0&&<span className={'text-ui-micro font-semibold text-brand '+(collapsed?'md:absolute md:right-0.5 md:top-0.5':'')}>{count}</span>}
  </Button>
 }
 return <>
  {open&&<Button variant="bare" type="button" className="fixed inset-0 z-40 bg-ink/40 min-[520px]:hidden" aria-label={t('shell.menuClose')} onClick={onClose}/>}
  <aside id="dominion-sidebar" aria-label={t('shell.mainNav')} className={[
   'fixed inset-y-0 left-0 z-50 flex w-[220px] shrink-0 flex-col bg-surface-soft text-ink transition-[width,transform] duration-200 max-[519px]:-translate-x-full min-[520px]:static',
   collapsed?'md:w-14':'',
   open?'max-[519px]:translate-x-0':'max-[519px]:invisible',
  ].join(' ')}>
   <div className={'flex h-14 shrink-0 items-center gap-2 '+(collapsed?'px-3 md:justify-center md:px-2':'px-4')}>
    <div className={'grid size-7 shrink-0 place-items-center rounded-full bg-brand text-ui-sm font-black text-white '+(collapsed?'md:hidden':'')}>D</div>
    <div className={'min-w-0 flex-1 truncate text-ui-sm font-extrabold tracking-[.08em] text-ink '+(collapsed?'md:hidden':'')}>DOMINION</div>
    <Button variant="ghost" size="icon" title={collapsed?t('shell.showMenu'):t('shell.hideMenu')} aria-label={collapsed?t('shell.showMenu'):t('shell.hideMenu')} aria-expanded={!collapsed} onClick={onToggleCollapsed}><Menu size={18}/></Button>
   </div>
   <div className="px-2.5 pt-1"><Button variant="bare" type="button" onClick={onNewChat} className="flex h-11 w-full items-center gap-3 rounded-xl px-3 text-left text-ui-sm font-semibold text-ink transition-colors hover:bg-surface-active min-[520px]:h-9"><Plus size={16}/> <span className={collapsed?'md:hidden':''}>{t('shell.newChat')}</span></Button></div>
   <nav className={'mt-4 min-h-0 flex-1 overflow-y-auto px-2.5 pb-4 '+(collapsed?'md:px-2':'')}>
    <div className="space-y-0.5">{navigation.map(item)}</div>
   </nav>
   <Suspense fallback={null}><BackgroundTray running={running} pending={pending} needsYou={needsYou} needsYouOldest={needsYouOldest} recentDone={recentDone} recentFailed={recentFailed} queued={queued} collapsed={collapsed}
    onOpenSession={id=>{onClose();onOpenSession(id)}}
    onOpenOperations={()=>onNavigate('operations')}/></Suspense>
   <nav aria-label={t('nav.settings')} className={'shrink-0 px-2.5 py-2 '+(collapsed?'md:px-2':'')}>
    <div className="space-y-0.5">{bottomNavigation.map(item)}</div>
   </nav>
   <div className={collapsed?'md:hidden':''}>
    <OwnerProfileEditor/>
   </div>
  </aside>
 </>
}
/** Persistent toolbar navigation; independent of either session list. */
export function ConversationSwitch({mode,onChange}:{mode:'chat'|'rooms';onChange:(mode:'chat'|'rooms')=>void}){
 useLocale()
 return <nav className={conversationSwitchClass} data-conversation-switch aria-label={t('shell.conversationSwitch')}><Button variant="ghost" aria-current={mode==='chat'?'page':undefined} onClick={()=>onChange('chat')}><MessageSquare size={16}/><span>{t('nav.chat')}</span></Button><Button variant="ghost" aria-current={mode==='rooms'?'page':undefined} onClick={()=>onChange('rooms')}><UsersRound size={16}/><span>{t('rooms.listTitle')}</span></Button></nav>
}
