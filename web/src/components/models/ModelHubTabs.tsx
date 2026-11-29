import {useEffect,useRef,type KeyboardEvent} from 'react'
import {Button} from '../Primitives'
import {t} from '../../i18n'

export type ModelHubTab='providers'|'cloud'|'connect'|'free'|'catalog'|'local'|'huggingface'|'oauth'
export type ModelHubTabItem={id:ModelHubTab;label:string;count?:number}

/** Scrollable native navigation: a URL-selected page is visible even on a narrow phone. */
export function ModelHubTabs({tabs,active,onSelect}:{tabs:ModelHubTabItem[];active:ModelHubTab;onSelect:(next:ModelHubTab)=>void}){
 const navigation=useRef<HTMLElement>(null)
 useEffect(()=>{
  const button=navigation.current?.querySelector<HTMLButtonElement>('[data-model-tab="'+active+'"]')
  if(!button||!navigation.current)return
  const nav=navigation.current
  const left=button.getBoundingClientRect().left-nav.getBoundingClientRect().left+nav.scrollLeft
  if(left<nav.scrollLeft)nav.scrollLeft=left
  else if(left+button.offsetWidth>nav.scrollLeft+nav.clientWidth)nav.scrollLeft=left+button.offsetWidth-nav.clientWidth
 },[active])
 const keyboard=(event:KeyboardEvent<HTMLButtonElement>,current:ModelHubTab)=>{
  const index=tabs.findIndex(item=>item.id===current)
  const next=event.key==='ArrowRight'?tabs[(index+1)%tabs.length]
   :event.key==='ArrowLeft'?tabs[(index+tabs.length-1)%tabs.length]
   :event.key==='Home'?tabs[0]:event.key==='End'?tabs[tabs.length-1]:undefined
  if(!next)return
  event.preventDefault()
  onSelect(next.id)
  navigation.current?.querySelector<HTMLButtonElement>('[data-model-tab="'+next.id+'"]')?.focus()
 }
 return <nav ref={navigation} className="mb-3 flex min-w-0 max-w-full gap-1 overflow-x-auto overscroll-x-contain rounded-xl border border-divider bg-surface p-1 [scrollbar-width:thin]" aria-label={t('models.simple.title')}>
  {tabs.map(item=><Button variant="bare" key={item.id} type="button"
   data-model-tab={item.id} aria-current={active===item.id?'page':undefined}
   onKeyDown={event=>keyboard(event,item.id)} onClick={()=>onSelect(item.id)}
   className={'inline-flex min-h-10 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-lg px-3 py-1.5 text-[12px] font-semibold '+(active===item.id?'bg-brand text-white':'text-muted hover:bg-canvas')}>
   {item.label}{item.count!==undefined&&<span className="rounded px-1.5 py-0.5 text-[10px]">{item.count}</span>}
  </Button>)}
 </nav>
}
