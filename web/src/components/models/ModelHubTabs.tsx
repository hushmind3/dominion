import {Button} from '../Primitives'
import {t} from '../../i18n'

export type ModelHubTab='providers'|'cloud'|'connect'|'free'|'catalog'|'local'|'huggingface'|'oauth'
export type ModelHubTabItem={id:ModelHubTab;label:string;count?:number}

/** Compact horizontal navigation keeps all model connections available on narrow screens. */
export function ModelHubTabs({tabs,active,onSelect}:{tabs:ModelHubTabItem[];active:ModelHubTab;onSelect:(next:ModelHubTab)=>void}){
 return <nav className="mb-3 flex min-w-0 max-w-full gap-1 overflow-x-auto overscroll-x-contain rounded-xl border border-divider bg-surface p-1 [scrollbar-width:thin]" aria-label={t('models.simple.title')}>
  {tabs.map(item=><Button variant="bare" key={item.id} type="button"
   aria-current={active===item.id?'page':undefined} onClick={()=>onSelect(item.id)}
   className={'inline-flex min-h-10 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-lg px-3 py-1.5 text-[12px] font-semibold '+(active===item.id?'bg-brand text-white':'text-muted hover:bg-canvas')}>
   {item.label}{item.count!==undefined&&<span className="rounded px-1.5 py-0.5 text-[10px]">{item.count}</span>}
  </Button>)}
 </nav>
}
