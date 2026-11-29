import {useRef,useState} from 'react'
import {useLocale} from '../../../i18n'
import {Notice,refresh} from '../../../components/UI'
import {Button,TextArea} from '../../../components/Primitives'
import {endpoint} from './contracts'

export function ScopedConnectionTest({appId,token,enabled,remaining,onRun}:{appId:string;token:string;enabled:boolean;remaining:number;onRun:(id:string)=>void}){
 const en=useLocale()==='en'
 const [instruction,setInstruction]=useState(en?'Reply with OK.':'연결되었습니다라고 답해주세요.')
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
  <strong className="text-xs">{en?'Test external connection':'외부 앱 연결 시험'}</strong>
  <p className="text-xs text-muted">{en?'Uses one request from this key and the selected model. No owner credential is sent.':'이 인증키로 실제 모델을 호출합니다. 요청 1회가 차감되며 관리자 인증키는 전송하지 않습니다.'}</p>
  <TextArea aria-label={en?'Test message':'연결 시험 메시지'} value={instruction} disabled={busy||!enabled} onChange={e=>{setInstruction(e.target.value);setSubmitted('')}}/>
  <Button disabled={!canSubmit||busy||!instruction.trim()||Boolean(submitted)} onClick={()=>void submit()}>{busy?(en?'Submitting…':'요청 중…'):replay?(en?'Retry same request':'같은 요청 다시 확인'):(en?'Send test request':'연결 시험 보내기')}</Button>
  {enabled&&remaining===0&&!submitted&&<p className="text-xs text-muted">{replay?(en?'No allowance remains. Retrying the same receipt will not create a new request.':'남은 횟수는 0회입니다. 같은 요청의 접수 기록만 다시 확인할 수 있습니다.'):(en?'Request allowance exhausted.':'허용 요청 횟수를 모두 사용했습니다.')}</p>}
  <Notice message={error}/>
  {submitted&&<p role="status" className="text-xs">{en?'Request accepted. See run history for the actual response.':'요청이 접수됐습니다. 아래 실행 기록에서 실제 응답을 확인하세요.'}</p>}
 </div>
}
