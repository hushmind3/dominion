import {useCallback,useEffect,useRef,useState} from 'react'
import {get,post} from '../api'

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
 if(!seconds)return '아직 없음'
 const diff=Math.max(0,Math.floor(Date.now()/1000)-seconds)
 if(diff<60)return diff+'초 전'
 if(diff<3600)return Math.floor(diff/60)+'분 전'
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
    .catch(error=>{if(active)setMessage('Cloud 세션을 로컬 엔진에 전달하지 못했습니다: '+(error as Error).message)})
    .finally(()=>{if(active)void load()})
  }else{void load()}
  const timer=window.setInterval(()=>{if(active)void load()},10000)
  return()=>{active=false;window.clearInterval(timer)}
 },[token,load])
 async function toggle(kind:'share'|'sync',enabled:boolean){
  if(!status||busy)return
  setBusy(true);setMessage('')
  try{
   await post('/api/cloud-link/share',{sync_only:kind==='sync',enabled:kind==='share'?enabled:status.share_models,sync:kind==='sync'?enabled:status.sync_enabled})
   await load()
  }catch(error){setMessage((error as Error).message)}finally{setBusy(false)}
 }
 async function syncNow(){
  if(busy)return
  setBusy(true);setMessage('')
  try{
   const result=await post<{message?:string;version?:number}>('/api/cloud-link/sync',{})
   setMessage((result.message||'동기화했습니다.')+(result.version?' · v'+result.version:''))
   await load()
  }catch(error){setMessage((error as Error).message)}finally{setBusy(false)}
 }
 if(!token)return null
 return <div className="mt-3 rounded-xl border border-divider bg-white p-3 text-ui-xs">
  <div className="flex flex-wrap items-center justify-between gap-2">
   <strong className="text-ui-sm">내 기기 연결 · 클라우드 동기화</strong>
   <span role="status" className="text-muted">{status?.linked?'Google 계정 연결됨':'연결 대기'}</span>
  </div>
  <p className="mt-1 text-ui-tiny leading-5 text-muted">같은 Google 계정으로 로그인한 PC·맥·폰에서 이 PC의 로컬 모델을 함께 쓰고, 대화·에이전트 설정·메모리를 이어서 사용합니다. API 키와 로컬 시크릿은 올라가지 않습니다.</p>
  {status&&<>
   <div className="mt-2 space-y-2">
    <label className="flex items-start gap-2">
     <input type="checkbox" className="mt-0.5" disabled={busy} checked={status.share_models} onChange={event=>void toggle('share',event.target.checked)}/>
     <span><strong>이 PC의 로컬 모델 공유</strong> · 다음 요청 1건만 허용 · 2분 안에 요청이 없으면 자동 해제<br/><span className="text-muted">{status.local_models.length?status.local_models.map(model=>model.name).join(', '):'127.0.0.1에서 실행 중인 모델을 찾지 못했습니다.'}</span></span>
    </label>
    <label className="flex items-start gap-2">
     <input type="checkbox" className="mt-0.5" disabled={busy} checked={status.sync_enabled} onChange={event=>void toggle('sync',event.target.checked)}/>
     <span><strong>대화·설정 동기화</strong><br/><span className="text-muted">현재 v{status.last_version} · 마지막 {when(status.last_sync_at)}{status.sync_enabled?'':' · 자동 동기화 꺼짐'}</span></span>
    </label>
   </div>
   <div className="mt-2 flex flex-wrap items-center gap-2">
    <button type="button" disabled={busy} onClick={()=>void syncNow()} className="rounded-lg border px-3 py-2 disabled:opacity-50">{busy?'처리 중…':'지금 동기화'}</button>
    <span className="text-muted">기기 ID {status.device_id.slice(0,10)} · {status.device_name}</span>
   </div>
   {status.devices.length>0&&<div className="mt-2 rounded-lg border border-divider-soft p-2">
    <strong>이 계정의 기기 · {status.devices.filter(device=>device.online).length}/{status.devices.length} 온라인</strong>
    <ul className="mt-1 space-y-1">
     {status.devices.map(device=><li key={device.device_id} className="flex flex-wrap items-center gap-2">
      <span className={device.online?'text-brand-hover':'text-muted'}>●</span>
      <span className="font-semibold">{device.name||device.platform}</span>
      <span className="text-muted">{device.device_id.slice(0,8)} · {device.online?'온라인':'오프라인'} · 모델 {device.models.length}개</span>
     </li>)}
    </ul>
   </div>}
   {status.last_error&&<p role="status" className="mt-2 text-ui-tiny text-brand-hover">{status.last_error}</p>}
   {status.last_sync_error&&<p role="status" className="mt-1 text-ui-tiny text-brand-hover">{status.last_sync_error}</p>}
   <p className="mt-2 text-ui-tiny text-muted">삭제한 대화는 기기 간에 전파되지 않습니다. 모델을 선택할 때 <span className="font-mono">device/…</span> 모델이 이 계정의 온라인 PC로 연결됩니다.</p>
  </>}
  {message&&<p role="status" className="mt-2 text-ui-tiny">{message}</p>}
 </div>
}
