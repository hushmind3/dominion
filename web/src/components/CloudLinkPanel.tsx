import {useCallback,useEffect,useRef,useState} from 'react'
import {get,post} from '../api'
import {tx} from '../i18n/uiExtra'

type LocalModel={id:string;name:string;context?:number|null}
type Device={device_id:string;name:string;platform:string;online:boolean;models:LocalModel[];last_seen:number}
type LinkStatus={
 linked:boolean
 device_id:string
 device_name:string
 share_models:boolean
 sync_enabled:boolean
 last_version:number
 last_sync_at:number
 last_error:string
 last_sync_error:string
 local_models:LocalModel[]
 devices:Device[]
 cloud:string
 deletions_synced:boolean
}

const when=(seconds:number)=>{
 if(!seconds)return tx('cloudlink.not.yet.15accf')
 const diff=Math.max(0,Math.floor(Date.now()/1000)-seconds)
 if(diff<60)return tx('cloudlink.v0.s.ago.fbd82d', {v0: diff})
 if(diff<3600)return tx('cloudlink.v0.m.ago.e4340a', {v0: Math.floor(diff/60)})
 return new Date(seconds*1000).toLocaleString('ko-KR')
}

/**
 * Same-account device link: this PC shares its loopback models with the owner's
 * other signed-in devices and keeps conversations/settings in step.
 * The Cloud session is handed to the local engine once per token; the token
 * itself never reaches the cloud from here.
 */
export function CloudLinkPanel({token}:{token:string}){
 const [status,setStatus]=useState<LinkStatus|null>(null)
 const [message,setMessage]=useState('')
 const [busy,setBusy]=useState(false)
 const handoff=useRef('')
 const load=useCallback(async()=>{
  try{setStatus(await get<LinkStatus>('/api/cloud-link/status'))}
  catch(error){setMessage((error as Error).message)}
 },[])
 useEffect(()=>{
  let active=true
  if(!token){
   if(handoff.current){void fetch('/api/cloud-link/session',{method:'DELETE'}).catch(()=>{});handoff.current=''}
   return
  }
  if(handoff.current!==token){
   handoff.current=token
   void post('/api/cloud-link/session',{token})
    .catch(error=>{if(active)setMessage(tx('cloudlink.could.not.pass.the.cloud.session.1f6a6b', {v0: (error as Error).message}))})
    .finally(()=>{if(active)void load()})
  }else{void load()}
  const timer=window.setInterval(()=>{if(active)void load()},10000)
  return()=>{active=false;window.clearInterval(timer)}
 },[token,load])
 async function toggle(kind:'share'|'sync',enabled:boolean){
  if(!status||busy)return
  setBusy(true);setMessage('')
  try{
   await post('/api/cloud-link/share',{enabled:kind==='share'?enabled:status.share_models,sync:kind==='sync'?enabled:status.sync_enabled})
   await load()
  }catch(error){setMessage((error as Error).message)}finally{setBusy(false)}
 }
 async function syncNow(){
  if(busy)return
  setBusy(true);setMessage('')
  try{
   const result=await post<{message?:string;version?:number}>('/api/cloud-link/sync',{})
   setMessage((result.message||tx('cloudlink.synced.105e84'))+(result.version?' · v'+result.version:''))
   await load()
  }catch(error){setMessage((error as Error).message)}finally{setBusy(false)}
 }
 if(!token)return null
 return <div className="mt-3 rounded-xl border border-divider bg-white p-3 text-ui-xs">
  <div className="flex flex-wrap items-center justify-between gap-2">
   <strong className="text-ui-sm">{tx('cloudlink.my.devices.cloud.sync.036135')}</strong>
   <span role="status" className="text-muted">{status?.linked?tx('cloudlink.google.account.connected.5daa00'):tx('cloudlink.waiting.to.connect.3f04ff')}</span>
  </div>
  <p className="mt-1 text-ui-tiny leading-5 text-muted">{tx('cloudlink.use.this.pc.s.local.models.18937f')}</p>
  {status&&<>
   <div className="mt-2 space-y-2">
    <label className="flex items-start gap-2">
     <input type="checkbox" className="mt-0.5" disabled={busy} checked={status.share_models} onChange={event=>void toggle('share',event.target.checked)}/>
     <span><strong>{tx('cloudlink.share.this.pc.s.local.models.0569e6')}</strong><br/><span className="text-muted">{status.local_models.length?status.local_models.map(model=>model.name).join(', '):tx('cloudlink.no.model.running.on.127.0.10f4fd')}</span></span>
    </label>
    <label className="flex items-start gap-2">
     <input type="checkbox" className="mt-0.5" disabled={busy} checked={status.sync_enabled} onChange={event=>void toggle('sync',event.target.checked)}/>
     <span><strong>{tx('cloudlink.sync.conversations.and.settings.dc56ca')}</strong><br/><span className="text-muted">{tx('cloudlink.current.v.v0.last.v1.0751a2', {v0: status.last_version, v1: when(status.last_sync_at)})}{status.sync_enabled?'':tx('cloudlink.auto.sync.off.d00cf7')}</span></span>
    </label>
   </div>
   <div className="mt-2 flex flex-wrap items-center gap-2">
    <button type="button" disabled={busy} onClick={()=>void syncNow()} className="rounded-lg border px-3 py-2 disabled:opacity-50">{busy?tx('cloudlink.working.24cd06'):tx('cloudlink.sync.now.c20efc')}</button>
    <span className="text-muted">{tx('cloudlink.device.id.v0.v1.d75f91', {v0: status.device_id.slice(0,10), v1: status.device_name})}</span>
   </div>
   {status.devices.length>0&&<div className="mt-2 rounded-lg border border-divider-soft p-2">
    <strong>{tx('cloudlink.devices.on.this.account.v0.v1.5892ce', {v0: status.devices.filter(device=>device.online).length, v1: status.devices.length})}</strong>
    <ul className="mt-1 space-y-1">
     {status.devices.map(device=><li key={device.device_id} className="flex flex-wrap items-center gap-2">
      <span className={device.online?'text-brand-hover':'text-muted'}>●</span>
      <span className="font-semibold">{device.name||device.platform}</span>
      <span className="text-muted">{device.device_id.slice(0,8)} · {device.online?tx('cloudlink.online.70716b'):tx('cloudlink.offline.7e422c')} {tx('cloudlink.v0.models.63d9f7', {v0: device.models.length})}</span>
     </li>)}
    </ul>
   </div>}
   {status.last_error&&<p role="status" className="mt-2 text-ui-tiny text-brand-hover">{status.last_error}</p>}
   {status.last_sync_error&&<p role="status" className="mt-1 text-ui-tiny text-brand-hover">{status.last_sync_error}</p>}
   <p className="mt-2 text-ui-tiny text-muted">{tx('cloudlink.deleted.conversations.are.not.propagated.between.7101e6')}<span className="font-mono">device/…</span>{tx('cloudlink.model.connects.to.this.account.s.4e4f05')}</p>
  </>}
  {message&&<p role="status" className="mt-2 text-ui-tiny">{message}</p>}
 </div>
}
