// Plugin catalog shell: state, selection and the install orchestrator only.
import {useEffect,useState} from 'react'
import {ArrowRight,LoaderCircle,Search,Settings,X} from 'lucide-react'
import {get,post} from '../../api'
import {Button,TextInput} from '../../components/Primitives'
import {DialogBackdrop,DialogPanel} from '../../components/Dialog'
import {Notice} from '../../components/UI'
import {useLocale} from '../../i18n'
import {usePluginDirectory,type Plugin} from './catalog/usePluginDirectory'
import {usePluginInstall} from './catalog/usePluginInstall'
import {PluginCard,PluginFilters} from './catalog/PluginCards'
import {PluginDetails} from './catalog/PluginDetails'
import {InstallProgress} from './catalog/InstallProgress'
import {PluginAdministration} from './catalog/PluginAdministration'
import '../../vendor/openclaw/plugins.css'
import '../../vendor/openclaw/install-action.css'
import './plugin-workspace.css'

export function PluginCatalog({initialCategory='all',initialInstalledOnly=false,embedded=false,kind,onMcpRegistered}:{initialCategory?:string;initialInstalledOnly?:boolean;embedded?:boolean;kind?:string;onMcpRegistered?:()=>void}={}){
 const en=useLocale()==='en'
 const [query,setQuery]=useState(''),[search,setSearch]=useState(''),[filter,setFilter]=useState(initialCategory),[installedOnly,setInstalledOnly]=useState(initialInstalledOnly),[selected,setSelected]=useState<Plugin>(),[progress,setProgress]=useState<string>(),[administration,setAdministration]=useState(false),[mcpError,setMcpError]=useState('')
 useEffect(()=>{const timer=setTimeout(()=>setSearch(query.trim()),300);return()=>clearTimeout(timer)},[query])
 const catalog=usePluginDirectory(filter,search,installedOnly,kind),operations=usePluginInstall(()=>void catalog.reload())
 const current=selected&&(catalog.items.find(item=>item.name===selected.name)||selected)
 const overview=filter==='all'&&!search&&!installedOnly
 const shelves=overview?[
  // Show connected services even if the public registry is offline or has no categories.
  {id:'installed',label:en?'Installed and connected':'설치·연결됨',items:catalog.items.filter(item=>item.installed).slice(0,8)},
  {id:'featured',label:en?'Featured':'추천',items:catalog.items.filter(item=>item.featured).sort((a,b)=>(a.featuredRank??0)-(b.featuredRank??0)).slice(0,8)},
  {id:'popular',label:en?'Popular':'인기',items:catalog.items.filter(item=>item.trending).sort((a,b)=>(a.trendingRank??0)-(b.trendingRank??0)).slice(0,8)},
  ...catalog.categories.map(category=>({id:category.slug,label:category.label,items:catalog.items.filter(item=>item.categories?.includes(category.slug)).slice(0,8)})),
 ]:[{id:filter,label:installedOnly?(en?'Installed plugins':'설치된 플러그인'):catalog.categories.find(category=>category.slug===filter)?.label||(filter==='featured'?(en?'Featured':'추천'):filter==='popular'?(en?'Popular':'인기'):(en?'Plugins':'플러그인')),items:catalog.items}]
 const install=async(plugin:Plugin)=>{
  if(plugin.connection){
   const connection=plugin.connection
   if(!connection.packageName&&!connection.url){setMcpError(en?'This server has no supported npm package or HTTPS endpoint yet.':'이 서버는 현재 지원하는 npm 패키지나 HTTPS 주소를 제공하지 않습니다.');return}
   setMcpError('')
   try{const packageRef=connection.packageVersion?`${connection.packageName}@${connection.packageVersion}`:connection.packageName;const saved=await post<{name:string}>('/api/mcp',{name:plugin.displayName||connection.name,transport:connection.packageName?'stdio':'http',command:connection.packageName?'npx':undefined,args:packageRef?['-y',packageRef]:[],url:connection.url||'',enabled:true});setSelected(plugin);await catalog.reload();onMcpRegistered?.();const tools=await get<{server:string}[]>('/api/mcp/discover');if(!tools.some(tool=>tool.server===saved.name))setMcpError(en?'Connected, but no tools were returned. Open settings to add credentials or check the server.':'연결은 등록했지만 도구가 반환되지 않았습니다. 설정에서 인증 정보나 서버 상태를 확인하세요.')}catch(e){setMcpError((e as Error).message);await catalog.reload()}return}
  if(plugin.nativeKind){setSelected(plugin);return}
  if(!plugin.latestVersion)return
  await operations.install(plugin.name,plugin.latestVersion);setProgress(plugin.name)
 }
 return <section aria-label={en?'Plugin catalog':'플러그인 둘러보기'} className="plugin-workspace-content">
  <Notice message={mcpError}/>
  {current?<PluginDetails item={current} en={en} onBack={()=>setSelected(undefined)} onChanged={()=>void catalog.reload()} onInstall={()=>void install(current)} operation={operations.entries.get(current.name)} onProgress={()=>setProgress(current.name)}/>:<div className="plugin-directory-scroll">
   <div className="mb-6 flex items-center gap-4"><label className="plugin-search"><Search size={23}/><TextInput aria-label={en?'Search plugins':'플러그인 검색'} placeholder={en?'Search plugins':'플러그인 검색'} value={query} onChange={e=>setQuery(e.target.value)} className="!border-0 !bg-transparent !text-base !shadow-none focus:!ring-0"/>{query&&<Button variant="ghost" size="icon" aria-label={en?'Clear search':'검색 지우기'} onClick={()=>setQuery('')}><X size={16}/></Button>}</label><Button variant="secondary" size="icon" aria-label={en?'Plugin administration':'플러그인 관리 설정'} onClick={()=>setAdministration(true)}><Settings size={21}/></Button></div>
   <PluginFilters categories={catalog.categories} selected={filter} onSelect={setFilter} en={en}/>
   <label className="mb-6 flex items-center gap-2 text-xs text-muted"><input type="checkbox" checked={installedOnly} onChange={e=>setInstalledOnly(e.target.checked)}/>{en?'Installed only':'설치된 항목만'}</label>
   <Notice message={catalog.error||operations.error} onRetry={()=>void catalog.reload()} retrying={catalog.loading}/>
   {catalog.loading&&<p role="status" className="my-5 flex items-center gap-2 text-sm text-muted"><LoaderCircle size={17} className="animate-spin"/>{en?'Loading registry…':'레지스트리를 불러오는 중…'}</p>}
   {shelves.filter(shelf=>shelf.items.length).map(shelf=><section key={shelf.id} aria-label={shelf.label} className="mb-9"><div className="mb-4 flex items-center justify-between"><h2 className="text-lg font-semibold">{shelf.label}</h2>{overview&&<Button variant="ghost" size="sm" onClick={()=>{if(shelf.id==='installed'){setFilter('all');setInstalledOnly(true)}else setFilter(shelf.id)}}>{en?'View all':'모두 보기'}<ArrowRight size={14}/></Button>}</div><div className="plugin-catalog-grid">{shelf.items.map(item=><PluginCard key={item.name} item={item} en={en} operation={operations.entries.get(item.name)} onOpen={()=>setSelected(item)} onInstall={()=>void install(item)} onProgress={()=>setProgress(item.name)}/>)}</div></section>)}
   {!catalog.loading&&!catalog.items.length&&<p role="status" className="p-10 text-center text-muted">{en?'No matching plugins. Try another search or category.':'일치하는 플러그인이 없어요. 검색어나 분야를 바꿔 보세요.'}</p>}
   {catalog.hasMore&&<div className="my-5 text-center"><Button variant="secondary" disabled={catalog.moreBusy} onClick={()=>void catalog.loadMore()}>{catalog.moreBusy?<LoaderCircle size={16} className="animate-spin"/>:null}{en?'Show more':'더 보기'}</Button></div>}
   <p className="mt-8 text-xs text-muted">ClawHub · MCP Registry <a href="https://clawhub.ai" target="_blank" rel="noreferrer" className="underline">ClawHub</a></p>
  </div>}
  {progress&&operations.entries.get(progress)&&<InstallProgress operation={operations.entries.get(progress)!} en={en} onClose={()=>setProgress(undefined)}/>}
  {administration&&<DialogBackdrop onDismiss={()=>setAdministration(false)}><DialogPanel size="wide" aria-label={en?'Plugin administration':'플러그인 관리 설정'} className="p-6"><PluginAdministration onChanged={()=>void catalog.reload()} onClose={()=>setAdministration(false)}/></DialogPanel></DialogBackdrop>}
 </section>
}
