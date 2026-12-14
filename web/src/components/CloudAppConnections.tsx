import {useEffect,useState} from 'react'
import {Button,TextInput} from './Primitives'
import {tx} from '../i18n/uiExtra'
type Link={id:string;app_name:string;status?:string;expires_at:number}
export function CloudAppConnections({cloudUrl,token}:{cloudUrl:string;token:string}){
 const [code,setCode]=useState(''),[preview,setPreview]=useState<Link|null>(null),[items,setItems]=useState<Link[]>([])
 const [busy,setBusy]=useState(false),[message,setMessage]=useState(''),[supported,setSupported]=useState<boolean|null>(null)
 const call=async<T,>(path:string,body?:unknown):Promise<T>=>{
  const r=await fetch(cloudUrl+'/v1/apps'+path,{redirect:'error',headers:{Authorization:'Bearer '+token,...(body===undefined?{}:{'content-type':'application/json'})},...(body===undefined?{}:{method:'POST',body:JSON.stringify(body)})})
  if(r.status===404&&path===''){setSupported(false);throw Error(tx('cloudapps.app.connections.are.not.deployed.on.c034c9'))}
  const data=await r.json();if(!r.ok)throw Error(data.error||'Cloud HTTP '+r.status)
  setSupported(true);return data as T
 }
 const reload=async()=>{const data=await call<{items:Link[]}>('');setItems(data.items||[])}
 useEffect(()=>{void reload().catch(e=>setMessage(e.message))},[cloudUrl,token])
 const run=async(action:()=>Promise<void>)=>{if(busy)return;setBusy(true);setMessage('');try{await action()}catch(e){setMessage((e as Error).message)}finally{setBusy(false)}}
 return <section className="mt-3 grid gap-2 rounded-xl border border-divider bg-white p-3 text-xs" aria-label={tx('cloudapps.cloud.external.app.connections.b7c24e')}>
  <strong>{tx('cloudapps.external.app.connections.dominion.assist.4b5eb8')}</strong>
  <p className="text-muted">{tx('cloudapps.enter.the.one.time.connection.code.aa5521')}</p>
  <form className="flex flex-wrap items-center gap-2" onSubmit={e=>{e.preventDefault();void run(async()=>setPreview(await call<Link>('/inspect',{id:code.trim()})))}}>
   <TextInput aria-label={tx('cloudapps.external.app.connection.code.890497')} className="min-w-0 flex-1" value={code} maxLength={43} onChange={e=>{setCode(e.target.value);setPreview(null)}} placeholder={tx('cloudapps.connection.code.c4888c')}/>
   <Button type="submit" size="sm" disabled={busy||supported===false||!/^[A-Za-z0-9_-]{43}$/.test(code.trim())}>{tx('cloudapps.verify.connection.f0b6cf')}</Button>
  </form>
  {preview&&<div className="rounded-lg border p-2"><p>{tx('cloudapps.app.requesting.connection.a78024')}<strong>{preview.app_name}</strong></p><p>{tx('cloudapps.only.approve.apps.you.launched.yourself.0cff39')}</p><div className="mt-2 flex gap-2"><Button size="sm" variant="primary" disabled={busy} onClick={()=>void run(async()=>{await call('/approve',{id:preview.id});setPreview(null);setCode('');await reload();setMessage(tx('cloudapps.app.connection.approved.3dff1c'))})}>{tx('cloudapps.approve.connection.4d9611')}</Button><Button size="sm" disabled={busy} onClick={()=>setPreview(null)}>{tx('cloudapps.cancel.19b2d1')}</Button></div></div>}
  <div className="flex justify-between"><strong>{tx('cloudapps.connected.apps.53728f')}</strong><Button size="sm" disabled={busy} onClick={()=>void run(reload)}>{tx('cloudapps.refresh.deb94a')}</Button></div>
  {items.map(app=><div key={app.id} className="flex flex-wrap items-center justify-between gap-2 border-t pt-2"><div><strong className="break-all">{app.app_name}</strong><p>{app.status==='revoked'?tx('cloudapps.disconnected.eb5883'):app.expires_at<=Date.now()/1000?tx('cloudapps.expired.36009e'):tx('cloudapps.connected.ca3372')} · {new Date(app.expires_at*1000).toLocaleString('ko-KR')}</p></div>{app.status==='approved'&&<Button size="sm" variant="danger" disabled={busy} onClick={()=>{if(window.confirm(tx('cloudapps.disconnect.this.app.from.cloud.b971ac')))void run(async()=>{await call('/revoke',{id:app.id});await reload()})}}>{tx('cloudapps.disconnect.eb5883')}</Button>}</div>)}
  {supported===true&&!items.length&&<p>{tx('cloudapps.no.connected.apps.8b4245')}</p>}{message&&<p role="status" className="break-words">{message}</p>}
 </section>
}
