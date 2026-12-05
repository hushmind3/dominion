import {useState} from 'react'
import {Button} from '../components/Primitives'
import {ExtensionPackagesPanel,CodexSkillsPanel,CodexMcpPanel} from './extensions/ExtensionPackagesPanel'
import {useLocale} from '../i18n'

export type ExtensionTab='discover'|'market'|'installed'|'plugins'|'packages'|'skills'|'skill-market'|'apps'
type ExtensionSurface='plugins'|'mcp'|'skills'
const sectionSurface=(section?:ExtensionTab|string):ExtensionSurface=>
 section==='skills'||section==='skill-market'?'skills':section==='installed'?'mcp':'plugins'

export function ExtensionsPage({section,embedded=false}:{initialCategory?:string;section?:ExtensionTab|string;embedded?:boolean}={}){
 const en=useLocale()==='en'
 const [tab,setTab]=useState<ExtensionSurface>(()=>sectionSurface(section))
 const active=embedded?sectionSurface(section):tab
 const content=active==='skills'?<CodexSkillsPanel/>:active==='mcp'?<CodexMcpPanel/>:<ExtensionPackagesPanel/>
 const tabs=[{id:'plugins',label:en?'Plugins':'플러그인'},{id:'mcp',label:'MCP'},{id:'skills',label:en?'Skills':'스킬'}] as const
 return <div className="dominion-plugin-workspace flex min-h-0 flex-1 flex-col">
  {!embedded&&<nav className="flex shrink-0 flex-wrap gap-5 border-b border-divider px-4 sm:gap-7 sm:px-8" aria-label={en?'Extensions':'확장 기능'}>{tabs.map(item=><Button key={item.id} variant="bare" className={'border-b-2 px-1 py-4 text-sm font-semibold '+(active===item.id?'border-brand text-brand':'border-transparent text-muted')} aria-current={active===item.id?'page':undefined} onClick={()=>setTab(item.id)}>{item.label}</Button>)}</nav>}
  <div className="min-h-0 flex-1 overflow-y-auto">{content}</div>
 </div>
}
