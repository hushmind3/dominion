import {useEffect,useState} from 'react'
import QRCode from 'qrcode'
import {Check,Copy,Link2,RefreshCw,ShieldCheck,Smartphone,Unlink} from 'lucide-react'
import {Button,TextInput} from '../components/Primitives'
import {Empty,Headline,Notice,Panel,Subheading} from '../components/UI'
import {useLocale} from '../i18n'
import {copyText} from '../utils/clipboard'
import {admin} from '../utils/admin'

type PairCode={code:string;exp:number;payload:{v:number;url:string;code:string;exp:number;name:string}}
type Pending={request_id:string;device_id:string;device_name:string;requested_at:number}
type Device={device_id:string;device_name:string;created_at:number;last_seen_at:number|null;revoked_at:number|null}
type KeySyncStatus={enabled:boolean;recoveryKey?:string;itemCount?:number;updatedAt?:string}
type RelayStatus={enabled:boolean;url?:string;room?:string;secret?:string}

function stamp(seconds?:number|null){
 if(typeof seconds!=='number'||!Number.isFinite(seconds)||seconds<=0)return '—'
 return new Date(seconds*1000).toLocaleString()
}

export function PairingPage(){
 const en=useLocale()==='en'
 const [code,setCode]=useState<PairCode|null>(null)
 const [qr,setQr]=useState('')
 const [pending,setPending]=useState<Pending[]>([])
 const [devices,setDevices]=useState<Device[]>([])
 const [loaded,setLoaded]=useState(false)
 const [busy,setBusy]=useState('')
 const [error,setError]=useState('')
 const [message,setMessage]=useState('')
 const [deviceName,setDeviceName]=useState('')
 const [issuedToken,setIssuedToken]=useState('')
 const [copied,setCopied]=useState(false)
 const [keySync,setKeySync]=useState<KeySyncStatus|null>(null)
 const [keySyncBusy,setKeySyncBusy]=useState(false)
 const [keyCopied,setKeyCopied]=useState(false)
 const [relay,setRelay]=useState<RelayStatus|null>(null)
 const [relayUrl,setRelayUrl]=useState('')
 const [relayBusy,setRelayBusy]=useState(false)

 async function refreshLists(){
  try{
   const [pendingResult,deviceResult]=await Promise.all([
    admin<{pending:Pending[]}>('/api/pair/pending'),
    admin<{devices:Device[]}>('/api/engine/devices')
   ])
   setPending(Array.isArray(pendingResult.pending)?pendingResult.pending:[])
   setDevices(Array.isArray(deviceResult.devices)?deviceResult.devices:[])
   setError('')
  }catch{
   setPending([]);setDevices([])
   setError(en?'The PC pairing service is not reachable. Keep the desktop engine running.':'PC 연결 관리 서비스에 연결하지 못했습니다. 데스크톱 엔진이 실행 중인지 확인하세요.')
  }finally{setLoaded(true)}
 }

 async function refreshRelay(){
  try{
   const result=await admin<RelayStatus>('/api/settings/relay')
   setRelay(result)
   setRelayUrl(previous=>previous||result.url||'')
  }catch{setRelay(null)}
 }

 async function applyRelay(enabled:boolean){
  if(relayBusy)return
  setRelayBusy(true);setError('');setMessage('')
  try{
   const result=await admin<RelayStatus>('/api/settings/relay',enabled?{enabled:true,url:relayUrl.trim()}:{enabled:false})
   setRelay(result)
   setMessage(enabled
    ? (en?'Self-hosted relay is on. The phone receives this relay setting on its next direct connection to this PC.':'자체 릴레이를 켰습니다. 휴대폰이 이 PC에 직접 연결될 때 릴레이 설정이 자동으로 저장됩니다.')
    : (en?'Self-hosted relay is off.':'자체 릴레이를 껐습니다.'))
  }catch{
   setError(en?'Could not change the relay. Check the relay address (http(s)://host[:port]).':'릴레이 설정을 바꾸지 못했습니다. 주소(http(s)://호스트[:포트])를 확인하세요.')
  }finally{setRelayBusy(false)}
 }

 async function refreshKeySync(){
  try{setKeySync(await admin<KeySyncStatus>('/api/settings/key-sync'))}
  catch{setKeySync(null)}
 }

 async function toggleKeySync(enabled:boolean){
  if(keySyncBusy)return
  setKeySyncBusy(true);setError('');setMessage('');setKeyCopied(false)
  try{
   const result=await admin<KeySyncStatus>('/api/settings/key-sync',{enabled})
   setKeySync(result)
   setMessage(enabled
    ? (en?'Encrypted key sync is on. Enter this recovery key on your phone once.':'암호화 키 동기화를 켰습니다. 복구 키를 휴대폰에 한 번 입력하세요.')
    : (en?'Encrypted key sync is off and the stored ciphertext was removed.':'암호화 키 동기화를 끄고 저장된 암호문을 삭제했습니다.'))
  }catch{
   setError(en?'Could not change encrypted key sync.':'암호화 키 동기화 설정을 바꾸지 못했습니다.')
  }finally{setKeySyncBusy(false)}
 }

 useEffect(()=>{
  void refreshKeySync()
  void refreshRelay()
 },[])

 useEffect(()=>{
  void refreshLists()
  const timer=window.setInterval(()=>{
   void admin<{pending:Pending[]}>('/api/pair/pending')
    .then(result=>{setPending(Array.isArray(result.pending)?result.pending:[]);setError('')})
    .catch(()=>{})
  },2000)
  return()=>window.clearInterval(timer)
 },[en])

 useEffect(()=>{
  if(!code){setQr('');return}
  let live=true
  void QRCode.toDataURL(JSON.stringify(code.payload),{width:280,margin:1,errorCorrectionLevel:'M'})
   .then(url=>{if(live)setQr(url)})
   .catch(()=>{if(live)setQr('')})
  const timer=window.setInterval(()=>{if(Date.now()/1000>code.exp)setCode(null)},1000)
  return()=>{live=false;window.clearInterval(timer)}
 },[code])

 async function createCode(){
  if(busy)return
  setBusy('code');setError('');setMessage('');setCopied(false)
  try{
   const result=await admin<PairCode>('/api/pair/code',{})
   setCode(result)
   setMessage(en?'A new pairing code was created. It can be used once within 5 minutes.':'새 연결 코드를 만들었습니다. 5분 안에 한 번만 사용할 수 있습니다.')
  }catch(e){
   setCode(null)
   const reason=(e as Error).message
   setError(reason==='serve_port_in_use'
    ? (en?'Another Tailscale Serve service is already using port 443 on this PC, so the home-PC address could not be opened automatically.':'이 PC의 Tailscale Serve 443 포트를 다른 서비스가 사용 중이라 집 PC 주소를 자동으로 열지 못했습니다.')
    : reason==='serve_url_unavailable'
    ? (en?'Could not prepare the home-PC address. Make sure Tailscale is installed and signed in on this PC, then try again.':'집 PC 주소를 준비하지 못했습니다. 이 PC에 Tailscale이 설치되어 로그인되어 있는지 확인한 뒤 다시 시도하세요.')
    : (en?'Could not create a pairing code.':'연결 코드를 만들지 못했습니다.'))
  }finally{setBusy('')}
 }

 async function decide(requestId:string,decision:'approve'|'deny'){
  if(busy)return
  setBusy(requestId+decision);setError('');setMessage('')
  try{
   await admin('/api/pair/approve',{request_id:requestId,decision})
   setMessage(decision==='approve'
    ? (en?'Approved. The phone is connected now.':'승인했습니다. 휴대폰이 연결되었습니다.')
    : (en?'The request was denied.':'연결 요청을 거부했습니다.'))
   if(decision==='approve')setCode(null)
   await refreshLists()
  }catch{
   setError(en?'Could not update the pairing request.':'연결 요청을 처리하지 못했습니다.')
  }finally{setBusy('')}
 }

 async function revoke(deviceId:string){
  if(busy)return
  if(!confirm(en?'Disconnect this device from the PC?':'이 기기의 연결을 해제할까요?'))return
  setBusy('revoke:'+deviceId);setError('');setMessage('')
  try{
   await admin('/api/engine/devices/'+encodeURIComponent(deviceId)+'/revoke',{})
   setMessage(en?'The device was disconnected.':'기기 연결을 해제했습니다.')
   await refreshLists()
  }catch{
   setError(en?'Could not disconnect the device.':'기기 연결을 해제하지 못했습니다.')
  }finally{setBusy('')}
 }

 async function issueToken(){
  const name=deviceName.trim()
  if(!name||busy)return
  setBusy('token');setError('');setMessage('');setCopied(false)
  try{
   const result=await admin<{device_id:string;device_token:string}>('/api/engine/devices/token',{device_name:name})
   setIssuedToken(result.device_token)
   setDeviceName('')
   setMessage(en?'A device token was issued. Copy it now; it is shown only once.':'기기 토큰을 발급했습니다. 지금 한 번만 표시되니 바로 복사하세요.')
   await refreshLists()
  }catch{
   setError(en?'Could not issue a device token.':'기기 토큰을 발급하지 못했습니다.')
  }finally{setBusy('')}
 }

 const activeDevices=devices.filter(device=>device.revoked_at===null)
 const revokedDevices=devices.filter(device=>device.revoked_at!==null)

 return <div className="mx-auto w-full max-w-[1100px] px-5 py-4 sm:px-7 lg:px-6 lg:pb-8">
  <Headline
   eyebrow={en?'Phone connection':'휴대폰 연결'}
   title={en?'Connect your phone':'휴대폰 연결'}
   description={en?'Scan the QR code with the DOMINION app on your phone, then approve the request on this screen. No account sign-up is needed for the home-PC connection.':'휴대폰 DOMINION 앱으로 QR 코드를 스캔한 뒤 이 화면에서 승인하세요. 집 PC 연결에는 회원가입이 필요 없습니다.'}
   actions={<Button type="button" variant="secondary" onClick={()=>void refreshLists()}><RefreshCw size={15}/> {en?'Refresh':'새로고침'}</Button>}
  />
  {error&&<Notice message={error} onRetry={()=>void refreshLists()} retrying={false}/>}
  {message&&<div role="status" className="mb-4 flex items-center gap-2 rounded-xl border border-emerald-200 bg-emerald-50 p-3 text-ui-tiny text-emerald-800"><Check size={15}/> {message}</div>}

  <div className="grid gap-4 lg:grid-cols-[minmax(0,360px)_minmax(0,1fr)]">
   <Panel className="min-w-0 p-5" data-pairing-code>
    <Subheading title={en?'Step 1 · Pairing QR':'1단계 · 연결 QR'} extra={<Smartphone size={19} className="text-muted"/>}/>
    <p className="mb-3 text-ui-tiny leading-5 text-muted">
     {en?'The code is single-use, expires in 5 minutes, and never contains a device token. A phone on the same Wi-Fi can also find this PC automatically without scanning the QR.':'코드는 1회용이며 5분 뒤 만료됩니다. QR에는 기기 토큰이 들어가지 않습니다. 같은 Wi-Fi의 휴대폰은 QR 없이도 이 PC를 자동으로 찾습니다.'}
    </p>
    {code&&qr
     ? <div className="flex flex-col items-center gap-3">
        <img src={qr} alt={en?'Pairing QR code':'휴대폰 연결 QR 코드'} className="size-[260px] rounded-xl border border-divider bg-white p-2" data-pairing-qr/>
        <code className="max-w-full break-all rounded-lg bg-surface-soft px-2 py-1 text-ui-micro text-muted" data-pairing-address>{code.payload.url}</code>
        <small className="text-ui-tiny text-muted">{en?'Expires at ':'만료 '}{stamp(code.exp)}</small>
       </div>
     : <div className="flex flex-col items-center gap-3 rounded-xl border border-dashed border-divider bg-surface-soft p-5 text-center">
        <Link2 size={26} className="text-muted"/>
        <p className="text-ui-tiny leading-5 text-muted">{en?'Create a code, then scan it with the DOMINION app.':'연결 코드를 만든 뒤 휴대폰 DOMINION 앱에서 스캔하세요.'}</p>
        <Button type="button" variant="primary" disabled={busy==='code'} onClick={()=>void createCode()}>
         <Smartphone size={15}/> {code?'':(en?'Create pairing code':'새 연결 코드 만들기')}
        </Button>
       </div>}
    {code&&<div className="mt-3 flex justify-center">
     <Button type="button" variant="ghost" size="sm" disabled={busy==='code'} onClick={()=>void createCode()}><RefreshCw size={13}/> {en?'New code':'새 코드'}</Button>
    </div>}
   </Panel>

   <div className="min-w-0 space-y-4">
    <Panel className="min-w-0 p-5" data-pairing-pending>
     <Subheading title={en?'Step 2 · Approve the phone':'2단계 · 휴대폰 승인'} extra={<span className="text-ui-micro font-semibold text-muted">{pending.length}</span>}/>
     {pending.length
      ? <div className="space-y-2">{pending.map(request=>
        <div key={request.request_id} className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-divider-soft p-3" data-pending-request>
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
      : <p className="rounded-xl bg-surface-soft p-4 text-ui-tiny text-muted">{en?'Waiting for a phone to scan the code.':'휴대폰이 코드를 스캔하면 여기에 표시됩니다.'}</p>}
    </Panel>

    <Panel className="min-w-0 p-5" data-pairing-devices>
     <Subheading title={en?'Connected devices':'연결된 기기'} extra={<ShieldCheck size={19} className="text-muted"/>}/>
     {activeDevices.length
      ? <div className="divide-y divide-divider-soft">{activeDevices.map(device=>
        <div key={device.device_id} className="flex flex-wrap items-center justify-between gap-3 py-3" data-connected-device>
         <div className="min-w-0">
          <strong className="block truncate text-ui-sm text-ink">{device.device_name}</strong>
          <small className="text-ui-tiny text-muted">{en?'Connected ':'연결 '}{stamp(device.created_at)} · {en?'Last seen ':'최근 확인 '}{stamp(device.last_seen_at)}</small>
         </div>
         <Button type="button" variant="ghost" disabled={Boolean(busy)} onClick={()=>void revoke(device.device_id)}><Unlink size={14}/> {en?'Disconnect':'연결 해제'}</Button>
        </div>)}
       </div>
      : <Empty icon={Smartphone} title={en?'No connected phones':'연결된 휴대폰이 없습니다'} description={en?'Approved phones appear here.':'승인된 휴대폰이 여기에 표시됩니다.'}/>}
     {revokedDevices.length>0&&<details className="mt-3 border-t border-divider-soft pt-3 text-ui-tiny text-muted">
      <summary className="cursor-pointer">{en?'Disconnected devices':'해제된 기기'} ({revokedDevices.length})</summary>
      <ul className="mt-2 space-y-1">{revokedDevices.map(device=>
       <li key={device.device_id} className="flex flex-wrap gap-x-2"><strong className="font-medium text-ink-muted">{device.device_name}</strong><span>{en?'Disconnected ':'해제 '}{stamp(device.revoked_at)}</span></li>)}
      </ul>
     </details>}
    </Panel>

    <details className="min-w-0 rounded-2xl border border-divider bg-surface p-5 shadow-panel" data-pairing-manual>
     <summary className="cursor-pointer text-ui-sm font-semibold text-ink-soft">{en?'Advanced · manual device token':'고급 · 수동 기기 토큰'}</summary>
     <p className="mt-2 text-ui-tiny leading-5 text-muted">
      {en?'For advanced setups, issue a device token and enter it with the PC address in the phone app. The token is shown only once; the PC stores only a hash.':'고급 설정용입니다. 기기 토큰을 발급해 휴대폰 앱의 수동 연결에 입력하세요. 토큰은 지금 한 번만 표시되며 PC에는 해시만 저장됩니다.'}
     </p>
     <div className="mt-3 flex flex-wrap items-end gap-2">
      <label className="min-w-[200px] flex-1">
       <span className="mb-1 block text-ui-tiny font-semibold text-ink-soft">{en?'Device name':'기기 이름'}</span>
       <TextInput value={deviceName} maxLength={60} onChange={event=>setDeviceName(event.target.value)} placeholder={en?'e.g. My phone':'예: 내 휴대폰'}/>
      </label>
      <Button type="button" variant="secondary" disabled={!deviceName.trim()||Boolean(busy)} onClick={()=>void issueToken()}>{en?'Issue token':'기기 토큰 발급'}</Button>
     </div>
     {issuedToken&&<div className="mt-3 rounded-xl border border-amber-200 bg-amber-50 p-3" data-pairing-token>
      <p className="mb-2 text-ui-tiny font-semibold text-amber-900">{en?'Copy this token now. It is not shown again.':'이 토큰을 지금 복사하세요. 다시 표시되지 않습니다.'}</p>
      <div className="flex flex-wrap items-center gap-2">
       <code className="min-w-0 flex-1 break-all rounded-lg bg-white px-2 py-1.5 text-ui-micro text-ink">{issuedToken}</code>
       <Button type="button" variant="secondary" size="sm" onClick={()=>{void copyText(issuedToken).then(ok=>{if(ok){setCopied(true);window.setTimeout(()=>setCopied(false),1600)}})}}>
        {copied?<Check size={13}/>:<Copy size={13}/>} {copied?(en?'Copied':'복사됨'):(en?'Copy':'복사')}
       </Button>
      </div>
     </div>}
    </details>
   </div>
  </div>
  <Panel className="mt-4 min-w-0 p-5" data-relay-settings>
   <Subheading title={en?'Self-hosted relay':'자체 호스팅 릴레이'} extra={<Link2 size={19} className="text-muted"/>}/>
   <p className="mb-3 text-ui-tiny leading-5 text-muted">
    {en?'Optional: run `dominion relay --port 8787` on any server both your PC and phone can reach (a VPS, home server, or VPN address). The PC connects outbound to the relay, so no inbound port is opened here. The relay only forwards opaque requests and stores nothing on disk.':'선택 사항: PC와 휴대폰이 모두 닿는 서버(VPS·집 서버·VPN 주소)에서 `dominion relay --port 8787`을 실행하세요. PC는 릴레이로만 나가는 연결을 맺으므로 이 PC에 인바운드 포트를 열 필요가 없습니다. 릴레이는 요청을 전달만 하고 디스크에 아무것도 저장하지 않습니다.'}
   </p>
   {relay?.enabled
    ? <div className="space-y-2">
       <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="min-w-0">
         <strong className="block break-all text-ui-sm text-ink">{relay.url}</strong>
         <small className="text-ui-tiny text-muted">{en?'Relay room ':'릴레이 방 '}{relay.room}</small>
        </div>
        <Button type="button" variant="ghost" disabled={relayBusy} onClick={()=>void applyRelay(false)}>{en?'Turn off':'끄기'}</Button>
       </div>
       <small className="block text-ui-tiny text-muted">{en?'The phone stores this relay automatically the next time it reaches this PC directly (same Wi-Fi or Tailscale).':'휴대폰이 이 PC에 직접 연결(같은 Wi-Fi 또는 Tailscale)될 때 이 릴레이 설정을 자동으로 저장합니다.'}</small>
      </div>
    : <div className="flex flex-wrap items-end gap-2">
       <label className="min-w-[220px] flex-1">
        <span className="mb-1 block text-ui-tiny font-semibold text-ink-soft">{en?'Relay address':'릴레이 주소'}</span>
        <TextInput value={relayUrl} maxLength={200} onChange={event=>setRelayUrl(event.target.value)} placeholder="https://relay.example.com"/>
       </label>
       <Button type="button" variant="secondary" disabled={relayBusy||!relayUrl.trim()} onClick={()=>void applyRelay(true)}>{en?'Turn on relay':'릴레이 켜기'}</Button>
      </div>}
  </Panel>
  <Panel className="mt-4 min-w-0 p-5" data-key-sync>
   <Subheading title={en?'Encrypted API key sync':'API 키 암호화 동기화'} extra={<ShieldCheck size={19} className="text-muted"/>}/>
   <p className="mb-3 text-ui-tiny leading-5 text-muted">
    {en?'Optionally seals this PC’s AI provider API keys with a random recovery key shown only here and stores only ciphertext for your paired phone. Enter the recovery key once in the phone’s Settings → Encrypted API key sync. Keys are never sent to any cloud.':'이 PC의 AI 서비스 API 키를 여기에서만 표시되는 무작위 복구 키로 암호화해, 페어링된 휴대폰이 가져갈 수 있게 합니다. PC에는 암호문만 저장되며 휴대폰 설정 → API 키 암호화 동기화에서 복구 키를 한 번 입력하세요. 키는 어떤 클라우드로도 전송되지 않습니다.'}
   </p>
   {keySync?.enabled
    ? <div className="space-y-3">
       <div className="rounded-xl border border-amber-200 bg-amber-50 p-3">
        <p className="mb-2 text-ui-tiny font-semibold text-amber-900">{en?'Recovery key — enter once on your phone':'복구 키 — 휴대폰에 한 번 입력하세요'}</p>
        <div className="flex flex-wrap items-center gap-2">
         <code className="min-w-0 flex-1 break-all rounded-lg bg-white px-2 py-1.5 text-ui-micro text-ink" data-key-sync-recovery>{keySync.recoveryKey}</code>
         <Button type="button" variant="secondary" size="sm" onClick={()=>{const value=keySync.recoveryKey||'';void copyText(value).then(ok=>{if(ok){setKeyCopied(true);window.setTimeout(()=>setKeyCopied(false),1600)}})}}>
          {keyCopied?<Check size={13}/>:<Copy size={13}/>} {keyCopied?(en?'Copied':'복사됨'):(en?'Copy':'복사')}
         </Button>
        </div>
       </div>
       <div className="flex flex-wrap items-center justify-between gap-2">
        <small className="text-ui-tiny text-muted">{en?'Encrypted keys: ':'암호화된 키 '}{keySync.itemCount??0}</small>
        <Button type="button" variant="ghost" disabled={keySyncBusy} onClick={()=>void toggleKeySync(false)}>{en?'Turn off and delete':'끄기 및 삭제'}</Button>
       </div>
      </div>
    : <div className="flex flex-wrap items-center justify-between gap-3">
       <small className="text-ui-tiny text-muted">{en?'Off · no ciphertext stored':'꺼짐 · 저장된 암호문 없음'}</small>
       <Button type="button" variant="primary" disabled={keySyncBusy} onClick={()=>void toggleKeySync(true)}><ShieldCheck size={15}/> {en?'Turn on key sync':'키 동기화 켜기'}</Button>
      </div>}
  </Panel>
  {!loaded&&<p role="status" className="mt-3 text-ui-tiny text-muted">{en?'Checking devices…':'기기 목록을 확인하는 중…'}</p>}
 </div>
}
