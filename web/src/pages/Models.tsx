import {lazy,Suspense,useEffect,useMemo,useRef,useState} from 'react'
import {Check,Cloud,HardDrive,KeyRound,LogIn,Plus,RefreshCw,Search,Settings2,ShieldCheck,Sparkles,X} from 'lucide-react'
import {Provider,del,get,post} from '../api'
import {Button,PresetChoice,TextInput,SelectInput} from '../components/Primitives'
import {FormField,Notice,refresh,useRemote} from '../components/UI'
import {DialogBackdrop,DialogPanel} from '../components/Dialog'
import {DominionCloudAccount} from '../components/DominionCloudAccount'
import {ModelPicker} from '../components/ModelPicker'
import {OAuthConnectionCard} from '../components/OAuthConnectionCard'
// Non-default tab panels load on first open, not with the account tab.
const ModelExplorer=lazy(()=>import('../components/ModelExplorer').then(module=>({default:module.ModelExplorer})))
const EnginePanel=lazy(()=>import('../components/StageHijPanels').then(module=>({default:module.EnginePanel})))
const ConnectedAccounts=lazy(()=>import('../components/ConnectedAccounts').then(module=>({default:module.ConnectedAccounts})))
import {CliAuthProgress, type CliAuthStatus} from '../components/CliAuthProgress'
import {ReasoningSelect} from '../components/ReasoningSelect'
import {useProviderModels} from '../hooks/useProviderModels'
import {ProviderPresetGrid} from '../features/models/ProviderPresetGrid'
import {opencodeGoPreset,providerPresets,type CatalogProvider,type CatalogResponse,type CliCredential,type FreeCatalog,type Tab,type CatalogView,type AccountView,type PresetCategory,type ProviderPreset} from '../features/models/providerPresets'
import {t,useLocale} from '../i18n'
import {tx} from '../i18n/uiExtra'


const updatedProviderEndpoint=(p:Provider):string|undefined=>{
 const url=p.baseUrl.replace(/\/+$/,'')
 if(p.name==='Hyperbolic'&&url==='https://api.hyperbolic.xyz/v1')
  return 'https://api.hyperbolic.ai/inference/v1'
 if(p.name==='Nebius'&&url==='https://api.studio.nebius.ai/v1')
  return 'https://api.tokenfactory.nebius.com/v1'
 return undefined
}

function Segmented<T extends string>({options,value,onChange,label}:{options:Array<{id:T;label:string}>;value:T;onChange:(id:T)=>void;label:string}){
 return <nav aria-label={label} className="flex shrink-0 flex-nowrap gap-1 overflow-x-auto rounded-xl border border-divider bg-surface p-1">
  {options.map(item=><Button variant="bare" key={item.id} type="button" aria-current={value===item.id?'page':undefined} onClick={()=>onChange(item.id)} className={'inline-flex min-h-9 shrink-0 items-center whitespace-nowrap rounded-lg px-3 py-1.5 text-ui-xs font-semibold transition-colors '+(value===item.id?'bg-brand-subtle text-brand-hover':'text-muted-strong hover:bg-surface-warm')}>{item.label}</Button>)}
 </nav>
}

