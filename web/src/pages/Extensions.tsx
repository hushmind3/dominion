import {useState} from 'react'
import {Button} from '../components/Primitives'
import {PluginCatalog} from './extensions/PluginCatalog'
import {SkillLibrary} from './extensions/SkillLibrary'
import {SdkIntegrationPanel} from './extensions/SdkIntegrationPanel'
import {ExtensionPackagesPanel} from './extensions/ExtensionPackagesPanel'
import {useLocale} from '../i18n'
export type ExtensionTab='discover'|'market'|'installed'|'plugins'|'skills'|'apps'|'sdk'|'packages'
/** One discovery surface. Transport and installation state are filters, not separate pages. */
export function ExtensionsPage({initialCategory='all'}:{initialCategory?:string}={}){
 const en=useLocale()==='en'
 const [tab,setTab]=useState<'plugins'|'skills'|'sdk'|'packages'>('plugins')
 return <div className="dominion-plugin-workspace flex min-h-0 flex-1 flex-col">
  <nav className="flex min-w-0 max-w-full shrink-0 gap-4 overflow-x-auto overscroll-x-contain border-b border-divider px-3 sm:gap-7 sm:px-8" aria-label={en?'Customize':'사용자 설정'}>
   <Button variant="bare" className={'min-h-11 shrink-0 whitespace-nowrap border-b-2 px-1 py-3 text-sm font-semibold '+(tab==='plugins'?'border-brand text-brand':'border-transparent text-muted')} aria-current={tab==='plugins'?'page':undefined} onClick={()=>setTab('plugins')}>{en?'Plugins':'플러그인'}</Button>
   <Button variant="bare" className={'min-h-11 shrink-0 whitespace-nowrap border-b-2 px-1 py-3 text-sm font-semibold '+(tab==='skills'?'border-brand text-brand':'border-transparent text-muted')} aria-current={tab==='skills'?'page':undefined} onClick={()=>setTab('skills')}>{en?'Skills':'스킬'}</Button>
   <Button variant="bare" className={'min-h-11 shrink-0 whitespace-nowrap border-b-2 px-1 py-3 text-sm font-semibold '+(tab==='sdk'?'border-brand text-brand':'border-transparent text-muted')} aria-current={tab==='sdk'?'page':undefined} onClick={()=>setTab('sdk')}>{en?'SDK':'SDK 연동'}</Button>
   <Button variant="bare" className={'min-h-11 shrink-0 whitespace-nowrap border-b-2 px-1 py-3 text-sm font-semibold '+(tab==='packages'?'border-brand text-brand':'border-transparent text-muted')} aria-current={tab==='packages'?'page':undefined} onClick={()=>setTab('packages')}>{en?'Packages':'확장 패키지'}</Button>
  </nav>
  {tab==='plugins'?<PluginCatalog initialCategory={initialCategory}/>:tab==='skills'?<div className="min-h-0 flex-1 overflow-y-auto"><SkillLibrary/></div>:tab==='sdk'?<div className="min-h-0 min-w-0 flex-1 overflow-y-auto p-3 sm:p-5"><SdkIntegrationPanel/></div>:<div className="min-h-0 min-w-0 flex-1 overflow-y-auto p-3 sm:p-5"><ExtensionPackagesPanel/></div>}
 </div>
}
