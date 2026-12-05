import {useCallback,useEffect,useState,type ReactNode} from 'react'
import {Button,SelectInput,TextArea,TextInput} from '../components/Primitives'
import {Panel,FormField,refresh} from '../components/UI'
import {piInvoke,onNative} from '../pi-desktop'

const message=(e:unknown)=>e instanceof Error?e.message:String(e)
function useNativeData(loader:()=>Promise<any>,key=''){
 const [data,setData]=useState<any>(null),[error,setError]=useState(''),[busy,setBusy]=useState(false)
 const load=useCallback(async()=>{try{setData(await loader());setError('')}catch(e){setError(message(e))}},[key])
 useEffect(()=>{void load()},[load])
 const act=async(fn:()=>Promise<unknown>,reload=true)=>{setBusy(true);setError('');try{await fn();if(reload)await load();refresh()}catch(e){setError(message(e))}finally{setBusy(false)}}
 return {data,error,busy,load,act,setError}
}
function Box({title,children}:{title:string;children:ReactNode}){return <Panel className="p-4 space-y-3"><h3 className="font-bold text-sm">{title}</h3>{children}</Panel>}
function Err({value}:{value:string}){return value?<p role="alert" className="text-rose-700 text-xs break-words">{value}</p>:null}
export function NativeComputerSettings(){
 const h=useNativeData(async()=>({settings:await piInvoke('settingsGet'),capabilities:await piInvoke('computerCapabilities'),providers:(await piInvoke('providersList')).providers}))
 const v=h.data?.settings?.computerUse||{enabled:false},cap=h.data?.capabilities
 const save=(patch:any)=>void h.act(()=>piInvoke('settingsSet',{computerUse:{...v,...patch}}))
 useEffect(()=>{const reload=()=>void h.load();window.addEventListener('focus',reload);return()=>window.removeEventListener('focus',reload)},[h.load])
 const models=(h.data?.providers||[]).filter((p:any)=>p.enabled).flatMap((p:any)=>(p.models||[]).map((m:any)=>({value:JSON.stringify([p.id,m.id]),label:p.name+' / '+m.id})))
 return <Box title="컴퓨터 제어 · 원본 Computer 도구">
 <Err value={h.error}/><label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={v.enabled} disabled={!h.data||h.busy||cap?.backend==='unsupported'} onChange={e=>{if(e.target.checked&&!confirm('지정한 모델이 데스크톱의 앱을 보고 조작할 수 있도록 허용합니까? 원본 호스트의 권한 및 금지 앱 제한이 적용됩니다.'))return;save({enabled:e.target.checked})}}/>컴퓨터 제어 허용</label>
 {cap&&<div className="text-xs space-y-1"><p>운영체제: {cap.platform} · {cap.backend} · {cap.fidelity}</p><p>접근성: {cap.applicationAccessibility||cap.accessibility} · 캡처: {cap.capture}</p>{cap.inputUnsupportedReason&&<p>{cap.inputUnsupportedReason}</p>}{cap.platform==='darwin'&&['denied','not-requested'].includes(cap.applicationAccessibility||cap.accessibility)&&<Button size="sm" disabled={h.busy} onClick={()=>void h.act(()=>piInvoke('computerRequestPermission'))}>OS 권한 요청</Button>}</div>}
 {v.enabled&&<><FormField label="제어 모델"><SelectInput value={v.model?JSON.stringify([v.model.providerId,v.model.modelId]):''} disabled={h.busy} onChange={e=>{const [providerId,modelId]=e.target.value?JSON.parse(e.target.value):[];save({model:providerId?{providerId,modelId}:null})}}><option value="">미설정</option>{models.map((m:any)=><option key={m.value} value={m.value}>{m.label}</option>)}</SelectInput></FormField><FormField label="화면 캡처 범위"><SelectInput value={v.defaultCapture||'a11y-only'} disabled={h.busy} onChange={e=>save({defaultCapture:e.target.value})}><option value="a11y-only">접근성 정보만</option><option value="a11y-and-pixels">접근성 + 화면 이미지</option></SelectInput></FormField><ComputerLimits value={v} disabled={h.busy} save={save}/></>}
 </Box>
}
function ComputerLimits({value,disabled,save}:{value:any;disabled:boolean;save:(p:any)=>void}){
 const [budget,setBudget]=useState(String(value.actionBudget??40)),[deny,setDeny]=useState((value.denylist||[]).join('\n'))
 return <><FormField label="동작 최대 횟수 (1~200)"><TextInput type="number" min={1} max={200} value={budget} onChange={e=>setBudget(e.target.value)}/></FormField><FormField label="추가 금지 앱 ID (줄마다 1개)"><TextArea value={deny} onChange={e=>setDeny(e.target.value)}/></FormField><Button size="sm" disabled={disabled||!Number.isInteger(Number(budget))||Number(budget)<1||Number(budget)>200} onClick={()=>save({actionBudget:Number(budget),denylist:deny.split('\n').map((s:string)=>s.trim()).filter(Boolean)})}>제한 저장</Button></>
}
export function NativeComputerIndicator({sessionId}:{sessionId?:string}){
 const [grant,setGrant]=useState<any>(null),[error,setError]=useState(''),[busy,setBusy]=useState(false)
 useEffect(()=>{let alive=true;void piInvoke('computerGrantDescribe').then(r=>{if(alive)setGrant(r.grant)}).catch(()=>{});const off=onNative('computerGrantChanged',r=>setGrant(r?.grant||null));return()=>{alive=false;off()}},[])
 if(!grant||grant.state!=='active')return null
 return <div className="rounded-lg border border-divider p-2 text-xs"><div className="flex items-center gap-2"><strong>컴퓨터 제어 중</strong><span className="flex-1 truncate">{grant.targetLabel} · 남은 동작 {grant.remainingBudget}</span><Button size="sm" variant="danger" disabled={busy} onClick={()=>{setBusy(true);setError('');void (async()=>{try{await piInvoke('computerGrantRevoke',{reason:'user'});if(grant.sessionId===sessionId&&sessionId)await piInvoke('agentAbort',{sessionId});}catch(e){setError(message(e))}finally{setBusy(false)}})()}}>제어 중지</Button></div><Err value={error}/></div>
}
export function NativeRemoteHosts({onOpen}:{onOpen:(id:string)=>void}){
 const h=useNativeData(()=>piInvoke('remoteHostList'))
 const [kind,setKind]=useState('pair'),[form,setForm]=useState({label:'',url:'',token:'',host:'',user:'',port:'',identityFile:'',password:''}),[auth,setAuth]=useState('key')
 const [selected,setSelected]=useState(''),[remote,setRemote]=useState<any>(null),[dir,setDir]=useState<any>(null),[projectPath,setProjectPath]=useState(''),[title,setTitle]=useState('')
 const update=(k:string,v:string)=>setForm(old=>({...old,[k]:v}))
 const loadRemote=async(hostKey:string)=>{const [projects,sessions]=await Promise.all([piInvoke('remoteHostProjects',{hostKey}),piInvoke('remoteHostSessions',{hostKey})]);setRemote({projects:projects.projects||[],sessions:sessions.sessions||[]})}
 const pick=(key:string)=>{setSelected(key);setRemote(null);setDir(null);setProjectPath('');void h.act(()=>loadRemote(key),false)}
 const connect=()=>void h.act(async()=>{
  if(!form.label.trim())throw Error('호스트 이름을 입력하세요.')
  if(kind==='pair'){
   const url=new URL(form.url);if(!['ws:','wss:'].includes(url.protocol)||url.username||url.password)throw Error('ws:// 또는 wss:// 주소가 필요합니다.')
   await piInvoke('remoteHostPair',{label:form.label.trim(),url:form.url.trim(),pairingToken:form.token.trim()})
  }else{
   if(!form.host.trim())throw Error('SSH 호스트를 입력하세요.')
   if(!confirm('이 SSH 호스트에 순정 pi-host를 설치하고 연결하시겠습니까?'))return
   const port=form.port?Number(form.port):undefined
   if(port!==undefined&&(!Number.isInteger(port)||port<1||port>65535))throw Error('SSH 포트 오류')
   await piInvoke('remoteHostBootstrap',{label:form.label.trim(),host:form.host.trim(),...(form.user?{user:form.user.trim()}:{}),...(port?{port}:{}),...(auth==='key'&&form.identityFile?{identityFile:form.identityFile}:{}),...(auth==='password'?{password:form.password}:{})})
  }
  setForm({label:'',url:'',token:'',host:'',user:'',port:'',identityFile:'',password:''})
 })
 useEffect(()=>onNative('sessionsChanged',()=>void h.load()),[h.load])
 return <Box title="원격 PI 호스트 · RACP / SSH"><Err value={h.error}/>
 {(h.data?.hosts||[]).map((x:any)=><div key={x.hostKey} className="border-t border-divider py-2 space-y-1"><strong>{x.label}</strong><p className="text-xs break-all">{x.status|| (x.connected?'연결됨':'오프라인')} · {x.url}</p><div className="flex flex-wrap gap-2"><Button size="sm" disabled={h.busy} onClick={()=>void h.act(()=>piInvoke('remoteHostReconnect',{hostKey:x.hostKey}))}>재연결</Button><Button size="sm" disabled={!x.connected||h.busy} onClick={()=>pick(x.hostKey)}>프로젝트·세션</Button><Button size="sm" variant="danger" disabled={h.busy} onClick={()=>{if(confirm(x.label+' 연결을 삭제하시겠습니까?'))void h.act(async()=>{await piInvoke('remoteHostRemove',{hostKey:x.hostKey});if(selected===x.hostKey){setSelected('');setRemote(null);setDir(null)}})}}>연결 제거</Button></div></div>)}
 <div className="flex gap-2"><Button size="sm" variant={kind==='pair'?'primary':'secondary'} onClick={()=>setKind('pair')}>기존 호스트 페어링</Button><Button size="sm" variant={kind==='ssh'?'primary':'secondary'} onClick={()=>setKind('ssh')}>SSH 설치</Button></div>
 <FormField label="호스트 이름"><TextInput value={form.label} onChange={e=>update('label',e.target.value)}/></FormField>
 {kind==='pair'?<><FormField label="RACP WebSocket 주소"><TextInput value={form.url} onChange={e=>update('url',e.target.value)} placeholder="wss://host.example/..."/></FormField><FormField label="일회용 페어링 토큰"><TextInput type="password" autoComplete="off" value={form.token} onChange={e=>update('token',e.target.value)}/></FormField></>:<><FormField label="SSH 호스트"><TextInput value={form.host} onChange={e=>update('host',e.target.value)}/></FormField><div className="grid gap-2 grid-cols-2"><FormField label="SSH 사용자"><TextInput value={form.user} onChange={e=>update('user',e.target.value)}/></FormField><FormField label="포트"><TextInput value={form.port} onChange={e=>update('port',e.target.value)} placeholder="22"/></FormField></div><SelectInput value={auth} onChange={e=>{setAuth(e.target.value);update('password','')}}><option value="key">SSH 키 / 에이전트</option><option value="password">SSH 비밀번호</option></SelectInput>{auth==='password'?<FormField label="SSH 비밀번호"><TextInput type="password" autoComplete="off" value={form.password} onChange={e=>update('password',e.target.value)}/></FormField>:<FormField label="선택적 SSH 키 파일"><input type="file" onChange={e=>{const f=e.target.files?.[0];if(f)update('identityFile',window.piDesktop?.getDroppedFilePath?.(f)||'')}}/>{form.identityFile&&<span className="text-xs">{form.identityFile}</span>}</FormField>}</>}
 <Button variant="primary" disabled={h.busy} onClick={connect}>{kind==='pair'?'연결':'원격 호스트 설치'}</Button>
 {selected&&remote&&<div className="rounded-xl border border-divider p-3 space-y-2"><h4 className="font-bold text-xs">원격 프로젝트</h4><Button size="sm" onClick={()=>void h.act(async()=>setDir(await piInvoke('remoteHostBrowseProjects',{hostKey:selected})),false)}>폴더 탐색</Button>
 {dir&&<div className="space-y-1 text-xs"><p className="break-all">{dir.path}</p>{dir.parent&&<Button size="sm" onClick={()=>void h.act(async()=>setDir(await piInvoke('remoteHostBrowseProjects',{hostKey:selected,path:dir.parent})),false)}>상위 폴더</Button>}{(dir.entries||[]).map((e:any)=><div key={e.path}><Button size="sm" variant="ghost" onClick={()=>void h.act(async()=>setDir(await piInvoke('remoteHostBrowseProjects',{hostKey:selected,path:e.path})),false)}>{e.name}</Button></div>)}<Button size="sm" onClick={()=>setProjectPath(dir.path)}>현재 폴더 선택</Button></div>}
 <FormField label="원격 프로젝트 경로"><TextInput value={projectPath} onChange={e=>setProjectPath(e.target.value)}/></FormField><Button size="sm" disabled={!projectPath.trim()||h.busy} onClick={()=>void h.act(async()=>{await piInvoke('remoteHostRegisterProject',{hostKey:selected,path:projectPath});await loadRemote(selected)},false)}>프로젝트 등록</Button>
 <FormField label="새 원격 세션 이름"><TextInput value={title} onChange={e=>setTitle(e.target.value)}/></FormField>
 {remote.projects.filter((p:any)=>!p.archived).map((p:any)=><div className="flex gap-2 items-center text-xs" key={p.id}><span className="flex-1">{p.label}</span><Button size="sm" disabled={h.busy} onClick={()=>void h.act(async()=>{const r=await piInvoke('remoteHostCreateSession',{hostKey:selected,projectId:p.id,title:title||undefined,mode:'agent',permissionMode:'ask'});if(r.session?.id)onOpen(r.session.id)},false)}>새 세션</Button></div>)}
 <h4 className="font-bold text-xs">원격 세션</h4>{remote.sessions.map((s:any)=><div key={s.id} className="flex gap-2 items-center"><span className="flex-1 text-xs">{s.title}</span><Button size="sm" onClick={()=>onOpen(s.id)}>열기</Button></div>)}
 <Button size="sm" onClick={()=>void h.act(()=>loadRemote(selected),false)}>새로고침</Button></div>}
 </Box>
}
export function NativeNotifications({onOpen}:{onOpen:(id:string)=>void}){
 const h=useNativeData(()=>piInvoke('notificationList',{limit:100}))
 useEffect(()=>onNative('notificationChanged',()=>void h.load()),[h.load])
 return <Box title="작업 완료·실패 알림"><Err value={h.error}/><div className="flex gap-2"><Button size="sm" onClick={()=>void h.act(()=>piInvoke('notificationMarkAllRead'))}>모두 읽음</Button><Button size="sm" variant="danger" onClick={()=>{if(confirm('알림 기록을 모두 지우시겠습니까?'))void h.act(()=>piInvoke('notificationClear'))}}>알림 지우기</Button></div>{(h.data?.notifications||[]).map((n:any)=><div key={n.id} className="border-t border-divider py-2 text-xs"><strong>{n.title||n.kind}</strong><p>{n.body||n.message}</p>{n.sessionId&&<Button size="sm" onClick={()=>{void h.act(()=>piInvoke('notificationMarkRead',{id:n.id}),false);onOpen(n.sessionId)}}>작업 열기</Button>}</div>)}</Box>
}