export function ModelHub(){
 useLocale()
 const providers=useRemote<Provider[]>('/api/providers',[])
 const cli=useRemote<CliCredential[]>('/api/providers/cli',[])
 const [counts,setCounts]=useState<Record<string,{list:string[];error?:string;info?:string;busy?:boolean}>>({})
 const [error,setError]=useState(''),[saving,setSaving]=useState(false)
 const [savedId,setSavedId]=useState(''),[removedName,setRemovedName]=useState('')
 const [integration,setIntegration]=useState<ProviderPreset['integration']>()
 const [freePreset,setFreePreset]=useState(false)
 const [modal,setModal]=useState(false),[presetMode,setPresetMode]=useState(false)
 const [edit,setEdit]=useState<Provider|null>(null)
 const [tab,setTabState]=useState<Tab>('account');const tabTouched=useRef(false);const setTab=(next:Tab)=>{tabTouched.current=true;setTabState(next)},[catalogView,setCatalogView]=useState<CatalogView>('free'),[accountView,setAccountView]=useState<AccountView>('cloud'),[category,setCategory]=useState<'all'|PresetCategory>('all'),[query,setQuery]=useState('')
 const [catalogLimit,setCatalogLimit]=useState(60)
 const [browseProviderId,setBrowseProviderId]=useState('')
 const catalog=useRemote<CatalogResponse>(tab==='catalog'&&catalogView==='browse'?'/api/providers/catalog':null,{providers:[]})
 const [loginPending,setLoginPending]=useState(false),[loginUrl,setLoginUrl]=useState(''),[loginMessage,setLoginMessage]=useState(''),[deviceCode,setDeviceCode]=useState<{userCode:string;verificationUrl:string}|null>(null)
 const freeCatalog=useRemote<FreeCatalog>('/api/providers/free-catalog',{providers:[]})
 const [freeBusy,setFreeBusy]=useState(false)
 const [oauthBusy,setOauthBusy]=useState('')
 const [cliAuth,setCliAuth]=useState<CliAuthStatus|null>(null)
 const cliLoginPopup=useRef<Window|null>(null)
 const cliLoginPopupUrl=useRef('')
 const [openCodeAuthProvider,setOpenCodeAuthProvider]=useState('openai')
 const [cliModelCatalog,setCliModelCatalog]=useState<Record<string,string[]>>({})
 const [cliModelSelection,setCliModelSelection]=useState<Record<string,string>>({})
 const [cliModelBusy,setCliModelBusy]=useState('')
 const cliModelRequested=useRef(new Set<string>())
 const fetchCliModels=async(source:string)=>{
  const providerId='cli-'+source
  setCliModelBusy(source)
  try{
   const rows=await get<{id:string}[]>('/api/providers/'+providerId+'/models')
   const available=rows.map(r=>r.id).filter(Boolean)
   const defaultChoice=source==='gemini'?'auto':'default'
   const options=[defaultChoice,...available.filter(model=>model!==defaultChoice)]
   setCliModelCatalog(old=>({...old,[source]:options}))
   setCliModelSelection(old=>({...old,[source]:old[source]&&options.includes(old[source])?old[source]:defaultChoice}))
  }catch(e){setError((e as Error).message)}
  finally{setCliModelBusy('')}
 }
 useEffect(()=>{
  if(tab!=='account'||accountView!=='oauth')return
  for(const item of cli.value){
   if(!item.connected||!['claude','gemini','opencode'].includes(item.id)||cliModelRequested.current.has(item.id))continue
   cliModelRequested.current.add(item.id)
   void fetchCliModels(item.id)
  }
 },[tab,accountView,cli.value])
 const saveCliModel=async(source:string)=>{
  const model=cliModelSelection[source]
  if(!model)return
  setCliModelBusy(source)
  try{
   await post('/api/providers/cli/'+source+'/model',{model})
   await Promise.all([providers.reload(),cli.reload()])
   setLoginMessage(tx('models.saved.the.model.to.use.you.can.now.select.it.86a71b'))
  }catch(e){setError((e as Error).message)}
  finally{setCliModelBusy('')}
 }
 const [name,setName]=useState(''),[baseUrl,setBaseUrl]=useState(''),[kind,setKind]=useState('openai'),[apiKey,setApiKey]=useState(''),[local,setLocal]=useState(false),[modelId,setModelId]=useState(''),[defaultModel,setDefaultModel]=useState(''),[reflection,setReflection]=useState(false),[rpm,setRpm]=useState(''),[accountId,setAccountId]=useState(''),[testBusy,setTestBusy]=useState(false),[testResult,setTestResult]=useState<{ok:boolean;message:string}|null>(null)
 const [defaultEffort,setDefaultEffort]=useState('')
 const [vision,setVision]=useState(false)
 const [allowRemoteFallback,setAllowRemoteFallback]=useState(false)
 const [allowCredentialedFallback,setAllowCredentialedFallback]=useState(false)
 const [dataClass,setDataClass]=useState<string|undefined>(undefined)
 const editModels=useProviderModels(modal&&edit?edit.id:'')
 const probe=async(p:Provider)=>{
  setCounts(old=>({...old,[p.id]:{list:[],busy:true}}))
  try{const list=await get<{id:string;catalogStale?:boolean;catalogSource?:string}[]>('/api/providers/'+p.id+'/models');setCounts(old=>({...old,[p.id]:{list:list.map(m=>m.id),error:list.some(m=>m.catalogStale)?tx('models.this.is.a.recently.saved.list.the.live.codex.ce52da'):undefined,info:list.some(m=>m.catalogSource==='models.dev')?tx('models.fetched.the.public.list.without.an.api.key.a.5198ca'):undefined}}))}
  catch(e){setCounts(old=>({...old,[p.id]:{list:[],error:(e as Error).message}}))}
 }
 const open=(p?:Provider)=>{setEdit(p||null);setIntegration(p?.integration==='freellmapi'?'freellmapi':p?.integration==='opencode-go'?'opencode-go':undefined);setFreePreset(false);setPresetMode(false);setName(p?.name||'');setBaseUrl(p?(updatedProviderEndpoint(p)||p.baseUrl):'');setKind(p?.kind||'openai');setApiKey('');setLocal(Boolean(p?.local));setModelId(p?.reflectionModel||(p?.reflection??p?.learning?p?.model:'')||'');setDefaultModel(p?.model||'');setDefaultEffort(String(p?.reasoningEffort||''));setReflection(Boolean(p?.reflection ?? p?.learning));setRpm(p?.requestsPerMinute?String(p.requestsPerMinute):'');setAccountId(p?.accountId||'');setVision(p?.capabilities?.vision===true);setAllowRemoteFallback(p?.allowRemoteFallback===true);setAllowCredentialedFallback(p?.allowCredentialedFallback===true);setDataClass(p?.dataClass);setTestResult(null);setError('');setModal(true)}
 const openPreset=(preset:ProviderPreset)=>{setEdit(null);setIntegration(preset.integration);setFreePreset(Boolean(preset.free&&preset.auth==='none'));setPresetMode(true);setName(preset.name);setBaseUrl(preset.baseUrl);setKind(preset.kind);setLocal(preset.local);setApiKey('');setModelId('');setDefaultModel('');setDefaultEffort('');setReflection(false);setRpm(preset.requestsPerMinute?String(preset.requestsPerMinute):'');setAccountId('');setVision(false);setAllowRemoteFallback(false);setAllowCredentialedFallback(false);setDataClass(preset.dataClass);setTestResult(null);setError('');setModal(true)}
 const goProvider=providers.value.find(p=>p.integration==='opencode-go'||p.baseUrl.includes('opencode.ai/zen/go')||p.baseUrl.includes('opencode.ai/inference/go'))
 const connectOpencodeGo=()=>{if(goProvider)open(goProvider);else openPreset(opencodeGoPreset)}
 const migratingHyperbolic=Boolean(edit&&edit.name==='Hyperbolic'&&updatedProviderEndpoint(edit)===baseUrl.trim())
 const needsNewKey=presetMode&&!freePreset&&(!local||integration==='freellmapi')||migratingHyperbolic
 const testConnection=async()=>{
  if(testBusy||!baseUrl.trim())return
  setTestBusy(true);setTestResult(null)
  try{
   const result=await post<{ok:boolean;message?:string;status?:number}>(`/api/providers/${edit?.id||'new'}/test`,{
    baseUrl:baseUrl.trim(),kind,integration,accountId:accountId.trim()||undefined,apiKey:apiKey.trim()||undefined,model:defaultModel.trim()||edit?.model,
   })
   setTestResult(result.ok?{ok:true,message:t('models.testOk')}:{ok:false,message:(result.message||t('models.testFail'))+(result.status?` (HTTP ${result.status})`:'')})
  }catch(e){setTestResult({ok:false,message:(e as Error).message})}
  finally{setTestBusy(false)}
 }
 const close=()=>{if(!saving)setModal(false)}
 const save=async()=>{
  if(saving||!baseUrl.trim()||(needsNewKey&&!apiKey.trim()))return
  if(reflection&&!modelId.trim()){setError(t('models.dlg.needReflectionModel'));return}
  setSaving(true);setError('')
  try{
   const saved=await post<Provider>('/api/providers',{
    ...edit,name:name.trim(),baseUrl:baseUrl.trim(),kind,apiKey:apiKey.trim()||undefined,local,integration,accountId:accountId.trim()||undefined,requestsPerMinute:Number(rpm)||0,
    toolMode:edit?.kind===kind?edit.toolMode:undefined,
    capabilities:{...((edit?.capabilities as Record<string,unknown>|undefined)||{}),vision},
    allowRemoteFallback,allowCredentialedFallback,dataClass,
    reasoningEffort:defaultEffort,enabled:edit?.enabled??true,model:defaultModel.trim()||edit?.model,reflection,reflectionModel:reflection?modelId.trim():undefined,
   })
   providers.setValue(rows=>rows.some(p=>p.id===saved.id)?rows.map(p=>p.id===saved.id?saved:p):[...rows,saved])
   setCounts(rows=>{const next={...rows};delete next[saved.id];return next})
   setSavedId(saved.id);setRemovedName('');setApiKey('');setModal(false);refresh()
   setTab('mine');setCategory(local?'local':'all')
  }catch(e){setError((e as Error).message)}finally{setSaving(false)}
 }
 const disconnect=async()=>{
  if(!edit||saving||edit.id==='dominion-native')return
  if(!window.confirm(t('models.dlg.disconnectConfirm',{name:edit.name})))return
  setSaving(true);setError('')
  try{
   await del('/api/providers/'+encodeURIComponent(edit.id))
   providers.setValue(rows=>rows.filter(provider=>provider.id!==edit.id))
   setCounts(rows=>{const next={...rows};delete next[edit.id];return next})
   setSavedId('');setRemovedName(edit.name);setApiKey('');setModal(false);refresh()
  }catch(e){setError((e as Error).message)}finally{setSaving(false)}
 }
 const startCodexDevice=async()=>{
  if(oauthBusy)return
  setOauthBusy('codex-device');setError('');setLoginMessage('');setLoginUrl('');setDeviceCode(null)
  try{
   const started=await post<{user_code:string;verification_url:string}>('/api/providers/codex/device',{})
   setDeviceCode({userCode:started.user_code,verificationUrl:started.verification_url})
   // The code and verification link are displayed below; the user opens it directly.
   setLoginPending(true)
  }catch(e){setOauthBusy('');setError((e as Error).message)}
 }
 const startCodexLogin=async()=>{
  if(oauthBusy)return
  // A blank tab must be opened synchronously from the click; after an
  // awaited API request browsers often block the OAuth login popup.
  const loginWindow=window.open('about:blank','_blank')
  setOauthBusy('codex-login');setError('');setLoginMessage('');setLoginUrl('');setDeviceCode(null)
  try{
   const started=await get<{url:string}>('/api/providers/codex/login')
   setLoginUrl(started.url)
   if(loginWindow)loginWindow.location.href=started.url
   setLoginPending(true)
   if(!loginWindow)setLoginMessage(tx('models.the.popup.was.blocked.please.click.the.login.d00d39'))
  }catch(e){loginWindow?.close();setOauthBusy('');setError((e as Error).message)}
 }
 useEffect(()=>{if(!tabTouched.current&&!providers.loading&&providers.value.length===0)setTabState('mine')},[providers.loading,providers.value.length])
 useEffect(()=>{
  if(tab!=='account'||accountView!=='oauth')return
  let alive=true
  get<{status:string;userCode?:string;verificationUrl?:string}>('/api/providers/codex/login/status').then(status=>{
   if(!alive||status.status!=='device_pending'||!status.userCode||!status.verificationUrl)return
   setDeviceCode({userCode:status.userCode,verificationUrl:status.verificationUrl})
   setLoginPending(true);setOauthBusy('codex-device')
  }).catch(()=>{})
  return()=>{alive=false}
 },[tab,accountView])
 useEffect(()=>{
  if(!loginPending)return
  let alive=true
  const timer=setInterval(async()=>{
   try{
    const status=await get<{status:string;message?:string}>('/api/providers/codex/login/status')
    if(!alive)return
    if(status.status==='success'){
     setLoginPending(false);setOauthBusy('');setDeviceCode(null);setLoginMessage(status.message||t('models.oauth.loginSuccess'))
     await Promise.all([providers.reload(),cli.reload()]);setSavedId('codex-oauth');refresh()
    }else if(status.status==='error'){
     setLoginPending(false);setOauthBusy('');setDeviceCode(null);setError(status.message||t('models.oauth.loginFailed'))
    }
   }catch{}
  },1500)
  return()=>{alive=false;clearInterval(timer)}
 },[loginPending])
 const startCliLogin=async(source:string)=>{
  if(oauthBusy)return
  // Open synchronously from the user click, as with Codex OAuth. Creating the
  // tab after the asynchronous Rust request would trigger popup blocking.
  const popup=window.open('about:blank','_blank')
  if(popup){
   popup.document.title=tx('models.dominion.connecting.login.97cca7')
   popup.document.body.textContent=tx('models.preparing.the.official.login.page.90d89a')
  }
  cliLoginPopup.current=popup
  cliLoginPopupUrl.current=''
  setOauthBusy('login-'+source);setError('');setLoginMessage('')
  setCliAuth({source,status:'starting',message:tx('models.preparing.the.official.login.window.ac6858')})
  try{
   const started=await post<CliAuthStatus>('/api/providers/cli/'+encodeURIComponent(source)+'/login',{provider:source==='opencode'?openCodeAuthProvider:undefined})
   setCliAuth(started)
  }catch(e){popup?.close();cliLoginPopup.current=null;setCliAuth(null);setError((e as Error).message)}
  finally{setOauthBusy('')}
 }
 useEffect(()=>{
  if(!cliAuth)return
  if(cliAuth.url && cliLoginPopupUrl.current!==cliAuth.url){
   const popup=cliLoginPopup.current
   if(popup && !popup.closed){
    popup.location.href=cliAuth.url
    cliLoginPopupUrl.current=cliAuth.url
    cliLoginPopup.current=null
   }
  }
  if(['completed','failed','cancelled'].includes(cliAuth.status)){
   cliLoginPopup.current?.close()
   cliLoginPopup.current=null
  }
 },[cliAuth?.url,cliAuth?.status])
 useEffect(()=>{
  if(!cliAuth||['completed','failed','cancelled'].includes(cliAuth.status))return
  let live=true
  const source=cliAuth.source
  const timer=setInterval(()=>{
   void get<CliAuthStatus>('/api/providers/cli/'+encodeURIComponent(source)+'/login/status').then(next=>{
    if(!live)return
    setCliAuth(current=>current?.source===source?next:current)
    if(['completed','failed','cancelled'].includes(next.status)){
     void cli.reload().then(()=>providers.reload()).then(()=>{
      if(next.status==='completed')void fetchCliModels(source)
     })
     if(next.status==='completed')setLoginMessage(tx('models.login.complete.loading.the.model.list.272869'))
    }
   }).catch(e=>{if(live)setError((e as Error).message)})
  },1200)
  return()=>{live=false;clearInterval(timer)}
 },[cliAuth?.source,cliAuth?.status])
 const sendCliInput=async(input:string)=>{
  if(!cliAuth)return
  try{await post('/api/providers/cli/'+encodeURIComponent(cliAuth.source)+'/login/input',{input})}
  catch(e){setError((e as Error).message)}
 }
 const cancelCliAuth=async()=>{
  if(!cliAuth)return
  try{
   await post('/api/providers/cli/'+encodeURIComponent(cliAuth.source)+'/login/cancel',{})
   setCliAuth({...cliAuth,status:'cancelled',message:tx('models.login.cancelled.5d9922')})
  }catch(e){setError((e as Error).message)}
 }
 const refreshFreeCatalog=async()=>{
  if(freeBusy)return
  setFreeBusy(true);setError('')
  try{const next=await post<FreeCatalog>('/api/providers/free-catalog/refresh',{});freeCatalog.setValue(next)}
  catch(e){setError((e as Error).message)}
  finally{setFreeBusy(false)}
 }
 const importCli=async(source:string)=>{
  if(oauthBusy)return
  setOauthBusy(source);setError('')
  try{
   const saved=await post<Provider&{importedCount?:number;skipped?:string[]}>('/api/providers/cli/import',{source})
   setSavedId(saved.id);await Promise.all([providers.reload(),cli.reload()]);refresh()
   if(source==='opencode-go')setLoginMessage(tx('models.saved.the.opencode.go.key.in.dominion.select.158be3'))
   else if(saved.importedCount&&saved.importedCount>1)setLoginMessage(tx('models.imported.v0.api.keys.85ffda',{v0:saved.importedCount}))
  }catch(e){setError((e as Error).message)}
  finally{setOauthBusy('')}
 }
 const visiblePresets=useMemo(()=>providerPresets.filter(preset=>{
  if(tab!=='mine')return false
  if(category!=='all'&&preset.category!==category)return false
  const term=query.trim().toLowerCase()
  return !term||(preset.name+' '+preset.baseUrl).toLowerCase().includes(term)
 }),[tab,category,query])
 const visibleProviders=useMemo(()=>providers.value.filter(p=>{
  if(category==='local'&&!p.local)return false
  if(category==='cloud'&&p.local)return false
  const term=query.trim().toLowerCase()
  return !term||(p.name+' '+p.baseUrl).toLowerCase().includes(term)
 }),[providers.value,query,tab])
 const catalogVisible=useMemo(()=>{const term=query.trim().toLowerCase();const unique=new Map<string,CatalogProvider>();for(const p of catalog.value.providers){const key=p.api.replace(/\/$/,'').toLowerCase();const old=unique.get(key);if(!old||p.models>old.models)unique.set(key,p)}return [...unique.values()].filter(p=>!term||(p.name+' '+p.id+' '+p.api).toLowerCase().includes(term)).sort((a,b)=>a.name.localeCompare(b.name))},[catalog.value.providers,query])
 // Model/connection tabs (blueprint §3.2): account/cloud first so the paid
 // surface is never buried, then my models, discovery, connections.
 const tabs:Array<{id:Tab;label:string;count?:number}>= [
  {id:'account',label:tx('models.account.cloud.c1a6f9')},
  {id:'mine',label:tx('models.my.models.8cc49e'),count:providers.value.length},
  {id:'catalog',label:tx('models.find.models.f8c704')},
  {id:'connect',label:tx('models.connections.901e3a')},
 ]
 return <div className="w-full px-4 pt-2 pb-5 lg:pt-3">

  <div className="mb-3 flex flex-nowrap items-center gap-2 overflow-x-auto pb-1">
   <nav aria-label={tx('models.model.management.01baf3')} className="flex max-w-full flex-nowrap gap-1 overflow-x-auto rounded-xl border border-divider bg-surface p-1">
    {tabs.map(item=><Button variant="bare" key={item.id} type="button" aria-current={tab===item.id?'page':undefined} onClick={()=>{setTab(item.id);setCategory('all');setQuery('');if(item.id==='account')setBrowseProviderId('')}} className={'inline-flex min-h-9 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-lg px-3 py-1.5 text-ui-xs font-semibold transition-colors '+(tab===item.id?'bg-brand text-white':'text-muted-strong hover:bg-surface-warm')}>{item.label}{item.count!==undefined&&<span className={'rounded px-1.5 py-0.5 text-ui-micro '+(tab===item.id?'bg-white/20':'bg-divider-soft text-muted')}>{item.count}</span>}</Button>)}
   </nav>
{tab==='catalog'&&<Segmented label={tx('models.catalog.da140d')} value={catalogView} onChange={setCatalogView} options={[{id:'free',label:tx('models.free.9caae3')},{id:'browse',label:tx('models.providers.a83764')},{id:'huggingface',label:tx('models.hugging.face.f48071')}]}/>}
  {tab==='account'&&<Segmented label={tx('models.account.connection.61fc1c')} value={accountView} onChange={view=>{setAccountView(view);if(view!=='connect')setBrowseProviderId('')}} options={[{id:'cloud',label:tx('models.cloud.66455e')},{id:'oauth',label:tx('models.account.authentication.9d784e')},{id:'connect',label:tx('models.provider.connection.1673a2')}]}/>}
   <Button type="button" onClick={()=>open()} className="ml-auto inline-flex h-8 shrink-0 items-center gap-2 rounded-lg border border-divider-strong bg-white px-3 text-ui-tiny font-semibold text-ink-soft hover:bg-surface-soft"><Plus size={14}/> {t('models.apiAdd')}</Button>
   {tab==='mine'&&<><div className="relative min-w-[180px] flex-1 sm:max-w-[280px]"><Search size={14} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted"/><TextInput value={query} onChange={e=>setQuery(e.target.value)} placeholder={t('models.providerSearch')} className="!pl-8 !text-ui-xs"/></div>
    {<div className="flex flex-nowrap gap-1">{(['all','free','cloud','local'] as const).map(value=><Button variant="bare" key={value} type="button" onClick={()=>setCategory(value)} className={'rounded-lg border px-2.5 py-1.5 text-ui-tiny font-semibold '+(category===value?'border-brand bg-status-danger-surface text-brand-hover':'border-divider bg-white text-muted')}>{value==='local'?tx('models.local.1ccfa5'):t(value==='all'?'models.filter.all':value==='free'?'models.filter.free':'models.filter.cloud')}</Button>)}</div>}</>}
  </div>

  {tab==='catalog'&&catalogView==='free'&&<section className="mb-4 flex flex-wrap items-center gap-2 rounded-xl border border-divider bg-surface px-3 py-2 text-ui-tiny text-muted" title={t('models.freeCheck.note')}>
   <strong className="text-ink-soft">{t('models.freeCheck.title')}</strong>
   <span className="rounded bg-status-success-surface px-1.5 py-0.5 font-semibold text-status-success">{t('models.freeCheck.free',{count:freeCatalog.value.counts?.free||0})}</span>
   <span className="rounded bg-surface-warm px-1.5 py-0.5 font-semibold text-muted">{t('models.freeCheck.unknown',{count:freeCatalog.value.counts?.unknown||0})}</span>
   <span className="rounded bg-surface-hover px-1.5 py-0.5 font-semibold text-brand-warm">{t('models.freeCheck.paid',{count:freeCatalog.value.counts?.paid||0})}</span>
   {freeCatalog.value.providers.filter(p=>!p.reachable).length>0&&<span className="font-semibold text-status-danger">{t('models.freeCheck.failed',{count:freeCatalog.value.providers.filter(p=>!p.reachable).length})}</span>}
   <span className="ml-auto text-ui-micro text-muted">{freeCatalog.value.updatedAt?t('models.freeCheck.updated',{time:new Date(freeCatalog.value.updatedAt).toLocaleString()}):t('models.freeCheck.empty')}</span>
   <Button type="button" variant="ghost" size="sm" disabled={freeBusy} onClick={()=>void refreshFreeCatalog()}>{freeBusy?<RefreshCw size={13} className="animate-spin"/>:<RefreshCw size={13}/>} {freeBusy?t('models.freeCheck.checking'):t('models.freeCheck.refresh')}</Button>
  </section>}
  {tab==='catalog'&&catalogView==='free'&&<section className="mb-4 rounded-2xl border border-divider bg-surface p-4">
   <h2 className="mb-2 text-ui-base font-semibold text-ink-soft">{tx('models.models.by.provider.ff821e')}</h2>
   <p className="mb-3 text-ui-xs text-muted">{tx('models.models.available.from.connected.providers.603144')}</p>
   {freeCatalog.value.providers.length===0?<p className="text-ui-xs text-muted">{tx('models.no.models.found.use.refresh.above.to.check.1f2e2b')}</p>:<div className="grid gap-2 sm:grid-cols-2">{freeCatalog.value.providers.map(provider=><div key={provider.providerId} className="rounded-xl border border-divider-soft bg-surface-soft p-3"><div className="flex items-center justify-between gap-2"><strong className="text-ui-xs text-ink-soft">{provider.providerName}</strong><span className={'text-ui-micro '+(provider.reachable?'text-status-success':'text-status-danger')}>{provider.reachable?tx('models.connected.ca3372'):tx('models.not.connected.yet.247c1e')}</span></div><details className="mt-2"><summary className="cursor-pointer text-ui-micro text-muted">{tx('models.model.list.08828a')}</summary><div className="mt-2 max-h-40 space-y-1 overflow-auto">{provider.models.filter(model=>model.free===true).map(model=><p key={model.id} className="break-all text-ui-tiny text-muted-strong">{model.id}</p>)}{!provider.models.some(model=>model.free===true)&&<p className="text-ui-tiny text-muted">{tx('models.no.models.to.show.fc7bcc')}</p>}</div></details></div>)}</div>}
  </section>}
  {tab==='account'&&(accountView==='cloud'||accountView==='connect')&&<div className="mb-4"><DominionCloudAccount key={accountView} initialTab={accountView==='connect'?'providers':'cloud'} initialProviderId={accountView==='connect'?browseProviderId:undefined} onProviderAdded={providers.reload}/></div>}
   {tab==='catalog'&&catalogView==='browse'&&<section className="rounded-2xl border border-divider bg-surface p-5 shadow-quiet">
   <div className="mb-3 flex flex-wrap items-start justify-between gap-2"><div><h2 className="m-0 text-ui-lg font-bold text-ink">{t('models.catalog.title')}</h2><p className="mt-1 text-ui-xs text-muted">{t('models.catalog.desc')}</p></div><Button type="button" variant="ghost" size="sm" disabled={catalog.loading} onClick={()=>void catalog.reload()}>{catalog.loading?<RefreshCw size={13} className="animate-spin"/>:<RefreshCw size={13}/>} {t('models.catalog.refresh')}</Button></div>
   {!catalog.loading&&catalogVisible.length===0&&<p className="py-4 text-center text-ui-tiny text-muted">{tx('models.no.providers.to.show.right.now.e30797')}</p>}
   {catalog.loading&&<p className="py-4 text-center text-ui-tiny text-muted">{t('models.catalog.loading')}</p>}
   <div className="grid max-h-[420px] grid-cols-1 gap-2 overflow-auto sm:grid-cols-2 xl:grid-cols-3">{catalogVisible.slice(0,catalogLimit).map(p=><div key={p.id} className="flex min-w-0 items-center justify-between gap-2 rounded-xl border border-divider-soft bg-surface-soft px-3 py-2.5"><div className="min-w-0"><strong className="block truncate text-ui-xs text-ink-soft">{p.name}</strong><small className="block truncate text-ui-micro text-muted">{t('models.catalog.modelCount',{count:p.models})}</small></div><Button type="button" size="sm" variant="secondary" onClick={()=>{setBrowseProviderId(p.id);setAccountView('connect');setTab('account')}}>{tx('models.view.models.392b9c')}</Button></div>)}</div>
   {catalogVisible.length>catalogLimit&&<div className="mt-3 text-center"><Button type="button" variant="secondary" onClick={()=>setCatalogLimit(n=>n+60)}>{tx('models.show.more.providers.v0.remaining.268bc1',{v0:catalogVisible.length-catalogLimit})}</Button></div>}
  </section>}

  {tab==='account'&&accountView==='oauth'&&<section className="rounded-2xl border border-divider bg-surface p-5 shadow-quiet">
   <div className="mb-4"><h2 className="m-0 text-ui-lg font-bold text-ink">{t('models.oauth.title')}</h2><p className="mt-1 text-ui-xs text-muted">{t('models.oauth.desc')}</p></div>
   <div className="grid grid-cols-1 items-start gap-3 md:grid-cols-2">
    {cli.value.map(item=><OAuthConnectionCard
     key={item.id}
     title={item.name}
     status={item.connected?tx('models.connected.to.dominion.0362ce'):item.available?tx('models.login.confirmed.8ba2ef'):tx('models.login.required.1a283d')}
     statusTone={item.connected?'connected':item.available?'available':'disconnected'}
     accountId={item.accountId}
     model={item.model}
     hint={item.hint}
    >
     {item.id==='codex'&&<>
      <Button type="button" variant="primary" size="sm" disabled={Boolean(oauthBusy)} onClick={()=>void startCodexLogin()}><LogIn size={13}/> {item.connected?tx('models.log.in.again.6e00aa'):tx('models.browser.login.5df503')}</Button>
      <Button type="button" variant="secondary" size="sm" disabled={Boolean(oauthBusy)} onClick={()=>void startCodexDevice()}><KeyRound size={13}/> {tx('models.device.code.login.2348c8')}</Button>
     </>}
     {item.id==='opencode'&&<SelectInput aria-label={tx('models.opencode.login.provider.cab1a5')} className="!w-auto !min-w-[128px] !py-1 !text-ui-xs" value={openCodeAuthProvider} onChange={event=>setOpenCodeAuthProvider(event.target.value)}>
      <option value="openai">OpenAI</option><option value="anthropic">Anthropic</option><option value="google">Google</option><option value="github-copilot">GitHub Copilot</option>
     </SelectInput>}
     {item.loginMethod==='browser-cli'&&<Button type="button" variant="primary" size="sm" disabled={Boolean(oauthBusy)||Boolean(cliAuth&&!['completed','failed','cancelled'].includes(cliAuth.status))} onClick={()=>void startCliLogin(item.id)}>{oauthBusy==='login-'+item.id?<RefreshCw size={13} className="animate-spin"/>:<LogIn size={13}/>} {item.available?tx('models.browser.re.login.0bd55c'):tx('models.browser.login.5df503')}</Button>}
     {item.id==='opencode-go'&&<Button type="button" variant="primary" size="sm" onClick={connectOpencodeGo}><KeyRound size={13}/> {goProvider?tx('models.key.model.settings.cc524d'):tx('models.connect.api.key.3aadb7')}</Button>}
     {item.supported&&(item.importAvailable??item.available)&&<Button type="button" variant="secondary" size="sm" disabled={Boolean(oauthBusy)} onClick={()=>void importCli(item.id)}><KeyRound size={13}/> {item.id==='opencode-go'?tx('models.import.existing.key.8e60d8'):tx('models.import.existing.authentication.ea9d88')}</Button>}
     {(item.id==='claude'||item.id==='gemini')&&<Button type="button" variant="secondary" size="sm" onClick={()=>openPreset(providerPresets.find(p=>p.name===(item.id==='claude'?'Anthropic':'Google Gemini'))!)}><KeyRound size={13}/> {tx('models.separate.api.connection.optional.a018a9')}</Button>}
     {item.connected&&['claude','gemini','opencode'].includes(item.id)&&<div className="flex w-full flex-wrap items-center gap-2 rounded-lg border border-divider bg-white p-2">
      <SelectInput aria-label={tx('models.select.model.to.use.for.v0.39b587',{v0:item.name})} className="min-w-[145px] flex-1 !py-1 !text-ui-xs"
       value={cliModelSelection[item.id]||item.model||'default'}
       onChange={event=>setCliModelSelection(old=>({...old,[item.id]:event.target.value}))}>
       {(!cliModelCatalog[item.id]?.length)&&<option value={item.model||'default'}>{item.model||tx('models.default.model.4e1425')}</option>}
       {(cliModelCatalog[item.id]||[]).map(model=><option key={model} value={model}>{model}</option>)}
      </SelectInput>
      <Button size="sm" type="button" variant="ghost" disabled={Boolean(cliModelBusy)} onClick={()=>void fetchCliModels(item.id)}><RefreshCw size={13}/> {tx('models.fetch.models.7f1a96')}</Button>
      <Button size="sm" type="button" variant="secondary" disabled={Boolean(cliModelBusy)} onClick={()=>void saveCliModel(item.id)}>{tx('models.apply.model.9c4258')}</Button>
      <a className="rounded-lg bg-brand px-3 py-2 text-ui-xs font-semibold text-white" href={'#/chat?provider=cli-'+item.id+'&model='+encodeURIComponent(cliModelSelection[item.id]||item.model||'default')}>{tx('models.start.chat.0330b1')}</a>
     </div>}
     {item.id==='codex'&&item.connected&&<Button type="button" variant="ghost" size="sm" onClick={()=>{setTab('mine');const p=providers.value.find(p=>p.id==='codex-oauth');if(p)void probe(p)}}><RefreshCw size={13}/> {tx('models.check.models.99ed1c')}</Button>}
     {item.id==='opencode-go'&&goProvider?.hasKey&&<Button type="button" variant="ghost" size="sm" disabled={counts[goProvider.id]?.busy} onClick={()=>void probe(goProvider)}><RefreshCw size={13}/> {tx('models.check.models.99ed1c')}</Button>}
     <Button type="button" variant="ghost" size="sm" disabled={Boolean(oauthBusy)} onClick={()=>void cli.reload()}><RefreshCw size={13}/> {tx('models.refresh.status.5a527e')}</Button>
    </OAuthConnectionCard>)}
   </div>
   {cliAuth&&<CliAuthProgress session={cliAuth} onInput={sendCliInput} onCancel={cancelCliAuth}/>}
   {deviceCode&&<div className="mt-3 rounded-xl border border-divider-strong bg-surface-soft px-4 py-3"><div className="text-ui-tiny text-muted">{t('models.oauth.deviceHint')}</div><div className="my-2 font-mono text-ui-hero font-bold tracking-[.18em] text-brand-hover">{deviceCode.userCode}</div><a className="text-ui-tiny font-semibold text-brand hover:underline" href={deviceCode.verificationUrl} target="_blank" rel="noreferrer">{t('models.oauth.openDevice')}</a></div>}
   {loginPending&&!deviceCode&&<p className="mt-3 rounded-xl border border-divider bg-surface-active px-3 py-2 text-ui-tiny text-muted">{t('models.oauth.loginHint')}{loginUrl&&<> · <a className="font-semibold text-brand hover:underline" href={loginUrl} target="_blank" rel="noreferrer">{t('models.oauth.openBrowser')}</a></>}</p>}
   {loginMessage&&<p className="mt-3 rounded-xl border border-divider bg-surface-soft px-3 py-2 text-ui-tiny text-status-success">{loginMessage}</p>}
  </section>}

  {tab==='mine'&&<section className="rounded-2xl border border-divider bg-surface p-5 shadow-quiet">
   <div className="mb-4 flex flex-wrap items-center justify-between gap-3"><h2 className="m-0 text-ui-base font-semibold text-ink-soft">{tx('models.registered.connections.d18c2b')}</h2><span className="text-ui-tiny text-muted">{tx('models.v0.connections.5ce993',{v0:visibleProviders.length})}</span></div>

   {visibleProviders.length>0&&<div className="mb-4 rounded-xl border border-divider-soft bg-surface-soft p-3"><h3 className="m-0 text-ui-xs font-semibold text-ink-soft">{t('models.registeredList',{count:visibleProviders.length})}</h3><div className="mt-2 max-h-[320px] divide-y divide-divider-soft overflow-auto">{visibleProviders.map(p=><div key={p.id} className="flex flex-wrap items-center gap-3 py-2.5"><span className="grid size-8 shrink-0 place-items-center rounded-lg bg-surface-warm text-brand">{p.local?<HardDrive size={15}/>:p.kind==='codex'?<Sparkles size={15}/>:<Cloud size={15}/>}</span><div className="min-w-0 flex-1"><div className="text-ui-xs font-semibold text-ink-soft">{p.name}{p.kind==='codex'&&<span className="ml-2 rounded bg-surface-warm px-1.5 py-0.5 text-ui-micro font-bold text-ink-muted">{tx('models.account.login.66c1c5')}</span>}{(p.reflection ?? p.learning)&&<span className="ml-2 rounded bg-brand-subtle px-1.5 py-0.5 text-ui-micro font-bold text-brand-hover">{t('models.review')}</span>}{p.kind!=='cli'&&(!p.local||p.integration==='freellmapi')&&p.hasKey===false&&<span className="ml-2 rounded bg-divider-quiet px-1.5 py-0.5 text-ui-micro text-muted">{t('models.needKey')}</span>}{p.capabilities?.vision===true&&<span className="ml-2 rounded bg-divider-soft px-1.5 py-0.5 text-ui-micro font-bold text-status-success">{t('models.visionBadge')}</span>}{!p.enabled&&<span className="ml-2 text-ui-micro text-muted">{t('models.disabled')}</span>}</div><details className="mt-0.5"><summary className="cursor-pointer text-ui-micro text-muted">{tx('models.details.744c6c')}</summary><div className="mt-0.5 break-all text-ui-tiny text-muted">{p.baseUrl}</div>{p.model&&<div className="mt-0.5 text-ui-micro text-muted">{t('models.defaultModel')} · {p.model}</div>}{p.requestsPerMinute?<div className="mt-0.5 text-ui-micro text-muted">{t('models.perMinute',{count:p.requestsPerMinute})}</div>:null}</details>{counts[p.id]?.error&&<div className="mt-1 text-ui-tiny text-status-danger">{counts[p.id].error}</div>}{counts[p.id]?.info&&<div className="mt-1 text-ui-tiny text-muted">{counts[p.id].info}</div>}{counts[p.id]&&!counts[p.id].busy&&!counts[p.id].error&&!counts[p.id].list.length&&<div className="mt-1 text-ui-tiny text-muted">{t('models.emptyList')}</div>}{(counts[p.id]?.list.length??0)>0&&<div className="mt-1 text-ui-micro text-status-success">{t('models.recognized',{count:counts[p.id].list.length})} · {counts[p.id].list.slice(0,2).join(', ')}</div>}</div><Button className="rounded-md px-2 py-1 text-ui-tiny text-brand hover:bg-status-danger-surface" type="button" disabled={counts[p.id]?.busy} onClick={()=>void probe(p)}>{counts[p.id]?.busy?t('models.checking'):t('models.checkModels')}</Button>{savedId===p.id&&<span role="status" className="text-ui-tiny text-status-success">{t('models.saved')}</span>}{p.enabled!==false&&<a className="text-ui-tiny font-semibold text-brand hover:underline" href={'#/chat?provider='+encodeURIComponent(p.id)}>{t('models.chatSelect')}</a>}<Button className="rounded-md p-2 text-muted hover:bg-surface-warm" type="button" onClick={()=>{if(p.kind==='cli'){setAccountView('oauth');setTab('account')}else open(p)}} aria-label={t('models.dlg.settingsAria',{name:p.name})}><Settings2 size={15}/></Button></div>)}</div></div>}

   <div><h3 className="m-0 flex min-h-9 items-center text-ui-xs font-medium text-muted">{tx('models.providers.and.runners.you.can.connect.v0.d92c9d',{v0:visiblePresets.length})}</h3>
   <ProviderPresetGrid presets={visiblePresets} providers={providers.value} onOpen={open} onRegister={preset=>openPreset(preset as ProviderPreset)} showEndpoint endpointOutdated={provider=>Boolean(updatedProviderEndpoint(provider))} endpointOutdatedText={t('models.endpointOutdated')}/>
   </div>

  </section>}
  <Suspense fallback={<div role="status" className="p-4 text-sm text-muted">{tx('models.loading.c78656')}</div>}>
  {tab==='mine'&&category==='local'&&<div className="mt-5"><ModelExplorer initialView="installed"/></div>}
  {tab==='mine'&&<EnginePanel/>}
  {tab==='connect'&&<ConnectedAccounts/>}
  {tab==='catalog'&&catalogView==='huggingface'&&<div className="mt-2"><ModelExplorer key="huggingface-browser" initialView="search" hideNavigation/></div>}
  </Suspense>

  {removedName&&<p role="status" className="mb-4 mt-4 text-ui-xs text-status-success">{t('models.dlg.disconnected',{name:removedName})}</p>}
  {!modal&&<div className="mt-4"><Notice message={error||providers.error}/></div>}
  {modal&&<DialogBackdrop onDismiss={close}><DialogPanel size="default">
   <div className="flex items-center justify-between border-b border-divider-soft p-4"><h2 className="text-ui-body font-bold">{presetMode&&!edit?name+' '+t('models.editConnection'):edit?t('models.editConnection'):t('models.addConnection')}</h2><Button size="icon" variant="ghost" aria-label={t('models.close')} onClick={close} disabled={saving}><X size={16}/></Button></div>
   <div className="grid gap-3 p-4">
    {edit&&updatedProviderEndpoint(edit)&&<p role="status" className="rounded-lg border border-status-warning/40 bg-status-warning-surface px-3 py-2 text-ui-xs text-status-warning-ink">{t('models.endpointMigrated')}{edit.name==='Hyperbolic'?' '+t('models.endpointNewKey'):''}</p>}
    {presetMode&&!edit?<>
     <div className="rounded-xl border border-divider-soft bg-surface-soft p-3">
      <strong className="block text-ui-sm text-ink-soft">{name}</strong>
     </div>
     {integration==='freellmapi'&&<FormField label={t('models.dlg.freeServer')}><TextInput value={baseUrl} onChange={e=>setBaseUrl(e.target.value)}/></FormField>}
     {baseUrl.includes('ACCOUNT_ID')&&<FormField label={t('models.dlg.accountId')} hint={t('models.dlg.accountIdHint')}><TextInput value={accountId} onChange={e=>setAccountId(e.target.value)} placeholder="a1b2c3d4e5f6..."/></FormField>}
     {(baseUrl.includes('ACCOUNT_ID')||baseUrl.includes('cloudflare.com'))&&<a className="text-ui-tiny font-semibold text-brand hover:underline" href="https://dash.cloudflare.com/profile/api-tokens" target="_blank" rel="noreferrer">{t('models.dlg.createCfToken')}</a>}
     {freePreset?<p className="text-ui-tiny leading-5 text-muted">{t('models.freeNote')}</p>:<FormField label={integration==='freellmapi'?t('models.dlg.integrationKey'):local?t('models.dlg.apiKeyOptional'):t('models.dlg.apiKey')} hint={integration==='freellmapi'?t('models.dlg.integrationHint'):undefined}><TextInput autoFocus type="password" value={apiKey} onChange={e=>setApiKey(e.target.value)} placeholder={t('models.dlg.pasteKey')}/></FormField>}
    </>:<>
     <FormField label={t('models.dlg.connectionName')} hint={t('models.dlg.connectionNameHint')}><TextInput value={name} onChange={e=>setName(e.target.value)} placeholder={t('models.dlg.connectionNamePlaceholder')}/></FormField>
     <FormField label={t('models.dlg.serverUrl')}><TextInput value={baseUrl} onChange={e=>setBaseUrl(e.target.value)} placeholder="http://127.0.0.1:1234/v1"/></FormField>
     {baseUrl.includes('ACCOUNT_ID')&&<FormField label={t('models.dlg.accountId')} hint={t('models.dlg.accountIdHint')}><TextInput value={accountId} onChange={e=>setAccountId(e.target.value)} placeholder="a1b2c3d4e5f6..."/></FormField>}
     <details><summary className="cursor-pointer text-ui-tiny text-muted">{tx('models.details.744c6c')}</summary><div className="mt-3 grid gap-3">
     <FormField label={t('models.dlg.apiMode')}><SelectInput value={kind} onChange={e=>setKind(e.target.value)}><option value="openai">{t('models.dlg.openaiCompat')}</option><option value="anthropic">Anthropic</option><option value="codex">{tx('models.codex.account.login.17e44c')}</option><option value="ollama">Ollama</option></SelectInput></FormField>
     {kind==='codex'&&edit&&<FormField label={tx('models.codex.default.model.f15e60')} hint={tx('models.choose.from.your.account.model.list.if.no.mo.c37878')}><ModelPicker providerId={edit.id} catalogue={editModels} value={defaultModel} onChange={model=>{setDefaultModel(model);setDefaultEffort('')}} className="w-full"/></FormField>}
     <FormField label={t('chat.reasoningEffort')} hint={tx('models.the.default.used.when.an.agent.or.conversati.f02c0c')}><ReasoningSelect value={defaultEffort} onChange={setDefaultEffort} model={editModels.value.find(item=>item.id===(defaultModel||edit?.model))} requireCatalog={kind==='codex'}/></FormField>
     </div></details>
     {kind!=='codex'&&<FormField label={t('models.dlg.apiKey')}><TextInput type="password" value={apiKey} onChange={e=>setApiKey(e.target.value)} placeholder={edit?.hasKey?t('models.dlg.keepKey'):t('models.dlg.keyIfNeeded')}/></FormField>}
     <details><summary className="cursor-pointer text-ui-tiny text-muted">{tx('models.show.more.dcd42d')}</summary><div className="mt-3 grid gap-3">
     <label className="flex items-center gap-2 text-ui-xs"><TextInput type="checkbox" checked={local} onChange={e=>setLocal(e.target.checked)}/> {t('models.dlg.localServer')}</label>
     <label className="flex items-center gap-2 text-ui-xs"><TextInput type="checkbox" checked={vision} onChange={e=>setVision(e.target.checked)}/> {t('models.dlg.vision')}</label>
     <p className="-mt-2 text-ui-tiny leading-5 text-muted">{t('models.dlg.visionHint')}</p>
     <div className="rounded-xl border border-divider-soft bg-surface-muted p-3">
      <p className="mb-2 text-ui-xs font-semibold">{t('models.dlg.fallbackPrivacy')}</p>
      <label className="flex items-start gap-2 text-ui-xs"><TextInput type="checkbox" checked={allowRemoteFallback} onChange={e=>setAllowRemoteFallback(e.target.checked)}/>{t('models.dlg.allowRemoteFallback')}</label>
      <label className="mt-2 flex items-start gap-2 text-ui-xs"><TextInput type="checkbox" checked={allowCredentialedFallback} onChange={e=>setAllowCredentialedFallback(e.target.checked)}/>{t('models.dlg.allowCredentialedFallback')}</label>
      <p className="mt-2 text-ui-tiny leading-5 text-muted">{t('models.dlg.fallbackPrivacyHint')}</p>
     </div>
     {edit&&<div className="rounded-xl border border-brand-wash bg-surface-muted p-3">
      <p className="m-0 text-ui-xs font-semibold">{t('models.dlg.reflection')}</p>
      <label className="my-2 flex items-center gap-2 text-ui-xs"><TextInput type="checkbox" checked={reflection} onChange={e=>setReflection(e.target.checked)}/> {t('models.dlg.useReflection')}</label>
      {reflection&&<FormField label={t('models.dlg.reflectionModel')} hint={t('models.dlg.reflectionHint')}>
       {baseUrl.trim()===edit.baseUrl&&kind===edit.kind&&!apiKey.trim()
        ?<ModelPicker providerId={edit.id} value={modelId} onChange={setModelId} className="w-full"/>
        :<TextInput value={modelId} onChange={e=>setModelId(e.target.value)} placeholder={t('models.dlg.modelIdPlaceholder')}/>}
      </FormField>}
     </div>}
     </div></details>
    </>}
    <details><summary className="cursor-pointer text-ui-tiny text-muted">{tx('models.default.model.speed.d049af')}</summary><div className="mt-3 grid gap-3">
    {kind!=='codex'&&<FormField label={tx('models.default.model.4e1425')} hint={tx('models.after.registering.a.key.choose.from.the.mode.46ef80')}>
     <div className="grid gap-2">
      {edit?.hasKey&&baseUrl.trim()===edit.baseUrl&&kind===edit.kind&&<ModelPicker providerId={edit.id} value={defaultModel} onChange={setDefaultModel} className="w-full"/>}
      <TextInput value={defaultModel} onChange={e=>setDefaultModel(e.target.value)} placeholder={integration==='opencode-go'?tx('models.e.g.deepseek.v4.1.flash.f085a7'):t('models.dlg.modelIdPlaceholder')}/>
     </div>
    </FormField>}
    <FormField label={t('models.dlg.rpm')} hint={t('models.dlg.rpmHint')}><PresetChoice ariaLabel={t('models.dlg.rpm')} value={rpm||'0'} onChange={setRpm} options={[{value:'2',label:t('preset.freeTier')},{value:'30',label:t('preset.normal')},{value:'0',label:t('preset.unlimited')}]}/></FormField>
    </div></details>
    {error&&<Notice message={error}/>}
    {testResult&&<div className={'rounded-xl border px-3 py-2 text-ui-xs '+(testResult.ok?'border-divider bg-surface-soft text-status-success':'border-divider-strong bg-surface-soft text-brand-warm')}>{testResult.message}</div>}
   </div>
   <div className="flex justify-end gap-2 border-t border-divider-soft p-4">{edit&&edit.id!=='dominion-native'&&<Button variant="danger" className="mr-auto" disabled={saving} onClick={()=>void disconnect()}>{t('models.disconnect')}</Button>}<Button variant="ghost" disabled={saving||testBusy||!baseUrl.trim()} onClick={()=>void testConnection()}>{testBusy?<RefreshCw size={14} className="animate-spin"/>:<ShieldCheck size={14}/>} {testBusy?t('models.testing'):t('models.test')}</Button><Button onClick={close} disabled={saving}>{t('models.cancel')}</Button><Button variant="primary" disabled={saving||!baseUrl.trim()||(needsNewKey&&!apiKey.trim())} onClick={()=>void save()}><Check size={14}/> {saving?t('models.saving'):t('models.save')}</Button></div>
  </DialogPanel></DialogBackdrop>}
 </div>
}
