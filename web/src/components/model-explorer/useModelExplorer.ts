import {useCallback,useEffect,useLayoutEffect,useRef,useState} from 'react'
import {ArrowDownToLine,ArrowRight,Check,CircleAlert,CloudDownload,Cpu,ExternalLink,FolderOpen,HardDrive,LoaderCircle,Play,RefreshCw,Search,Square,Trash2,X} from 'lucide-react'
import {Button,SelectInput,TextInput} from '../Primitives'
import {get,post,del} from '../../api'
import {matchesRefreshTarget,type RefreshScope} from '../../refreshEvents'
import {t,useLocale} from '../../i18n'
import {ModelDownloadPanel,type DownloadOption} from '../../features/models/ModelDownloadPanel'
import {translateError} from '../../i18n/errors'
import {classifyRuntimeFailure,engineForModel,memoryFit as getMemoryFit,modelPreflight,planDownloadLaunch,preferredServerModelFormat,requiredMemory,selectRecommended,selectSmaller} from '../../utils/modelHardware'
import {Catalog,Option,Detail,Installed,Job,Runtime,fmt,shorten,compactNumber,cleanMarkdown,updatedLabel,viewTabs,PendingLaunch,launchKey,readPendingLaunch,PendingEngineLaunch,engineLaunchKey,readPendingEngineLaunch} from './shared'

