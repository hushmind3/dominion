import {MessageCircle,Plus,Settings} from 'lucide-react'
import type {ChatSession} from '../../api'
import {Button,TextInput} from '../../components/Primitives'
import {t} from '../../i18n'

export function HistorySidebar({showHistory,history,historyLimit,historyQuery,current,onNewChat,onQueryChange,onMore,onPick,onOpenSettings}:{showHistory:boolean;history:ChatSession[];historyLimit:number;historyQuery:string;current?:string;onNewChat:()=>void;onQueryChange:(query:string)=>void;onMore:()=>void;onPick:(session:ChatSession)=>void;onOpenSettings:()=>void}){
 return <aside className={'flex min-h-0 flex-col overflow-hidden border-r border-divider bg-surface-soft '+(showHistory?'max-md:absolute max-md:inset-y-0 max-md:left-0 max-md:z-30 max-md:w-[232px] max-md:shadow-2xl':'hidden')}>
   <div className="flex items-center justify-between gap-3 px-4 pb-3 pt-2"><div className="min-w-0"><span className="block text-ui-micro font-extrabold uppercase tracking-widest text-brand">{t('ui.label.conversations')}</span><strong className="mt-1 block text-sm text-ink-soft">{t('chat.recent')}</strong></div></div>
   <Button className="mx-3 mb-4 inline-flex items-center justify-center gap-2 rounded-xl border border-brand-wash bg-brand-subtle px-4 py-2.5 text-xs font-bold text-brand-hover hover:bg-brand-wash" onClick={onNewChat}><Plus size={17}/> {t('chat.newChat')}</Button>
   <div className="px-3 pb-3"><TextInput type="search" aria-label={t('chat.searchHistory')} placeholder={t('chat.searchHistory')} value={historyQuery} onChange={event=>onQueryChange(event.target.value)}/></div>
   <div className="min-h-0 flex-1 overflow-y-auto px-2">{history.slice(0,historyLimit).map(s=><Button variant="bare" onClick={()=>onPick(s)} key={s.id} title={s.title} className={'flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-left text-xs text-muted hover:bg-brand-subtle '+(current===s.id?'bg-brand-subtle font-bold text-brand-hover':'')}><MessageCircle size={15} className="shrink-0"/><span className="truncate">{s.title}</span></Button>)}{history.length>historyLimit&&<Button variant="ghost" className="my-2 w-full" onClick={onMore}>{t('chat.moreHistory')}</Button>}{!history.length&&<div className="p-5 text-center text-xs text-muted">{t('chat.first')}</div>}</div>
   <div className="shrink-0 border-t border-divider p-2"><Button variant="ghost" onClick={onOpenSettings} className="w-full !justify-start gap-2 !text-xs" aria-label={t('nav.settings')}><Settings size={17}/>{t('nav.settings')}</Button></div>
  </aside>
}
