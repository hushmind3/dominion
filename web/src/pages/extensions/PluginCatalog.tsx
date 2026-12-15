import {lazy,Suspense,useEffect,useState} from 'react'
import {BadgeCheck,Check,ChevronRight,LoaderCircle,Plus,Settings,Trash2,X} from 'lucide-react'
import {del,get,post} from '../../api'
import {Button,SelectInput} from '../../components/Primitives'
import {DialogBackdrop,DialogPanel} from '../../components/Dialog'
import {Notice,useRemote,Folded} from '../../components/UI'
import {ChatRichText} from '../../components/ChatRichText'
import {useLocale} from '../../i18n'
import {tx} from '../../i18n/uiExtra'
// Detail/admin panels load when opened, not with the catalog list.
const SdkExtensionsPanel=lazy(()=>import('./SdkExtensionsPanel').then(module=>({default:module.SdkExtensionsPanel})))
const McpPluginSettings=lazy(()=>import('./McpPluginSettings').then(module=>({default:module.McpPluginSettings})))
const PluginConfiguration=lazy(()=>import('./PluginConfiguration').then(module=>({default:module.PluginConfiguration})))
const PluginAssistant=lazy(()=>import('./PluginAssistant').then(module=>({default:module.PluginAssistant})))
import {usePluginDirectory,type Plugin} from './catalog/usePluginDirectory'
import {loadArtwork} from './catalog/artwork'
import {usePluginInstall,type Installation} from './catalog/usePluginInstall'

