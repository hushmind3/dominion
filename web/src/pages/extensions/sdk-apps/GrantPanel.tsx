import {useRef,useState} from 'react'
import {del,post} from '../../../api'
import {useProviderModels} from '../../../hooks/useProviderModels'
import {useLocale} from '../../../i18n'
import {Action,FormField,Notice,useRemote} from '../../../components/UI'
import {Button,TextInput,SelectInput} from '../../../components/Primitives'
import {type Grant,endpoint} from './contracts'
import {ScopedConnectionTest} from './ScopedConnectionTest'

type Provider={id:string;name:string;kind?:string;enabled?:boolean;model?:string}
export function GrantPanel({appId,enabled,onRun}:{appId:string;enabled:boolean;onRun:(id:string)=>void}){
 const en=useLocale()==='en',grantPath=endpoint+'/'+encodeURIComponent(appId)+'/grant'
 const [opened,setOpened]=useState(false)
 const grant=useRemote<Grant|null>(opened?grantPath:null,null)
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
  <Button variant="ghost" disabled={busy} onClick={()=>{setOpened(v=>!v);setToken('')}}>{opened?(en?'Close credential settings':'인증 설정 닫기'):(en?'Scoped credentials':'앱별 인증키 관리')}</Button>
  {opened&&<div className="mt-2 grid gap-2">
   <p className="text-xs text-muted">{en?'Isolated chat only: no tools, owner memory, other app history or owner API access. Existing owner SDK tasks remain separate.':'제한형 인증키는 지정 모델의 독립 대화만 허용합니다. 도구·사용자 기억·다른 앱 기록·본체 관리 접근은 허용하지 않습니다.'}</p>
   <Notice message={error||grant.error||providers.error}/>
   {grant.loading?<p className="text-xs text-muted">{en?'Loading…':'불러오는 중…'}</p>:grant.value?<p className="text-xs">{grant.value.model} · {en?'Remaining requests':'남은 요청'} {grant.value.remainingRuns} · {grant.value.tokenBudget} tokens</p>:<p className="text-xs text-muted">{en?'No credential issued':'발급된 인증키 없음'}</p>}
   <FormField label={en?'Provider':'허용 제공자'}><SelectInput aria-label={en?'Allowed provider':'허용 제공자'} value={providerId} disabled={busy} onChange={e=>{setProviderId(e.target.value);setModel('')}}><option value="">{en?'Select provider':'제공자 선택'}</option>{available.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</SelectInput></FormField>
   <FormField label={en?'Model':'허용 모델'}><SelectInput aria-label={en?'Allowed model':'허용 모델'} value={model} disabled={busy||!provider||catalogue.loading} onChange={e=>setModel(e.target.value)}><option value="">{en?'Select model':'모델 선택'}</option>{models.map(m=><option key={m} value={m}>{m}</option>)}</SelectInput></FormField>
   <Notice message={catalogue.error}/>
   <div className="grid grid-cols-2 gap-2"><FormField label={en?'Tokens per request':'요청당 토큰 예산'}><TextInput type="number" min={1024} max={32768} value={budget} disabled={busy} onChange={e=>setBudget(e.target.value)}/></FormField>
   <FormField label={en?'Request allowance':'허용 요청 횟수'}><TextInput aria-label={en?'Request allowance':'허용 요청 횟수'} type="number" min={1} max={100} value={maxRuns} disabled={busy} onChange={e=>setMaxRuns(e.target.value)}/></FormField></div>
   <label className="flex items-center gap-2 text-xs"><input type="checkbox" checked={allowTasks} disabled={busy} onChange={e=>setAllowTasks(e.target.checked)}/>{en?'Allow task proposals (owner review required)':'에이전트 작업 제안 허용 (사용자 승인 필요)'}</label>
   {grant.value?.allowTaskRequests&&<p className="text-xs text-muted">{en?'Current key permits task proposals.':'현재 인증키는 작업 제안을 허용합니다.'}</p>}
   <div className="flex gap-2"><Action disabled={busy||!valid||grant.loading||Boolean(grant.error)} onClick={()=>{if(grant.value&&!confirm(en?'Rotate credential and reset request allowance?':'기존 인증키를 폐기하고 새 요청 한도를 발급할까요?'))return;void run(async()=>{const response=await post<{grant:Grant;token:string}>(grantPath,{providerId,model,tokenBudget:Number(budget),maxRuns:Number(maxRuns),allowTaskRequests:allowTasks});setToken(response.token)})}}>{grant.value?(en?'Rotate key':'키 재발급'):(en?'Issue key':'키 발급')}</Action>
   <Button variant="ghost" disabled={busy||!grant.value} onClick={()=>{if(confirm(en?'Revoke this credential?':'이 인증키를 폐기할까요?'))void run(async()=>{await del(grantPath)})}}>{en?'Revoke key':'키 폐기'}</Button></div>
   {!enabled&&<p className="text-xs text-muted">{en?'Enable the app before testing its connection.':'연결 시험은 앱을 활성화한 뒤 사용할 수 있습니다.'}</p>}
   {token&&<div className="rounded-lg border border-divider p-3"><p className="text-xs">{en?'Copy this key now. It will not be shown again.':'한 번만 표시되는 인증키입니다. 지금 복사해 외부 앱에 설정하세요.'}</p><TextInput aria-label={en?'One-time credential':'일회 표시 인증키'} readOnly value={token}/><Button variant="ghost" onClick={()=>setToken('')}>{en?'Hide key':'키 숨기기'}</Button><ScopedConnectionTest appId={appId} token={token} enabled={enabled&&!busy&&!grant.error&&Boolean(grant.value)} remaining={grant.value?.remainingRuns??0} onRun={onRun}/></div>}
  </div>}
 </div>
}
