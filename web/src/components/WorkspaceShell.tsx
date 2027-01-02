import {useState} from 'react'
import {OwnerProfileEditor} from './OwnerProfile'
import {Activity,BookOpenText,Bot,Cpu,House,MessageSquare,MonitorSmartphone,RadioTower,Settings2,Smartphone,UsersRound,Plus,X,Settings,Menu} from 'lucide-react'
import {Button} from './Primitives'
import {t,type LocaleKey,useLocale} from '../i18n'

export type PageId='home'|'chat'|'models'|'agents'|'rooms'|'pairing'|'peers'|'memory'|'capabilities'|'extensions'|'connections'|'activity'|'settings'
type NavItem={id:PageId;label:LocaleKey;icon:typeof House;advanced?:boolean}
export const navigation:{title:LocaleKey;items:NavItem[];collapsible?:boolean}[]=[
 {title:'nav.group.workspace',items:[{id:'home',label:'nav.home',icon:House,advanced:true},{id:'chat',label:'nav.chat',icon:MessageSquare},{id:'rooms',label:'nav.rooms',icon:UsersRound},{id:'pairing',label:'nav.pairing',icon:Smartphone},{id:'peers',label:'nav.peers',icon:MonitorSmartphone},{id:'models',label:'nav.models',icon:Cpu,advanced:true},{id:'agents',label:'nav.agents',icon:Bot,advanced:true}]},
 {title:'nav.group.extensions',items:[{id:'connections',label:'nav.connections',icon:RadioTower,advanced:true},{id:'memory',label:'nav.memory',icon:BookOpenText,advanced:true}]},
 {title:'nav.group.operations',items:[{id:'activity',label:'nav.activity',icon:Activity,advanced:true},{id:'settings',label:'nav.settings',icon:Settings2}]}
]
const items=navigation.flatMap(g=>g.items)
export function WorkspaceSidebar({page,open,collapsed,online,running,pending,onNavigate,onNewChat,onClose,settingsOnly=false,navOpen=true,onToggleNav}:{settingsOnly?:boolean;page:PageId;open:boolean;collapsed:boolean;online:boolean;running:number;pending:number;onNavigate:(id:PageId)=>void;onNewChat:()=>void;onClose:()=>void;navOpen?:boolean;onToggleNav?:()=>void}){
 const locale=useLocale()
 const ko=locale==='ko'
 const [showAdvanced,setShowAdvanced]=useState(()=>{try{return localStorage.getItem('dominion.nav.advanced')==='1'}catch{return false}})
 const toggleAdvanced=()=>setShowAdvanced(value=>{const next=!value;try{localStorage.setItem('dominion.nav.advanced',next?'1':'0')}catch{}return next})
 const groups=navigation.map(group=>({...group,items:group.items.filter(item=>(!settingsOnly||!['chat','rooms'].includes(item.id))&&(showAdvanced||!item.advanced))})).filter(group=>group.items.length>0)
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
    {groups.map(group=><section key={group.title} className={"mt-5 "+(settingsOnly?"max-md:contents":"")}>
     <h2 className={"mb-2 px-3 text-ui-tiny font-semibold text-muted "+(settingsOnly?"max-md:hidden":"")}>{t(group.title)}</h2>
     {<div className={"space-y-0.5 "+(settingsOnly?"max-md:contents":"")}>{group.items.map(item=>{const Icon=item.icon;const count=item.id==='activity'?running:item.id==='settings'?pending:0;return <Button variant="bare" key={item.id} type="button" aria-current={page===item.id?'page':undefined} onClick={()=>onNavigate(item.id)}
      className={(settingsOnly?'max-md:w-auto max-md:shrink-0 max-md:whitespace-nowrap max-md:gap-1.5 max-md:px-2 ':'')+'group flex h-9 w-full items-center gap-3 rounded-xl px-3 text-left text-ui-sm transition-colors '+(page===item.id?'bg-surface font-semibold text-ink shadow-nav-active':'text-muted-strong hover:bg-divider hover:text-ink')}>
      <Icon size={15} strokeWidth={1.8}/><span className="min-w-0 flex-1">{t(item.label)}</span>{count>0&&<span className="text-ui-micro font-semibold text-brand">{count}</span>}
     </Button>})}</div>}
    </section>)}
   </nav>
   {settingsOnly&&<div className="px-3 pb-2">
    <Button variant="ghost" type="button" className="w-full !justify-start gap-2 !text-ui-tiny" aria-expanded={showAdvanced} onClick={toggleAdvanced}>
     <Settings size={14}/>{ko?(showAdvanced?'고급 도구 접기':'고급 도구 보기'):(showAdvanced?'Hide advanced tools':'Show advanced tools')}
    </Button>
   </div>}
   <OwnerProfileEditor/>
   <div className="flex h-14 shrink-0 items-center gap-2.5 border-t border-divider-warm px-5">
    <span className={'size-2 rounded-full '+(online?'bg-emerald-500':'bg-rose-400')}/>
    <span className="text-ui-tiny text-muted-strong">{online?t('shell.engineConnected'):t('shell.engineDisconnected')}</span>
   </div>
  </aside>
 </>
}
export function SettingsHeader({page,online,onClose}:{page:PageId;online:boolean;build?:{branch:string;commit:string}|null;onClose:()=>void}){
 useLocale()
 const selected=items.find(x=>x.id===page)
 return <header className="flex h-13 shrink-0 items-center gap-3 border-b border-divider bg-surface px-4">
  <Settings size={17} className="text-muted"/><h1 className="min-w-0 flex-1 truncate text-ui-base font-semibold text-ink">{selected?t(selected.label):t('nav.settings')}</h1>
  <span className={'inline-flex size-2 rounded-full '+(online?'bg-emerald-500':'bg-rose-400')} title={online?t('shell.connected'):t('shell.disconnected')} aria-label={online?t('shell.connected'):t('shell.disconnected')}/>
  <Button variant="ghost" size="icon" aria-label={t('rooms.close')} onClick={onClose}><X size={18}/></Button>
 </header>
}
/** Persistent toolbar navigation; independent of either session list. */
export function ConversationSwitch({mode,onChange}:{mode:'chat'|'rooms';onChange:(mode:'chat'|'rooms')=>void}){
 useLocale()
 return <nav className="conversation-switch" aria-label={t('shell.conversationSwitch')}><Button variant="ghost" aria-current={mode==='chat'?'page':undefined} onClick={()=>onChange('chat')}><MessageSquare size={16}/><span>{t('nav.chat')}</span></Button><Button variant="ghost" aria-current={mode==='rooms'?'page':undefined} onClick={()=>onChange('rooms')}><UsersRound size={16}/><span>{t('rooms.listTitle')}</span></Button></nav>
}
