import {useEffect,useState} from 'react'
import {Link2,Plus,Copy,RefreshCw,KeyRound} from 'lucide-react'
import {Button,SelectInput,TextInput} from '../../components/Primitives'
import {Notice,StateTag,useRemote} from '../../components/UI'
import {post} from '../../api'
import {useLocale} from '../../i18n'
import {sdkPluginPresence} from '../../utils/sdkPluginPresence'
import {tx} from '../../i18n/uiExtra'

type Plugin={id:string;name:string;agentId:string;status:'enabled'|'disabled';lastSeenAt?:string|null;registeredAt:string;maxRounds:number;tokenBudget:number;dailyLimit:number}
type Receipt={plugin:Plugin;token:string}
const endpoint='/api/sdk/plugins'
export function SdkPluginRegistry({onSelect}:{onSelect:(id:string)=>void}){
 const en=useLocale()==='en'
 const plugins=useRemote<Plugin[]>(endpoint,[])
 const agents=useRemote<{id:string;name:string}[]>('/api/agents',[])
 const [now,setNow]=useState(Date.now())
 const [show,setShow]=useState(false)
 const [id,setId]=useState('')
 const [name,setName]=useState('')
 const [agent,setAgent]=useState('')
 const [secret,setSecret]=useState<Receipt|null>(null)
 const [busy,setBusy]=useState(false)
 const [error,setError]=useState('')
 const [message,setMessage]=useState('')
 useEffect(()=>{const timer=window.setInterval(()=>setNow(Date.now()),15000);return()=>window.clearInterval(timer)},[])
 const act=async(action:()=>Promise<unknown>)=>{
  if(busy)return
  setBusy(true);setError('');setMessage('');setSecret(null)
  try{await action();await plugins.reload();setNow(Date.now())}
  catch(e){setError((e as Error).message);await plugins.reload()}
  finally{setBusy(false)}
 }
 const enroll=()=>void act(async()=>{
  const receipt=await post<Receipt>(endpoint,{pluginId:id.trim(),name:name.trim(),agentId:agent})
  setSecret(receipt);setId('');setName('');setShow(false)
 })
 const copy=async(value:string)=>{
  try{await navigator.clipboard.writeText(value);setMessage(tx('sdkreg.copied.737665'));setError('')}
  catch(e){setError((e as Error).message)}
 }
 const apiBase=window.location.origin
 const valid=/^[A-Za-z0-9_.-]{1,96}$/.test(id.trim())&&id.trim()!=='.'&&id.trim()!=='..'
 return <section className="mt-3 rounded-xl border border-divider bg-white p-3" aria-label={tx('sdkreg.registered.sdk.plugins.1c504b')}>
  <div className="flex flex-wrap items-center justify-between gap-2">
   <strong className="flex items-center gap-1.5 text-sm"><Link2 size={15}/>{tx('sdkreg.registered.external.sdk.plugins.86d942')}</strong>
   <div className="flex gap-1.5">
    <Button size="sm" onClick={()=>void plugins.reload()}><RefreshCw size={13}/>{tx('sdkreg.refresh.0aca6b')}</Button>
    <Button size="sm" variant="primary" disabled={busy} onClick={()=>{setShow(!show);setSecret(null)}}><Plus size={13}/>{tx('sdkreg.register.plugin.925b39')}</Button>
   </div>
  </div>
  <p className="mt-1 text-ui-tiny leading-5 text-muted">{tx('sdkreg.only.authenticated.programs.show.recent.6e0de3')}</p>
  {plugins.error&&<Notice message={plugins.error}/>}
  {error&&<Notice message={error}/>}
  {message&&<p role="status" className="mt-2 text-xs">{message}</p>}
  {show&&<form className="my-3 grid gap-2 rounded-lg border border-divider p-3" onSubmit={e=>{e.preventDefault();if(valid&&name.trim()&&agent&&!busy)enroll()}}>
   <label className="text-xs">{tx('sdkreg.plugin.id.96b39f')}<TextInput value={id} maxLength={96} onChange={e=>setId(e.target.value)} required placeholder="my-plugin"/></label>
   <label className="text-xs">{tx('sdkreg.display.name.f0aae3')}<TextInput value={name} maxLength={200} onChange={e=>setName(e.target.value)} required/></label>
   <label className="text-xs">{tx('sdkreg.execution.agent.b05d41')}<SelectInput value={agent} onChange={e=>setAgent(e.target.value)} required><option value="">{tx('sdkreg.select.agent.3642e3')}</option>{agents.value.map(a=><option key={a.id} value={a.id}>{a.name||a.id}</option>)}</SelectInput></label>
   {agents.error&&<Notice message={agents.error}/>}
   <p className="text-ui-tiny leading-5 text-muted">{tx('sdkreg.one.active.task.20.per.b0cf30')}</p>
   <Button type="submit" size="sm" variant="primary" disabled={busy||!valid||!name.trim()||!agent}>{tx('sdkreg.register.and.issue.key.7550b2')}</Button>
  </form>}
  {secret&&<div className="my-3 rounded-lg border border-status-warning/40 bg-status-warning-surface p-3">
   <strong className="text-xs">{tx('sdkreg.connection.key.shown.once.0602bf')}</strong>
   <p className="mt-1 break-all text-xs">ID: {secret.plugin.id}</p>
   <code className="my-2 block break-all text-xs">{secret.token}</code>
   <div className="flex flex-wrap gap-2">
    <Button size="sm" onClick={()=>void copy(secret.token)}><Copy size={13}/>{tx('sdkreg.copy.key.3555b7')}</Button>
    <Button size="sm" onClick={()=>void copy(JSON.stringify({baseUrl:apiBase,pluginId:secret.plugin.id,pluginToken:secret.token},null,2))}><Copy size={13}/>{tx('sdkreg.copy.sdk.config.00bce3')}</Button>
    <Button size="sm" onClick={()=>setSecret(null)}>{tx('sdkreg.close.3ea43d')}</Button>
   </div>
  </div>}
  {!plugins.loading&&!plugins.error&&!plugins.value.length&&<p className="mt-2 rounded-lg border border-dashed border-divider p-3 text-center text-xs text-muted">{tx('sdkreg.no.plugins.registered.register.one.7ef4a5')}</p>}
  <div className="mt-2 grid gap-2">
   {plugins.value.map(p=>{
    const presence=plugins.error?'unknown':sdkPluginPresence(p,now)
    const label=presence==='recent'?tx('sdkreg.recently.authenticated.371b98'):presence==='disabled'?tx('sdkreg.disabled.4b408b'):presence==='never'?tx('sdkreg.not.yet.connected.12e8fc'):presence==='unknown'?tx('sdkreg.unknown.e688e6'):tx('sdkreg.no.recent.activity.4d7fbd')
    return <div key={p.id} className="rounded-lg border border-divider p-3">
     <div className="flex flex-wrap items-center justify-between gap-2"><strong className="break-all text-xs">{p.name}</strong><StateTag online={presence==='recent'}>{label}</StateTag></div>
     <p className="mt-1 break-all text-ui-tiny text-muted">{p.id} · {agents.value.find(a=>a.id===p.agentId)?.name||p.agentId}</p>
     <p className="mt-1 text-ui-tiny text-muted">{tx('sdkreg.last.authenticated.d76ee0')}: {p.lastSeenAt?new Date(p.lastSeenAt).toLocaleString(en?'en-US':'ko-KR'):'—'}</p>
     <div className="mt-2 flex flex-wrap gap-1.5">
      <Button size="sm" onClick={()=>onSelect(p.id)}>{tx('sdkreg.view.runs.fa658d')}</Button>
      <Button size="sm" disabled={busy} onClick={()=>void copy(apiBase+endpoint+'/'+encodeURIComponent(p.id)+'/heartbeat')}><Copy size={13}/>{tx('sdkreg.copy.heartbeat.url.05b0f0')}</Button>
      <Button size="sm" disabled={busy} onClick={()=>{if(window.confirm(tx('sdkreg.revoke.the.old.key.and.4e488c')))void act(async()=>setSecret(await post<Receipt>(endpoint+'/'+encodeURIComponent(p.id)+'/rotate',{})))}}><KeyRound size={13}/>{tx('sdkreg.rotate.key.7f8cfd')}</Button>
      <Button size="sm" variant={p.status==='enabled'?'danger':'secondary'} disabled={busy} onClick={()=>{const enabled=p.status!=='enabled';if(enabled||window.confirm(tx('sdkreg.block.new.requests.and.authentication.51eee0')))void act(()=>post(endpoint+'/'+encodeURIComponent(p.id)+'/state',{enabled}))}}>{p.status==='enabled'?tx('sdkreg.disable.1cf771'):tx('sdkreg.enable.88dd6e')}</Button>
     </div>
    </div>
   })}
  </div>
  <details className="mt-3 text-xs"><summary className="cursor-pointer font-semibold">{tx('sdkreg.external.client.code.bfb519')}</summary>
   <p className="mt-2 text-ui-tiny leading-5">{tx('sdkreg.store.the.key.securely.call.84cb16')}</p>
   <pre className="mt-2 overflow-x-auto whitespace-pre-wrap rounded-lg bg-surface-warm p-2 text-ui-tiny">{'const client = new DominionPluginClient({\n  baseUrl: "'+apiBase+'", pluginId: "my-plugin",\n  pluginToken: process.env.DOMINION_PLUGIN_TOKEN!\n});\nawait client.heartbeat();\nawait client.startRun({instruction: "Check project",\n  idempotencyKey: "task-1"});'}</pre>
  </details>
 </section>
}
