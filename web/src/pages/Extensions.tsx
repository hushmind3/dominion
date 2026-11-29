import {useEffect,useState,type KeyboardEvent} from 'react'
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
 type Tab='plugins'|'skills'|'sdk'|'packages'
 const fromLocation=():Tab=>{
  const value=new URLSearchParams(window.location.hash.split('?')[1]||'').get('tab')
  return value==='skills'||value==='sdk'||value==='packages'?value:'plugins'
 }
 const [tab,setTab]=useState<Tab>(fromLocation)
 useEffect(()=>{
  const sync=()=>setTab(fromLocation())
  window.addEventListener('hashchange',sync)
  window.addEventListener('popstate',sync)
  return()=>{window.removeEventListener('hashchange',sync);window.removeEventListener('popstate',sync)}
 },[])
 const choose=(next:Tab)=>{setTab(next);if(window.location.hash.startsWith('#/extensions'))window.location.hash='#/extensions?tab='+next}
 const onTabKey=(event:KeyboardEvent<HTMLButtonElement>,current:Tab)=>{
  const all:Tab[]=['plugins','skills','sdk','packages']
  const index=all.indexOf(current)
  const next=event.key==='ArrowRight'?all[(index+1)%all.length]
   :event.key==='ArrowLeft'?all[(index+all.length-1)%all.length]
   :event.key==='Home'?all[0]:event.key==='End'?all.at(-1):null
  if(!next)return
  event.preventDefault();choose(next)
  event.currentTarget.parentElement?.querySelector<HTMLButtonElement>('[data-extension-tab="'+next+'"]')?.focus()
 }
 return <div className="dominion-plugin-workspace flex min-h-0 flex-1 flex-col">
  <nav role="tablist" className="flex min-w-0 max-w-full shrink-0 gap-4 overflow-x-auto overscroll-x-contain border-b border-divider px-3 sm:gap-7 sm:px-8" aria-label={en?'Customize':'사용자 설정'}>
   <Button variant="bare" className={'min-h-11 shrink-0 whitespace-nowrap border-b-2 px-1 py-3 text-sm font-semibold '+(tab==='plugins'?'border-brand text-brand':'border-transparent text-muted')} role="tab" id="extension-tab-plugins" data-extension-tab="plugins" aria-controls="extension-active-panel" aria-selected={tab==='plugins'} tabIndex={tab==='plugins'?0:-1} onKeyDown={event=>onTabKey(event,'plugins')} onClick={()=>choose('plugins')}>{en?'Plugins':'플러그인'}</Button>
   <Button variant="bare" className={'min-h-11 shrink-0 whitespace-nowrap border-b-2 px-1 py-3 text-sm font-semibold '+(tab==='skills'?'border-brand text-brand':'border-transparent text-muted')} role="tab" id="extension-tab-skills" data-extension-tab="skills" aria-controls="extension-active-panel" aria-selected={tab==='skills'} tabIndex={tab==='skills'?0:-1} onKeyDown={event=>onTabKey(event,'skills')} onClick={()=>choose('skills')}>{en?'Skills':'스킬'}</Button>
   <Button variant="bare" className={'min-h-11 shrink-0 whitespace-nowrap border-b-2 px-1 py-3 text-sm font-semibold '+(tab==='sdk'?'border-brand text-brand':'border-transparent text-muted')} role="tab" id="extension-tab-sdk" data-extension-tab="sdk" aria-controls="extension-active-panel" aria-selected={tab==='sdk'} tabIndex={tab==='sdk'?0:-1} onKeyDown={event=>onTabKey(event,'sdk')} onClick={()=>choose('sdk')}>{en?'SDK':'SDK 연동'}</Button>
   <Button variant="bare" className={'min-h-11 shrink-0 whitespace-nowrap border-b-2 px-1 py-3 text-sm font-semibold '+(tab==='packages'?'border-brand text-brand':'border-transparent text-muted')} role="tab" id="extension-tab-packages" data-extension-tab="packages" aria-controls="extension-active-panel" aria-selected={tab==='packages'} tabIndex={tab==='packages'?0:-1} onKeyDown={event=>onTabKey(event,'packages')} onClick={()=>choose('packages')}>{en?'Packages':'확장 패키지'}</Button>
  </nav>
  <div id="extension-active-panel" role="tabpanel" aria-labelledby={'extension-tab-'+tab} tabIndex={0} className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
   {tab==='plugins'?<PluginCatalog initialCategory={initialCategory}/>:tab==='skills'?<div className="min-h-0 flex-1 overflow-y-auto"><SkillLibrary/></div>:tab==='sdk'?<div className="min-h-0 min-w-0 flex-1 overflow-y-auto p-3 sm:p-5"><SdkIntegrationPanel/></div>:<div className="min-h-0 min-w-0 flex-1 overflow-y-auto p-3 sm:p-5"><ExtensionPackagesPanel/></div>}
  </div>
 </div>
}
