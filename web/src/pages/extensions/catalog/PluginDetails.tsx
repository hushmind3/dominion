import {useState} from 'react'
import {BadgeCheck,ChevronRight,Settings} from 'lucide-react'
import {post} from '../../../api'
import {Button} from '../../../components/Primitives'
import {Notice,useRemote} from '../../../components/UI'
import {ChatRichText} from '../../../components/ChatRichText'
import {PluginAssistant} from '../PluginAssistant'
import type {Plugin} from './usePluginDirectory'
import type {Installation} from './usePluginInstall'
import {PluginArtwork,InstallButton} from './PluginCards'
import {PluginSettingSurfaces} from './PluginSurfaces'

type Surface=string|{name?:string;id?:string;description?:string}
type Detail={readme?:string|null;version?:{pluginManifestSummary?:{bundledSkills?:Surface[];channels?:Surface[];mcpServers?:Surface[];contracts?:Record<string,Surface[]>}}}

export function PluginDetails({item,en,onBack,onChanged,onInstall,operation,onProgress}:{item:Plugin;en:boolean;onBack:()=>void;onChanged:()=>void;onInstall:()=>void;operation?:Installation;onProgress:()=>void}){
 const remote=!item.connection&&!item.appId&&!item.nativeKind&&!item.nativeTools&&!item.packageId
 const detail=useRemote<Detail>(remote?'/api/plugins/catalog?view=detail&id='+encodeURIComponent(item.name):null,{},false)
 const [asking,setAsking]=useState(false),[settings,setSettings]=useState(false),[busy,setBusy]=useState(false),[error,setError]=useState('')
 const summary=detail.value.version?.pluginManifestSummary
 const contents=[...Object.entries(summary?.contracts||{}).filter(([,items])=>Array.isArray(items)).map(([name,items])=>({name,items})),{name:en?'Skills':'스킬',items:summary?.bundledSkills||[]},{name:en?'Channels':'채널',items:summary?.channels||[]},{name:en?'Connections':'연결',items:summary?.mcpServers||[]},...(item.nativeTools?[{name:en?'Included tools':'포함된 도구',items:item.nativeTools}]:[]),...(item.packageTools?[{name:en?'Package tools':'패키지 도구',items:item.packageTools}]:[])].filter(group=>group.items.length)
 const action=async(method:string,params:Record<string,unknown>)=>{if(busy)return;setBusy(true);setError('');try{await post('/api/plugins/host/action',{method,params});onChanged();if(method==='plugins.uninstall')onBack()}catch(e){setError((e as Error).message)}finally{setBusy(false)}}
 return <div className={'plugin-detail-layout '+(asking?'has-assistant':'')}><div className="plugin-detail-scroll"><nav className="plugins-settings-breadcrumb" aria-label={en?'Plugin navigation':'플러그인 경로'}><button type="button" onClick={onBack}>{en?'Plugins':'플러그인'}</button><ChevronRight size={16}/><span>{item.displayName||item.name}</span></nav><section className="plugin-catalog-detail plugin-catalog-detail--no-sidebar"><div className="plugin-catalog-detail__hero"><PluginArtwork item={item} large/><div className="plugin-catalog-detail__heading"><h1 className="plugin-detail-title">{item.displayName||item.name}</h1><p className="plugin-detail-author">{item.ownerHandle?'@'+item.ownerHandle:item.host?.packageName||'Dominion'} {item.ownerOfficial&&<BadgeCheck className="inline size-5 text-blue-600"/>}</p><p className="plugin-catalog-detail__summary">{item.summary}</p><div className="plugin-catalog-detail__actions">{!item.installed&&<InstallButton en={en} operation={operation} onInstall={onInstall} onProgress={onProgress}/>}<Button onClick={()=>setAsking(true)}>{en?'Ask about this plugin':'이 플러그인에 대해 질문하기'}</Button>{item.host&&<><Button variant="secondary" disabled={busy} onClick={()=>void action('plugins.setEnabled',{pluginId:item.host!.id,enabled:!item.enabled})}>{item.enabled?(en?'Disable':'비활성화'):(en?'Enable':'활성화')}</Button>{item.host.removable&&<Button variant="secondary" disabled={busy} onClick={()=>void action('plugins.uninstall',{pluginId:item.host!.id})}>{en?'Remove':'제거'}</Button>}<Button variant="secondary" size="icon" aria-label={en?'Plugin settings':'플러그인 설정'} onClick={()=>setSettings(value=>!value)}><Settings size={20}/></Button></>}{item.nativeTools&&<Button variant="secondary" onClick={()=>setSettings(value=>!value)}>{en?'Connected accounts':'연결된 계정'}</Button>}</div></div></div>
  <Notice message={error||detail.error} onRetry={()=>void detail.reload()}/>{detail.loading&&<p role="status" className="my-4 text-muted">{en?'Loading plugin contents…':'플러그인 구성을 불러오는 중…'}</p>}
  <PluginSettingSurfaces item={item} settings={settings} onChanged={onChanged} onBack={onBack}/>
  {contents.length>0&&<section className="plugin-catalog-detail__panel"><h2 className="mb-5 border-b border-divider pb-4 text-xl font-semibold">{en?'Included features':'이 플러그인에 포함된 기능'}</h2>{contents.map(group=><div key={group.name} className="mb-6"><h3 className="mb-3 text-sm text-muted">{group.name} · {group.items.length}</h3><ul className="divide-y divide-divider">{group.items.map((surface,index)=><li key={index} className="py-4"><strong className="text-sm">{typeof surface==='string'?surface:surface.name||('id' in surface?surface.id:undefined)}</strong>{typeof surface!=='string'&&surface.description&&<p className="mt-2 text-sm leading-6 text-muted">{surface.description}</p>}</li>)}</ul></div>)}</section>}
  {detail.value.readme&&<section className="plugin-catalog-detail__readme-section"><h2 className="mb-5 border-b border-divider pb-4 text-xl font-semibold">README</h2><ChatRichText text={detail.value.readme}/></section>}
 </section></div>{asking&&<PluginAssistant key={item.name} plugin={item} onClose={()=>setAsking(false)} onChanged={onChanged}/>}</div>
}
