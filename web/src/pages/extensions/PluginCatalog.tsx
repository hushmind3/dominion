import {useEffect,useState} from 'react'
import {BadgeCheck,Check,ChevronRight,LoaderCircle,Plus,Settings,X} from 'lucide-react'
import {get,post} from '../../api'
import {Button,TextInput} from '../../components/Primitives'
import {DialogBackdrop,DialogPanel} from '../../components/Dialog'
import {Notice,useRemote} from '../../components/UI'
import {ChatRichText} from '../../components/ChatRichText'
import {ConnectedAccounts} from '../../components/ConnectedAccounts'
import {useLocale} from '../../i18n'
import {ConnectionsPage} from '../Connections'
import {SdkExtensionsPanel} from './SdkExtensionsPanel'
import {McpPluginSettings} from './McpPluginSettings'
import {PluginConfiguration} from './PluginConfiguration'
import {PluginAssistant} from './PluginAssistant'
import {usePluginDirectory,type Category,type Plugin} from './catalog/usePluginDirectory'
import {loadArtwork} from './catalog/artwork'
import {usePluginInstall,type Installation} from './catalog/usePluginInstall'
import {StandardMarket} from './StandardMarket'
import {TrendFeed} from './TrendFeed'

type Detail={readme?:string|null;version?:{pluginManifestSummary?:{bundledSkills?:Surface[];channels?:Surface[];mcpServers?:Surface[];contracts?:Record<string,Surface[]>}}}
type Surface=string|{name?:string;id?:string;description?:string}
export type MarketView='catalog'|'standard'|'trends'
const stateDotClass=(item:Plugin)=>'inline-block size-2.5 shrink-0 rounded-full '+(item.host?.state==='needs-setup'?'bg-status-warning':item.host?.state==='error'?'bg-status-danger':item.enabled?'bg-status-success':'bg-muted-faint')
export function PluginCatalog({initialCategory='all',initialInstalledOnly=false,embedded=false,kind,view='catalog',query:externalQuery=''}:{initialCategory?:string;initialInstalledOnly?:boolean;embedded?:boolean;kind?:string;view?:MarketView;query?:string}={}){
 const en=useLocale()==='en'
 const query=externalQuery,[search,setSearch]=useState(''),[filter,setFilter]=useState(kind||initialCategory),[installedOnly,setInstalledOnly]=useState(initialInstalledOnly),[selected,setSelected]=useState<Plugin>(),[progress,setProgress]=useState<string>(),[administration,setAdministration]=useState(false),[mcpError,setMcpError]=useState('')
 useEffect(()=>{const timer=setTimeout(()=>setSearch(query.trim()),300);return()=>clearTimeout(timer)},[query])
 const catalog=usePluginDirectory(filter,search,installedOnly),operations=usePluginInstall(()=>void catalog.reload())
 const current=selected&&(catalog.items.find(item=>item.name===selected.name)||selected)
 const overview=filter==='all'&&!search&&!installedOnly
 // One wide grid instead of stacked featured/popular/category shelves
 // repeating the same cards down a long scroll. Categories are the
 // horizontal filter row; overview just floats featured/popular first.
 const gridItems=overview?[...catalog.items].sort((a,b)=>
  Number(b.featured??false)-Number(a.featured??false)||(a.featuredRank??0)-(b.featuredRank??0)||
  Number(b.trending??false)-Number(a.trending??false)||(a.trendingRank??0)-(b.trendingRank??0)):catalog.items
 const gridLabel=installedOnly?(en?'Installed plugins':'설치된 플러그인')
  :search?(en?'Search results':'검색 결과')
  :filter==='all'?(en?'All plugins':'전체 플러그인')
  :filter==='featured'?(en?'Featured':'추천')
  :filter==='popular'?(en?'Popular':'인기')
  :catalog.categories.find(category=>category.slug===filter)?.label||(en?'Plugins':'플러그인')
 const install=async(plugin:Plugin)=>{
  if(plugin.connection){
   const connection=plugin.connection
   if(!connection.packageName&&!connection.url){setMcpError(en?'This server has no supported npm package or HTTPS endpoint yet.':'이 서버는 현재 지원하는 npm 패키지나 HTTPS 주소를 제공하지 않습니다.');return}
   setMcpError('')
   try{const packageRef=connection.packageVersion?`${connection.packageName}@${connection.packageVersion}`:connection.packageName;const saved=await post<{name:string}>('/api/mcp',{name:plugin.displayName||connection.name,transport:connection.packageName?'stdio':'http',command:connection.packageName?'npx':undefined,args:packageRef?['-y',packageRef]:[],url:connection.url||'',enabled:true});setSelected(plugin);await catalog.reload();const tools=await get<{server:string}[]>('/api/mcp/discover');if(!tools.some(tool=>tool.server===saved.name))setMcpError(en?'Connected, but no tools were returned. Open settings to add credentials or check the server.':'연결은 등록했지만 도구가 반환되지 않았습니다. 설정에서 인증 정보나 서버 상태를 확인하세요.')}catch(e){setMcpError((e as Error).message);await catalog.reload()}return}
  if(plugin.nativeKind){setSelected(plugin);return}
  if(!plugin.latestVersion)return
  await operations.install(plugin.name,plugin.latestVersion);setProgress(plugin.name)
 }
 return <section aria-label={en?'Plugin catalog':'플러그인 둘러보기'} className="flex min-h-0 min-w-0 flex-1 flex-col">
  <Notice message={mcpError}/>
  {current?<PluginDetails item={current} en={en} onBack={()=>setSelected(undefined)} onChanged={()=>void catalog.reload()} onInstall={()=>void install(current)} operation={operations.entries.get(current.name)} onProgress={()=>setProgress(current.name)}/>:<div className={'min-h-0 min-w-0 flex-1 overflow-auto '+(embedded?'px-0 pt-1 pb-6':'px-4 pt-4 pb-10 sm:px-6')}>
   {view==='standard'&&<StandardMarket onInstalled={()=>void catalog.reload()}/>}
   {view==='trends'&&<TrendFeed/>}
   {view==='catalog'&&<>
   <div className="mb-3 flex flex-wrap items-center gap-2">
    <select aria-label={en?'Plugin category':'플러그인 분야'} value={filter} onChange={e=>setFilter(e.target.value)} className="min-h-9 rounded-xl border border-divider bg-surface-raised px-2 text-ui-xs text-ink">
     <option value="all">{en?'All':'전체'}</option>
     <option value="featured">{en?'Featured':'추천'}</option>
     <option value="popular">{en?'Popular':'인기'}</option>
     {catalog.categories.map(category=><option key={category.slug} value={category.slug}>{category.label}</option>)}
    </select>
    <label className="flex items-center gap-2 text-xs text-muted"><input type="checkbox" checked={installedOnly} onChange={e=>setInstalledOnly(e.target.checked)}/>{en?'Installed only':'설치된 항목만'}</label>
    <Button variant="secondary" size="icon" className="ml-auto" aria-label={en?'Plugin administration':'플러그인 관리 설정'} onClick={()=>setAdministration(true)}><Settings size={17}/></Button>
   </div>
   <Notice message={operations.error}/>
   {catalog.loading&&<p role="status" className="my-4 flex items-center gap-2 text-sm text-muted"><LoaderCircle size={17} className="animate-spin"/>{en?'Loading…':'불러오는 중…'}</p>}
   {!catalog.loading&&gridItems.length>0&&<section aria-label={gridLabel}>
    <div className="mb-3 flex items-baseline gap-2"><h2 className="text-base font-semibold">{gridLabel}</h2><span className="text-ui-tiny text-muted">{gridItems.length}</span></div>
    <div className="grid grid-cols-[repeat(auto-fill,minmax(250px,1fr))] gap-3 max-[760px]:grid-cols-[repeat(auto-fill,minmax(220px,1fr))]">{gridItems.map(item=><PluginCard key={item.name} item={item} en={en} operation={operations.entries.get(item.name)} onOpen={()=>setSelected(item)} onInstall={()=>void install(item)} onProgress={()=>setProgress(item.name)}/>)}</div>
   </section>}
   {!catalog.loading&&!catalog.items.length&&<p role="status" className="p-10 text-center text-muted">{catalog.error||catalog.offline?(en?'The market cannot be reached right now. Installed plugins still work; try again later.':'지금은 마켓에 연결할 수 없어요. 설치된 플러그인은 그대로 동작합니다. 잠시 후 다시 열어 보세요.'):(en?'No matching plugins. Try another search or category.':'일치하는 플러그인이 없어요. 검색어나 분야를 바꿔 보세요.')}</p>}
   {catalog.hasMore&&<div className="my-5 text-center"><Button variant="secondary" disabled={catalog.moreBusy} onClick={()=>void catalog.loadMore()}>{catalog.moreBusy?<LoaderCircle size={16} className="animate-spin"/>:null}{en?'Show more':'더 보기'}</Button></div>}
   </>}
  </div>}
  {progress&&operations.entries.get(progress)&&<InstallProgress operation={operations.entries.get(progress)!} en={en} onClose={()=>setProgress(undefined)}/>}
  {administration&&<DialogBackdrop onDismiss={()=>setAdministration(false)}><DialogPanel size="wide" aria-label={en?'Plugin administration':'플러그인 관리 설정'} className="p-6"><PluginAdministration onChanged={()=>void catalog.reload()} onClose={()=>setAdministration(false)}/></DialogPanel></DialogBackdrop>}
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
function PluginCard({item,en,onOpen,onInstall,operation,onProgress}:{item:Plugin;en:boolean;onOpen:()=>void;onInstall:()=>void;operation?:Installation;onProgress:()=>void}){
 return <article className="relative grid min-h-[132px] min-w-0 content-start gap-2 rounded-2xl border border-divider bg-surface-raised p-4 text-inherit transition hover:-translate-y-px hover:border-divider-warm hover:shadow-quiet focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-brand"><Button variant="bare" className="absolute inset-0 z-[2] cursor-pointer rounded-[inherit]" aria-label={(en?'Details: ':'상세 보기: ')+(item.displayName||item.name)} onClick={onOpen}/><div className="grid min-w-0 gap-3"><div className="flex min-w-0 items-center gap-[15px]"><PluginArtwork item={item}/><div className="grid min-w-0 flex-1 content-center"><div className="flex min-w-0 items-center gap-1.5"><h3 className="line-clamp-2 whitespace-normal text-ui-lg font-[650] text-ink">{item.displayName||item.name}</h3>{item.ownerOfficial&&<BadgeCheck className="size-4 shrink-0 text-feature-info-ink" aria-label={en?'Verified publisher':'확인된 게시자'}/>}</div><span className="truncate text-ui-xs leading-[1.3] text-muted">{item.ownerHandle?'@'+item.ownerHandle:item.host?.packageName||item.latestVersion||''}</span></div><div className="relative z-[3] ml-auto flex h-[1lh] shrink-0 items-center">{item.installed?<span className={stateDotClass(item)} role="img" aria-label={item.host?.state==='needs-setup'?(en?'Setup required':'추가 설정 필요'):item.host?.state==='error'?(en?'Needs attention':'확인 필요'):item.enabled?(en?'Enabled':'활성화됨'):(en?'Disabled':'비활성화됨')}/>:<InstallButton en={en} operation={operation} onInstall={onInstall} onProgress={onProgress}/>}</div></div><p className="mt-1 line-clamp-2 min-h-[2.6em] text-ui-xs leading-[1.55] text-muted">{item.summary}</p></div></article>
}
function InstallButton({en,operation,onInstall,onProgress}:{en:boolean;operation?:Installation;onInstall:()=>void;onProgress:()=>void}){
 return <Button variant="secondary" className="shrink-0" aria-busy={operation?.status==='running'} onClick={operation&&operation.status!=='completed'?onProgress:onInstall}>{operation?.status==='running'?<LoaderCircle size={15} className="animate-spin"/>:null}{operation?.status==='running'?(en?'Installing':'설치 중'):operation?.status==='failed'?(en?'Check status':'상태 확인'):(en?'Install':'설치')}</Button>
}
function InstallProgress({operation,en,onClose}:{operation:Installation;en:boolean;onClose:()=>void}){
 const [now,setNow]=useState(Date.now())
 useEffect(()=>{if(operation.status!=='running')return;const timer=setInterval(()=>setNow(Date.now()),1000);return()=>clearInterval(timer)},[operation.status])
 return <DialogBackdrop onDismiss={onClose}><DialogPanel aria-label={en?'Installation progress':'설치 진행 상황'} className="p-7"><div className="flex items-center gap-4 text-ui-sm"><strong className="font-semibold text-ink">{en?'Installation progress':'설치 진행 상황'}</strong><span className="ml-auto text-ui-xs tabular-nums text-muted">{Math.floor(((operation.finishedAt||now)-operation.startedAt)/1000)}{en?'s':'초'}</span><Button variant="ghost" size="icon" onClick={onClose} aria-label={en?'Close installation progress':'설치 진행 상황 닫기'}><X size={17}/></Button></div><ul className="grid gap-3 pt-[18px] empty:pt-0">{operation.activities.map((activity,index)=><li key={index} className="flex min-w-0 items-center gap-[9px] py-1.5 text-ui-sm leading-[1.35]">{activity.status==='completed'||!activity.status&&operation.status==='completed'?<Check size={22} className="text-status-success"/>:activity.status!=='failed'&&operation.status==='running'?<LoaderCircle size={22} className="animate-spin text-brand"/>:<X size={22} className="text-status-danger"/>}<span>{activity.label}</span></li>)}</ul>{operation.status==='completed'&&<p role="status" className="mt-4 font-semibold text-status-success">{en?'Installed and applied':'설치 및 적용 완료'}</p>}<Notice message={operation.error||''}/></DialogPanel></DialogBackdrop>
}
function PluginDetails({item,en,onBack,onChanged,onInstall,operation,onProgress}:{item:Plugin;en:boolean;onBack:()=>void;onChanged:()=>void;onInstall:()=>void;operation?:Installation;onProgress:()=>void}){
 const remote=!item.connection&&!item.appId&&!item.nativeKind&&!item.nativeTools
 const detail=useRemote<Detail>(remote?'/api/plugins/catalog?view=detail&id='+encodeURIComponent(item.name):null,{},false)
 const [asking,setAsking]=useState(false),[settings,setSettings]=useState(false),[busy,setBusy]=useState(false),[error,setError]=useState('')
 const summary=detail.value.version?.pluginManifestSummary
 const contents=[...Object.entries(summary?.contracts||{}).filter(([,items])=>Array.isArray(items)).map(([name,items])=>({name,items})),{name:en?'Skills':'스킬',items:summary?.bundledSkills||[]},{name:en?'Channels':'채널',items:summary?.channels||[]},{name:en?'Connections':'연결',items:summary?.mcpServers||[]},...(item.nativeTools?[{name:en?'Included tools':'포함된 도구',items:item.nativeTools}]:[])].filter(group=>group.items.length)
 const action=async(method:string,params:Record<string,unknown>)=>{if(busy)return;setBusy(true);setError('');try{await post('/api/plugins/host/action',{method,params});onChanged();if(method==='plugins.uninstall')onBack()}catch(e){setError((e as Error).message)}finally{setBusy(false)}}
 return <div className={'grid min-h-0 flex-1 overflow-hidden '+(asking?'grid-cols-[minmax(0,1fr)_clamp(360px,31vw,640px)] max-[1050px]:grid-cols-[minmax(0,1fr)_360px] max-[760px]:grid-cols-[minmax(0,1fr)]':'grid-cols-[minmax(0,1fr)]')}><div className={'min-w-0 overflow-auto px-10 pt-[30px] pb-16 max-[1050px]:p-6 '+(asking?'max-[760px]:hidden':'')}><nav className="mb-9 flex items-center gap-3 text-ui-base text-muted" aria-label={en?'Plugin navigation':'플러그인 경로'}><Button variant="bare" className="shrink-0 hover:text-ink-soft" onClick={onBack}>{en?'Plugins':'플러그인'}</Button><ChevronRight size={16} className="shrink-0"/><span className="min-w-0 truncate">{item.displayName||item.name}</span></nav><section className="w-full min-w-0"><div className="mb-9 flex items-start gap-[30px]"><PluginArtwork item={item} large/><div className="min-w-0"><h1 className="text-ui-heading font-[720] leading-[1.25] tracking-[-0.03em]">{item.displayName||item.name}</h1><p className="mt-[15px] text-ui-emphasis text-muted">{item.ownerHandle?'@'+item.ownerHandle:item.host?.packageName||'Dominion'} {item.ownerOfficial&&<BadgeCheck className="inline size-5 text-feature-info-ink"/>}</p><p className="mt-5 mb-7 max-w-[720px] text-ui-emphasis leading-[1.75] text-muted">{item.summary}</p><div className="mt-6 flex flex-wrap items-center gap-2.5">{!item.installed&&<InstallButton en={en} operation={operation} onInstall={onInstall} onProgress={onProgress}/>}<Button onClick={()=>setAsking(true)}>{en?'Ask about this plugin':'이 플러그인에 대해 질문하기'}</Button>{item.host&&<><Button variant="secondary" disabled={busy} onClick={()=>void action('plugins.setEnabled',{pluginId:item.host!.id,enabled:!item.enabled})}>{item.enabled?(en?'Disable':'비활성화'):(en?'Enable':'활성화')}</Button>{item.host.removable&&<Button variant="secondary" disabled={busy} onClick={()=>void action('plugins.uninstall',{pluginId:item.host!.id})}>{en?'Remove':'제거'}</Button>}<Button variant="secondary" size="icon" aria-label={en?'Plugin settings':'플러그인 설정'} onClick={()=>setSettings(value=>!value)}><Settings size={20}/></Button></>}{item.nativeTools&&<Button variant="secondary" onClick={()=>setSettings(value=>!value)}>{en?'Connected accounts':'연결된 계정'}</Button>}</div></div></div>
  <Notice message={error||detail.error} onRetry={()=>void detail.reload()}/>{detail.loading&&<p role="status" className="my-4 text-muted">{en?'Loading plugin contents…':'플러그인 구성을 불러오는 중…'}</p>}
  {settings&&item.host&&<PluginConfiguration id={item.host.id} onChanged={onChanged}/>}{settings&&item.nativeTools&&<ConnectedAccounts/>}
  {item.connection&&(item.installed?<McpPluginSettings connection={item.connection} onChanged={onChanged} onRemoved={onBack}/>:<p className="my-5 text-sm text-muted">{item.connection.packageName||item.connection.url}</p>)}
  {item.appId&&<SdkExtensionsPanel appId={item.appId}/>}{item.nativeKind&&<ConnectionsPage kind={item.nativeKind} embedded/>}
  {contents.length>0&&<section className="min-w-0"><h2 className="mb-5 border-b border-divider pb-4 text-xl font-semibold">{en?'Included features':'이 플러그인에 포함된 기능'}</h2>{contents.map(group=><div key={group.name} className="mb-6"><h3 className="mb-3 text-sm text-muted">{group.name} · {group.items.length}</h3><ul className="divide-y divide-divider">{group.items.map((surface,index)=><li key={index} className="py-4"><strong className="text-sm">{typeof surface==='string'?surface:surface.name||('id' in surface?surface.id:undefined)}</strong>{typeof surface!=='string'&&surface.description&&<p className="mt-2 text-sm leading-6 text-muted">{surface.description}</p>}</li>)}</ul></div>)}</section>}
  {detail.value.readme&&<section className="mt-[35px] min-w-0"><h2 className="mb-5 border-b border-divider pb-4 text-xl font-semibold">README</h2><ChatRichText text={detail.value.readme}/></section>}
 </section></div>{asking&&<PluginAssistant key={item.name} plugin={item} onClose={()=>setAsking(false)} onChanged={onChanged}/>}</div>
}
function PluginAdministration({onChanged,onClose}:{onChanged:()=>void;onClose:()=>void}){
 const en=useLocale()==='en',host=useRemote<{installed:boolean;running:boolean;version:string}>('/api/plugins/host',{installed:false,running:false,version:''})
 const [mode,setMode]=useState<'menu'|'connection'|'app'>('menu'),[error,setError]=useState('')
 return <><div className="mb-5 flex items-center justify-between"><h2 className="text-lg font-semibold">{en?'Plugin administration':'플러그인 관리 설정'}</h2><Button variant="ghost" size="icon" aria-label={en?'Close plugin administration':'플러그인 관리 설정 닫기'} onClick={onClose}><X size={18}/></Button></div><Notice message={error||host.error}/>{mode==='menu'?<div className="grid gap-4"><p className="text-sm text-muted">{host.value.running?(en?'Plugin host is running':'플러그인 준비됨'):(en?'The plugin host starts automatically on installation.':'설치 버튼을 누르면 필요한 준비가 자동으로 됩니다.')} {host.value.version}</p><Button variant="secondary" onClick={()=>setMode('connection')}><Plus size={16}/>{en?'Connect a custom plugin':'직접 플러그인 연결'}</Button><Button variant="secondary" onClick={()=>setMode('app')}>{en?'Register an SDK app':'개발자 앱 등록'}</Button>{!host.value.running&&<Button variant="ghost" onClick={()=>void post('/api/plugins/host/start',{}).then(()=>{void host.reload();onChanged()}).catch(e=>setError(e.message))}>{en?'Check plugin host':'플러그인 준비 확인'}</Button>}{host.value.running&&<Button variant="ghost" onClick={()=>void post('/api/plugins/host/stop',{}).then(()=>{void host.reload();onChanged()}).catch(e=>setError(e.message))}>{en?'Stop plugin host':'플러그인 중지'}</Button>}</div>:mode==='connection'?<McpPluginSettings connection={{name:'',transport:'http',enabled:false}} onChanged={onChanged} onRemoved={onClose}/>:<SdkExtensionsPanel registrationOnly onRegistered={()=>{onChanged();onClose()}}/>}</>
}
