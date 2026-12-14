import {useCallback,useEffect,useLayoutEffect,useRef,useState} from 'react'
import {ArrowRight,Check,CircleAlert,FolderOpen,HardDrive,Play,RefreshCw,Search,Square,X} from 'lucide-react'
import {Button} from './Primitives'
import {get,post,del} from '../api'
import {matchesRefreshTarget,type RefreshScope} from '../refreshEvents'
import {t,useLocale} from '../i18n'
import {tx} from '../i18n/uiExtra'
import {translateError} from '../i18n/errors'
import {cleanMarkdown,engineLaunchKey,fmt,launchKey,readPendingEngineLaunch,readPendingLaunch,type Catalog,type Detail,type Installed,type Job,type Option,type PendingEngineLaunch,type PendingLaunch,type Runtime} from './modelExplorerShared'
import {ImportModelsView,InstalledModelsView} from './modelExplorerViews'
import {SearchModelsView} from './modelExplorerSearch'
import {classifyRuntimeFailure,engineForModel,memoryFit as getMemoryFit,modelPreflight,planDownloadLaunch,preferredServerModelFormat,requiredMemory,selectRecommended,selectSmaller} from '../utils/modelHardware'
const viewTabs=[{id:'installed',label:'models.tab.installed',icon:HardDrive},{id:'search',label:'models.tab.search',icon:Search},{id:'import',label:'models.tab.import',icon:FolderOpen}] as const
export function ModelExplorer({initialView='installed',hideNavigation=false}:{initialView?:'installed'|'search'|'import';hideNavigation?:boolean}={}){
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
 useLayoutEffect(()=>{if(detailScroll.current)detailScroll.current.scrollTop=0},[selected])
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
  setDetail(null);setVariant('')
  get<Detail>('/api/model-library/details?id='+encodeURIComponent(selected),controller.signal).then(d=>{
   if(!controller.signal.aborted){setDetail(d);setVariant(d.options.find(o=>format==='all'||o.format===format)?.id||d.options[0]?.id||'')}
  }).catch(e=>{if(!controller.signal.aborted)setError((e as Error).message)})
  return()=>controller.abort()
 },[selected,view,format])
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
 const recommendationBasis=recommendation.basis==='gpu'?tx('modelexp.free.gpu.memory.8c17a1'):recommendation.basis==='ram'?tx('modelexp.free.system.memory.2fd934'):''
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
 const installing=['checking','downloading','extracting','verifying'].includes(runtime.setup?.status||'');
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
    throw Error(tx('modelexp.the.v0.runner.is.required.after.installing.i.07285a',{v0:check.engine}))
   }
  }
  await post('/api/model-library/runtime/load',{id})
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
  setWorking('download');setError('')
  try{
   const job=plan==='resume'&&previous
    ?await post<Job>('/api/model-library/jobs/'+encodeURIComponent(previous.id)+'/resume',{})
    :await post<Job>('/api/model-library/download',{repo:detail.id,optionId:target.id,format:target.format,files:target.files,revision:detail.revision})
   if(autoLaunch)setPendingLaunch({jobId:job.id,repo:detail.id,optionId:target.id,revision:detail.revision,createdAt:Date.now()})
   await refresh()
  }catch(e){if(autoLaunch)setPendingLaunch(null);setError((e as Error).message)}
  finally{setWorking('')}
 }
 useEffect(()=>{
  if(!pendingLaunch)return
  const job=jobs.find(j=>j.id===pendingLaunch.jobId)
  if(!job)return
  if(['failed','cancelled'].includes(job.status)){
   setError(tx('modelexp.auto.launch.after.download.was.stopped.v0.bcc13b',{v0:job.error?translateError(job.error):job.status}))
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
 const btn='inline-flex h-8 items-center justify-center gap-2 rounded-lg border border-divider bg-white px-3 text-ui-tiny font-semibold text-ink-soft hover:bg-surface-soft disabled:opacity-40'
 return <section className="overflow-hidden rounded-xl border border-divider bg-white">
  <div className="flex flex-wrap items-center justify-between gap-3 border-b border-divider-soft px-4 py-3">
   <div className="flex flex-nowrap items-center gap-1 overflow-x-auto whitespace-nowrap">{(!hideNavigation||view!=='search')&&viewTabs.map(tab=>{const Icon=tab.icon;return <Button variant="bare" key={tab.id} type="button" onClick={()=>{setView(tab.id);setError('')}} className={'flex h-8 shrink-0 items-center gap-1.5 rounded-lg px-3 text-ui-xs font-semibold '+(view===tab.id?'bg-brand-subtle text-brand-hover':'text-muted hover:bg-surface-warm')}><Icon size={14}/>{t(tab.label)}{tab.id==='installed'&&<span className="ml-1 rounded bg-white/75 px-1.5 text-ui-micro">{installed.length}</span>}</Button>})}</div>
   <div className="flex items-center gap-2 text-ui-tiny text-muted"><span className={'size-1.5 rounded-full '+(runtime.status==='ready'?'bg-status-success':runtime.status==='loading'?'bg-status-warning':'bg-divider-strong')}/>{runtime.status==='ready'?t('models.status.ready'):runtime.status==='loading'?t('models.status.loading'):runtime.status==='installing'?t('models.status.installing'):t('models.status.idle')}<Button variant="bare" type="button" aria-label={t('models.refresh')} onClick={()=>void refresh()} className="ml-2 text-muted hover:text-ink-warm"><RefreshCw size={14}/></Button></div>
  </div>
  {error&&<div role="alert" className="mx-4 mt-3 flex items-start gap-2 rounded-lg border border-status-danger/30 bg-status-danger-surface px-3 py-2 text-ui-xs text-status-danger"><CircleAlert size={15}/><span className="flex-1">{error}</span><Button variant="bare" aria-label={t('models.ui.close')} onClick={()=>setError('')}><X size={14}/></Button></div>}
  {pendingEngineLaunch&&view!=='import'&&<div role="status" className="mx-4 mt-3 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-divider-warm bg-surface-soft px-3 py-2 text-ui-tiny text-ink-muted">
   <span className="min-w-0 break-all">{tx('modelexp.model.to.continue.after.runner.installation.06a1f7',{v0:pendingEngineLaunch.id})}</span>
   <Button variant="bare" type="button" className={btn} onClick={()=>setView('import')}><ArrowRight size={13}/>{tx('modelexp.continue.launch.setup.c00691')}</Button>
  </div>}
  {pendingLaunch&&<div role="status" className="mx-4 mt-3 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-status-success/30 bg-status-success-surface px-3 py-2 text-ui-xs text-status-success"><span className="min-w-0 break-all">{tx('modelexp.waiting.to.auto.launch.after.download.v0.v1.bec9bd',{v0:pendingLaunch.repo,v1:pendingLaunch.optionId})}</span><Button variant="bare" type="button" className="text-ui-tiny font-semibold underline" onClick={()=>setPendingLaunch(null)}>{tx('modelexp.cancel.auto.launch.keep.download.61dd01')}</Button></div>}
  {runtime.status==='error'&&runtime.error&&<div role="alert" className="flex flex-wrap items-center justify-between gap-3 border-t border-status-danger/20 bg-status-danger-surface px-4 py-3 text-ui-tiny text-status-danger"><div className="flex min-w-0 flex-1 items-start gap-2"><CircleAlert size={15} className="mt-0.5 shrink-0"/><div><strong className="block">{tx('modelexp.model.launch.failed.f3c261')}</strong><p className="mt-1 break-words">{translateError(runtime.error)}</p><p className="mt-1 text-status-danger">{runtimeFailure==='memory'?tx('modelexp.memory.may.be.insufficient.try.selecting.a.s.235d1d'):runtimeFailure==='file'?tx('modelexp.the.model.file.may.be.missing.or.damaged.che.9f0fb8'):runtimeFailure==='engine'?tx('modelexp.the.execution.engine.is.unavailable.check.th.5acc5b'):tx('modelexp.review.the.error.and.check.the.runtime.statu.381645')}</p></div></div><div className="flex shrink-0 flex-wrap gap-2">{runtimeFailure==='memory'&&smallerOption&&(runtime.id===existing?.id||runtime.id===selectedJob?.installedId)&&<Button variant="bare" type="button" className={btn} disabled={Boolean(working)} onClick={()=>{
 setView('search');setVariant(smallerOption.id);setError('')
 if(!smaller.fits)return
 const completed=jobs.filter(j=>j.repo===detail?.id&&j.optionId===smallerOption.id&&j.status==='completed').sort((a,b)=>(b.startedAt||'').localeCompare(a.startedAt||''))[0]
 const ready=installed.find(m=>m.id===completed?.installedId)
 if(ready)void load(ready.id)
 else void requestDownload(true,smallerOption)
}}>{tx('modelexp.smaller.quantization.2995b6')} {smaller.fits?tx('modelexp.download.run.0fb84b'):tx('modelexp.select.08109e')} · {fmt(smallerOption.bytes)}{smaller.fits?'':tx('modelexp.memory.check.needed.db6d30')}</Button>}{runtimeFailure==='memory'&&(!smallerOption||(runtime.id!==existing?.id&&runtime.id!==selectedJob?.installedId))&&<Button variant="bare" type="button" className={btn} onClick={()=>{setView('search');setError('')}}>{tx('modelexp.find.a.smaller.model.ca4ba6')}</Button>}{runtimeFailure==='file'&&<Button variant="bare" type="button" className={btn} onClick={()=>{setView('installed');setError('')}}>{tx('modelexp.check.installed.list.a6d2b4')}</Button>}{runtimeFailure==='engine'&&<Button variant="bare" type="button" className={btn} onClick={()=>{queueEngineSetup(installed.find(m=>m.id===runtime.id));setError('')}}>{tx('modelexp.check.execution.engine.695a4a')}</Button>}<Button variant="bare" type="button" className={btn} onClick={()=>void refresh()}><RefreshCw size={13}/>{tx('modelexp.check.status.c08439')}</Button>{activeModel&&<Button variant="bare" type="button" className={btn} disabled={Boolean(working)} onClick={()=>void load(activeModel.id)}><Play size={13}/>{tx('modelexp.run.again.689760')}</Button>}</div></div>}
  {runtime.status==='ready'&&<div className="flex flex-wrap items-center justify-between gap-3 border-b border-status-success/20 bg-surface-soft px-4 py-3">
   <span className="flex min-w-0 items-center gap-2 text-ui-xs"><Check size={16} className="text-status-success"/><strong className="truncate">{runtime.name||runtime.repo}</strong><span className="text-status-success">{t('models.ui.running')}</span></span>
   <div className="flex gap-2"><Button variant="bare" type="button" className={btn} disabled={!runtime.model} onClick={()=>{if(runtime.model)window.location.hash='#/chat?'+new URLSearchParams({provider:'dominion-native',model:runtime.model})}}><ArrowRight size={14}/> {t('models.chat')}</Button><Button variant="bare" type="button" className={btn} onClick={()=>void unload()} disabled={Boolean(working)}><Square size={13}/> {t('models.stop')}</Button></div>
  </div>}
  {view==='installed'&&<InstalledModelsView installed={installed} runtime={runtime} working={working} unsupported={unsupported} btn={btn} onView={setView} onLoad={load} onRemove={remove}/>}
  {view==='import'&&<ImportModelsView pendingEngineLaunch={pendingEngineLaunch} pendingEngineModel={pendingEngineModel} pendingEngineCheck={pendingEngineCheck} pendingEngineItem={pendingEngineItem} pendingEngineId={pendingEngineId} installing={installing} working={working} runtime={runtime} runtimes={runtimes} localPath={localPath} localPicker={localPicker} picking={picking} btn={btn} onLocalPath={setLocalPath} onChooseLocal={()=>void chooseLocal()} onChooseFolder={()=>void chooseFolder()} onImport={()=>void importLocal()} onInstall={engine=>void safe('install-'+engine,()=>post('/api/model-library/runtime/install',{engine}))} onContinueLaunch={()=>void continueEngineLaunch()} onCancelPending={()=>setPendingEngineLaunch(null)}/>}
  {view==='search'&&<SearchModelsView q={q} setQ={setQ} format={format} setFormat={setFormat} onChooseFormat={()=>{userChoseFormat.current=true}} preferredFormat={preferredFormat} chatOnly={chatOnly} setChatOnly={setChatOnly} maxParams={maxParams} setMaxParams={setMaxParams} sort={sort} setSort={setSort} catalog={catalog} loading={loading} selected={selected} setSelected={setSelected} catalogLayout={catalogLayout} setCatalogLayout={setCatalogLayout} catalogueScroll={catalogueScroll} detailScroll={detailScroll} limit={limit} setLimit={setLimit} detail={detail} option={option} variant={variant} setVariant={setVariant} recommendedOption={recommendedOption} recommendationBasis={recommendationBasis} availableMemory={availableMemory} totalMemory={totalMemory} memoryHeadroom={memoryHeadroom} memoryFit={memoryFit} gpuMemory={gpuMemory} gpuKind={gpuKind} gpuFit={gpuFit} selectedPreflight={selectedPreflight} existing={existing} smallerOption={smallerOption} queueEngineSetup={queueEngineSetup} working={working} runtime={runtime} load={load} setView={setView} requestDownload={requestDownload} pendingLaunch={pendingLaunch} selectedJob={selectedJob} btn={btn} safe={safe} refresh={refresh} readmePlain={readmePlain} readmeSummary={readmeSummary}/>}
  {(installing||runtime.setup?.status==='failed'||(runtime.status==='installing'))&&<div role="status" className="border-t border-divider-soft bg-surface-warm px-4 py-3 text-ui-tiny text-ink-muted">
    <div className="flex flex-wrap items-center justify-between gap-2"><strong>{runtime.setup?.status==='failed'?t('models.installFailed'):runtime.setup?.engine==='mlx'?t('models.installingMlx'):runtime.setup?.status==='verifying'?t('models.verifying'):runtime.setup?.status==='extracting'?t('models.extracting'):t('models.installingRunner')}</strong><span>{runtime.setup?.tag||''} {runtime.setup?.total?installerPercent+'%':''}</span></div>
    {installing&&<div className="mt-2 h-1.5 overflow-hidden rounded-full bg-divider"><div className="h-full bg-brand" style={{width:installerPercent+'%'}}/></div>}
    {runtime.setup?.error&&<p className="mt-2 text-status-danger">{translateError(runtime.setup.error)}</p>}
    {runtime.setup?.file&&<p className="mt-1 truncate text-muted">{runtime.setup.file}</p>}
   </div>}

 </section>
}
