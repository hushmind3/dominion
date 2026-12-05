import {useEffect,useState} from 'react'
import {Button,TextInput} from '../../components/Primitives'
import {Notice,Panel} from '../../components/UI'
import {isPiDesktop,piInvoke} from '../../pi-desktop'
export function ExtensionPackagesPanel(){
 const [plugins,setPlugins]=useState<any[]>([]),[error,setError]=useState(''),[busy,setBusy]=useState(false),[limit,setLimit]=useState('8')
 const load=async()=>{const r=await piInvoke('pluginList');setPlugins(r.plugins||[]);const o=(r.plugins||[]).find((p:any)=>p.id==='pi.session-orchestrator');if(o){const s=await piInvoke('pluginSettingsGet',o.id);const v=s.settings?.find((x:any)=>x.key==='maxConcurrentSessions');setLimit(String(v?.value??v?.default??8))}}
 const act=async(fn:()=>Promise<unknown>)=>{setBusy(true);setError('');try{await fn();await load()}catch(e){setError(e instanceof Error?e.message:String(e))}finally{setBusy(false)}}
 useEffect(()=>{if(isPiDesktop())void load().catch(e=>setError(String(e.message||e)))},[])
 const orchestrator=plugins.find(p=>p.id==='pi.session-orchestrator')
 if(!isPiDesktop())return <Panel className="p-4">PI-Desktop 실행 모드에서 공식 확장 기능을 사용하세요.</Panel>
 return <div className="flex-1 overflow-auto p-4">
 <Panel className="p-4 mb-4">
 <h3 className="font-bold">공식 Session Orchestrator</h3>
 <p className="text-sm mt-2">원본 플러그인 설치 후 자연어로 병렬 작업을 지시할 수 있습니다. 설치할 때 저장소의 vendor/pi-session-orchestrator 폴더를 선택하세요. 원본 호스트의 권한 검토를 거칩니다.</p>
 <Button disabled={busy} onClick={()=>void act(async()=>{
  const r=await piInvoke('pluginLoadDev')
  if(r.canceled)return
  const review=r.review
  if(!review||review.id!=='pi.session-orchestrator')throw Error('공식 Session Orchestrator 폴더를 선택하세요.')
  if(!window.confirm(review.name+' '+review.version+'\n'+review.permissions.join('\n')+'\n위 권한을 허용하고 설치하시겠습니까?'))return
  await piInvoke('pluginLoadDevConfirm',{path:review.path,grantedPermissions:review.permissions})
 })}>원본 플러그인 설치 및 권한 검토</Button>
 <div className="flex gap-2 flex-wrap mt-3"><Button size="sm" disabled={busy} onClick={()=>void act(async()=>{const r=await piInvoke('pluginLoadDev');if(r.canceled)return;const review=r.review;if(!review)throw Error('권한 검토 결과 없음');if(confirm(review.name+'\n'+review.permissions.join('\n')+'\n설치 권한을 허용하시겠습니까?'))await piInvoke('pluginLoadDevConfirm',{path:review.path,grantedPermissions:review.permissions})})}>다른 개발 플러그인 설치</Button><Button size="sm" disabled={busy} onClick={()=>void act(()=>piInvoke('pluginInstallFromPackage'))}>패키지 설치</Button></div>
 {orchestrator&&<div className="mt-3 flex gap-2 items-center"><TextInput type="number" min={1} max={32} value={limit} onChange={e=>setLimit(e.target.value)}/><Button disabled={busy} onClick={()=>void act(async()=>{const n=Number(limit);if(!Number.isInteger(n)||n<1||n>32)throw Error('1~32 사이의 정수를 입력하세요.');await piInvoke('pluginSettingsSet',{id:orchestrator.id,settings:{maxConcurrentSessions:n}})})}>동시 작업 수 저장</Button></div>}
 </Panel><Notice message={error}/>
 {plugins.map(p=><Panel key={p.id} className="mb-2 p-3 flex items-center gap-3"><div className="flex-1"><strong>{p.name} {p.version}</strong><p className="text-xs">{p.status}{p.errorMessage?' · '+p.errorMessage:''}</p></div><Button disabled={busy} onClick={()=>void act(()=>piInvoke(p.enabled?'pluginDisable':'pluginEnable',p.id))}>{p.enabled?'비활성화':'활성화'}</Button><Button size="sm" disabled={busy} onClick={()=>void act(async()=>{const r=await piInvoke('pluginReload',p.id);if(r.review&&confirm(r.review.name+'\n'+r.review.permissions.join('\n')+'\n새 권한 허용?'))await piInvoke('pluginReloadConfirm',{id:p.id,grantedPermissions:r.review.permissions})})}>재로드</Button>{!p.bundled&&<Button size="sm" variant="danger" disabled={busy} onClick={()=>{if(confirm(p.name+' 삭제?'))void act(()=>piInvoke('pluginUninstall',p.id))}}>삭제</Button>}</Panel>)}
 </div>
}