type Detail={readme?:string|null;version?:{pluginManifestSummary?:{bundledSkills?:Surface[];channels?:Surface[];mcpServers?:Surface[];contracts?:Record<string,Surface[]>}}}
type Surface=string|{name?:string;id?:string;description?:string}
const installable=(item:Plugin)=>item.connection?Boolean(item.connection.packageName||item.connection.url):Boolean(item.latestVersion&&!item.nativeKind&&!item.appId)
const stateDotClass=(item:Plugin)=>'inline-block size-2.5 shrink-0 rounded-full '+(item.host?.state==='needs-setup'?'bg-status-warning':item.host?.state==='error'?'bg-status-danger':item.enabled?'bg-status-success':'bg-muted-faint')
export function PluginCatalog({initialInstalledOnly=false}:{initialInstalledOnly?:boolean}={}){
 useLocale()
 const [filter,setFilter]=useState('all'),[installedOnly]=useState(initialInstalledOnly),[selected,setSelected]=useState<Plugin>(),[progress,setProgress]=useState<string>(),[administration,setAdministration]=useState(false),[mcpError,setMcpError]=useState('')
 const catalog=usePluginDirectory(filter,'',installedOnly),operations=usePluginInstall(()=>void catalog.reload())
 const current=selected&&(catalog.items.find(item=>item.name===selected.name)||selected)
 const overview=filter==='all'&&!installedOnly
 // One wide grid instead of stacked featured/popular/category shelves
 // repeating the same cards down a long scroll. Categories are the
 // horizontal filter row; overview just floats featured/popular first.
 const choosable=catalog.items.filter(item=>item.installed||installable(item))
 const gridItems=overview?[...choosable].sort((a,b)=>
  Number(b.featured??false)-Number(a.featured??false)||(a.featuredRank??0)-(b.featuredRank??0)||
  Number(b.trending??false)-Number(a.trending??false)||(a.trendingRank??0)-(b.trendingRank??0)):choosable
 const gridLabel=installedOnly?(tx('plugcat.installed.plugins.36ba3f'))
  :filter==='all'?(tx('plugcat.all.plugins.6c56e1'))
  :filter==='featured'?(tx('plugcat.featured.ae31ad'))
  :filter==='popular'?(tx('plugcat.popular.9bc2c5'))
  :catalog.categories.find(category=>category.slug===filter)?.label||(tx('plugcat.plugins.ab2e26'))
 const install=async(plugin:Plugin)=>{
  if(plugin.connection){
   const connection=plugin.connection
   if(!connection.packageName&&!connection.url){setMcpError(tx('plugcat.this.tool.cannot.be.connected.here.259705'));return}
   setMcpError('')
   try{const packageRef=connection.packageVersion?`${connection.packageName}@${connection.packageVersion}`:connection.packageName;const saved=await post<{name:string}>('/api/mcp',{name:plugin.displayName||connection.name,transport:connection.packageName?'stdio':'http',command:connection.packageName?'npx':undefined,args:packageRef?['-y',packageRef]:[],url:connection.url||'',enabled:true});setSelected(plugin);await catalog.reload();const tools=await get<{server:string}[]>('/api/mcp/discover');if(!tools.some(tool=>tool.server===saved.name))setMcpError(tx('plugcat.connected.but.no.tools.were.returned.cef9f4'))}catch(e){setMcpError((e as Error).message);await catalog.reload()}return}
  if(plugin.nativeKind){setSelected(plugin);return}
  if(!plugin.latestVersion)return
  await operations.install(plugin.name,plugin.latestVersion);setProgress(plugin.name)
 }
 // Removal from the list, same scope as install: an MCP connection is
 // deleted as a connection, a host plugin through the host. Detail
 // screens keep their own remove buttons; this only ends the asymmetry
 // where the list could install but never remove.
 const remove=async(plugin:Plugin)=>{
  setMcpError('')
  try{
   if(plugin.connection?.id)await del('/api/mcp/'+encodeURIComponent(plugin.connection.id))
   else if(plugin.host?.removable)await post('/api/plugins/host/action',{method:'plugins.uninstall',params:{pluginId:plugin.host.id}})
   else return
   await catalog.reload()
  }catch(e){setMcpError((e as Error).message)}
 }
 return <section aria-label={tx('plugcat.plugin.catalog.0736c5')} className="flex min-h-0 min-w-0 flex-1 flex-col">
  <Notice message={mcpError}/>
  {current?<PluginDetails item={current} onBack={()=>setSelected(undefined)} onChanged={()=>void catalog.reload()} onInstall={()=>void install(current)} operation={operations.entries.get(current.name)} onProgress={()=>setProgress(current.name)}/>:<div className={'min-h-0 min-w-0 flex-1 overflow-auto '+'px-4 pt-4 pb-6 sm:px-6'}>
   <>
   <Notice message={operations.error}/>
   {catalog.loading&&<p role="status" className="my-4 flex items-center gap-2 text-sm text-muted"><LoaderCircle size={17} className="animate-spin"/>{tx('runevent.loading.f4f838')}</p>}
   {!catalog.loading&&gridItems.length>0&&<section aria-label={gridLabel}>
    <h2 className="mb-1 text-base font-semibold">{gridLabel}</h2>
    <div className="divide-y divide-divider">{gridItems.map(item=><PluginCard key={item.name} item={item} operation={operations.entries.get(item.name)} onOpen={()=>setSelected(item)} onInstall={()=>void install(item)} onRemove={()=>void remove(item)} onProgress={()=>setProgress(item.name)}/>)}</div>
   </section>}
   {!catalog.loading&&!choosable.length&&<p role="status" className="p-6 text-center text-muted">{catalog.error||catalog.offline?(tx('plugcat.the.market.cannot.be.reached.right.c0b096')):(tx('plugcat.no.plugins.in.this.category.yet.e7e508'))}</p>}
   <Folded className="mt-4" label={tx('plugcat.more.4bab2d')}><div className="mt-3 flex flex-wrap items-center gap-2">
    <SelectInput aria-label={tx('plugcat.plugin.category.330e42')} value={filter} onChange={e=>setFilter(e.target.value)} className="min-h-9 w-auto text-ui-xs">
     <option value="all">{tx('plugcat.all.6a7208')}</option>
     <option value="featured">{tx('plugcat.featured.ae31ad')}</option>
     <option value="popular">{tx('plugcat.popular.9bc2c5')}</option>
     {catalog.categories.map(category=><option key={category.slug} value={category.slug}>{category.label}</option>)}
    </SelectInput>
    <Button variant="ghost" size="sm" aria-label={tx('plugcat.plugin.administration.c1e06f')} onClick={()=>setAdministration(true)}><Settings size={15}/>{tx('plugcat.manage.bf58d1')}</Button>
   </div></Folded>
   {catalog.hasMore&&<div className="my-5 text-center"><Button variant="secondary" disabled={catalog.moreBusy} onClick={()=>void catalog.loadMore()}>{catalog.moreBusy?<LoaderCircle size={16} className="animate-spin"/>:null}{tx('plugcat.show.more.25911d')}</Button></div>}
   </>
  </div>}
  {progress&&operations.entries.get(progress)&&<InstallProgress operation={operations.entries.get(progress)!} onClose={()=>setProgress(undefined)}/>}
  {administration&&<DialogBackdrop onDismiss={()=>setAdministration(false)}><DialogPanel size="wide" aria-label={tx('plugcat.plugin.administration.c1e06f')} className="p-6"><PluginAdministration onChanged={()=>void catalog.reload()} onClose={()=>setAdministration(false)}/></DialogPanel></DialogBackdrop>}
 </section>
}
function artwork(value?:string|null){if(!value)return undefined;try{const url=new URL(value,'https://clawhub.ai');return url.protocol==='https:'?'/api/plugins/artwork?src='+encodeURIComponent(url.href):undefined}catch{return undefined}}
function PluginArtwork({item,large=false}:{item:Plugin;large?:boolean}){
 const sources=[...new Set([artwork(item.icon),artwork(item.ownerImage)].filter(Boolean))] as string[]
 const [index,setIndex]=useState(0),[data,setData]=useState<string>()
 const source=sources[index]
 useEffect(()=>setIndex(0),[item.icon,item.ownerImage])
 useEffect(()=>{let live=true;setData(undefined);if(source)void loadArtwork(source).then(value=>{if(live)setData(value)}).catch(()=>{if(live)setIndex(value=>value+1)});return()=>{live=false}},[source])
 return <span className={'grid shrink-0 place-items-center overflow-hidden bg-transparent '+(large?'size-[120px] rounded-[26px] max-[1050px]:size-20':'size-12 rounded-xl')}>{data?<img src={data} alt="" loading="lazy" onError={()=>setIndex(value=>value+1)} className="h-full w-full object-contain"/>:<span className="grid h-full w-full place-items-center bg-divider-quiet text-ui-emphasis font-[650] text-brand-deep">{(item.displayName||item.name).slice(0,2).toUpperCase()}</span>}</span>
}
function PluginCard({item,onOpen,onInstall,onRemove,operation,onProgress}:{item:Plugin;onOpen:()=>void;onInstall:()=>void;onRemove:()=>void;operation?:Installation;onProgress:()=>void}){
 const removable=item.installed&&Boolean(item.connection?.id||item.host?.removable)
 return <article className="relative flex min-w-0 items-center gap-3 py-3.5 text-inherit focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-brand"><Button variant="bare" className="absolute inset-0 z-[2] cursor-pointer" aria-label={(tx('plugcat.details.a8a9c7'))+(item.displayName||item.name)} onClick={onOpen}/><PluginArtwork item={item}/><div className="grid min-w-0 flex-1 content-center gap-0.5"><div className="flex min-w-0 items-center gap-1.5"><h3 className="truncate text-ui-base font-[650] text-ink">{item.displayName||item.name}</h3>{item.ownerOfficial&&<BadgeCheck className="size-4 shrink-0 text-ink-soft" aria-label={tx('plugcat.verified.publisher.acac8f')}/>}</div><p className="line-clamp-2 text-ui-xs leading-[1.5] text-muted">{item.summary}</p></div><div className="relative z-[3] ml-auto flex shrink-0 items-center gap-2">{item.installed?<><span className={stateDotClass(item)} role="img" aria-label={item.host?.state==='needs-setup'?(tx('plugcat.setup.required.9fa0e0')):item.host?.state==='error'?(tx('plugcat.needs.attention.a12672')):item.enabled?(tx('plugcat.enabled.df174a')):(tx('plugcat.disabled.f4f447'))}/>{removable&&<Button variant="ghost" size="sm" aria-label={(tx('skilllib.remove.d4be5a'))+' '+(item.displayName||item.name)} onClick={onRemove}><Trash2 size={14}/>{tx('skilllib.remove.d4be5a')}</Button>}</>:installable(item)?<InstallButton operation={operation} onInstall={onInstall} onProgress={onProgress}/>:null}</div></article>
}
function InstallButton({operation,onInstall,onProgress}:{operation?:Installation;onInstall:()=>void;onProgress:()=>void}){
 return <Button variant="secondary" className="shrink-0" aria-busy={operation?.status==='running'} onClick={operation&&operation.status!=='completed'?onProgress:onInstall}>{operation?.status==='running'?<LoaderCircle size={15} className="animate-spin"/>:null}{operation?.status==='running'?(tx('stdmarket.installing.9604c3')):operation?.status==='failed'?(tx('plugcat.check.status.07adf9')):(tx('stdmarket.install.2371e8'))}</Button>
}
function InstallProgress({operation,onClose}:{operation:Installation;onClose:()=>void}){
 const [now,setNow]=useState(Date.now())
 useEffect(()=>{if(operation.status!=='running')return;const timer=setInterval(()=>setNow(Date.now()),1000);return()=>clearInterval(timer)},[operation.status])
 return <DialogBackdrop onDismiss={onClose}><DialogPanel aria-label={tx('plugcat.installation.progress.87ec87')} className="p-7"><div className="flex items-center gap-4 text-ui-sm"><strong className="font-semibold text-ink">{tx('plugcat.installation.progress.87ec87')}</strong><span className="ml-auto text-ui-xs tabular-nums text-muted">{Math.floor(((operation.finishedAt||now)-operation.startedAt)/1000)}{tx('plugcat.s.a0f149')}</span><Button variant="ghost" size="icon" onClick={onClose} aria-label={tx('plugcat.close.installation.progress.052bf6')}><X size={17}/></Button></div><ul className="grid gap-3 pt-[18px] empty:pt-0">{operation.activities.map((activity,index)=><li key={index} className="flex min-w-0 items-center gap-[9px] py-1.5 text-ui-sm leading-[1.35]">{activity.status==='completed'||!activity.status&&operation.status==='completed'?<Check size={22} className="text-status-success"/>:activity.status!=='failed'&&operation.status==='running'?<LoaderCircle size={22} className="animate-spin text-brand"/>:<X size={22} className="text-status-danger"/>}<span>{activity.label}</span></li>)}</ul>{operation.status==='completed'&&<p role="status" className="mt-4 font-semibold text-status-success">{tx('plugcat.installed.and.applied.ecd5ac')}</p>}<Notice message={operation.error||''}/></DialogPanel></DialogBackdrop>
}
function PluginDetails({item,onBack,onChanged,onInstall,operation,onProgress}:{item:Plugin;onBack:()=>void;onChanged:()=>void;onInstall:()=>void;operation?:Installation;onProgress:()=>void}){
 const remote=!item.connection&&!item.appId&&!item.nativeKind&&!item.nativeTools
 const detail=useRemote<Detail>(remote?'/api/plugins/catalog?view=detail&id='+encodeURIComponent(item.name):null,{},false)
 const [asking,setAsking]=useState(false),[settings,setSettings]=useState(false),[busy,setBusy]=useState(false),[error,setError]=useState('')
 const summary=detail.value.version?.pluginManifestSummary
 const contents=[...Object.entries(summary?.contracts||{}).filter(([,items])=>Array.isArray(items)).map(([name,items])=>({name,items})),{name:tx('stdmarket.skills.a691e4'),items:summary?.bundledSkills||[]},{name:tx('agents.channels'),items:summary?.channels||[]},{name:tx('plugcat.connections.8f3509'),items:summary?.mcpServers||[]},...(item.nativeTools?[{name:tx('plugcat.included.tools.e381af'),items:item.nativeTools}]:[])].filter(group=>group.items.length)
 const action=async(method:string,params:Record<string,unknown>)=>{if(busy)return;setBusy(true);setError('');try{await post('/api/plugins/host/action',{method,params});onChanged();if(method==='plugins.uninstall')onBack()}catch(e){setError((e as Error).message)}finally{setBusy(false)}}
 return <div className={'grid min-h-0 flex-1 overflow-hidden '+(asking?'grid-cols-[minmax(0,1fr)_clamp(360px,31vw,640px)] max-[1050px]:grid-cols-[minmax(0,1fr)_360px] max-[760px]:grid-cols-[minmax(0,1fr)]':'grid-cols-[minmax(0,1fr)]')}><div className={'min-w-0 overflow-auto px-4 pt-4 pb-6 sm:px-6 '+(asking?'max-[760px]:hidden':'')}><nav className="mb-4 flex items-center gap-3 text-ui-base text-muted" aria-label={tx('plugcat.plugin.navigation.bf467f')}><Button variant="bare" className="shrink-0 hover:text-ink-soft" onClick={onBack}>{tx('plugcat.plugins.ab2e26')}</Button><ChevronRight size={16} className="shrink-0"/><span className="min-w-0 truncate">{item.displayName||item.name}</span></nav><section className="w-full min-w-0"><div className="mb-5 flex flex-wrap items-start gap-5"><PluginArtwork item={item} large/><div className="min-w-0"><h1 className="text-ui-heading font-[720] leading-[1.25] tracking-[-0.03em]">{item.displayName||item.name}</h1><p className="mt-[15px] text-ui-emphasis text-muted">{item.ownerHandle?'@'+item.ownerHandle:item.host?.packageName||'Dominion'} {item.ownerOfficial&&<BadgeCheck className="inline size-5 text-ink-soft"/>}</p><p className="mt-3 max-w-[720px] text-ui-emphasis leading-[1.75] text-muted">{item.summary}</p><div className="mt-4 flex flex-wrap items-center gap-2.5">{!item.installed&&installable(item)&&<InstallButton operation={operation} onInstall={onInstall} onProgress={onProgress}/>}<Button onClick={()=>setAsking(true)}>{tx('plugcat.ask.about.this.plugin.9a9956')}</Button>{item.host&&<><Button variant="secondary" disabled={busy} onClick={()=>void action('plugins.setEnabled',{pluginId:item.host!.id,enabled:!item.enabled})}>{item.enabled?(tx('algo.disable.9b81f6')):(tx('skilllib.enable.f0c476'))}</Button>{item.host.removable&&<Button variant="secondary" disabled={busy} onClick={()=>void action('plugins.uninstall',{pluginId:item.host!.id})}>{tx('skilllib.remove.d4be5a')}</Button>}<Button variant="secondary" size="icon" aria-label={tx('plugcat.plugin.settings.d7eea8')} onClick={()=>setSettings(value=>!value)}><Settings size={20}/></Button></>}</div></div></div>
  <Notice message={error||detail.error} onRetry={()=>void detail.reload()}/>{detail.loading&&<p role="status" className="my-4 text-muted">{tx('plugcat.loading.plugin.contents.ca335a')}</p>}
  {settings&&item.host&&<Suspense fallback={null}><PluginConfiguration id={item.host.id} onChanged={onChanged}/></Suspense>}
  {item.connection&&item.installed&&<Folded className="my-4" label={tx('plugcat.connection.details.ab30a5')}><Suspense fallback={null}><McpPluginSettings connection={item.connection} onChanged={onChanged} onRemoved={onBack}/></Suspense></Folded>}
  {item.connection&&!item.installed&&installable(item)&&<p className="my-4 text-sm text-muted">{tx('plugcat.install.it.to.connect.and.use.d9fc1c')}</p>}
  {item.appId&&item.installed&&<Folded className="my-4" label={tx('plugcat.more.4bab2d')}><Suspense fallback={null}><SdkExtensionsPanel appId={item.appId}/></Suspense></Folded>}
  {item.nativeKind&&<p className="my-4 text-sm text-muted">{tx('plugcat.built.in.feature.manage.it.in.e9a53a')}</p>}
  {contents.length>0&&<section className="min-w-0"><h2 className="mb-3 border-b border-divider pb-2 text-ui-lg font-semibold">{tx('plugcat.included.features.b87fa8')}</h2>{contents.map(group=><div key={group.name} className="mb-6"><h3 className="mb-3 text-sm text-muted">{group.name}</h3><ul className="divide-y divide-divider">{group.items.map((surface,index)=><li key={index} className="py-4"><strong className="text-sm">{typeof surface==='string'?surface:surface.name}</strong>{typeof surface!=='string'&&surface.description&&<p className="mt-2 text-sm leading-6 text-muted">{surface.description}</p>}</li>)}</ul></div>)}</section>}
  {detail.value.readme&&<section className="mt-5 min-w-0"><h2 className="mb-3 border-b border-divider pb-2 text-ui-lg font-semibold">{tx('plugcat.readme.0446cd')}</h2><ChatRichText text={detail.value.readme}/></section>}
 </section></div>{asking&&<Suspense fallback={null}><PluginAssistant key={item.name} plugin={item} onClose={()=>setAsking(false)} onChanged={onChanged}/></Suspense>}</div>
}
function PluginAdministration({onChanged,onClose}:{onChanged:()=>void;onClose:()=>void}){
 useLocale();const host=useRemote<{installed:boolean;running:boolean;version:string}>('/api/plugins/host',{installed:false,running:false,version:''})
 const [mode,setMode]=useState<'menu'|'connection'|'app'>('menu'),[error,setError]=useState('')
 return <><div className="mb-5 flex items-center justify-between"><h2 className="text-lg font-semibold">{tx('plugcat.plugin.administration.c1e06f')}</h2><Button variant="ghost" size="icon" aria-label={tx('plugcat.close.plugin.administration.1099f8')} onClick={onClose}><X size={18}/></Button></div><Notice message={error||host.error}/>{mode==='menu'?<div className="grid gap-4"><p className="text-sm text-muted">{host.value.running?(tx('plugcat.plugin.host.is.running.03a2be')):(tx('plugcat.the.plugin.host.starts.automatically.on.13ee5e'))}</p><Button variant="secondary" onClick={()=>setMode('connection')}><Plus size={16}/>{tx('plugcat.connect.a.custom.plugin.e66a9f')}</Button><Button variant="secondary" onClick={()=>setMode('app')}>{tx('plugcat.register.my.app.2e84eb')}</Button>{!host.value.running&&<Button variant="ghost" onClick={()=>void post('/api/plugins/host/start',{}).then(()=>{void host.reload();onChanged()}).catch(e=>setError(e.message))}>{tx('plugcat.check.plugin.host.f22251')}</Button>}{host.value.running&&<Button variant="ghost" onClick={()=>void post('/api/plugins/host/stop',{}).then(()=>{void host.reload();onChanged()}).catch(e=>setError(e.message))}>{tx('plugcat.stop.plugin.host.c5f797')}</Button>}</div>:mode==='connection'?<Suspense fallback={null}><McpPluginSettings connection={{name:'',transport:'http',enabled:false}} onChanged={onChanged} onRemoved={onClose}/></Suspense>:<Suspense fallback={null}><SdkExtensionsPanel registrationOnly onRegistered={()=>{onChanged();onClose()}}/></Suspense>}</>
}
