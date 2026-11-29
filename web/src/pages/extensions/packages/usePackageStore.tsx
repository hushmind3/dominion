// Server state and mutation orchestration are independent from the package UI.
import {useEffect,useRef,useState,type ReactNode} from 'react'
import {Package,LoaderCircle} from 'lucide-react'
import {get,post,del} from '../../../api'
import {useLocale} from '../../../i18n'
import {useRemote,refresh} from '../../../components/UI'
import {type Manifest,type Entry,type Installed,type Results,type ExtensionStatus,type ExtensionRegistries,type ExtensionBundle,type ExtensionVersions,type Detail,type Review,sourceLabel,runtimeLabel} from './contracts'

export function usePackageStore(){

 const en=useLocale()==='en'
 const tr=(ko:string,english:string)=>en?english:ko
 const sources=useRemote<ExtensionRegistries>('/api/extensions/registries',{urls:[],githubDiscovery:true},false)
 const installed=useRemote<Installed[]>('/api/extensions',[])
 const [view,setView]=useState<'browse'|'installed'>('browse')
 const linkedId=new URLSearchParams(window.location.hash.split('?')[1]||'').get('package')
 const linkedOpened=useRef<string|null>(null)
 const [query,setQuery]=useState(''),[installedQuery,setInstalledQuery]=useState('')
 const [filter,setFilter]=useState('all'),[runtime,setRuntime]=useState('all')
 const [results,setResults]=useState<Results>({items:[],errors:[]})
 const [searched,setSearched]=useState<string|null>(null),[searching,setSearching]=useState(false),[searchError,setSearchError]=useState('')
 const searchAbort=useRef<AbortController|null>(null)
 const [settings,setSettings]=useState(false)
 const [sourceText,setSourceText]=useState(''),[githubDiscovery,setGithubDiscovery]=useState(true)
 const [detail,setDetail]=useState<Detail|null>(null),[review,setReview]=useState<Review>(null)
 const [reviewedRevision,setReviewedRevision]=useState<string|null>(null)
 const [busy,setBusy]=useState(''),[error,setError]=useState(''),[notice,setNotice]=useState('')
 const [diagnostics,setDiagnostics]=useState<Record<string,ExtensionStatus>>({})
 const [versions,setVersions]=useState<Record<string,ExtensionVersions>>({})
 const running=useRef(false),fileRef=useRef<HTMLInputElement>(null)
 const byId=new Map(installed.value.map(row=>[row.id,row]))
 useEffect(()=>{
  if(!linkedId||linkedOpened.current===linkedId||!installed.value.some(row=>row.id===linkedId))return
  linkedOpened.current=linkedId
  setView('installed');setDetail({kind:'installed',id:linkedId})
 },[linkedId,installed.value])
 const sourceCount=sources.value.urls.length+(sources.value.githubDiscovery?1:0)
 const canSearch=!sources.loading&&!sources.error&&sourceCount>0
 const invalidateSearch=()=>{searchAbort.current?.abort();searchAbort.current=null;setSearching(false);setSearched(null);setResults({items:[],errors:[]});setSearchError('')}
 useEffect(()=>()=>searchAbort.current?.abort(),[])
 const search=async(text=query)=>{
  if(!canSearch)return
  searchAbort.current?.abort()
  const controller=new AbortController()
  searchAbort.current=controller;setSearching(true);setSearchError('')
  const q=text.trim()
  try{const response=await get<Results>('/api/extensions/catalog?q='+encodeURIComponent(q),controller.signal)
   if(!controller.signal.aborted){setResults(response);setSearched(q)}
  }catch(e){if(!controller.signal.aborted)setSearchError((e as Error).message)}
  finally{if(searchAbort.current===controller){searchAbort.current=null;setSearching(false)}}
 }
 const run=async(key:string,fn:()=>Promise<void>)=>{
  if(running.current)return
  running.current=true;setBusy(key);setError('');setNotice('')
  try{await fn()}catch(e){setError((e as Error).message)}finally{running.current=false;setBusy('')}
 }
 const openSettings=()=>{setError('');setSourceText(sources.value.urls.join('\n'));setGithubDiscovery(sources.value.githubDiscovery);setSettings(true)}
 const save=()=>run('sources',async()=>{
  const saved=await post<ExtensionRegistries>('/api/extensions/registries',{urls:sourceText.split('\n').map(s=>s.trim()).filter(Boolean),githubDiscovery})
  sources.setValue(saved);void sources.reload();invalidateSearch();setVersions({});setSettings(false);setNotice(tr('검색 출처를 저장했습니다.','Search sources saved.'))
 })
 const show=(next:Detail,step:Review=null)=>{setError('');setReview(step);setDetail(next)}
 const close=()=>{if(!running.current){setDetail(null);setReview(null);setError('')}}
 const updateInstalled=(row:Installed)=>{
  installed.setValue(old=>[...old.filter(item=>item.id!==row.id),row])
  setDiagnostics(old=>{const next={...old};delete next[row.id];return next})
  setVersions(old=>{const next={...old};delete next[row.id];return next})
  refresh('/api/tools')
 }
 const finishInstall=(saved:Installed)=>{
  updateInstalled(saved);setView('installed');setDetail({kind:'installed',id:saved.id});setReview(null)
  setNotice(tr('설치했습니다. 사용하려면 활성화하세요.','Installed. Enable the extension to use it.'))
 }
 const install=()=>run('install',async()=>{
  if(detail?.kind==='catalog'){const {entry}=detail;finishInstall(await post<Installed>('/api/extensions',{source:entry.source,manifest:entry.manifest,confirmed:true}))}
  else if(detail?.kind==='local'){finishInstall(await post<Installed>('/api/extensions/import',{...detail.bundle,confirmed:true}))}
 })
 const importFile=(file:File)=>run('import',async()=>{
  if(file.size>8*1024*1024)throw Error(tr('패키지 파일이 8 MiB를 초과합니다.','Package exceeds 8 MiB.'))
  const bundle=JSON.parse(await file.text()) as ExtensionBundle
  const m=bundle?.manifest
  if(bundle?.bundleVersion!==1||!m||typeof m.name!=='string'||typeof m.version!=='string'||typeof m.id!=='string'||typeof m.artifact?.sha256!=='string'||typeof bundle.artifactBase64!=='string'||!Array.isArray(m.tools))throw Error(tr('도미니온 패키지 형식이 올바르지 않습니다.','Invalid DOMINION package.'))
  show({kind:'local',bundle},'install')
 })
 const enable=(row:Installed,enabled:boolean)=>run('enable',async()=>{
  const saved=await post<Installed>('/api/extensions/'+encodeURIComponent(row.id)+'/enable',{enabled,confirmed:enabled,...(enabled?{expectedRevision:reviewedRevision}: {})})
  updateInstalled(saved);setReview(null);setNotice(enabled?tr('활성화했습니다. 에이전트에게 확장 이름으로 요청하세요.','Enabled. Ask an agent to use the extension by name.'):tr('비활성화했습니다.','Disabled.'))
 })
 const diagnose=(row:Installed)=>run('status',async()=>{
  const status=await get<ExtensionStatus>('/api/extensions/'+encodeURIComponent(row.id)+'/status')
  setDiagnostics(old=>({...old,[row.id]:status}))
 })
 const checkVersions=(row:Installed)=>run('versions',async()=>{
  const available=await get<ExtensionVersions>('/api/extensions/'+encodeURIComponent(row.id)+'/versions')
  setVersions(old=>({...old,[row.id]:available}))
 })
 const remove=(row:Installed)=>run('remove',async()=>{
  await del('/api/extensions/'+encodeURIComponent(row.id))
  installed.setValue(old=>old.filter(item=>item.id!==row.id));setDetail(null);setReview(null);refresh('/api/tools')
  setNotice(tr('확장 프로그램을 삭제했습니다.','Extension removed.'))
 })
 const selected=detail?.kind==='installed'?byId.get(detail.id):detail?.kind==='catalog'?byId.get(detail.entry.manifest.id):detail?.kind==='local'?byId.get(detail.bundle.manifest.id):undefined
 const manifest=detail?.kind==='catalog'?detail.entry.manifest:detail?.kind==='local'?detail.bundle.manifest:selected?.manifest
 const source=detail?.kind==='catalog'?detail.entry.source:detail?.kind==='local'?'local:'+detail.bundle.manifest.id:selected?.source||''
 const conflict=Boolean(selected&&selected.source!==source)
 const same=detail?.kind==='catalog'&&selected?.revision===detail.entry.revision
 const compatible=detail?.kind!=='catalog'||detail.entry.compatible
 const shownCatalog=results.items.filter(row=>runtime==='all'||row.manifest.runtime===runtime)
 const shownInstalled=installed.value.filter(row=>(filter==='all'||(filter==='enabled')===row.enabled)&&[row.manifest.name,row.id,row.manifest.description].join(' ').toLowerCase().includes(installedQuery.trim().toLowerCase())).sort((a,b)=>a.manifest.name.localeCompare(b.manifest.name))
 const active=installed.value.filter(row=>row.enabled).length
 const stateLabel=(enabled:boolean)=>enabled?tr('활성','Enabled'):tr('비활성','Disabled')
 const pill=(enabled:boolean)=><span className={'rounded-full px-2 py-0.5 text-[11px] '+(enabled?'bg-emerald-50 text-emerald-800':'bg-[#F3EEE5] text-[#6F675D]')}>{stateLabel(enabled)}</span>
 const busyIcon=<LoaderCircle size={15} className="animate-spin"/>
 const card=(m:Manifest,s:string,action:()=>void,extra:ReactNode)=><article className="flex min-w-0 items-start gap-3 rounded-xl border border-[#E7E0D5] bg-white p-4">
   <span className="grid size-11 shrink-0 place-items-center rounded-xl bg-[#F3EEE5] text-[#7C7469]"><Package size={22}/></span>
   <button type="button" onClick={action} className="min-w-0 flex-1 text-left focus-visible:outline focus-visible:outline-[#C96442]">
    <strong className="block break-words text-sm">{m.name}</strong>
    <span className="block truncate text-[11px] text-[#7C7469]">{sourceLabel(s,en)} · {m.version}</span>
    <span className="mt-2 block line-clamp-2 text-xs leading-5 text-[#625B52]">{m.description||tr('설명 없음','No description')}</span>
    <span className="mt-2 block text-[11px] text-[#7C7469]">{runtimeLabel(m.runtime)} · {m.tools.length} {tr('개 도구','tools')}</span>
   </button>
   <div className="flex shrink-0 flex-col items-end gap-2">{extra}</div>
  </article>
 return {en,tr,sources,installed,view,setView,query,setQuery,installedQuery,setInstalledQuery,filter,setFilter,runtime,setRuntime,results,searched,searching,setSearching,searchError,searchAbort,settings,setSettings,sourceText,setSourceText,githubDiscovery,setGithubDiscovery,detail,review,setReview,reviewedRevision,setReviewedRevision,busy,error,notice,diagnostics,versions,fileRef,byId,canSearch,search,openSettings,save,show,close,install,importFile,enable,diagnose,checkVersions,remove,selected,manifest,source,conflict,same,compatible,shownCatalog,shownInstalled,active,pill,busyIcon,card,running}
}
