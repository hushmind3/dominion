import {lazy,Suspense,useState} from 'react'
import {Blocks,BookOpenText,PackageCheck,Sparkles,Wrench} from 'lucide-react'
import {Button} from '../components/Primitives'
import {PluginCatalog} from './extensions/PluginCatalog'
import {tx} from '../i18n/uiExtra'
// Non-default tabs load on first open; browse/installed share the catalog.
const SkillLibrary=lazy(()=>import('./extensions/SkillLibrary').then(module=>({default:module.SkillLibrary})))
const StandardMarket=lazy(()=>import('./extensions/StandardMarket').then(module=>({default:module.StandardMarket})))
const TrendFeed=lazy(()=>import('./extensions/TrendFeed').then(module=>({default:module.TrendFeed})))

type Tab='browse'|'skills'|'tools'|'trends'|'installed'
/**
 * Market (blueprint §3.2): one tab line — browse/skills/tools/trends/installed.
 * The catalog is hub-fed and quality-sorted from the start, so there is no
 * manual search box to configure: the orchestrator searches internally and
 * the owner only chooses what to install or remove. Built-in and developer
 * features are not market items (developer connection lives in
 * settings > advanced), and there is exactly one catalog (no duplicate
 * standard-market tab: standard MCP tools are the tools tab).
 */
export function MarketPage(){
 const [tab,setTab]=useState<Tab>('browse')
 const tabs=[
  {id:'browse',label:tx('market.browse.0cb5e8'),icon:Blocks},
  {id:'skills',label:tx('market.skills.2b4712'),icon:BookOpenText},
  {id:'tools',label:tx('market.tools.b80ec2'),icon:Wrench},
  {id:'trends',label:tx('market.trends.77c32f'),icon:Sparkles},
  {id:'installed',label:tx('market.installed.5dc982'),icon:PackageCheck},
 ] as const
 return <div className="flex min-h-0 min-w-0 flex-1 flex-col bg-white">
  <nav className="mx-auto flex w-full max-w-3xl shrink-0 items-center gap-1 overflow-x-auto whitespace-nowrap px-4 pb-1 pt-5 sm:px-6" aria-label={tx('market.market.469655')}>
   {tabs.map(({id,label,icon:Icon})=><Button key={id} variant="bare"
    className={'flex min-h-10 shrink-0 items-center gap-1.5 rounded-full px-3.5 py-2 text-ui-sm '+(tab===id?'bg-ink font-semibold text-white':'text-muted hover:bg-surface-hover hover:text-ink')}
    aria-current={tab===id?'page':undefined} onClick={()=>setTab(id)}>
    <Icon size={15}/>{label}
   </Button>)}
  </nav>
  {tab==='browse'&&<div className="mx-auto flex min-h-0 w-full max-w-3xl flex-1 flex-col"><PluginCatalog/></div>}
  <Suspense fallback={<div role="status" className="p-8 text-sm text-muted">{tx('market.loading.c78656')}</div>}>
  {tab==='skills'&&<div className="mx-auto min-h-0 w-full max-w-3xl flex-1 overflow-y-auto"><SkillLibrary/></div>}
  {tab==='tools'&&<div className="mx-auto min-h-0 w-full max-w-3xl flex-1 overflow-y-auto px-4 py-4 sm:px-6"><StandardMarket onInstalled={()=>setTab('installed')}/></div>}
  {tab==='trends'&&<div className="mx-auto min-h-0 w-full max-w-3xl flex-1 overflow-y-auto px-4 py-4 sm:px-6"><TrendFeed/></div>}
  </Suspense>
  {tab==='installed'&&<div className="mx-auto flex min-h-0 w-full max-w-3xl flex-1 flex-col"><PluginCatalog key="installed" initialInstalledOnly/></div>}
 </div>
}
