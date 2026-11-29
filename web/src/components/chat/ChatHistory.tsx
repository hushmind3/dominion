import {useMemo,useState} from 'react'
import {MessageCircle,Search,Trash2,X} from 'lucide-react'
import type {ChatSession} from '../../api'
import {Button} from '../Primitives'
import {t} from '../../i18n'

type ChatHistoryProps={
 sessions:ChatSession[]
 current?:string
 loading:boolean
 error?:string
 deletingSessionId:string
 isSessionBusy:(id:string)=>boolean
 onSelect:(session:ChatSession)=>void
 onDelete:(session:ChatSession)=>void
}

/** Searchable private conversation history, kept separate from chat execution state. */
export function ChatHistory({sessions,current,loading,error,deletingSessionId,isSessionBusy,onSelect,onDelete}:ChatHistoryProps){
 const [query,setQuery]=useState('')
 const visible=useMemo(()=>sessions.filter(session=>!session.roomId
  &&session.title.toLocaleLowerCase('ko').includes(query.trim().toLocaleLowerCase('ko'))),[sessions,query])
 return <>
  <div className="chat-session-search"><Search size={14}/><input type="search" aria-label="대화 목록 검색" placeholder="대화 검색" value={query} onChange={event=>setQuery(event.target.value)}/>{query&&<button type="button" aria-label="검색 지우기" onClick={()=>setQuery('')}><X size={13}/></button>}</div>
  <div className="min-h-0 flex-1 overflow-y-auto px-2">
   {visible.map(session=><div key={session.id} className={'group flex min-w-0 items-center rounded-xl '+(current===session.id?'bg-brand-wash':'hover:bg-brand-wash')}>
    <Button variant="bare" onClick={()=>onSelect(session)} title={session.title} className={'!min-w-0 flex-1 !justify-start gap-3 !rounded-xl !px-3 !py-2.5 text-left text-xs '+(current===session.id?'font-bold text-brand-hover':'text-muted')}><MessageCircle size={15} className="shrink-0"/><span className="min-w-0 truncate">{session.title}</span></Button>
    <Button type="button" size="icon" variant="ghost" disabled={Boolean(deletingSessionId)||isSessionBusy(session.id)} title={t('chat.deleteSession')} aria-label={session.title+' '+t('chat.deleteSession')} className="!mr-1 !size-7 shrink-0 !rounded-lg text-ink-soft hover:!bg-rose-50 hover:!text-rose-700" onClick={()=>onDelete(session)}><Trash2 size={13}/></Button>
   </div>)}
   {loading&&!visible.length?<div className="p-5 text-center text-xs leading-5 text-ink-subtle">{t('chat.sessionsLoading')}</div>:error&&!visible.length?<div role="status" className="p-5 text-center text-xs leading-5 text-ink-subtle">{t('chat.sessionsUnavailable')}</div>:!visible.length&&<div className="p-5 text-center text-xs leading-5 text-ink-subtle">{query.trim()?'일치하는 대화가 없습니다.':t('chat.first')}</div>}
  </div>
 </>
}
