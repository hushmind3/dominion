import {useEffect,useRef,useState} from 'react'
import {Check,Laptop,Link2,MonitorSmartphone,RefreshCw,ShieldCheck,Unlink,X} from 'lucide-react'
import {Button} from '../components/Primitives'
import {Empty,Headline,Notice,Panel,Subheading} from '../components/UI'
import {useLocale} from '../i18n'
import {admin} from '../utils/admin'

type Nearby={device_id:string;name:string}
type Pending={request_id:string;device_id:string;device_name:string;requested_at:number}
type Outgoing={request_id:string;name:string;requested_at:number;expires_at:number}
type LinkedPeer={device_id:string;name:string;paired_at:number;last_sync_at:number|null;last_error:string;online:boolean}
type LastLink={name:string;result:string;at:number}
type PeerStatus={
 self:{device_id:string;name:string}
 nearby:Nearby[]
 pending:Pending[]
 outgoing:Outgoing[]
 peers:LinkedPeer[]
 last_link:LastLink|null
}

function stamp(seconds?:number|null){
 if(typeof seconds!=='number'||!Number.isFinite(seconds)||seconds<=0)return '—'
 return new Date(seconds*1000).toLocaleString()
}

function errorText(en:boolean,code:string){
 switch(code){
  case 'offline':return en?'Could not reach the other PC. Check that DOMINION is running on it and both PCs are on the same Wi-Fi.':'상대 PC에 연결하지 못했습니다. 상대 PC에서 DOMINION이 실행 중이고 두 PC가 같은 Wi-Fi인지 확인하세요.'
  case 'unauthorized':return en?'This link is no longer authorized. Unlink it and link again.':'연결 인증이 만료되었습니다. 연결을 해제한 뒤 다시 연결하세요.'
  case 'not_found':return en?'That PC is no longer nearby. Searching again now.':'그 PC가 더 이상 보이지 않습니다. 다시 찾는 중입니다.'
  case 'already_linked':return en?'This PC is already linked.':'이미 연결된 PC입니다.'
  case 'already_pending':return en?'An approval request is already waiting on that PC.':'이미 그 PC에서 승인을 기다리고 있습니다.'
  case 'pairing_disabled':return en?'New device linking is turned off on this PC.':'이 PC에서 새 기기 연결이 꺼져 있습니다.'
  case 'rate_limited':return en?'Too many attempts. Try again shortly.':'시도가 너무 많습니다. 잠시 후 다시 시도하세요.'
  case 'no_local_address':return en?'No local Wi-Fi address was found on this PC. Connect this PC to Wi-Fi and try again.':'이 PC의 Wi-Fi 주소를 찾지 못했습니다. Wi-Fi에 연결한 뒤 다시 시도하세요.'
  default:return en?'Could not complete the request.':'작업을 완료하지 못했습니다.'
 }
}

