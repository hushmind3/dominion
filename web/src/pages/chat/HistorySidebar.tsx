import {MessageCircle,Plus,Settings} from 'lucide-react'
import type {ChatSession} from '../../api'
import {Button,TextInput} from '../../components/Primitives'
import {t} from '../../i18n'

export function HistorySidebar({showHistory,history,historyLimit,historyQuery,current,onNewChat,onQueryChange,onMore,onPick,onOpenSettings}:{showHistory:boolean;history:ChatSession[];historyLimit:number;historyQuery:string;current?:string;onNewChat:()=>void;onQueryChange:(query:string)=>void;onMore:()=>void;onPick:(session:ChatSession)=>void;onOpenSettings:()=>void}){
 return <aside className={'absolute inset-y-0 left-0 z-30 flex w-[280px] max-w-[85vw] min-h-0 flex-col overflow-hidden bg-surface shadow-2xl '+(showHistory?'':'hidden')}>
   <div className="px-4 pb-2 pt-4"><strong className="text-ui-sm text-ink">{t('chat.recent')}</strong></div>
   <Button className="mx-2 mb-2 flex items-center gap-3 rounded-xl px-3 py-2 text-left text-ui-sm font-semibold text-ink hover:bg-surface-hover" onClick={onNewChat}><Plus size={17}/> {t('chat.newChat')}</Button>
   <div className="px-3 pb-3"><TextInput type="search" aria-label={t('chat.searchHistory')} placeholder={t('chat.searchHistory')} value={historyQuery} onChange={event=>onQueryChange(event.target.value)}/></div>
   <div className="min-h-0 flex-1 overflow-y-auto px-2">{history.slice(0,historyLimit).map(s=><Button variant="bare" onClick={()=>onPick(s)} key={s.id} title={s.title} className={'flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-left text-xs text-muted hover:bg-surface-hover '+(current===s.id?'bg-surface-active font-semibold text-ink':'')}><MessageCircle size={15} className="shrink-0"/><span className="truncate">{s.title}</span></Button>)}{history.length>historyLimit&&<Button variant="ghost" className="my-2 w-full" onClick={onMore}>{t('chat.moreHistory')}</Button>}{!history.length&&<div className="p-5 text-center text-xs text-muted">{t('chat.first')}</div>}</div>
   <div className="shrink-0 border-t border-divider p-2"><Button variant="ghost" onClick={onOpenSettings} className="w-full !justify-start gap-2 !text-xs" aria-label={t('nav.settings')}><Settings size={17}/>{t('nav.settings')}</Button></div>
  </aside>
}
