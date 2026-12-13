import {OwnerProfileEditor} from './OwnerProfile'
import {Activity,BookOpenText,Bot,Cpu,House,MessageSquare,RadioTower,Settings2,UsersRound,Plus,X,Settings,Menu} from 'lucide-react'
import {Button} from './Primitives'
import {t,type LocaleKey,useLocale} from '../i18n'

export type PageId='home'|'chat'|'models'|'agents'|'rooms'|'memory'|'capabilities'|'extensions'|'connections'|'activity'|'settings'
type NavItem={id:PageId;label:LocaleKey;icon:typeof House}
export const navigation:{title:LocaleKey;items:NavItem[];collapsible?:boolean}[]=[
 {title:'nav.group.workspace',items:[{id:'home',label:'nav.home',icon:House},{id:'chat',label:'nav.chat',icon:MessageSquare},{id:'rooms',label:'nav.rooms',icon:UsersRound},{id:'models',label:'nav.models',icon:Cpu},{id:'agents',label:'nav.agents',icon:Bot}]},
 {title:'nav.group.extensions',items:[{id:'connections',label:'nav.connections',icon:RadioTower},{id:'memory',label:'nav.memory',icon:BookOpenText}]},
 {title:'nav.group.operations',items:[{id:'activity',label:'nav.activity',icon:Activity},{id:'settings',label:'nav.settings',icon:Settings2}]}
]
const items=navigation.flatMap(g=>g.items)
export function WorkspaceSidebar({page,open,collapsed,online,running,pending,onNavigate,onNewChat,onClose,settingsOnly=false,navOpen=true,onToggleNav}:{settingsOnly?:boolean;page:PageId;open:boolean;collapsed:boolean;online:boolean;running:number;pending:number;onNavigate:(id:PageId)=>void;onNewChat:()=>void;onClose:()=>void;navOpen?:boolean;onToggleNav?:()=>void}){
 useLocale()
 // The 56px rail keeps only the mark and the menu button. The status row is
 // rendered as its dot alone, because a wrapped "Rust 엔진 연결됨" label
 // stacked one syllable per line in the rail.
 const rail=settingsOnly&&!navOpen
 const status=online?t('shell.engineConnected'):t('shell.engineDisconnected')
 return <>
  {!settingsOnly&&open&&<Button variant="bare" type="button" className="fixed inset-0 z-40 bg-slate-900/40 min-[520px]:hidden" aria-label={t('shell.menuClose')} onClick={onClose}/>}
  <aside aria-label={t('shell.mainNav')} className={(settingsOnly?'absolute inset-y-0 left-0 z-10 flex max-md:bottom-auto max-md:top-13 max-md:h-14 max-md:w-full max-md:flex-row max-md:border-r-0 max-md:border-b max-md:translate-x-0 max-md:[&>div]:hidden':'fixed inset-y-0 left-0 z-50 flex')+' w-[216px] flex-col border-r border-divider-warm bg-divider-soft text-ink-warm transition-[width,transform] duration-200 '+(settingsOnly&&!navOpen?'settings-nav-collapsed ':'')+(!settingsOnly?'max-[519px]:-translate-x-full ':'')+(collapsed?'min-[520px]:-translate-x-full ':'')+(open?'max-[519px]:translate-x-0':'')}>
   <div className="flex h-16 shrink-0 items-center gap-3 border-b border-divider-warm px-5">
    <div className="grid size-8 shrink-0 place-items-center rounded-xl bg-brand text-ui-emphasis font-black text-white shadow-brand-mark">D</div>
    <div className="min-w-0 flex-1 truncate text-ui-base font-extrabold tracking-[.14em] text-ink">DOMINION</div>
    {settingsOnly&&onToggleNav&&<Button variant="ghost" size="icon" aria-label={navOpen?t('shell.hideMenu'):t('shell.showMenu')} aria-expanded={navOpen} onClick={onToggleNav}><Menu size={18}/></Button>}
   </div>
   {!settingsOnly&&<div className="px-3 pt-5"><Button variant="bare" type="button" onClick={onNewChat} className="flex h-10 w-full items-center justify-center gap-2 rounded-xl bg-brand text-ui-xs font-semibold text-white shadow-brand-cta transition-colors hover:bg-brand-hover"><Plus size={16}/> {t('shell.newChat')}</Button></div>}
   <nav className={"mt-4 min-h-0 flex-1 overflow-y-auto px-2.5 pb-4 "+(settingsOnly?"max-md:mt-0 max-md:flex max-md:items-center max-md:gap-1 max-md:overflow-x-auto max-md:overflow-y-hidden max-md:px-2 max-md:py-1":"")}>
    {navigation.map(group=><section key={group.title} className={"mt-5 "+(settingsOnly?"max-md:contents":"")}>
     <h2 className={"mb-2 px-3 text-ui-tiny font-semibold text-muted "+(settingsOnly?"max-md:hidden":"")}>{t(group.title)}</h2>
     {<div className={"space-y-0.5 "+(settingsOnly?"max-md:contents":"")}>{group.items.filter(item=>!settingsOnly||!['chat','rooms'].includes(item.id)).map(item=>{const Icon=item.icon;const count=item.id==='activity'?running:item.id==='settings'?pending:0;return <Button variant="bare" key={item.id} type="button" aria-current={page===item.id?'page':undefined} onClick={()=>onNavigate(item.id)}
      className={(settingsOnly?'max-md:w-auto max-md:shrink-0 max-md:whitespace-nowrap max-md:gap-1.5 max-md:px-2 ':'')+'group flex h-9 w-full items-center gap-3 rounded-xl px-3 text-left text-ui-sm transition-colors '+(page===item.id?'bg-surface font-semibold text-ink shadow-nav-active':'text-muted-strong hover:bg-divider hover:text-ink')}>
      <Icon size={15} strokeWidth={1.8}/><span className="min-w-0 flex-1">{t(item.label)}</span>{count>0&&<span className="text-ui-micro font-semibold text-brand">{count}</span>}
     </Button>})}</div>}
    </section>)}
   </nav>
   <OwnerProfileEditor/>
   <div className={(rail?'justify-center px-0 ':'px-5 ')+'flex h-14 shrink-0 items-center gap-2.5 border-t border-divider-warm'} title={rail?status:undefined}>
    <span aria-hidden className={'size-2 shrink-0 rounded-full '+(online?'bg-emerald-500':'bg-rose-400')}/>
    {rail
      ? <span className="sr-only">{status}</span>
      : <span className="truncate whitespace-nowrap text-ui-tiny text-muted-strong">{status}</span>}
   </div>
  </aside>
 </>
}
export function SettingsHeader({page,online,build,onClose}:{page:PageId;online:boolean;build?:{branch:string;commit:string}|null;onClose:()=>void}){
 useLocale()
 const selected=items.find(x=>x.id===page)
 return <header className="flex h-13 shrink-0 items-center gap-3 border-b border-divider bg-surface px-4">
  <Settings size={17} className="text-muted"/><h1 className="min-w-0 flex-1 truncate text-ui-base font-semibold text-ink">{selected?t(selected.label):t('nav.settings')}</h1>
  <span className={'hidden items-center gap-1.5 text-ui-tiny sm:inline-flex '+(online?'text-emerald-700':'text-rose-600')}><i className={'size-1.5 rounded-full '+(online?'bg-emerald-500':'bg-rose-500')}/>{online?t('shell.connected'):t('shell.disconnected')}</span>
  {build?.branch&&build.branch!=='unknown'&&<span className="hidden max-w-[185px] truncate rounded-md border border-divider bg-canvas px-2 py-1 text-ui-micro font-mono text-muted lg:block" title={build.branch+' · '+build.commit}>{build.branch.replace(/^dominion-/,'')} · {build.commit.slice(0,7)}</span>}
  <Button variant="ghost" size="icon" aria-label={t('rooms.close')} onClick={onClose}><X size={18}/></Button>
 </header>
}
/** Persistent toolbar navigation; independent of either session list. */
export function ConversationSwitch({mode,onChange}:{mode:'chat'|'rooms';onChange:(mode:'chat'|'rooms')=>void}){
 useLocale()
 return <nav className="conversation-switch" aria-label={t('shell.conversationSwitch')}><Button variant="ghost" aria-current={mode==='chat'?'page':undefined} onClick={()=>onChange('chat')}><MessageSquare size={16}/><span>{t('nav.chat')}</span></Button><Button variant="ghost" aria-current={mode==='rooms'?'page':undefined} onClick={()=>onChange('rooms')}><UsersRound size={16}/><span>{t('rooms.listTitle')}</span></Button></nav>
}