export function useModelExplorer({initialView='installed',hideNavigation=false}:{initialView?:'installed'|'search'|'import';hideNavigation?:boolean}={}){
 useLocale()
 const [view,setView]=useState<'installed'|'search'|'import'>(initialView)
 const [installed,setInstalled]=useState<Installed[]>([])
 const [jobs,setJobs]=useState<Job[]>([])
 const [runtime,setRuntime]=useState<Runtime>({status:'idle'})
 const [runtimes,setRuntimes]=useState<any[]>([])
 const [q,setQ]=useState('')
 const [format,setFormat]=useState('gguf')
 const userChoseFormat=useRef(false)
 const preferredFormat=preferredServerModelFormat(runtime.capabilities?.memory.platform,runtime.capabilities?.memory.arch,runtime.capabilities?.mlx,runtime.capabilities?.gguf)
 useEffect(()=>{if(preferredFormat&&!userChoseFormat.current)setFormat(preferredFormat)},[preferredFormat])
 const [chatOnly,setChatOnly]=useState(false)
 const [maxParams,setMaxParams]=useState('')
 const [sort,setSort]=useState<'downloads'|'likes'|'lastModified'>('downloads')
 const [catalogLayout,setCatalogLayout]=useState<'cards'|'list'>('cards')
 const [catalog,setCatalog]=useState<Catalog[]>([])
 const [limit,setLimit]=useState(80)
 const [selected,setSelected]=useState('')
 const [detail,setDetail]=useState<Detail|null>(null)
 const [detailError,setDetailError]=useState(''),[detailRevision,setDetailRevision]=useState(0),[downloadError,setDownloadError]=useState('')
 const [variant,setVariant]=useState('')
 const [loading,setLoading]=useState(false)
 const [working,setWorking]=useState('')
 const [error,setError]=useState('')
 const [pendingLaunch,setPendingLaunch]=useState<PendingLaunch|null>(readPendingLaunch)
 const [pendingEngineLaunch,setPendingEngineLaunch]=useState<PendingEngineLaunch|null>(readPendingEngineLaunch)
 useEffect(()=>{try{if(pendingEngineLaunch)window.sessionStorage.setItem(engineLaunchKey,JSON.stringify(pendingEngineLaunch));else window.sessionStorage.removeItem(engineLaunchKey)}catch{/* private session */}},[pendingEngineLaunch])
 useEffect(()=>{try{if(pendingLaunch)window.sessionStorage.setItem(launchKey,JSON.stringify(pendingLaunch));else window.sessionStorage.removeItem(launchKey)}catch{/* private browser session */}},[pendingLaunch])
 const [localPath,setLocalPath]=useState('')
 const [picking,setPicking]=useState(false)
 const detailScroll=useRef<HTMLDivElement>(null)
 const catalogueScroll=useRef<HTMLDivElement>(null)
 const localPicker=['127.0.0.1','localhost','[::1]'].includes(window.location.hostname)
 const unsupported=t('models.ui.unsupported')
 const [context,setContext]=useState(4096)
 const refresh=useCallback(async()=>{
  const results=await Promise.allSettled([get<Installed[]>('/api/model-library/installed'),get<Job[]>('/api/model-library/jobs'),get<Runtime>('/api/model-library/runtime'),get<any>('/api/model-library/runtimes')])
  if(results[0].status==='fulfilled')setInstalled(results[0].value)
  if(results[1].status==='fulfilled')setJobs(results[1].value)
  if(results[2].status==='fulfilled')setRuntime(results[2].value)
  if(results[3].status==='fulfilled')setRuntimes(results[3].value?.items||[])
 },[])
 useEffect(()=>{
  let live=true;
  let timer:ReturnType<typeof setTimeout>;
  // Local model state changes slowly; ten seconds is enough and hidden tabs
  // stop polling entirely. Focus triggers an immediate refresh.
  const update=async()=>{if(!document.hidden)await refresh();if(live)timer=setTimeout(update,10000)};
  const onVisible=()=>{if(!document.hidden)void refresh()};
  // The Rust event stream reports model download progress and runtime state.
  // Throttle event-triggered refreshes instead of waiting for the 10-second
  // fallback poll or starting one request per incoming download chunk.
  let eventTimer:ReturnType<typeof setTimeout>|undefined;
  const onChange=(event?:Event)=>{
   if(event?.type==='dominion-data-change'){
    const targets=(event as CustomEvent<RefreshScope>).detail?.targets||[]
    if(!matchesRefreshTarget('/api/model-library/runtime',targets))return
   }
   if(document.hidden||eventTimer)return;
   eventTimer=setTimeout(()=>{
    eventTimer=undefined;
    if(live&&!document.hidden)void refresh();
   },800);
  };
  document.addEventListener('visibilitychange',onVisible);
  window.addEventListener('dominion-refresh',onChange);
  window.addEventListener('dominion-data-change',onChange);
  void update();
  return()=>{
   live=false;
   clearTimeout(timer);clearTimeout(eventTimer);
   document.removeEventListener('visibilitychange',onVisible);
   window.removeEventListener('dominion-refresh',onChange);
   window.removeEventListener('dominion-data-change',onChange);
  };
 },[refresh])
 useLayoutEffect(()=>{if(detailScroll.current){detailScroll.current.scrollTop=0;if(selected&&window.matchMedia('(max-width: 1023px)').matches)detailScroll.current.scrollIntoView({block:'start',behavior:'smooth'})}},[selected])
 useLayoutEffect(()=>{if(catalogueScroll.current)catalogueScroll.current.scrollTop=0},[q])
 useEffect(()=>{
  if(view!=='search')return
  const controller=new AbortController()
  const timer=setTimeout(async()=>{
   setLoading(true)
   try{
    const data=await get<Catalog[]>('/api/model-library/catalog?'+new URLSearchParams({q,limit:String(limit),format,sort,chatOnly:String(chatOnly),...(maxParams?{maxParams}:{})}),controller.signal)
    if(!controller.signal.aborted){setCatalog(data);setSelected(s=>data.some(m=>m.id===s)?s:'');setError('')}
   }catch(e){if(!controller.signal.aborted){setCatalog([]);setSelected('');setError((e as Error).message)}}
   finally{if(!controller.signal.aborted)setLoading(false)}
  },300)
  return()=>{controller.abort();clearTimeout(timer)}
 },[view,q,limit,format,sort,chatOnly,maxParams])
 useEffect(()=>{setLimit(80)},[q,format,sort,chatOnly,maxParams])
 useEffect(()=>{
  if(view!=='search'||!selected){setDetail(null);setVariant('');return}
  const controller=new AbortController()
  setDetail(null);setVariant('');setDetailError('');setDownloadError('')
  get<Detail>('/api/model-library/details?id='+encodeURIComponent(selected),controller.signal).then(d=>{
   if(!controller.signal.aborted){setDetail(d);setVariant(d.options.find(o=>format==='all'||o.format===format)?.id||d.options[0]?.id||'')}
  }).catch(e=>{if(!controller.signal.aborted)setDetailError((e as Error).message)})
  return()=>controller.abort()
 },[selected,view,format,detailRevision])
 const readmePlain=detail?cleanMarkdown(detail.readme):''
 const readmeSummary=detail?(detail.description||readmePlain.slice(0,600)):''
 const option=detail?.options.find(o=>o.id===variant)
 const availableMemory=runtime.capabilities?.memory.free||0
 const totalMemory=runtime.capabilities?.memory.total||0
 const memoryHeadroom=requiredMemory(option?.bytes||0)
 const memoryFit=getMemoryFit(option?.bytes||0,runtime.capabilities?.memory.free||0)
 const gpuMemory=runtime.capabilities?.gpu?.free||0
 const gpuKind=runtime.capabilities?.gpu?.kind||''
 const gpuFit=gpuMemory>0&&option?.bytes?(getMemoryFit(option.bytes,gpuMemory)==='insufficient'?'partial':getMemoryFit(option.bytes,gpuMemory)):'unknown'
 const compatibleOptions=detail?.options.filter(o=>(format==='all'||o.format===format)&&o.bytes>0)||[]
 const recommendation=selectRecommended(compatibleOptions,availableMemory,gpuMemory)
 const recommendedOption=recommendation.option
 const recommendationBasis=recommendation.basis==='gpu'?'GPU 여유 메모리':recommendation.basis==='ram'?'시스템 여유 메모리':''
 const runtimeFailure=classifyRuntimeFailure(runtime.error||'')
 const smaller=selectSmaller(compatibleOptions,option?.bytes||0,availableMemory,gpuMemory)
 const smallerOption=smaller.option
 const selectedJob=jobs.filter(j=>j.repo===detail?.id&&j.optionId===option?.id&&(j.revision||'main')===(detail?.revision||'main')&&['resolving','downloading','paused','failed','cancelled','completed'].includes(j.status)).sort((a,b)=>(b.startedAt||'').localeCompare(a.startedAt||''))[0]
 const installedId=selectedJob?.installedId??
  (selectedJob?.status==='completed'?selectedJob.optionId.split('/').at(-1):undefined)
 const existing=installed.find(m=>m.id===installedId||(m.repo===detail?.id&&m.optionId===option?.id))
 const selectedPreflight=option&&detail?modelPreflight(existing||{id:option.format==='mlx'?'mlx:'+detail.id:'hf:'+detail.id,format:option.format,bytes:option.bytes},runtime.capabilities):null
 const activeModel=installed.find(m=>m.id===runtime.id)
 const pendingEngineModel=installed.find(m=>m.id===pendingEngineLaunch?.id)
 const pendingEngineCheck=pendingEngineModel?modelPreflight(pendingEngineModel,runtime.capabilities):null
 const pendingEngineId=pendingEngineModel?engineForModel(pendingEngineModel):null
 const pendingEngineItem=runtimes.find((item:any)=>item.id===pendingEngineId)
 const needEngine=runtime.capabilities?.gguf.available===false;
 const installing=['checking','downloading','extracting','verifying'].includes(runtime.setup?.status||'');
 const recommendedBackend=runtime.capabilities?.memory.platform==='win32'&&runtime.capabilities.memory.arch==='x64'?'cuda':'cpu';
 const installerPercent=Math.round((runtime.setup?.downloaded||0)/Math.max(1,runtime.setup?.total||0)*100);
 const safe=async(key:string,action:()=>Promise<unknown>):Promise<boolean>=>{
  setWorking(key);setError('')
  try{await action();await refresh();return true}
  catch(e){setError((e as Error).message);return false}
  finally{setWorking('')}
 }
 const importLocal=()=>safe('import',async()=>{
  const result=await post<Installed>('/api/model-library/import',{filePath:localPath.trim(),reference:true})
  setLocalPath('');setView('installed');return result
 })
 const chooseFolder=async()=>{
  if(picking||!localPicker)return;
  setPicking(true);setError('');
  try{const {path}=await post<{path?:string}>('/api/system/pick-folder',{});if(path)setLocalPath(path)}
  catch(e){setError((e as Error).message)}finally{setPicking(false)}
 }
 const chooseLocal=async()=>{
  if(picking||!localPicker)return;
  setPicking(true);setError('');
  try{const {path}=await post<{path?:string}>('/api/model-library/pick-file',{});if(path)setLocalPath(path)}
  catch(e){setError((e as Error).message)}finally{setPicking(false)}
 }
 const queueEngineSetup=(model:Installed|undefined)=>{
  if(model)setPendingEngineLaunch(current=>current?.id===model.id?current:{id:model.id,from:view==='search'?'search':'installed',createdAt:Date.now()})
  setView('import')
 }
 const load=(id:string)=>safe('load'+id,async()=>{
  // Fetch a fresh snapshot: an engine may have been installed or removed since the last poll.
  const snapshot=await get<Runtime>('/api/model-library/runtime')
  setRuntime(snapshot)
  const model=installed.find(m=>m.id===id)
  if(model){
   const check=modelPreflight(model,snapshot.capabilities)
   if(check.status==='blocked'){
    queueEngineSetup(model)
    throw Error(check.engine+' 실행기가 필요합니다. 설치 후 아래에서 실행을 이어갈 수 있습니다.')
   }
  }
  await post('/api/model-library/runtime/load',{id,context})
  setPendingEngineLaunch(current=>current?.id===id?null:current)
 })
 const continueEngineLaunch=async()=>{
  const pending=pendingEngineLaunch
  if(!pending||!installed.some(m=>m.id===pending.id))return
  const succeeded=await load(pending.id)
  if(succeeded)setView(pending.from)
 }
 const requestDownload=async(autoLaunch:boolean,target:Option|undefined=option)=>{
  if(!detail||!target)return
  const previous=jobs.filter(j=>j.repo===detail.id&&j.optionId===target.id
   &&(j.revision||'main')===(detail.revision||'main'))
   .sort((a,b)=>(b.startedAt||'').localeCompare(a.startedAt||''))[0]
  const alreadyInstalled=installed.find(m=>m.id===previous?.installedId)
   ||installed.find(m=>m.repo===detail.id&&m.optionId===target.id)
  const plan=planDownloadLaunch(previous?.status,Boolean(alreadyInstalled))
  if(plan==='installed'){
   if(autoLaunch&&alreadyInstalled)void load(alreadyInstalled.id)
   return
  }
  if(plan==='wait'&&previous){
   if(autoLaunch)setPendingLaunch({jobId:previous.id,repo:detail.id,optionId:target.id,revision:detail.revision,createdAt:Date.now()})
   return
  }
  if(working)return
  setWorking('download');setError('');setDownloadError('')
  try{
   const job=plan==='resume'&&previous
    ?await post<Job>('/api/model-library/jobs/'+encodeURIComponent(previous.id)+'/resume',{})
    :await post<Job>('/api/model-library/download',{repo:detail.id,optionId:target.id,format:target.format,files:target.files,revision:detail.revision})
   if(autoLaunch)setPendingLaunch({jobId:job.id,repo:detail.id,optionId:target.id,revision:detail.revision,createdAt:Date.now()})
   setJobs(current=>[job,...current.filter(item=>item.id!==job.id)])
   await refresh()
  }catch(e){if(autoLaunch)setPendingLaunch(null);setDownloadError((e as Error).message)}
  finally{setWorking('')}
 }
 useEffect(()=>{
  if(!pendingLaunch)return
  const job=jobs.find(j=>j.id===pendingLaunch.jobId)
  if(!job)return
  if(['failed','cancelled'].includes(job.status)){
   setError('다운로드 후 자동 실행이 중단됐습니다: '+(job.error?translateError(job.error):job.status))
   setPendingLaunch(null)
   return
  }
  if(job.status!=='completed')return
  const model=installed.find(m=>m.id===job.installedId)
  if(!model)return
  setPendingLaunch(null)
  void load(model.id)
 },[pendingLaunch,jobs,installed])
 const unload=()=>safe('unload',()=>post('/api/model-library/runtime/unload',{}))
 const remove=async(m:Installed)=>{
  if(!window.confirm(m.source==='external'?t('models.ui.removeExternal'):t('models.ui.removeDownloaded')))return
  await safe('remove'+m.id,()=>del('/api/model-library/installed/'+encodeURIComponent(m.id)))
 }
 const btn='inline-flex h-8 items-center justify-center gap-2 rounded-lg border border-divider bg-surface px-3 text-[11px] font-semibold text-ink hover:bg-surface disabled:opacity-40'
 return {initialView,hideNavigation,view,setView,installed,setInstalled,jobs,setJobs,runtime,setRuntime,runtimes,setRuntimes,q,setQ,format,setFormat,userChoseFormat,preferredFormat,chatOnly,setChatOnly,maxParams,setMaxParams,sort,setSort,catalogLayout,setCatalogLayout,catalog,setCatalog,limit,setLimit,selected,setSelected,detail,setDetail,detailError,setDetailError,detailRevision,setDetailRevision,downloadError,setDownloadError,variant,setVariant,loading,setLoading,working,setWorking,error,setError,pendingLaunch,setPendingLaunch,pendingEngineLaunch,setPendingEngineLaunch,localPath,setLocalPath,picking,setPicking,detailScroll,catalogueScroll,localPicker,unsupported,context,setContext,refresh,readmePlain,readmeSummary,option,availableMemory,totalMemory,memoryHeadroom,memoryFit,gpuMemory,gpuKind,gpuFit,compatibleOptions,recommendation,recommendedOption,recommendationBasis,runtimeFailure,smaller,smallerOption,selectedJob,installedId,existing,selectedPreflight,activeModel,pendingEngineModel,pendingEngineCheck,pendingEngineId,pendingEngineItem,needEngine,installing,recommendedBackend,installerPercent,safe,importLocal,chooseFolder,chooseLocal,queueEngineSetup,load,continueEngineLaunch,requestDownload,unload,remove,btn}
}
