import {PiPackages} from '../features/PiPackages'
import {piWebEnabled} from '../pi-web'
import {PiWebTools} from '../features/PiWebTools'
import {useState} from 'react'
import {Button} from '../components/Primitives'
import {PluginCatalog} from './extensions/PluginCatalog'
import {ExtensionPackagesPanel} from './extensions/ExtensionPackagesPanel'
import {SkillLibrary} from './extensions/SkillLibrary'
import {useLocale} from '../i18n'

/** All extension transports belong to one workspace, sharing the Rust /api/* host. */
export type ExtensionTab='discover'|'market'|'installed'|'plugins'|'packages'|'skills'|'skill-market'|'apps'
type ExtensionSurface='plugins'|'packages'|'skills'
const sectionSurface=(section?:ExtensionTab|string):ExtensionSurface=>
 section==='skills'||section==='skill-market'?'skills':
 section==='plugins'||section==='packages'||section==='apps'?'packages':'plugins'

export function ExtensionsPage({initialCategory='all',section,embedded=false}:{initialCategory?:string;section?:ExtensionTab|string;embedded?:boolean}={}){
 const en=useLocale()==='en'
 const [tab,setTab]=useState<ExtensionSurface>(()=>sectionSurface(section))
 // Connections owns navigation when embedded: a change of section must
 // immediately display the corresponding tool rather than stale local state.
 const active=embedded?sectionSurface(section):tab
 const content=piWebEnabled?<div className="p-4 overflow-y-auto">{active==='packages'?<PiPackages/>:<PiWebTools section="extensions"/>}</div>:active==='plugins'
  ?<PluginCatalog key={embedded?(section||'market'):'standalone'} initialCategory={section==='installed'?'all':initialCategory} initialInstalledOnly={section==='installed'} mcpServersOnly={embedded&&section==='installed'} embedded={embedded}/>
  :active==='packages'?<ExtensionPackagesPanel/>
  :<div className="min-h-0 flex-1 overflow-y-auto"><SkillLibrary mode={embedded?(section==='skill-market'?'catalog':'installed'):'all'}/></div>
 // The imported marketplace CSS is deliberately scoped to this workspace.
 // Embedded Connections must keep that boundary, or the card grid/toolbar
 // lose their layout while the standalone Extensions screen stays correct.
 if(embedded)return <div className="dominion-plugin-workspace flex min-h-0 w-full flex-1 flex-col">{content}</div>
 const tabs=[
  {id:'plugins',label:en?'Plugins':'플러그인'},
  {id:'packages',label:en?'SDK extensions':'SDK 확장'},
  {id:'skills',label:en?'Skills':'스킬'},
 ] as const
 return <div className="dominion-plugin-workspace flex min-h-0 flex-1 flex-col">
  <nav className="flex shrink-0 flex-wrap gap-5 border-b border-divider px-4 sm:gap-7 sm:px-8" aria-label={en?'Extensions':'확장 기능'}>
   {tabs.map(item=><Button key={item.id} variant="bare" className={'border-b-2 px-1 py-4 text-sm font-semibold '+(active===item.id?'border-brand text-brand':'border-transparent text-muted')} aria-current={active===item.id?'page':undefined} onClick={()=>setTab(item.id)}>{item.label}</Button>)}
  </nav>
  {content}
 </div>
}
