import {useEffect,useState} from 'react'
import {post} from '../../../api'
import {useLocale} from '../../../i18n'
import {Action,Notice,StateTag,useRemote} from '../../../components/UI'
import {Button} from '../../../components/Primitives'
import {endpoint,labels} from './contracts'

type HistoryRow={id:string;status:string;model?:string;instruction?:string;createdAt?:string;scoped:boolean;taskOutcome?:string;verified?:boolean}
type RunDetail=HistoryRow&{answer?:string;error?:string;actions?:{cancel?:boolean;approve?:boolean;deny?:boolean};checkpoint?:{pendingCall?:{id:string;name:string;arguments:unknown}|null}}
export function AppRunHistory({appId,selected,onSelect}:{appId:string;selected:string;onSelect:(id:string)=>void}){
 const en=useLocale()==='en',path=endpoint+'/'+encodeURIComponent(appId)+'/history'
 const [opened,setOpened]=useState(false),[error,setError]=useState(''),[busy,setBusy]=useState(false)
 useEffect(()=>{if(selected)setOpened(true)},[selected])
 const history=useRemote<HistoryRow[]>(opened?path:null,[])
 const detail=useRemote<RunDetail|null>(opened&&selected?'/api/sdk/runs/'+encodeURIComponent(selected):null,null)
 const status=(value:string)=>en?value:(labels[value]||value)
 const live=Boolean(detail.value&&['queued','running','awaiting_approval'].includes(detail.value.status))
 useEffect(()=>{if(!opened||!live)return;const timer=window.setInterval(()=>void detail.reload(),2000);return()=>window.clearInterval(timer)},[opened,live,detail.reload])
 const pending=detail.value?.checkpoint?.pendingCall
 const decide=async(allow:boolean)=>{
  if(busy||!pending||!(allow?detail.value?.actions?.approve:detail.value?.actions?.deny))return
  setBusy(true);setError('')
  try{
   if(allow)await post('/api/sdk/runs/'+encodeURIComponent(selected)+'/approve',{callId:pending.id})
   else await post('/api/sdk/runs/'+encodeURIComponent(selected)+'/deny',{callId:pending.id})
   await Promise.all([history.reload(),detail.reload()])
  }catch(e){setError((e as Error).message)}finally{setBusy(false)}
 }
 const cancel=async()=>{
  if(!detail.value?.actions?.cancel||busy||!confirm(en?'Cancel this run?':'이 작업을 취소할까요?'))return
  setBusy(true);setError('')
  try{await post('/api/sdk/runs/'+encodeURIComponent(selected)+'/cancel',{});await Promise.all([history.reload(),detail.reload()])}
  catch(e){setError((e as Error).message)}finally{setBusy(false)}
 }
 return <div className="w-full border-t border-divider pt-2">
  <div className="flex flex-wrap items-center gap-2"><Button variant="ghost" onClick={()=>{if(opened)onSelect('');setOpened(!opened)}}>{opened?(en?'Close run history':'실행 기록 닫기'):(en?'Run history':'앱 실행 기록')}</Button>
  {opened&&<Button variant="ghost" disabled={history.loading||detail.loading} onClick={()=>void Promise.all([history.reload(),detail.reload()])}>{en?'Refresh':'기록 새로고침'}</Button>}</div>
  {opened&&<div className="mt-2 grid gap-3">
   <Notice message={error||history.error||detail.error}/>
   <p className="text-xs text-muted">{en?'Latest 40 requests for this app. Select a run for its live result.':'이 앱의 최근 40개 요청입니다. 작업을 선택하면 실제 결과와 상태를 확인할 수 있습니다.'}</p>
   {history.loading?<p role="status" className="text-xs text-muted">{en?'Loading…':'기록 불러오는 중…'}</p>:!history.error&&!history.value.length?<p className="text-xs text-muted">{en?'No runs yet.':'아직 실행 기록이 없습니다.'}</p>:null}
   <div className="grid max-h-72 gap-1 overflow-y-auto">{history.value.map(row=><button type="button" key={row.id} aria-pressed={selected===row.id} className={'min-w-0 rounded-lg border p-2 text-left '+(selected===row.id?'border-current bg-surface':'border-divider')} onClick={()=>{setError('');onSelect(row.id)}}>
    <div className="flex flex-wrap items-center gap-2"><StateTag online={row.status==='completed'}>{status(row.status)}</StateTag><span className="text-xs text-muted">{row.scoped?(en?'Restricted app':'제한형 앱'):(en?'Owner SDK':'관리자 SDK')} · {row.model||'—'}</span></div>
    <p className="mt-1 truncate text-sm">{row.instruction||row.id}</p><p className="text-xs text-muted">{row.createdAt||''}</p>
   </button>)}</div>
   {selected&&detail.loading&&<p role="status" className="text-xs text-muted">{en?'Loading result…':'결과 불러오는 중…'}</p>}
   {detail.value&&<div className="grid gap-2 rounded-lg border border-divider p-3">
    <div className="flex flex-wrap items-center gap-2"><strong>{en?'Run result':'실행 결과'}</strong><StateTag online={detail.value.status==='completed'}>{status(detail.value.status)}</StateTag><span className="text-xs text-muted">{detail.value.verified===true?(en?'Verified':'검증 완료'):(en?'Not verified':'검증되지 않음')}</span></div>
    <p className="break-all text-xs text-muted">{detail.value.id}</p>
    {detail.value.answer&&<pre className="max-h-64 overflow-auto whitespace-pre-wrap break-words text-sm">{detail.value.answer}</pre>}
    <Notice message={detail.value.error||''}/>
    {pending&&(detail.value.actions?.approve||detail.value.actions?.deny)&&<div className="grid gap-2 rounded-lg border border-divider p-3">
     <strong>{en?'Tool approval required':'도구 실행 승인 필요'}</strong><p className="text-xs">{pending.name}</p><pre className="max-h-48 overflow-auto whitespace-pre-wrap break-words text-xs">{JSON.stringify(pending.arguments,null,2)}</pre>
     <div className="flex gap-2"><Action disabled={busy||!detail.value.actions?.approve} onClick={()=>void decide(true)}>{en?'Approve tool once':'도구 1회 승인'}</Action><Button disabled={busy||!detail.value.actions?.deny} onClick={()=>void decide(false)}>{en?'Deny tool':'도구 거절'}</Button></div>
    </div>}
    {detail.value.actions?.cancel&&<Button disabled={busy} onClick={()=>void cancel()}>{en?'Cancel run':'실행 취소'}</Button>}
   </div>}
  </div>}
 </div>
}
