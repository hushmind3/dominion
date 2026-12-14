import {OwnerProfileEditor} from './OwnerProfile'
import {Activity,Blocks,BookOpenText,Bot,Cpu,House,MessageSquare,Settings2,UsersRound,Plus,Menu} from 'lucide-react'
import {Button} from './Primitives'
import {t,type LocaleKey,useLocale} from '../i18n'
import {conversationSwitchClass} from './chat/uiClasses'

export type PageId='home'|'chat'|'rooms'|'agents'|'models'|'market'|'memory'|'operations'|'settings'
type NavItem={id:PageId;label:LocaleKey;icon:typeof House}
// Information architecture (blueprint §3.2): seven main menus plus two
// pinned at the bottom. There are no hidden screens; every page in the
// product is reachable from this list.
export const navigation:NavItem[]=[
 {id:'home',label:'nav.home',icon:House},
 {id:'chat',label:'nav.chat',icon:MessageSquare},
 {id:'rooms',label:'nav.rooms',icon:UsersRound},
 {id:'agents',label:'nav.agents',icon:Bot},
 {id:'models',label:'nav.models',icon:Cpu},
 {id:'market',label:'nav.market',icon:Blocks},
 {id:'memory',label:'nav.memory',icon:BookOpenText},
]
export const bottomNavigation:NavItem[]=[
 {id:'operations',label:'nav.operations',icon:Activity},
 {id:'settings',label:'nav.settings',icon:Settings2},
]
export const allPages:PageId[]=[...navigation,...bottomNavigation].map(item=>item.id)
// Retired routes keep working as redirects to the screen that absorbed
// them; they are not pages of their own anymore.
export const legacyRoutes:Record<string,PageId>={
 extensions:'market',
 capabilities:'agents',
 connections:'models',
 activity:'operations',
}
export function WorkspaceSidebar({page,open,collapsed,online,running,pending,onNavigate,onNewChat,onClose,onToggleCollapsed}:{
 page:PageId;open:boolean;collapsed:boolean;online:boolean;running:number;pending:number;
 onNavigate:(id:PageId)=>void;onNewChat:()=>void;onClose:()=>void;onToggleCollapsed:()=>void}){
 useLocale()
 const engineLabel=online?t('shell.engineConnected'):t('shell.engineDisconnected')
 const item=(entry:NavItem)=>{
  const Icon=entry.icon
  // Approval badge lives on 실행 기록, where the queue actually is.
  const count=entry.id==='operations'?pending+running:0
  const label=t(entry.label)
  return <Button variant="bare" key={entry.id} type="button"
   title={collapsed?label:undefined}
   aria-label={collapsed?label:undefined}
   aria-current={page===entry.id?'page':undefined}
   onClick={()=>onNavigate(entry.id)}
   className={[
    'group relative flex h-9 w-full items-center gap-3 rounded-xl px-3 text-left text-ui-sm transition-colors',
    collapsed?'md:justify-center md:gap-0 md:px-0':'',
    page===entry.id?'bg-surface font-semibold text-ink shadow-nav-active':'text-muted-strong hover:bg-divider hover:text-ink',
   ].join(' ')}>
   <Icon size={15} strokeWidth={1.8} className="shrink-0"/>
   <span className={'min-w-0 flex-1 '+(collapsed?'md:hidden':'')}>{label}</span>
   {count>0&&<span className={'text-ui-micro font-semibold text-brand '+(collapsed?'md:absolute md:right-0.5 md:top-0.5':'')}>{count}</span>}
  </Button>
 }
 return <>
  {open&&<Button variant="bare" type="button" className="fixed inset-0 z-40 bg-slate-900/40 min-[520px]:hidden" aria-label={t('shell.menuClose')} onClick={onClose}/>}
  <aside aria-label={t('shell.mainNav')} className={[
   'fixed inset-y-0 left-0 z-50 flex w-[188px] shrink-0 flex-col border-r border-divider-warm bg-divider-soft text-ink-warm transition-[width,transform] duration-200 max-[519px]:-translate-x-full min-[520px]:static',
   collapsed?'md:w-14':'',
   open?'max-[519px]:translate-x-0':'',
  ].join(' ')}>
   <div className={'flex h-16 shrink-0 items-center gap-2 border-b border-divider-warm '+(collapsed?'px-3 md:justify-center md:px-2':'px-3')}>
    <div className={'grid size-8 shrink-0 place-items-center rounded-xl bg-brand text-ui-emphasis font-black text-white shadow-brand-mark '+(collapsed?'md:hidden':'')}>D</div>
    <div className={'min-w-0 flex-1 truncate text-ui-sm font-extrabold tracking-[.08em] text-ink '+(collapsed?'md:hidden':'')}>DOMINION</div>
    <Button variant="ghost" size="icon" title={collapsed?t('shell.showMenu'):t('shell.hideMenu')} aria-label={collapsed?t('shell.showMenu'):t('shell.hideMenu')} aria-expanded={!collapsed} onClick={onToggleCollapsed}><Menu size={18}/></Button>
   </div>
   <div className="px-3 pt-5"><Button variant="bare" type="button" onClick={onNewChat} className="flex h-10 w-full items-center justify-center gap-2 rounded-xl bg-brand text-ui-xs font-semibold text-white shadow-brand-cta transition-colors hover:bg-brand-hover"><Plus size={16}/> <span className={collapsed?'md:hidden':''}>{t('shell.newChat')}</span></Button></div>
   <nav className={'mt-4 min-h-0 flex-1 overflow-y-auto px-2.5 pb-4 '+(collapsed?'md:px-2':'')}>
    <div className="space-y-0.5">{navigation.map(item)}</div>
   </nav>
   <nav aria-label={t('nav.settings')} className={'shrink-0 border-t border-divider-warm px-2.5 py-2 '+(collapsed?'md:px-2':'')}>
    <div className="space-y-0.5">{bottomNavigation.map(item)}</div>
   </nav>
   <div className={collapsed?'md:hidden':''}>
    <OwnerProfileEditor/>
   </div>
   <div className={'flex h-14 shrink-0 items-center gap-2.5 border-t border-divider-warm '+(collapsed?'px-5 md:justify-center md:gap-0 md:px-0':'px-5')} title={collapsed?engineLabel:undefined}>
    <span className={'size-2 shrink-0 rounded-full '+(online?'bg-emerald-500':'bg-rose-400')}/>
    <span className={'text-ui-tiny text-muted-strong '+(collapsed?'md:hidden':'')}>{engineLabel}</span>
   </div>
  </aside>
 </>
}
/** Persistent toolbar navigation; independent of either session list. */
export function ConversationSwitch({mode,onChange}:{mode:'chat'|'rooms';onChange:(mode:'chat'|'rooms')=>void}){
 useLocale()
 return <nav className={conversationSwitchClass} data-conversation-switch aria-label={t('shell.conversationSwitch')}><Button variant="ghost" aria-current={mode==='chat'?'page':undefined} onClick={()=>onChange('chat')}><MessageSquare size={16}/><span>{t('nav.chat')}</span></Button><Button variant="ghost" aria-current={mode==='rooms'?'page':undefined} onClick={()=>onChange('rooms')}><UsersRound size={16}/><span>{t('rooms.listTitle')}</span></Button></nav>
}
