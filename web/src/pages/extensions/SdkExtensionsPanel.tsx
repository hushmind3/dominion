import {useRef,useState} from 'react'
import {del,get,post} from '../../api'
import {useLocale} from '../../i18n'
import {tx} from '../../i18n/uiExtra'
import {Action,FormField,Notice,Panel,StateTag,Subheading,useRemote,refresh} from '../../components/UI'
import {Button,TextInput,TextArea,SelectInput} from '../../components/Primitives'
import {AppRunHistory,GrantPanel,ManagedPackage,TaskRequests,endpoint,type App,type Manifest} from './sdkExtensionsParts'
const empty:Manifest={schemaVersion:1,id:'',name:'',version:'1.0.0',description:''}
export function SdkExtensionsPanel({appId,registrationOnly=false,onRegistered}:{appId?:string;registrationOnly?:boolean;onRegistered?:()=>void}={}){
 useLocale()
 const apps=useRemote<App[]>(endpoint,[])
 const [draft,setDraft]=useState<Manifest>(empty),[open,setOpen]=useState(registrationOnly)
 const [busy,setBusy]=useState(false),[error,setError]=useState('')
 const [filter,setFilter]=useState<'all'|'enabled'|'disabled'>('all'),[query,setQuery]=useState('')
 const visibleApps=apps.value.filter(app=>(!appId||app.id===appId)&&!registrationOnly&&(filter==='all'||app.enabled===(filter==='enabled'))&&[app.id,app.manifest.name,app.manifest.description||''].join(' ').toLocaleLowerCase().includes(query.trim().toLocaleLowerCase()))
 const [selectedRuns,setSelectedRuns]=useState<Record<string,string>>({})
 const inFlight=useRef(false)
 const change=async(fn:()=>Promise<unknown>)=>{
  if(inFlight.current)return false
  inFlight.current=true;setBusy(true);setError('')
  try{await fn();await apps.reload();refresh(endpoint);return true}
  catch(e){setError((e as Error).message);return false}
  finally{inFlight.current=false;setBusy(false)}
 }
 const save=async()=>{
  if(await change(()=>post(endpoint,draft))){setOpen(false);setDraft(empty);onRegistered?.()}
 }
 const remove=(app:App)=>{
  if(app.enabled||!confirm(tx('sdkext.unregister.this.app.its.prior.runs.e3dea5')))return
  void change(()=>del(endpoint+'/'+encodeURIComponent(app.id)))
 }
 return <section className="mb-6" aria-label={tx('sdkext.external.sdk.apps.d6cd62')}>
  {!appId&&<Subheading title={tx('sdkext.external.sdk.apps.d6cd62')} extra={<Action onClick={()=>setOpen(v=>!v)} disabled={busy}>{tx('sdkext.register.app.d377a3')}</Action>}/>}
  <p className="mb-3 text-xs leading-5 text-muted">{tx('sdkext.register.trusted.external.applications.that.use.95284a')}</p>
  {!appId&&!registrationOnly&&<>  {!apps.loading&&!apps.error&&<div className="mb-3 flex flex-wrap gap-2 text-xs"><StateTag online={apps.value.some(app=>app.enabled)}>{tx('sdkext.enabled.df174a')} {apps.value.filter(app=>app.enabled).length}</StateTag><StateTag>{tx('sdkext.registered.a844fc')} {apps.value.length}</StateTag></div>}
  <div className="mb-3 flex flex-wrap items-center gap-2">
   <TextInput aria-label={tx('sdkext.search.registered.apps.18bf08')} placeholder={tx('sdkext.name.id.or.capability.83ced7')} value={query} onChange={e=>setQuery(e.target.value)} className="min-w-0 flex-1"/>
   <SelectInput aria-label={tx('sdkext.app.status.2e429f')} value={filter} onChange={e=>setFilter(e.target.value as typeof filter)}><option value="all">{tx('sdkext.all.apps.6f3347')}</option><option value="enabled">{tx('sdkext.enabled.df174a')}</option><option value="disabled">{tx('sdkext.disabled.f4f447')}</option></SelectInput>
  </div>
  {!apps.loading&&!apps.error&&apps.value.length>0&&!visibleApps.length&&<p role="status" className="mb-3 text-xs text-muted">{tx('sdkext.no.matching.apps.change.the.search.528ab5')}</p>}
</>}
  <Notice message={error||apps.error} onRetry={apps.error?()=>void apps.reload():undefined}/>
  {open&&<Panel className="mb-3 grid gap-3 p-4">
   <FormField label={tx('sdkext.app.id.c88134')} hint="example.assistant"><TextInput aria-label={tx('sdkext.app.id.c88134')} value={draft.id} onChange={e=>setDraft({...draft,id:e.target.value})} disabled={busy}/></FormField>
   <FormField label={tx('sdkext.name.709a23')}><TextInput aria-label={tx('sdkext.app.name.c877cb')} value={draft.name} onChange={e=>setDraft({...draft,name:e.target.value})} disabled={busy}/></FormField>
   <FormField label={tx('sdkext.version.2da600')}><TextInput value={draft.version} onChange={e=>setDraft({...draft,version:e.target.value})} disabled={busy}/></FormField>
   <FormField label={tx('sdkext.description.55f8eb')}><TextArea value={draft.description} onChange={e=>setDraft({...draft,description:e.target.value})} disabled={busy}/></FormField>
   <div className="flex gap-2"><Action disabled={busy||!draft.id||!draft.name||!draft.version} onClick={()=>void save()}>{tx('sdkext.save.registration.99877c')}</Action><Button variant="ghost" onClick={()=>setOpen(false)} disabled={busy}>{tx('sdkext.cancel.77dfd2')}</Button></div>
  </Panel>}
  {apps.loading?<p role="status" className="text-xs text-muted">{tx('runevent.loading.f4f838')}</p>:!apps.error&&!apps.value.length?<p className="text-xs text-muted">{tx('sdkext.no.registered.apps.eb14fc')}</p>:null}
  <div className="grid gap-2">{visibleApps.map(app=><Panel key={app.id} className="flex flex-wrap items-center gap-3 p-4">
    <div className="min-w-0 flex-1"><strong>{app.manifest.name}</strong><p className="break-all text-xs text-muted">{app.id} · {app.manifest.version}</p><p className="text-xs text-muted">{app.manifest.description}</p><p className="text-xs">{app.enabled?(tx('sdkext.enabled.for.new.sdk.requests.2dae84')):(tx('sdkext.disabled.f4f447x'))}</p></div>
    <Button disabled={busy||Boolean(apps.error)} onClick={()=>void change(()=>post(endpoint+'/'+encodeURIComponent(app.id)+'/state',{enabled:!app.enabled}))}>{app.enabled?(tx('algo.disable.9b81f6')):(tx('skilllib.enable.f0c476'))}</Button>
    <Button variant="ghost" disabled={busy||app.enabled||Boolean(apps.error)} onClick={()=>remove(app)}>{tx('sdkext.unregister.11b7c8')}</Button>
    <ManagedPackage app={app}/>
    <GrantPanel appId={app.id} enabled={app.enabled} onRun={id=>setSelectedRuns(previous=>({...previous,[app.id]:id}))}/>
    <TaskRequests appId={app.id} enabled={app.enabled} onRun={id=>setSelectedRuns(previous=>({...previous,[app.id]:id}))}/>
    <AppRunHistory appId={app.id} selected={selectedRuns[app.id]||''} onSelect={id=>setSelectedRuns(previous=>({...previous,[app.id]:id}))}/>
  </Panel>)}</div>
 </section>
}

