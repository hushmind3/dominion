import {useEffect,useState} from 'react'
import {Blocks,BookOpenText,PackagePlus,Search,Sparkles,X} from 'lucide-react'
import {Button,TextInput} from '../components/Primitives'
import {PluginCatalog,type MarketView} from './extensions/PluginCatalog'
import {SkillLibrary} from './extensions/SkillLibrary'
import {useLocale} from '../i18n'
export type ExtensionTab='discover'|'market'|'installed'|'plugins'|'skills'|'skill-market'|'apps'
type Tab='market'|'skills'|'catalog'|'standard'|'trends'
/**
 * One tab line at the very top: Market / Skills / Catalog / Standard
 * market / AI trends, with search on the same line. No stacked tab rows,
 * no filter-button shelves underneath.
 */
export function ExtensionsPage({initialCategory='all',section,embedded=false}:{initialCategory?:string;section?:ExtensionTab|string;embedded?:boolean}={}){
 const en=useLocale()==='en'
 const sectionTab:Tab=section==='skills'||section==='skill-market'?'skills':'market'
 const [tab,setTab]=useState<Tab>(sectionTab)
 const [query,setQuery]=useState('')
 useEffect(()=>{if(section)setTab(sectionTab)},[section,sectionTab])
 const view:MarketView=tab==='standard'?'standard':tab==='trends'?'trends':'catalog'
 const tabs=[
  {id:'market',label:en?'Market':'마켓',icon:Blocks},
  {id:'skills',label:en?'Skills':'스킬',icon:BookOpenText},
  {id:'catalog',label:en?'Catalog':'카탈로그',icon:Blocks},
  {id:'standard',label:en?'Standard market':'표준 마켓',icon:PackagePlus},
  {id:'trends',label:en?'AI trends':'AI 트렌드',icon:Sparkles},
 ] as const
 const content=tab==='skills'
  ?<div className={embedded?'min-w-0':'min-h-0 flex-1 overflow-y-auto'}><SkillLibrary/></div>
  :<PluginCatalog key={section==='installed'?'installed':'browse'} initialCategory={section==='installed'?'all':initialCategory} initialInstalledOnly={section==='installed'} embedded={embedded} view={view} query={query}/>
 return <div className="flex min-h-0 min-w-0 flex-1 flex-col">
  <nav className="flex shrink-0 items-center gap-1 overflow-x-auto whitespace-nowrap border-b border-divider px-4 py-2 sm:px-6" aria-label={en?'Market, skills and catalog':'마켓·스킬·카탈로그'}>
   {tabs.map(({id,label,icon:Icon})=><Button key={id} variant="bare"
    className={'flex min-h-10 shrink-0 items-center gap-1.5 rounded-[9px] px-3 py-2 text-ui-xs '+(tab===id?'bg-brand-subtle font-[650] text-brand-hover':'text-muted hover:bg-divider-soft')}
    aria-current={tab===id?'page':undefined} onClick={()=>setTab(id)}>
    <Icon size={15}/>{label}
   </Button>)}
   {tab!=='skills'&&<label className="ml-auto flex min-w-40 flex-1 max-w-xs items-center gap-2 rounded-xl border border-divider bg-surface-raised px-3 py-1 text-muted sm:flex-none sm:basis-64">
    <Search size={16}/>
    <TextInput aria-label={en?'Search plugins':'플러그인 검색'} placeholder={en?'Search plugins':'플러그인 검색'} value={query}
     onChange={e=>{setQuery(e.target.value);if(tab==='standard'||tab==='trends')setTab('catalog')}}
     className="!border-0 !bg-transparent !shadow-none focus:!ring-0"/>
    {query&&<Button variant="ghost" size="icon" aria-label={en?'Clear search':'검색 지우기'} onClick={()=>setQuery('')}><X size={14}/></Button>}
   </label>}
  </nav>
  {content}
 </div>
}