export function PeersPage(){
 const en=useLocale()==='en'
 const [status,setStatus]=useState<PeerStatus|null>(null)
 const [loaded,setLoaded]=useState(false)
 const [busy,setBusy]=useState('')
 const [error,setError]=useState('')
 const [message,setMessage]=useState('')
 const refreshBusy=useRef(false)

 async function refresh(){
  if(refreshBusy.current)return
  refreshBusy.current=true
  try{
   const result=await admin<PeerStatus>('/api/peer/status')
   setStatus(result)
   setError('')
  }catch{
   setError(en?'The PC link service is not reachable. Keep the desktop engine running.':'PC 연결 관리 서비스에 연결하지 못했습니다. 데스크톱 엔진이 실행 중인지 확인하세요.')
  }finally{
   refreshBusy.current=false
   setLoaded(true)
  }
 }

 useEffect(()=>{
  void refresh()
  const timer=window.setInterval(()=>{void refresh()},2500)
  return()=>window.clearInterval(timer)
 },[en])

 async function link(deviceId:string){
  if(busy)return
  setBusy('link:'+deviceId);setError('');setMessage('')
  try{
   const result=await admin<{status:string;name:string}>('/api/peer/link',{device_id:deviceId},15000)
   setMessage(en?`Asked ${result.name} to link. Approve it on that PC's PC link screen.`:`${result.name}에 연결을 요청했습니다. 상대 PC의 'PC 연결' 화면에서 승인하세요.`)
   await refresh()
  }catch(e){
   setError(errorText(en,(e as Error).message))
  }finally{setBusy('')}
 }

 async function decide(requestId:string,decision:'approve'|'deny'){
  if(busy)return
  setBusy(requestId+decision);setError('');setMessage('')
  try{
   await admin('/api/peer/approve',{request_id:requestId,decision})
   setMessage(decision==='approve'
    ? (en?'Approved. Syncing conversations, memory and settings now.':'승인했습니다. 대화·메모리·설정을 지금 동기화합니다.')
    : (en?'The link request was denied.':'연결 요청을 거부했습니다.'))
   await refresh()
  }catch(e){
   setError(errorText(en,(e as Error).message))
  }finally{setBusy('')}
 }

 async function cancel(requestId:string){
  if(busy)return
  setBusy('cancel:'+requestId);setError('');setMessage('')
  try{
   await admin('/api/peer/cancel',{request_id:requestId})
   setMessage(en?'The link request was cancelled.':'연결 요청을 취소했습니다.')
   await refresh()
  }catch(e){
   setError(errorText(en,(e as Error).message))
  }finally{setBusy('')}
 }

 async function sync(deviceId:string){
  if(busy)return
  setBusy('sync:'+deviceId);setError('');setMessage('')
  try{
   await admin('/api/peer/sync',{device_id:deviceId},30000)
   setMessage(en?'Sync complete.':'동기화했습니다.')
   await refresh()
  }catch(e){
   setError(errorText(en,(e as Error).message))
   await refresh()
  }finally{setBusy('')}
 }

 async function unlink(deviceId:string){
  if(busy)return
  if(!confirm(en?'Unlink this PC? Its link and sync stop on both PCs.':'이 PC와의 연결을 해제할까요? 두 PC 모두에서 연동과 동기화가 중지됩니다.'))return
  setBusy('unlink:'+deviceId);setError('');setMessage('')
  try{
   await admin('/api/peer/unlink',{device_id:deviceId})
   setMessage(en?'The PC was unlinked.':'PC 연결을 해제했습니다.')
   await refresh()
  }catch(e){
   setError(errorText(en,(e as Error).message))
  }finally{setBusy('')}
 }

 const nearby=status?.nearby??[]
 const pending=status?.pending??[]
 const outgoing=status?.outgoing??[]
 const peers=status?.peers??[]
 const lastLink=status?.last_link

 function lastLinkText(last:LastLink){
  if(last.result==='denied')return en?`${last.name} denied the link request.`:`${last.name}에서 연결 요청을 거부했습니다.`
  if(last.result==='expired')return en?`The link request to ${last.name} expired.`:`${last.name}에 대한 연결 요청이 만료되었습니다.`
  return en?`Could not link with ${last.name}.`:`${last.name}과 연결하지 못했습니다.`
 }

 return <div className="mx-auto w-full max-w-[1100px] px-5 py-4 sm:px-7 lg:px-6 lg:pb-8">
  <Headline
   eyebrow={en?'PC link':'PC 연결'}
   title={en?'Link your PCs':'다른 PC와 연결'}
   description={en?'Find another DOMINION PC on the same Wi-Fi and link it with one approval. Conversations, memory and assistant settings then sync automatically, with no cloud sign-up.':'같은 Wi-Fi의 DOMINION PC를 찾아 승인 한 번으로 연결하세요. 연결되면 대화·메모리·어시스턴트 설정이 클라우드 가입 없이 자동으로 동기화됩니다.'}
   actions={<Button type="button" variant="secondary" onClick={()=>void refresh()}><RefreshCw size={15}/> {en?'Refresh':'새로고침'}</Button>}
  />
  {error&&<Notice message={error} onRetry={()=>void refresh()} retrying={false}/>}
  {message&&<div role="status" className="mb-4 flex items-center gap-2 rounded-xl border border-emerald-200 bg-emerald-50 p-3 text-ui-tiny text-emerald-800"><Check size={15}/> {message}</div>}
  {lastLink&&!error&&!message&&<div role="status" className="mb-4 flex items-center gap-2 rounded-xl border border-amber-200 bg-amber-50 p-3 text-ui-tiny text-amber-900"><X size={15}/> {lastLinkText(lastLink)}</div>}

  <div className="grid gap-4 lg:grid-cols-2">
   <Panel className="min-w-0 p-5" data-peer-nearby>
    <Subheading title={en?'1 · Nearby PCs':'1단계 · 가까운 PC'} extra={<Laptop size={19} className="text-muted"/>}/>
    <p className="mb-3 text-ui-tiny leading-5 text-muted">
     {en?'PCs running DOMINION on this Wi-Fi appear here automatically.':'같은 Wi-Fi에서 DOMINION이 실행 중인 PC가 여기에 자동으로 나타납니다.'}
    </p>
    {nearby.length
     ? <div className="space-y-2">{nearby.map(pc=>
       <div key={pc.device_id} className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-divider-soft p-3" data-nearby-pc>
        <div className="flex min-w-0 items-center gap-2">
         <MonitorSmartphone size={16} className="shrink-0 text-muted"/>
         <strong className="truncate text-ui-sm text-ink">{pc.name}</strong>
        </div>
        <Button type="button" variant="primary" size="sm" disabled={Boolean(busy)} onClick={()=>void link(pc.device_id)}>
         <Link2 size={14}/> {en?'Link':'연결 요청'}
        </Button>
       </div>)}
      </div>
     : <p className="rounded-xl bg-surface-soft p-4 text-ui-tiny leading-5 text-muted">
       {en?'Looking for other DOMINION PCs on this Wi-Fi. Keep DOMINION running on the other PC and make sure both PCs are on the same Wi-Fi.':'같은 Wi-Fi의 다른 DOMINION PC를 찾는 중입니다. 상대 PC에서 DOMINION이 실행 중이고 두 PC가 같은 Wi-Fi인지 확인하세요.'}
      </p>}
    {outgoing.length>0&&<div className="mt-4 space-y-2">
     <p className="text-ui-tiny font-semibold text-ink-soft">{en?'Waiting for approval':'승인 대기 중'}</p>
     {outgoing.map(item=>
      <div key={item.request_id} className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-divider-soft bg-surface-soft p-3" data-outgoing-link>
       <div className="min-w-0">
        <strong className="block truncate text-ui-sm text-ink">{item.name}</strong>
        <small className="text-ui-tiny text-muted">{en?'Approve it on that PC under PC link.':'상대 PC의 PC 연결 화면에서 승인하세요.'}</small>
       </div>
       <Button type="button" variant="ghost" size="sm" disabled={Boolean(busy)} onClick={()=>void cancel(item.request_id)}><X size={13}/> {en?'Cancel':'취소'}</Button>
      </div>)}
    </div>}
   </Panel>

   <Panel className="min-w-0 p-5" data-peer-pending>
    <Subheading title={en?'2 · Approve a PC':'2단계 · PC 승인'} extra={<span className="text-ui-micro font-semibold text-muted">{pending.length}</span>}/>
    {pending.length
     ? <div className="space-y-2">{pending.map(request=>
       <div key={request.request_id} className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-divider-soft p-3" data-peer-request>
        <div className="min-w-0">
         <strong className="block truncate text-ui-sm text-ink">{request.device_name}</strong>
         <small className="text-ui-tiny text-muted">{stamp(request.requested_at)}</small>
        </div>
        <div className="flex gap-2">
         <Button type="button" variant="primary" disabled={Boolean(busy)} onClick={()=>void decide(request.request_id,'approve')}><Check size={14}/> {en?'Approve':'승인'}</Button>
         <Button type="button" variant="ghost" disabled={Boolean(busy)} onClick={()=>void decide(request.request_id,'deny')}>{en?'Deny':'거부'}</Button>
        </div>
       </div>)}
      </div>
     : <p className="rounded-xl bg-surface-soft p-4 text-ui-tiny leading-5 text-muted">
       {en?'When another PC asks to link, its name appears here for approval.':'다른 PC에서 연결을 요청하면 여기에 표시됩니다.'}
      </p>}
   </Panel>
  </div>

  <Panel className="mt-4 min-w-0 p-5" data-peer-linked>
   <Subheading title={en?'Linked PCs':'연결된 PC'} extra={<ShieldCheck size={19} className="text-muted"/>}/>
   {peers.length
    ? <div className="divide-y divide-divider-soft">{peers.map(peer=>
      <div key={peer.device_id} className="flex flex-wrap items-center justify-between gap-3 py-3" data-linked-pc>
       <div className="min-w-0">
        <strong className="flex items-center gap-2 text-ui-sm text-ink">
         <span className={'inline-block size-2 rounded-full '+(peer.online?'bg-emerald-500':'bg-slate-300')}/>
         {peer.name}
        </strong>
        <small className="mt-0.5 block text-ui-tiny text-muted">
         {peer.online?(en?'Connected':'연결됨'):(en?'Offline':'오프라인')} · {en?'Last sync ':'최근 동기화 '}{peer.last_sync_at?stamp(peer.last_sync_at):(en?'not yet':'없음')}
        </small>
        {peer.last_error&&<small className="mt-0.5 block text-ui-tiny text-red-600">{errorText(en,peer.last_error)}</small>}
       </div>
       <div className="flex gap-2">
        <Button type="button" variant="secondary" size="sm" disabled={Boolean(busy)} onClick={()=>void sync(peer.device_id)}><RefreshCw size={13}/> {en?'Sync now':'지금 동기화'}</Button>
        <Button type="button" variant="ghost" size="sm" disabled={Boolean(busy)} onClick={()=>void unlink(peer.device_id)}><Unlink size={14}/> {en?'Unlink':'연결 해제'}</Button>
       </div>
      </div>)}
     </div>
    : <Empty icon={MonitorSmartphone} title={en?'No linked PCs yet':'연결된 PC가 없습니다'} description={en?'Link another PC on this Wi-Fi and your conversations, memory and settings sync automatically.':'같은 Wi-Fi의 다른 PC를 연결하면 대화·메모리·설정이 자동으로 동기화됩니다.'}/>}
   <p className="mt-3 border-t border-divider-soft pt-3 text-ui-tiny leading-5 text-muted">
    {en?'Synced: conversations, agents, memory and assistant settings (SOUL). Provider API keys and vault secrets are never sent.':'동기화 대상: 대화, 에이전트, 메모리, 어시스턴트 설정(SOUL). 모델 API 키와 비밀 값은 전송되지 않습니다.'}
   </p>
  </Panel>
  {!loaded&&<p role="status" className="mt-3 text-ui-tiny text-muted">{en?'Checking PCs…':'PC 목록을 확인하는 중…'}</p>}
 </div>
}
