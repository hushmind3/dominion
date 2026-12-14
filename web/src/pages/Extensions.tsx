import {useEffect,useState} from 'react'
import {Blocks,BookOpenText} from 'lucide-react'
import {Button} from '../components/Primitives'
import {PluginCatalog} from './extensions/PluginCatalog'
import {SkillLibrary} from './extensions/SkillLibrary'
import {useLocale} from '../i18n'
export type ExtensionTab='discover'|'market'|'installed'|'plugins'|'skills'|'skill-market'|'apps'
/**
 * Two horizontal tabs only: Market (plugins/MCP, incl. the installed
 * filter) and Skills. When embedded, the host page (Connections) owns
 * the tab bar, so no second bar or nested scroll box is added here.
 */
export function ExtensionsPage({initialCategory='all',section,embedded=false}:{initialCategory?:string;section?:ExtensionTab|string;embedded?:boolean}={}){
 const en=useLocale()==='en'
 const sectionTab=section==='skills'||section==='skill-market'?'skills':'market'
 const [tab,setTab]=useState<'market'|'skills'>(sectionTab)
 useEffect(()=>{if(section)setTab(sectionTab)},[section,sectionTab])
 const content=tab==='market'
  ?<PluginCatalog key={section==='installed'?'installed':'browse'} initialCategory={section==='installed'?'all':initialCategory} initialInstalledOnly={section==='installed'} embedded={embedded}/>
  :<div className={embedded?'min-w-0':'min-h-0 flex-1 overflow-y-auto'}><SkillLibrary/></div>
 if(embedded)return <div className="flex min-w-0 flex-col">{content}</div>
 const tabs=[
  {id:'market',label:en?'Market':'마켓',icon:Blocks},
  {id:'skills',label:en?'Skills':'스킬',icon:BookOpenText},
 ] as const
 return <div className="flex min-h-0 flex-1 flex-col">
  <nav className="flex shrink-0 gap-1 overflow-x-auto whitespace-nowrap border-b border-divider px-4 py-2 sm:px-6" aria-label={en?'Market and skills':'마켓과 스킬'}>
   {tabs.map(({id,label,icon:Icon})=><Button key={id} variant="bare"
    className={'flex min-h-10 items-center gap-1.5 rounded-[9px] px-3 py-2 text-ui-xs '+(tab===id?'bg-brand-subtle font-[650] text-brand-hover':'text-muted hover:bg-divider-soft')}
    aria-current={tab===id?'page':undefined} onClick={()=>setTab(id)}>
    <Icon size={15}/>{label}
   </Button>)}
  </nav>
  {content}
 </div>
}
