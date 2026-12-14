import {useEffect,useRef,useState} from 'react'
import {del,get,post} from '../../api'
import {useProviderModels} from '../../hooks/useProviderModels'
import {useLocale} from '../../i18n'
import {tx} from '../../i18n/uiExtra'
import {Action,FormField,Notice,Panel,StateTag,Subheading,useRemote,refresh} from '../../components/UI'
import {Button,PresetChoice,TextInput,TextArea,SelectInput} from '../../components/Primitives'
type Manifest={schemaVersion:1;id:string;name:string;version:string;description?:string}
type App={id:string;manifest:Manifest;enabled:boolean}
const endpoint='/api/extensions/apps'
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

type Grant={providerId:string;model:string;tokenBudget:number;remainingRuns:number;capability:string;generation:string;allowTaskRequests?:boolean}
type Provider={id:string;name:string;kind?:string;enabled?:boolean;model?:string}
function GrantPanel({appId,enabled,onRun}:{appId:string;enabled:boolean;onRun:(id:string)=>void}){
 useLocale();const path=endpoint+'/'+encodeURIComponent(appId)+'/grant'
 const [opened,setOpened]=useState(false)
 const grant=useRemote<Grant|null>(opened?path:null,null)
 const providers=useRemote<Provider[]>(opened?'/api/providers':null,[])
 const [providerId,setProviderId]=useState(''),[model,setModel]=useState('')
 const [budget,setBudget]=useState('8192'),[maxRuns,setMaxRuns]=useState('10'),[allowTasks,setAllowTasks]=useState(false)
 const [token,setToken]=useState(''),[busy,setBusy]=useState(false),[error,setError]=useState('')
 const inFlight=useRef(false)
 const catalogue=useProviderModels(opened?providerId:'')
 const available=providers.value.filter(p=>p.enabled!==false&&!['codex','cli'].includes(p.kind||''))
 const provider=available.find(p=>p.id===providerId)
 const models=[...new Set([...(provider?.model?[provider.model]:[]),...catalogue.value.map(m=>m.id)])]
 const valid=Boolean(provider&&model&&models.includes(model)&&Number.isInteger(Number(budget))&&Number(budget)>=1024&&Number(budget)<=32768&&Number.isInteger(Number(maxRuns))&&Number(maxRuns)>=1&&Number(maxRuns)<=100)
 const run=async(fn:()=>Promise<void>)=>{
  if(inFlight.current)return
  inFlight.current=true;setBusy(true);setError('');setToken('')
  try{await fn();await grant.reload()}
  catch(e){setError((e as Error).message)}
  finally{inFlight.current=false;setBusy(false)}
 }
 return <div className="w-full border-t border-divider pt-2">
  <Button variant="ghost" disabled={busy} onClick={()=>{setOpened(v=>!v);setToken('')}}>{opened?(tx('sdkext.close.credential.settings.cb85ea')):(tx('sdkext.scoped.credentials.1efdf2'))}</Button>
  {opened&&<div className="mt-2 grid gap-2">
   <p className="text-xs text-muted">{tx('sdkext.isolated.chat.only.no.tools.owner.4eeb89')}</p>
   <Notice message={error||grant.error||providers.error}/>
   {grant.loading?<p className="text-xs text-muted">{tx('runevent.loading.f4f838')}</p>:grant.value?<p className="text-xs">{grant.value.model} · {tx('sdkext.remaining.requests.5ec013')} {grant.value.remainingRuns} · {grant.value.tokenBudget} tokens</p>:<p className="text-xs text-muted">{tx('sdkext.no.credential.issued.ccbacc')}</p>}
   <FormField label={tx('sdkext.provider.7ceee3')}><SelectInput aria-label={tx('sdkext.allowed.provider.62f3ef')} value={providerId} disabled={busy} onChange={e=>{setProviderId(e.target.value);setModel('')}}><option value="">{tx('sdkext.select.provider.c7a9e8')}</option>{available.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</SelectInput></FormField>
   <FormField label={tx('sdkext.model.68c2cc')}><SelectInput aria-label={tx('sdkext.allowed.model.6bee57')} value={model} disabled={busy||!provider||catalogue.loading} onChange={e=>setModel(e.target.value)}><option value="">{tx('sdkext.select.model.426e99')}</option>{models.map(m=><option key={m} value={m}>{m}</option>)}</SelectInput></FormField>
   <Notice message={catalogue.error}/>
   <div className="grid grid-cols-2 gap-2"><FormField label={tx('sdkext.usage.per.request.81a54d')}><PresetChoice ariaLabel={tx('sdkext.usage.per.request.81a54d')} value={budget} disabled={busy} onChange={setBudget} options={[{value:'4096',label:tx('sdkext.small.c74fd9')},{value:'8192',label:tx('plugconf.normal.a3a2fe')},{value:'32768',label:tx('sdkext.large.738fd1')}]}/></FormField>
   <FormField label={tx('sdkext.request.allowance.9d9a4f')}><PresetChoice ariaLabel={tx('sdkext.request.allowance.9d9a4f')} value={maxRuns} disabled={busy} onChange={setMaxRuns} options={[{value:'1',label:tx('sdkext.once.d9c768')},{value:'10',label:tx('plugconf.normal.a3a2fe')},{value:'100',label:tx('sdkext.many.4e1c7a')}]}/></FormField></div>
   <label className="flex items-center gap-2 text-xs"><input type="checkbox" checked={allowTasks} disabled={busy} onChange={e=>setAllowTasks(e.target.checked)}/>{tx('sdkext.allow.task.proposals.owner.review.required.873685')}</label>
   {grant.value?.allowTaskRequests&&<p className="text-xs text-muted">{tx('sdkext.current.key.permits.task.proposals.4d575b')}</p>}
   <div className="flex gap-2"><Action disabled={busy||!valid||grant.loading||Boolean(grant.error)} onClick={()=>{if(grant.value&&!confirm(tx('sdkext.rotate.credential.and.reset.request.allowance.fc56d1')))return;void run(async()=>{const response=await post<{grant:Grant;token:string}>(path,{providerId,model,tokenBudget:Number(budget),maxRuns:Number(maxRuns),allowTaskRequests:allowTasks});setToken(response.token)})}}>{grant.value?(tx('sdkreg.rotate.key.7f8cfd')):(tx('sdkext.issue.key.708c02'))}</Action>
   <Button variant="ghost" disabled={busy||!grant.value} onClick={()=>{if(confirm(tx('sdkext.revoke.this.credential.cd5538')))void run(async()=>{await del(path)})}}>{tx('sdkext.revoke.key.acb203')}</Button></div>
   {!enabled&&<p className="text-xs text-muted">{tx('sdkext.enable.the.app.before.testing.its.7093f0')}</p>}
   {token&&<div className="rounded-lg border border-divider p-3"><p className="text-xs">{tx('sdkext.copy.this.key.now.it.will.65893c')}</p><TextInput aria-label={tx('sdkext.one.time.credential.b73e4d')} readOnly value={token}/><Button variant="ghost" onClick={()=>setToken('')}>{tx('sdkext.hide.key.772f80')}</Button><ScopedConnectionTest appId={appId} token={token} enabled={enabled&&!busy&&!grant.error&&Boolean(grant.value)} remaining={grant.value?.remainingRuns??0} onRun={onRun}/></div>}
  </div>}
 </div>
}

type HistoryRow={id:string;status:string;model?:string;instruction?:string;createdAt?:string;scoped:boolean;taskOutcome?:string;verified?:boolean}
type RunDetail=HistoryRow&{answer?:string;error?:string;actions?:{cancel?:boolean;approve?:boolean;deny?:boolean};checkpoint?:{pendingCall?:{id:string;name:string;arguments:unknown}|null}}
const statusLabel=(value:string)=>({ queued:tx('sdkext.status.queued.6a5998'),running:tx('sdkext.running.73989d'),completed:tx('sdkext.status.completed.1798b3'),failed:tx('teamwf.failed.09fef5'),cancelled:tx('sdkext.status.cancelled.a1bf92'),interrupted:tx('sdkext.status.interrupted.50be3a'),awaiting_approval:tx('sdkext.status.awaiting.approval.d0a0d8'),needs_review:tx('sdkext.status.needs.review.33a506'),in_doubt:tx('sdkext.status.effect.unknown.46430a') } as Record<string,string>)[value]||value
function AppRunHistory({appId,selected,onSelect}:{appId:string;selected:string;onSelect:(id:string)=>void}){
 useLocale();const path=endpoint+'/'+encodeURIComponent(appId)+'/history'
 const [opened,setOpened]=useState(false),[error,setError]=useState(''),[busy,setBusy]=useState(false)
 useEffect(()=>{if(selected)setOpened(true)},[selected])
 const history=useRemote<HistoryRow[]>(opened?path:null,[])
 const detail=useRemote<RunDetail|null>(opened&&selected?'/api/sdk/runs/'+encodeURIComponent(selected):null,null)
 const status=statusLabel
 const live=Boolean(detail.value&&['queued','running','awaiting_approval'].includes(detail.value.status))
 useEffect(()=>{if(!opened||!live)return;const timer=window.setInterval(()=>void detail.reload(),2000);return()=>window.clearInterval(timer)},[opened,live,detail.reload])
 const pending=detail.value?.checkpoint?.pendingCall
 const decide=async(allow:boolean)=>{
  if(busy||!pending||!(allow?detail.value?.actions?.approve:detail.value?.actions?.deny))return
  setBusy(true);setError('')
  try{
   if(allow)await post('/api/sdk/runs/'+encodeURIComponent(selected)+'/approve',{callId:pending.id})
   else await post('/api/approvals',{id:pending.id,allow:false})
   await Promise.all([history.reload(),detail.reload()])
  }catch(e){setError((e as Error).message)}finally{setBusy(false)}
 }
 const cancel=async()=>{
  if(!detail.value?.actions?.cancel||busy||!confirm(tx('sdkext.cancel.this.run.73dc15')))return
  setBusy(true);setError('')
  try{await post('/api/sdk/runs/'+encodeURIComponent(selected)+'/cancel',{});await Promise.all([history.reload(),detail.reload()])}
  catch(e){setError((e as Error).message)}finally{setBusy(false)}
 }
 return <div className="w-full border-t border-divider pt-2">
  <div className="flex flex-wrap items-center gap-2"><Button variant="ghost" onClick={()=>{if(opened)onSelect('');setOpened(!opened)}}>{opened?(tx('sdkext.close.run.history.4e3d55')):(tx('sdkext.run.history.476489'))}</Button>
  {opened&&<Button variant="ghost" disabled={history.loading||detail.loading} onClick={()=>void Promise.all([history.reload(),detail.reload()])}>{tx('sdkext.refresh.56e3ba')}</Button>}</div>
  {opened&&<div className="mt-2 grid gap-3">
   <Notice message={error||history.error||detail.error}/>
   <p className="text-xs text-muted">{tx('sdkext.latest.40.requests.for.this.app.544616')}</p>
   {history.loading?<p role="status" className="text-xs text-muted">{tx('sdkext.loading.33ce41')}</p>:!history.error&&!history.value.length?<p className="text-xs text-muted">{tx('sdkext.no.runs.yet.7a8b1c')}</p>:null}
   <div className="grid max-h-72 gap-1 overflow-y-auto">{history.value.map(row=><button type="button" key={row.id} aria-pressed={selected===row.id} className={'min-w-0 rounded-lg border p-2 text-left '+(selected===row.id?'border-current bg-surface':'border-divider')} onClick={()=>{setError('');onSelect(row.id)}}>
    <div className="flex flex-wrap items-center gap-2"><StateTag online={row.status==='completed'}>{status(row.status)}</StateTag><span className="text-xs text-muted">{row.scoped?(tx('sdkext.restricted.app.0467e3')):(tx('sdkext.owner.sdk.15c62e'))} · {row.model||'—'}</span></div>
    <p className="mt-1 truncate text-sm">{row.instruction||row.id}</p><p className="text-xs text-muted">{row.createdAt||''}</p>
   </button>)}</div>
   {selected&&detail.loading&&<p role="status" className="text-xs text-muted">{tx('sdkext.loading.result.7fe276')}</p>}
   {detail.value&&<div className="grid gap-2 rounded-lg border border-divider p-3">
    <div className="flex flex-wrap items-center gap-2"><strong>{tx('sdkext.run.result.f1760e')}</strong><StateTag online={detail.value.status==='completed'}>{status(detail.value.status)}</StateTag><span className="text-xs text-muted">{detail.value.verified===true?(tx('sdkext.verified.aed3b8')):(tx('sdkext.not.verified.fbc0fa'))}</span></div>
    <p className="break-all text-xs text-muted">{detail.value.id}</p>
    {detail.value.answer&&<pre className="max-h-64 overflow-auto whitespace-pre-wrap break-words text-sm">{detail.value.answer}</pre>}
    <Notice message={detail.value.error||''}/>
    {pending&&(detail.value.actions?.approve||detail.value.actions?.deny)&&<div className="grid gap-2 rounded-lg border border-divider p-3">
     <strong>{tx('sdkext.tool.approval.required.d63a9e')}</strong><p className="text-xs">{pending.name}</p><pre className="max-h-48 overflow-auto whitespace-pre-wrap break-words text-xs">{JSON.stringify(pending.arguments,null,2)}</pre>
     <div className="flex gap-2"><Action disabled={busy||!detail.value.actions?.approve} onClick={()=>void decide(true)}>{tx('sdkext.approve.tool.once.d004d4')}</Action><Button disabled={busy||!detail.value.actions?.deny} onClick={()=>void decide(false)}>{tx('sdkext.deny.tool.0ec46f')}</Button></div>
    </div>}
    {detail.value.actions?.cancel&&<Button disabled={busy} onClick={()=>void cancel()}>{tx('sdkext.cancel.run.83dc24')}</Button>}
   </div>}
  </div>}
 </div>
}
function ScopedConnectionTest({appId,token,enabled,remaining,onRun}:{appId:string;token:string;enabled:boolean;remaining:number;onRun:(id:string)=>void}){
 useLocale()
 const [instruction,setInstruction]=useState(tx('sdkext.reply.with.ok.7e82ab'))
 const [busy,setBusy]=useState(false),[error,setError]=useState(''),[submitted,setSubmitted]=useState('')
 const retry=useRef<{instruction:string;key:string}|null>(null),inFlight=useRef(false)
 // The server checks the durable retry receipt before charging quota. If the
 // response was lost after the last allowance was consumed, allow replay of
 // that exact message only, never a new submission at zero remaining.
 const replay=Boolean(retry.current&&retry.current.instruction===instruction)
 const canSubmit=enabled&&(remaining>0||replay)
 const submit=async()=>{
  if(!canSubmit||!instruction.trim()||inFlight.current)return
  inFlight.current=true;setBusy(true);setError('')
  try{
   const attempt=retry.current?.instruction===instruction?retry.current:{instruction,key:crypto.randomUUID()}
   retry.current=attempt
   // Intentionally do not use the owner transport; exercise exactly the external credential.
   const res=await fetch(endpoint+'/'+encodeURIComponent(appId)+'/runs',{method:'POST',redirect:'error',cache:'no-store',
    headers:{'Content-Type':'application/json','x-dominion-extension-token':token},
    body:JSON.stringify({instruction,idempotencyKey:attempt.key})})
   const row=await res.json()
   if(!res.ok||typeof row.id!=='string')throw new Error(row.error||('HTTP '+res.status))
   setSubmitted(row.id);retry.current=null;onRun(row.id);refresh(endpoint+'/'+encodeURIComponent(appId)+'/history')
  }catch(e){setError((e as Error).message)}finally{inFlight.current=false;setBusy(false)}
 }
 return <div className="mt-3 grid gap-2 border-t border-divider pt-3">
  <strong className="text-xs">{tx('sdkext.test.external.connection.a40493')}</strong>
  <p className="text-xs text-muted">{tx('sdkext.uses.one.request.from.this.key.67367d')}</p>
  <TextArea aria-label={tx('sdkext.test.message.8de39b')} value={instruction} disabled={busy||!enabled} onChange={e=>{setInstruction(e.target.value);setSubmitted('')}}/>
  <Button disabled={!canSubmit||busy||!instruction.trim()||Boolean(submitted)} onClick={()=>void submit()}>{busy?(tx('sdkext.submitting.25bdf9')):replay?(tx('sdkext.retry.same.request.613dd0')):(tx('sdkext.send.test.request.e4cc11'))}</Button>
  {enabled&&remaining===0&&!submitted&&<p className="text-xs text-muted">{replay?(tx('sdkext.no.allowance.remains.retrying.the.same.413871')):(tx('sdkext.request.allowance.exhausted.c4407a'))}</p>}
  <Notice message={error}/>
  {submitted&&<p role="status" className="text-xs">{tx('sdkext.request.accepted.see.run.history.for.e93380')}</p>}
 </div>
}

type ReleaseAsset={name:string;version:string;source:string;sha256:string;bytes:number}
type PackageState={installed:boolean;filePresent:boolean;version?:string;sha256?:string;running:boolean;exitCode?:number|null;platform:string;arch:string}
function ManagedPackage({app}:{app:App}){
 useLocale();const root=endpoint+'/'+encodeURIComponent(app.id),path=root+'/package'
 const [opened,setOpened]=useState(false),[source,setSource]=useState(''),[version,setVersion]=useState(app.manifest.version),[sha,setSha]=useState('')
 const [token,setToken]=useState(''),[trust,setTrust]=useState(false),[busy,setBusy]=useState(false),[error,setError]=useState('')
 const [repo,setRepo]=useState(''),[catalog,setCatalog]=useState<ReleaseAsset[]>([]),[lookup,setLookup]=useState(false),[catalogNote,setCatalogNote]=useState('')
 const findRelease=async()=>{
  if(lookup||!repo.trim())return
  setLookup(true);setCatalog([]);setCatalogNote('');setError('')
  try{const result=await get<{tag:string;assets:ReleaseAsset[]}>('/api/extensions/releases?repo='+encodeURIComponent(repo.trim()));setCatalog(result.assets);setCatalogNote(result.assets.length?(tx('sdkext.select.the.file.matching.your.platform.eb69c5')):(tx('sdkext.no.standalone.asset.with.a.sha.64f776')))}
  catch(e){setError((e as Error).message)}finally{setLookup(false)}
 }
 const inFlight=useRef(false)
 const pkg=useRemote<PackageState|null>(opened?path:null,null)
 const grant=useRemote<Grant|null>(opened?root+'/grant':null,null)
 useEffect(()=>{if(!opened||!pkg.value?.running)return;const timer=window.setInterval(()=>void pkg.reload(),2000);return()=>window.clearInterval(timer)},[opened,pkg.value?.running,pkg.reload])
 const act=async(fn:()=>Promise<unknown>)=>{
  if(inFlight.current)return
  inFlight.current=true;setBusy(true);setError('')
  try{await fn();await pkg.reload();refresh(endpoint)}
  catch(e){setError((e as Error).message)}finally{inFlight.current=false;setBusy(false);setToken('')}
 }
 const installed=Boolean(pkg.value?.installed),running=Boolean(pkg.value?.running),ready=opened&&!pkg.loading&&!pkg.error&&Boolean(pkg.value)
 return <div className="w-full border-t border-divider pt-2">
  <Button variant="ghost" disabled={busy} onClick={()=>{setOpened(!opened);setToken('');setTrust(false)}}>{opened?(tx('sdkext.close.installation.135ee8')):(tx('sdkext.installation.and.process.f09160'))}</Button>
  {opened&&<div className="mt-2 grid gap-3">
   <Notice message={error||pkg.error||grant.error}/>
   {pkg.loading?<p role="status" className="text-xs text-muted">{tx('sdkext.checking.installation.869337')}</p>:pkg.value&&<div className="flex flex-wrap items-center gap-2"><StateTag online={installed&&pkg.value.filePresent}>{installed?(tx('stdmarket.installed.e5ae73')):(tx('sdkext.not.installed.1aab9f'))}</StateTag><StateTag online={running}>{running?(tx('sdkext.running.73989d')):(tx('sdkext.stopped.51e911'))}</StateTag><span className="text-xs text-muted">{pkg.value.platform}/{pkg.value.arch} {pkg.value.version||''} {pkg.value.exitCode!=null?' · exit '+pkg.value.exitCode:''}</span></div>}
   {installed&&!pkg.value?.filePresent&&<Notice message={tx('sdkext.executable.missing.reinstall.the.package.4a71e2')}/>}
   {installed&&<p className="break-all text-xs text-muted">SHA-256: {pkg.value?.sha256}</p>}
   <p className="text-xs text-muted">{tx('sdkext.install.a.trusted.standalone.executable.up.fc000e')}</p>
   <label className="flex items-start gap-2 text-xs"><input type="checkbox" checked={trust} onChange={e=>setTrust(e.target.checked)} disabled={busy}/>{tx('sdkext.i.trust.this.executable.and.its.d3d790')}</label>
   {!app.enabled&&<div className="grid gap-2">
    <FormField label={tx('sdkext.github.repository.c66519')} hint="owner/repository"><TextInput aria-label={tx('sdkext.github.repository.c66519')} value={repo} disabled={lookup||busy} onChange={e=>{setRepo(e.target.value);setCatalog([]);setCatalogNote('')}}/></FormField>
    <Button disabled={lookup||busy||!repo.trim()} onClick={()=>void findRelease()}>{lookup?(tx('sdkext.checking.release.6bb5af')):(tx('sdkext.find.latest.release.01dc32'))}</Button>
    {catalogNote&&<p role="status" className="text-xs text-muted">{catalogNote}</p>}
    {catalog.length>0&&<div className="grid gap-1 max-h-48 overflow-y-auto">{catalog.map(asset=><Button key={asset.source} variant="ghost" disabled={busy} className="justify-start whitespace-normal break-all text-left" onClick={()=>{setSource(asset.source);setVersion(asset.version);setSha(asset.sha256);setTrust(false)}}>{asset.name} · v{asset.version} · {(asset.bytes/1024/1024).toFixed(1)} MiB{pkg.value?.sha256===asset.sha256?(tx('sdkext.installed.d73d01')):''}</Button>)}</div>}
    <FormField label={tx('sdkext.executable.source.690760')} hint={tx('sdkext.absolute.local.path.or.pinned.github.f9343a')}><TextInput aria-label={tx('sdkext.executable.source.690760')} value={source} onChange={e=>setSource(e.target.value)} disabled={busy}/></FormField>
    <FormField label={tx('sdkext.package.version.dafbcd')}><TextInput aria-label={tx('sdkext.package.version.dafbcd')} value={version} onChange={e=>setVersion(e.target.value)} disabled={busy}/></FormField>
    <FormField label="SHA-256"><TextInput aria-label="SHA-256" value={sha} onChange={e=>setSha(e.target.value)} disabled={busy}/></FormField>
    <div className="flex flex-wrap gap-2"><Action disabled={!ready||busy||!trust||!source.trim()||!version.trim()||!/^[a-f0-9]{64}$/i.test(sha)} onClick={()=>void act(()=>post(path,{source:source.trim(),version:version.trim(),sha256:sha,trustExecutable:true}))}>{installed?(tx('sdkext.update.package.84a18a')):(tx('sdkext.install.package.cb1fe3'))}</Action>
    {installed&&<Button disabled={busy||!ready} variant="ghost" onClick={()=>{if(confirm(tx('sdkext.uninstall.the.executable.app.registration.and.91e17d')))void act(()=>del(path))}}>{tx('sdkext.uninstall.a735da')}</Button>}</div>
   </div>}
   {app.enabled&&!running&&<p className="text-xs text-muted">{tx('sdkext.disable.the.app.before.installing.or.959ecb')}</p>}
   {installed&&app.enabled&&!running&&<div className="grid gap-2"><FormField label={tx('sdkext.app.credential.3086dd')}><TextInput aria-label={tx('sdkext.app.credential.3086dd')} type="password" autoComplete="off" value={token} onChange={e=>setToken(e.target.value)} disabled={busy}/></FormField>
    {!grant.loading&&!grant.value&&<p className="text-xs text-muted">{tx('sdkext.issue.an.app.credential.below.first.718e3e')}</p>}
    <Action disabled={!ready||busy||!trust||!grant.value||token.length!==64||!pkg.value?.filePresent} onClick={()=>void act(()=>post(root+'/process/start',{token,trustExecutable:true}))}>{tx('sdkext.start.app.b51ded')}</Action></div>}
   {running&&<Button disabled={busy} onClick={()=>void act(()=>post(root+'/process/stop',{}))}>{tx('sdkext.stop.app.4ce577')}</Button>}
   <Button variant="ghost" disabled={busy||pkg.loading} onClick={()=>void pkg.reload()}>{tx('sdkext.refresh.process.status.7a0286')}</Button>
  </div>}
 </div>
}

type SharedArtifact={id:string;name:string;sha256:string;bytes:number}
type TaskRequest={id:string;instruction:string;status:string;model:string;tokenBudget:number;runId?:string;runStatus?:string;canApprove:boolean;canPublish:boolean;publishedMessage?:string;parentRequestId?:string;parentMessage?:string;canShareArtifact?:boolean;artifacts?:SharedArtifact[]}
function TaskRequests({appId,enabled,onRun}:{appId:string;enabled:boolean;onRun:(id:string)=>void}){
 useLocale();const path=endpoint+'/'+encodeURIComponent(appId)+'/requests'
 const [open,setOpen]=useState(false),[selected,setSelected]=useState(''),[workspace,setWorkspace]=useState(''),[rounds,setRounds]=useState('12'),[message,setMessage]=useState(''),[error,setError]=useState(''),[busy,setBusy]=useState(false)
 const requests=useRemote<TaskRequest[]>(path,[])
 const pendingCount=requests.value.filter(r=>r.status==='pending'&&r.canApprove).length
 const row=requests.value.find(r=>r.id===selected)
 const [file,setFile]=useState<File|null>(null),fileInput=useRef<HTMLInputElement>(null)
 const inFlight=useRef(false)
 const act=async(suffix:string,body:unknown)=>{
  if(inFlight.current||!row)return
  inFlight.current=true;setBusy(true);setError('')
  try{await post(path+'/'+row.id+'/'+suffix,body);await requests.reload();if(suffix==='publish')setMessage('');if(suffix==='artifacts'){setFile(null);if(fileInput.current)fileInput.current.value=''}}
  catch(e){setError((e as Error).message)}finally{inFlight.current=false;setBusy(false)}
 }
 const shareFile=async()=>{
  if(!file||!row?.canShareArtifact||busy)return
  if(file.size>2*1024*1024){setError(tx('sdkext.maximum.file.size.2.mib.b2f0c4'));return}
  if(!confirm(tx('sdkext.share.this.exact.file.with.the.b9298c')))return
  if(inFlight.current)return
  inFlight.current=true;setBusy(true);setError('')
  try{
   const bytes=new Uint8Array(await file.arrayBuffer())
   let binary=''
   for(let offset=0;offset<bytes.length;offset+=8192)binary+=String.fromCharCode(...bytes.subarray(offset,offset+8192))
   await post(path+'/'+row.id+'/artifacts',{name:file.name,contentBase64:btoa(binary)})
   await requests.reload();setFile(null);if(fileInput.current)fileInput.current.value=''
  }catch(e){setError((e as Error).message)}finally{inFlight.current=false;setBusy(false)}
 }
 return <div className="w-full border-t border-divider pt-2">
  <Button variant="ghost" onClick={()=>setOpen(!open)}>{open?(tx('sdkext.close.task.requests.d8e1fb')):(tx('sdkext.task.requests.2c4a78'))}{pendingCount>0&&<span className="rounded-full bg-brand px-2 text-white">{pendingCount}</span>}</Button>
  {open&&<div className="mt-2 grid gap-2">
   <p className="text-xs text-muted">{tx('sdkext.an.external.app.cannot.start.agent.9bfc28')}</p>
   <Notice message={error||requests.error}/>
   <Button variant="ghost" disabled={requests.loading||busy} onClick={()=>void requests.reload()}>{tx('sdkext.refresh.requests.0a3ed7')}</Button>
   {requests.loading&&<p role="status" className="text-xs text-muted">{tx('sdkext.loading.requests.1f8b5b')}</p>}
   {!requests.loading&&!requests.value.length&&<p className="text-xs text-muted">{tx('sdkext.no.task.requests.d2f5e2')}</p>}
   <div className="grid max-h-64 gap-1 overflow-auto">{requests.value.map(r=><button type="button" key={r.id} disabled={busy} aria-pressed={selected===r.id} className="rounded-lg border border-divider p-2 text-left" onClick={()=>{setSelected(r.id);setMessage('');setFile(null);if(fileInput.current)fileInput.current.value='';setError('')}}><StateTag online={r.status==='approved'}>{r.status==='pending'?tx('sdkext.awaiting.approval.d0a0d8'):r.status==='approved'?tx('sdkext.approved.41b81e'):r.status==='rejected'?tx('sdkext.rejected.27eeb7'):r.status}</StateTag><span className="ml-2 text-xs text-muted">{r.model} · {r.tokenBudget} tokens</span><p className="truncate text-sm">{r.instruction}</p></button>)}</div>
   {row&&<Panel className="grid gap-2 p-3">
    {row.parentRequestId&&<div className="grid gap-1 rounded-lg border border-divider p-2"><span className="text-xs text-muted">{tx('sdkext.follow.up.to.a.prior.completed.c564f2')}</span><p className="whitespace-pre-wrap break-words text-xs">{row.parentMessage}</p></div>}
    <strong>{tx('sdkext.requested.instruction.107582')}</strong><pre className="max-h-64 overflow-auto whitespace-pre-wrap break-words text-sm">{row.instruction}</pre>
    {row.status==='pending'&&<><FormField label={tx('sdkext.owner.workspace.a85940')} hint={tx('sdkext.absolute.path.3b4e9d')}><TextInput aria-label={tx('sdkext.owner.workspace.a85940')} value={workspace} onChange={e=>setWorkspace(e.target.value)} disabled={busy}/></FormField>
    <FormField label={tx('sdkext.work.depth.5b6bcd')}><PresetChoice ariaLabel={tx('sdkext.work.depth.5b6bcd')} value={rounds} onChange={setRounds} disabled={busy} options={[{value:'4',label:tx('sdkext.short.0fe7d8')},{value:'12',label:tx('plugconf.normal.a3a2fe')},{value:'24',label:tx('sdkext.deep.be7a6a')}]}/></FormField>
    {!row.canApprove&&<p className="text-xs text-muted">{tx('sdkext.permission.changed.or.app.disabled.reject.acb48a')}</p>}
    <div className="flex gap-2"><Action disabled={busy||!enabled||!row.canApprove||!workspace.trim()||!Number.isInteger(Number(rounds))||Number(rounds)<1||Number(rounds)>24} onClick={()=>{if(confirm(tx('sdkext.run.the.displayed.instruction.using.native.a3f827')))void act('review',{approve:true,workspaceDir:workspace.trim(),maxRounds:Number(rounds)})}}>{tx('sdkext.approve.and.run.ca5ba8')}</Action><Button disabled={busy} onClick={()=>void act('review',{approve:false})}>{tx('sdkext.reject.2b03b5')}</Button></div></>}
    {row.runId&&<div className="flex items-center gap-2"><StateTag>{statusLabel(row.runStatus||'queued')}</StateTag><Button onClick={()=>onRun(row.runId!)}>{tx('sdkext.inspect.native.run.d31218')}</Button></div>}
    {row.publishedMessage!=null?<><strong>{tx('sdkext.published.message.c4b5b6')}</strong><p className="whitespace-pre-wrap break-words text-sm">{row.publishedMessage}</p></>:row.canPublish&&<><FormField label={tx('sdkext.message.to.share.d0d14b')}><TextArea aria-label={tx('sdkext.message.to.share.d0d14b')} value={message} onChange={e=>setMessage(e.target.value)} disabled={busy}/></FormField><Action disabled={busy||!message.trim()} onClick={()=>{if(confirm(tx('sdkext.publish.this.exact.message.to.the.57aa15')))void act('publish',{message})}}>{tx('sdkext.share.message.c1c0e6')}</Action></>}
    {(row.canShareArtifact||Boolean(row.artifacts?.length))&&<div className="grid gap-2 border-t border-divider pt-2">
     <strong>{tx('sdkext.shared.files.cfe54b')}</strong>
     {(row.artifacts||[]).map(a=><div key={a.id} className="rounded-lg border border-divider p-2"><p className="break-all text-sm">{a.name} · {a.bytes} B</p><p className="break-all text-xs text-muted">SHA-256: {a.sha256}</p></div>)}
     {row.canShareArtifact&&<><p className="text-xs text-muted">{tx('sdkext.select.a.file.you.intend.to.25141e')}</p><input ref={fileInput} type="file" aria-label={tx('sdkext.file.to.share.045522')} disabled={busy} onChange={e=>setFile(e.target.files?.[0]||null)}/><Action disabled={busy||!file||file.size>2*1024*1024} onClick={()=>void shareFile()}>{tx('sdkext.share.file.e1822d')}</Action></>}
    </div>}
   </Panel>}
  </div>}
 </div>
}
