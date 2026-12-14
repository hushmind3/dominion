import {useState} from 'react'
import {Blocks,BookOpenText,PackageCheck,Search,Sparkles,Wrench,X} from 'lucide-react'
import {Button,TextInput} from '../components/Primitives'
import {PluginCatalog} from './extensions/PluginCatalog'
import {SkillLibrary} from './extensions/SkillLibrary'
import {StandardMarket} from './extensions/StandardMarket'
import {TrendFeed} from './extensions/TrendFeed'
import {SdkIntegrationPanel} from './extensions/SdkIntegrationPanel'
import {useLocale} from '../i18n'

type Tab='browse'|'skills'|'tools'|'trends'|'installed'
/**
 * Market (blueprint §3.2): one tab line — 둘러보기/스킬/도구/AI 트렌드/설치됨 —
 * with search on the same line. Only things the owner can choose to
 * install or remove live here; built-in features are not market items,
 * and there is exactly one catalog (no duplicate standard-market tab:
 * standard MCP tools are the 도구 tab).
 */
export function MarketPage(){
 const en=useLocale()==='en'
 const [tab,setTab]=useState<Tab>('browse')
 const [query,setQuery]=useState('')
 const tabs=[
  {id:'browse',label:en?'Browse':'둘러보기',icon:Blocks},
  {id:'skills',label:en?'Skills':'스킬',icon:BookOpenText},
  {id:'tools',label:en?'Tools':'도구',icon:Wrench},
  {id:'trends',label:en?'AI trends':'AI 트렌드',icon:Sparkles},
  {id:'installed',label:en?'Installed':'설치됨',icon:PackageCheck},
 ] as const
 return <div className="flex min-h-0 min-w-0 flex-1 flex-col">
  <nav className="flex shrink-0 items-center gap-1 overflow-x-auto whitespace-nowrap border-b border-divider bg-surface px-4 py-2 sm:px-6" aria-label={en?'Market':'마켓'}>
   {tabs.map(({id,label,icon:Icon})=><Button key={id} variant="bare"
    className={'flex min-h-10 shrink-0 items-center gap-1.5 rounded-[9px] px-3 py-2 text-ui-xs '+(tab===id?'bg-brand-subtle font-[650] text-brand-hover':'text-muted hover:bg-divider-soft')}
    aria-current={tab===id?'page':undefined} onClick={()=>setTab(id)}>
    <Icon size={15}/>{label}
   </Button>)}
   {tab==='browse'&&<label className="ml-auto flex min-w-40 flex-1 max-w-xs items-center gap-2 rounded-xl border border-divider bg-surface-raised px-3 py-1 text-muted sm:flex-none sm:basis-64">
    <Search size={16}/>
    <TextInput aria-label={en?'Search plugins':'플러그인 검색'} placeholder={en?'Search plugins':'플러그인 검색'} value={query}
     onChange={e=>setQuery(e.target.value)}
     className="!border-0 !bg-transparent !shadow-none focus:!ring-0"/>
    {query&&<Button variant="ghost" size="icon" aria-label={en?'Clear search':'검색 지우기'} onClick={()=>setQuery('')}><X size={14}/></Button>}
   </label>}
  </nav>
  {tab==='browse'&&<PluginCatalog query={query}/>}
  {tab==='skills'&&<div className="min-h-0 flex-1 overflow-y-auto"><SkillLibrary/></div>}
  {tab==='tools'&&<div className="min-h-0 flex-1 overflow-y-auto px-4 py-4 sm:px-6"><StandardMarket onInstalled={()=>setTab('installed')}/></div>}
  {tab==='trends'&&<div className="min-h-0 flex-1 overflow-y-auto px-4 py-4 sm:px-6"><TrendFeed/></div>}
  {tab==='installed'&&<>
   <PluginCatalog key="installed" initialInstalledOnly/>
   <details className="shrink-0 border-t border-divider bg-surface px-4 py-3 sm:px-6">
    <summary className="cursor-pointer text-ui-xs font-semibold text-ink-soft">{en?'SDK plugins':'개발자 플러그인'}</summary>
    <div className="max-h-[40vh] overflow-y-auto pt-3"><SdkIntegrationPanel/></div>
   </details>
  </>}
 </div>
}
