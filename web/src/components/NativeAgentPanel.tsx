import {useEffect, useRef, useState} from 'react'
import {Check, Play, RefreshCw, ShieldAlert, Square, Sparkles} from 'lucide-react'
import {get, post, resolveApproval, type Provider} from '../api'
import {useLocale} from '../i18n'
import {useProviderModels} from '../hooks/useProviderModels'
import {matchesRefreshTarget,type RefreshScope} from '../refreshEvents'
import {ExecutionInsights} from './ExecutionInsights'
import {RunEventTimeline} from './RunEventTimeline'

type SdkState = {state: string; detail?: {call_id?: string; tool?: string}}
type SdkAction='approve'|'deny'|'cancel'|'resume'|'reconcile'|'steer'|'refresh'
type SdkRun = {
 actions?:Partial<Record<SdkAction,boolean>>; taskOutcome?:string; verified?:boolean; uncertainEffectCount?:number;
 id: string; status: string; instruction: string; answer?: string; error?: string; createdAt?:string; model?:string; sessionId?:string; runRef?:{executionId:string}; readOnly?:boolean; failureClass?:string|null;
 checkpoint?: {
  state?: SdkState; rounds?: number; toolCalls?: number; answer?: string; executionId?:string;
  usage?: {prompt_tokens?:number|null; completion_tokens?:number|null; cached_prompt_tokens?:number|null; estimated?:boolean};
  pendingCall?: {id:string; name:string; arguments:unknown} | null;
  events?: {kind:string; detail:unknown}[];
 } | null
}
const fmtTokens=(value?:number|null)=>typeof value==='number'&&Number.isFinite(value)?value.toLocaleString():'—'
const stateNames:Record<string,[string,string]>={
 queued:['대기 중','Queued'], running:['작업 진행 중','Working'],
 completed:['완료','Completed'], failed:['실패','Failed'],
 cancelled:['중단됨','Stopped'], exhausted:['실행 한도 도달','Limit reached'],
 awaiting_approval:['실행 승인 필요','Needs approval'],
 in_doubt:['수동 확인 필요','Needs manual review'],
 needs_review:['검증 결과 재확인 필요','Needs evidence review'],
 interrupted:['재개 필요','Resume required'], denied:['실행 거부됨','Denied']
}
export function NativeAgentPanel({providers,openRunId,onRunChanged}:{providers:Provider[];openRunId?:string;onRunChanged?:()=>void}){
 const locale=useLocale()
 const en=locale==='en'
 const [instruction,setInstruction]=useState('')
 const [providerId,setProviderId]=useState('')
 const [model,setModel]=useState('')
 const provider=providers.find(p=>p.id===providerId&&p.enabled!==false)
 const catalogue=useProviderModels(providerId)
 const modelIds=[...new Set([...(provider?.model?[provider.model]:[]),...catalogue.value.map(item=>item.id)])]
 const validSelection=(!providerId||Boolean(provider))&&(!model||modelIds.includes(model))
 const [verification,setVerification]=useState('')
 const [observation,setObservation]=useState('')
 const [run,setRun]=useState<SdkRun|null>(null)
 const [history,setHistory]=useState<SdkRun[]>([])
 const [historyOpen,setHistoryOpen]=useState(false)
 const [steering,setSteering]=useState('')
 const [notice,setNotice]=useState('')
 const selectionGeneration=useRef(0)
 const operationInFlight=useRef(false)
 const retryStart=useRef<{snapshot:string;key:string}|null>(null)
 const beginOperation=()=>{if(operationInFlight.current)return false;operationInFlight.current=true;++selectionGeneration.current;setBusy(true);return true}
 const endOperation=(generation:number)=>{
  // An obsolete owner request may resolve after the next owner has already
  // started another operation; it must not clear the new operation's busy flag.
  if(generation!==selectionGeneration.current)return
  operationInFlight.current=false;setBusy(false)
 }
 const selectHistory=async(id:string)=>{
  if(operationInFlight.current)return
  const selected=++selectionGeneration.current
  setError('');setNotice('');setSteering('');setObservation('')
  try{
   const current=await get<SdkRun>(`/api/sdk/runs/${encodeURIComponent(id)}`)
   if(selected===selectionGeneration.current)setRun(current)
  }catch(e){
   if(selected===selectionGeneration.current)setError((e as Error).message)
  }
 }
 useEffect(()=>{if(openRunId)void selectHistory(openRunId)},[openRunId])
 const [busy,setBusy]=useState(false)
 const [error,setError]=useState('')
 const refreshHistory=async()=>{
  const revision=selectionGeneration.current
  const list=await get<SdkRun[]>('/api/sdk/runs')
  if(revision===selectionGeneration.current)
   setHistory([...list].sort((a,b)=>(b.createdAt||'').localeCompare(a.createdAt||'')).slice(0,30))
  return list
 }
 useEffect(()=>{
  let alive=true
  const revision=selectionGeneration.current
  get<SdkRun[]>('/api/sdk/runs').then(list=>{
   if(!alive||revision!==selectionGeneration.current)return
   const sorted=[...list].sort((a,b)=>(b.createdAt||'').localeCompare(a.createdAt||''))
   setHistory(sorted.slice(0,30))
   if(sorted.length&&selectionGeneration.current===0)setRun(sorted[0])
  }).catch(e=>{if(alive&&revision===selectionGeneration.current)setError((e as Error).message)})
  return()=>{alive=false}
 },[])
 useEffect(()=>{
  const reset=()=>{
   ++selectionGeneration.current
   operationInFlight.current=false
   retryStart.current=null
   setRun(null);setHistory([]);setHistoryOpen(false)
   setInstruction('');setVerification('');setObservation('')
   setProviderId('');setModel('');setSteering('')
   setNotice('');setError('');setBusy(false)
   const revision=selectionGeneration.current
   // Rehydrate only the newly authenticated owner's SDK history.
   void get<SdkRun[]>('/api/sdk/runs').then(list=>{
    if(revision!==selectionGeneration.current)return
    const sorted=[...list].sort((a,b)=>(b.createdAt||'').localeCompare(a.createdAt||''))
    setHistory(sorted.slice(0,30))
    if(sorted.length)setRun(sorted[0])
   }).catch(error=>{
    if(revision===selectionGeneration.current)setError((error as Error).message)
   })
  }
  window.addEventListener('dominion-auth-changed',reset)
  return()=>window.removeEventListener('dominion-auth-changed',reset)
 },[])
 useEffect(()=>{
  if(!run?.id||busy||!run.actions?.cancel)return
  let alive=true,polling=false
  const controller=new AbortController()
  const selected=selectionGeneration.current
  const target=`/api/sdk/runs/${encodeURIComponent(run.id)}`
  const refresh=()=>{
   if(polling||operationInFlight.current||document.visibilityState==='hidden')return
   polling=true
   get<SdkRun>(target,controller.signal)
    .then(next=>{if(alive&&selected===selectionGeneration.current&&!operationInFlight.current)setRun(next)})
    .catch(e=>{if(alive&&selected===selectionGeneration.current&&!controller.signal.aborted)setError((e as Error).message)})
    .finally(()=>{polling=false})
  }
  const scoped=(event:Event)=>{
   if(matchesRefreshTarget(target,(event as CustomEvent<RefreshScope>).detail?.targets||[]))refresh()
  }
  const visible=()=>{if(document.visibilityState==='visible')refresh()}
  // Native runs have an event-driven invalidation; a slow timeout remains
  // for browsers that suspended an SSE connection in the background.
  const timer=setInterval(refresh,12000)
  window.addEventListener('dominion-data-change',scoped)
  window.addEventListener('dominion-refresh',refresh)
  document.addEventListener('visibilitychange',visible)
  return()=>{
   alive=false;controller.abort();clearInterval(timer)
   window.removeEventListener('dominion-data-change',scoped)
   window.removeEventListener('dominion-refresh',refresh)
   document.removeEventListener('visibilitychange',visible)
  }
 },[run?.id,run?.status,run?.actions?.cancel,busy])
 const start=async()=>{
  if(!instruction.trim()||!validSelection||!beginOperation())return
  const generation=selectionGeneration.current
  setError('')
  const request={instruction:instruction.trim(),providerId:providerId||undefined,model:model||undefined,verifyCommand:verification.trim()||undefined}
  const snapshot=JSON.stringify(request)
  if(retryStart.current?.snapshot!==snapshot)retryStart.current={snapshot,key:crypto.randomUUID()}
  try{
   const created=await post<SdkRun>('/api/sdk/runs',{...request,idempotencyKey:retryStart.current.key})
   if(generation!==selectionGeneration.current)return
   retryStart.current=null
   // beginOperation already owns this generation. Advancing it again would
   // make endOperation(generation) a no-op, permanently locking the panel
   // busy and preventing approval polling after starting a run.
   setRun(created);setHistoryOpen(false);setNotice('');onRunChanged?.()
   void refreshHistory().catch(()=>{})
  }catch(e){if(generation===selectionGeneration.current)setError((e as Error).message)}
  finally{endOperation(generation)}
 }
 const action=async(kind:'approve'|'deny'|'cancel'|'resume')=>{
  if(!run||!run.actions?.[kind]||!beginOperation())return
  const generation=selectionGeneration.current
  setError('')
  try{
   const call=run.checkpoint?.pendingCall
   if((kind==='approve'||kind==='deny')&&!call?.id)throw Error(en?'Missing approval details':'승인할 도구 정보를 찾지 못했습니다.')
   if(kind==='deny'){
    await resolveApproval(call!.id,false)
   }else{
    await post(`/api/sdk/runs/${encodeURIComponent(run.id)}/${kind}`,
     kind==='approve'?{callId:call!.id}:{})
   }
   const refreshed=await get<SdkRun>(`/api/sdk/runs/${encodeURIComponent(run.id)}`)
   if(generation!==selectionGeneration.current)return
   setRun(refreshed);onRunChanged?.();void refreshHistory().catch(()=>{})
  }catch(e){if(generation===selectionGeneration.current)setError((e as Error).message)}
  finally{endOperation(generation)}
 }
 const reconcile=async(applied:boolean)=>{
  if(!run?.actions?.reconcile||!observation.trim()||!beginOperation())return
  const generation=selectionGeneration.current
  setError('')
  try{
   const updated=await post<SdkRun>(`/api/sdk/runs/${encodeURIComponent(run.id)}/reconcile`,
    {applied,details:observation.trim()})
   if(generation!==selectionGeneration.current)return
   setRun(updated);setObservation('');onRunChanged?.();void refreshHistory().catch(()=>{})
  }catch(e){if(generation===selectionGeneration.current)setError((e as Error).message)}
  finally{endOperation(generation)}
 }
 const followUp=async()=>{
  if(!run?.actions?.steer||!steering.trim()||!beginOperation())return
  const generation=selectionGeneration.current
  setError('');setNotice('')
  try{
   await post(`/api/sdk/runs/${encodeURIComponent(run.id)}/steer`,{instruction:steering.trim(),mode:'append'})
   if(generation!==selectionGeneration.current)return
   const updated=await get<SdkRun>(`/api/sdk/runs/${encodeURIComponent(run.id)}`)
   if(generation!==selectionGeneration.current)return
   setSteering('');setNotice(en?'Instruction queued for the current run.':'현재 작업에 추가 지시를 전달했습니다.')
   setRun(updated);onRunChanged?.()
  }catch(e){if(generation===selectionGeneration.current)setError((e as Error).message)}
  finally{endOperation(generation)}
 }
 const status=run?.status||''
 const call=run?.checkpoint?.pendingCall
 const needsApproval=run?.actions?.approve && call
 const canRecheck=status==='needs_review'&&run?.failureClass==='completion_evidence_unavailable'
 const canResume=run?.actions?.resume===true
 const events=(run?.checkpoint?.events||[]).slice(-4)
 return <section className="mt-4 rounded-xl border border-divider bg-white">
  <div className="flex items-center gap-2 border-b border-[#F0EAE1] px-4 py-3">
   <Sparkles size={17} className="text-[#AF5B3A]"/>
   <div><h2 className="text-[13px] font-bold">{en?'Autonomous work':'자동 작업'}</h2>
    <p className="mt-0.5 text-[11px] text-[#8A8176]">{en?'Describe what you need. Dominion’s own Rust engine handles the steps.':'할 일을 말씀하시면 도미니언 Rust 엔진이 작업을 실행합니다.'}</p>
   </div>
  </div>
  <div className="border-b border-[#F0EAE1] px-4 py-2">
   <button type="button" onClick={()=>setHistoryOpen(v=>!v)} aria-expanded={historyOpen}
    className="flex w-full items-center justify-between text-[11px] text-[#6F675D]">
    <span>{en?'Previous SDK runs':'기존 SDK 실행 기록'} ({history.length})</span>
    {historyOpen?'▴':'▾'}
   </button>
   {historyOpen&&<div className="mt-2 max-h-44 space-y-1 overflow-y-auto">
    <button type="button" className="mb-1 text-[10px] underline" onClick={()=>void refreshHistory().catch(e=>setError((e as Error).message))}>{en?'Refresh history':'목록 새로고침'}</button>
    {history.map(item=><button type="button" key={item.id}
      aria-pressed={run?.id===item.id} disabled={busy} onClick={()=>void selectHistory(item.id)}
      className={'flex w-full items-center justify-between gap-2 rounded-lg px-3 py-2 text-left text-[11px] '+(run?.id===item.id?'bg-[#F7E8E1]':'bg-[#FAF7F1] hover:bg-[#F3EEE5]')}>
      <span className="min-w-0 flex-1 truncate">{item.instruction||item.id}</span>
      <span className="shrink-0 text-[#8A8176]">{item.status}</span>
     </button>)}
    {!history.length&&<p className="text-[11px] text-[#8A8176]">{en?'No previous runs':'이전 실행이 없습니다.'}</p>}
   </div>}
  </div>
  <div className="grid gap-3 p-4">
   <label className="text-[12px] font-semibold" htmlFor="sdk-goal">{en?'What would you like done?':'무엇을 해드릴까요?'}</label>
   <textarea id="sdk-goal" value={instruction} onChange={e=>setInstruction(e.target.value)}
    rows={3} maxLength={64000}
    placeholder={en?'Describe a task, such as inspecting a project or fixing an issue.':'프로젝트를 분석하거나 문제를 해결하는 등 필요한 작업을 적어주세요.'}
    className="w-full resize-y rounded-xl border border-divider bg-[#FCFBF9] p-3 text-[12px] outline-none focus:border-[#A36A4A]"/>
   <div className="flex flex-wrap items-end gap-3">
    <label className="flex min-w-44 flex-1 flex-col gap-1 text-[11px] text-[#746A5F]">
     {en?'AI provider':'AI 제공자'}
     <select id="sdk-provider" aria-label={en?'AI provider':'AI 제공자'} value={providerId} disabled={busy} onChange={e=>{setProviderId(e.target.value);setModel('')}}
      className="h-9 rounded-lg border border-divider bg-white px-3 text-[12px]">
      <option value="">{en?'Automatic selection':'자동 선택'}</option>
      {providers.filter(p=>p.enabled!==false).map(p=><option key={p.id} value={p.id}>{p.name}{p.model?` · ${p.model}`:''}</option>)}
     </select>
    </label>
    {providerId&&<label className="flex min-w-44 flex-1 flex-col gap-1 text-[11px] text-muted">
     {en?'AI model':'사용할 AI 모델'}
     <select id="sdk-model" aria-label={en?'AI model':'사용할 AI 모델'} value={model} onChange={e=>setModel(e.target.value)} disabled={busy||!provider||catalogue.loading}
      className="h-9 rounded-lg border border-divider bg-white px-3 text-[12px]">
      <option value="">{en?'Provider default':'제공자 기본 모델'}{provider?.model?' · '+provider.model:''}</option>
      {modelIds.map(id=><option key={id} value={id}>{id}</option>)}
      {model&&!modelIds.includes(model)&&<option value={model} disabled>{model} · {en?'Unavailable':'사용 불가'}</option>}
     </select>
     {catalogue.error&&<span role="status">{en?'Model list unavailable; the saved provider default is still available.':'모델 목록 조회 실패 · 저장된 기본 모델 사용 가능'} <button type="button" onClick={()=>void catalogue.reload()} className="underline">{en?'Retry':'재시도'}</button></span>}
    </label>}
    <button type="button" onClick={()=>void start()} disabled={busy||!instruction.trim()||!validSelection}
     className="flex h-9 items-center gap-2 rounded-lg bg-[#AE5337] px-4 text-[12px] font-semibold text-white disabled:opacity-40">
     <Play size={14}/>{busy?(en?'Please wait…':'처리 중…'):(en?'Start task':'작업 시작')}
    </button>
   </div>
   <details className="text-[11px] text-[#746A5F]">
    <summary className="cursor-pointer select-none">{en?'Optional: verify the result with a command':'선택 사항: 명령어로 결과 검증'}</summary>
    <label className="mt-2 block" htmlFor="sdk-verify">
     {en?'Verification command (runs after the agent finishes)':'검증 명령어 (작업 결과를 확인할 때 실행)'}
    </label>
    <input id="sdk-verify" value={verification} onChange={e=>setVerification(e.target.value)}
     maxLength={2048} placeholder="cargo test"
     className="mt-1 h-9 w-full rounded-lg border border-divider px-3 text-[12px]"/>
   </details>
   {error&&<p role="alert" className="rounded-lg bg-[#FFF3EE] p-3 text-[11px] text-[#A54027]">{error}</p>}
   {run&&<div className="rounded-xl border border-divider bg-[#FCFBF9] p-3">
    <div className="flex flex-wrap items-center justify-between gap-2">
     <strong className="text-[12px]">{en?stateNames[status]?.[1]||status:stateNames[status]?.[0]||status}</strong>
     <span className="text-[11px] text-[#82796D]">{run.checkpoint?.rounds??0} {en?'rounds':'회 판단'} · {run.checkpoint?.toolCalls??0} {en?'actions':'회 도구 실행'}</span>
    {run.checkpoint?.usage&&<p className="mt-2 text-[11px] text-[#82796D]">
     {run.checkpoint.usage.estimated?(en?'Estimated tokens':'추정 토큰'):(en?'Token usage':'토큰 사용량')}: {fmtTokens(run.checkpoint.usage.prompt_tokens)} {en?'input':'입력'} · {fmtTokens(run.checkpoint.usage.completion_tokens)} {en?'output':'출력'} · {fmtTokens(run.checkpoint.usage.cached_prompt_tokens)} {en?'cached input':'캐시 입력'}
    </p>}
    </div>
    <p className="mt-2 line-clamp-2 text-[11px] text-[#766F67]">{run.instruction}</p>
    {(status==='completed'||run.taskOutcome)&&<p className="mt-2 text-[11px] text-muted">{run.verified===true?(en?'Verified outcome':'검증된 작업 결과'):(en?'Outcome not verified':'작업 결과 미검증')}{run.taskOutcome?' · '+run.taskOutcome:''}</p>}
    {status==='in_doubt'&&!run.actions?.reconcile&&<p role="status" className="mt-2 text-[11px] text-amber-700">{en?'Manual reconciliation is not currently available. Review the execution evidence.':'현재 수동 복구가 가능한 상태가 아닙니다. 실행 증거를 확인하세요.'} ({run.uncertainEffectCount??0})</p>}
    {events.length>0&&<div className="mt-3 space-y-1 border-t border-divider pt-2">
     {events.map((event,i)=><p key={i} className="text-[11px] text-[#82796D]">
      {event.kind==='tool_started'?(en?'Running tool':'도구 실행'):
       event.kind==='model_started'?(en?'Model is working':'모델 판단 중'):
       event.kind==='verified'?(en?'Result verification':'결과 검증'):event.kind}
     </p>)}
    </div>}
    {needsApproval&&<div className="mt-3 rounded-lg border border-[#E5C4AB] bg-white p-3">
     <div className="flex items-center gap-2 text-[12px] font-semibold"><ShieldAlert size={16}/>
      {en?'Review before allowing this action':'아래 작업을 확인하고 승인하세요'}
     </div>
     <div className="mt-2 text-[11px] font-semibold">{call.name}</div>
     <pre className="mt-2 max-h-56 overflow-auto whitespace-pre-wrap break-all rounded-lg bg-[#F5F2EE] p-3 text-[11px]">{JSON.stringify(call.arguments,null,2)}</pre>
     <button type="button" disabled={busy} onClick={()=>void action('approve')}
      className="mt-3 flex items-center gap-2 rounded-lg bg-[#A4583E] px-3 py-2 text-[11px] font-semibold text-white">
      <Check size={14}/>{en?'Approve this action only':'이 작업 1회 승인'}
     </button>
     <button type="button" disabled={busy} onClick={()=>void action('deny')}
      className="ml-2 mt-3 rounded-lg border border-rose-200 px-3 py-2 text-[11px] font-semibold text-rose-700 disabled:opacity-50">
      {en?'Reject this action':'이 작업 거절'}
     </button>
    </div>}
    {run.answer||run.checkpoint?.answer?<div className="mt-3 whitespace-pre-wrap break-words border-t border-divider pt-3 text-[12px]">{run.answer||run.checkpoint?.answer}</div>:null}
    {run.error&&<p className="mt-2 text-[11px] text-[#A54027]">{run.error}</p>}
    {notice&&<p role="status" className="mt-2 text-[11px] text-emerald-700">{notice}</p>}
    {run.actions?.steer&&<form onSubmit={event=>{event.preventDefault();void followUp()}} className="mt-3 flex flex-wrap gap-2">
     <input type="text" maxLength={4000} value={steering} disabled={busy} onChange={e=>setSteering(e.target.value)}
      aria-label={en?'Steer current task':'실행 중 추가 지시'} placeholder={en?'Add a follow-up instruction…':'진행 중인 작업에 추가 지시…'}
      className="min-w-40 flex-1 rounded-lg border border-divider bg-white px-3 py-2 text-[11px]"/>
     <button type="submit" disabled={busy||!steering.trim()} className="rounded-lg border border-[#D9BAA6] px-3 py-2 text-[11px] text-[#A4583E] disabled:opacity-40">{en?'Submit':'전달'}</button>
    </form>}
    {(run.runRef?.executionId||run.checkpoint?.executionId)&&<>
      <ExecutionInsights executionId={(run.runRef?.executionId||run.checkpoint?.executionId)!} compact/>
      <RunEventTimeline executionId={(run.runRef?.executionId||run.checkpoint?.executionId)!}/>
    </>}
    <div className="mt-3 flex flex-wrap gap-2">
     <button type="button" disabled={busy} onClick={()=>void selectHistory(run.id)} className="flex items-center gap-1 rounded-lg border border-divider px-3 py-2 text-[11px]"><RefreshCw size={13}/>{en?'Refresh run':'실행 상태 새로고침'}</button>
     {run.actions?.cancel&&<button type="button" disabled={busy} onClick={()=>void action('cancel')} className="flex items-center gap-1 rounded-lg border border-divider px-3 py-2 text-[11px]">
      <Square size={13}/>{en?'Stop':'중단'}
     </button>}
     {canResume&&<button type="button" disabled={busy} onClick={()=>void action('resume')} className="flex items-center gap-1 rounded-lg border border-divider px-3 py-2 text-[11px]">
      <RefreshCw size={13}/>{canRecheck?(en?'Recheck completion evidence':'완료 증거 재확인'):(en?'Resume':'재개')}
     </button>}
    </div>
    {run.actions?.reconcile&&<div className="mt-3 rounded-lg border border-[#E5C4AB] bg-white p-3">
     <p className="text-[11px] text-[#A54027]">
      {en?'The interrupted tool may have changed files. Inspect the workspace before continuing.':'중단 직전 도구가 파일을 변경했을 수 있습니다. 실제 상태를 확인한 뒤 기록하세요.'}
     </p>
     <label htmlFor="sdk-observation" className="mt-3 block text-[11px] font-semibold">
      {en?'What did you observe?':'확인한 작업 결과'}
     </label>
     <textarea id="sdk-observation" rows={2} maxLength={8192}
      value={observation} onChange={e=>setObservation(e.target.value)}
      placeholder={en?'Describe the files or outcomes you inspected.':'실제로 확인한 파일 상태나 실행 결과를 입력하세요.'}
      className="mt-1 w-full rounded-lg border border-divider p-2 text-[11px]" />
     <div className="mt-2 flex flex-wrap gap-2">
      <button type="button" disabled={busy||!observation.trim()} onClick={()=>void reconcile(true)}
       className="rounded-lg border border-divider px-3 py-2 text-[11px] disabled:opacity-40">
       {en?'Effect already applied':'변경이 적용됐음'}
      </button>
      <button type="button" disabled={busy||!observation.trim()} onClick={()=>void reconcile(false)}
       className="rounded-lg border border-divider px-3 py-2 text-[11px] disabled:opacity-40">
       {en?'Effect not applied':'변경이 적용되지 않았음'}
      </button>
     </div>
    </div>}
   </div>}
  </div>
 </section>
}
