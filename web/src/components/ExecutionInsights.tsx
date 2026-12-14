import {useState} from 'react'
import {toolLabel,toolDescription} from '../toolPresentation'
import {statusLabel} from './StatusPill'
import {ExecutionDecisionDetails} from './ExecutionDecisionDetails'
import {Activity,ChevronDown,ChevronRight,LoaderCircle} from 'lucide-react'
import {useLocale,t} from '../i18n'
import {useRemote} from './UI'
import {Button} from './Primitives'
import {RunEventTimeline} from './RunEventTimeline'

type ModelCallUsage = {
 completedCallIndex?:number;
 promptTokens?:number|null;
 cachedPromptTokens?:number|null;
 newPromptTokens?:number|null;
 outputTokens?:number|null;
 estimatedPromptTokens?:number|null;
 estimatedOutputTokens?:number|null;
 usageExact?:boolean;
 providerId?:string;
 model?:string;
 workingView?:{rebaseReason?:string};
}
type InputContext = {
 policy?:string;
 systemTokens?:number|null;
 retrievalTokens?:number|null;
 historyTokens?:number|null;
 toolSchemaTokens?:number|null;
 totalInputTokens?:number|null;
 reservedOutputTokens?:number|null;
 requiredOverBudget?:boolean;
 providerPromptTokens?:number|null;
 providerCachedPromptTokens?:number|null;
 providerNewPromptTokens?:number|null;
 providerOutputTokens?:number|null;
 providerContextTokens?:number|null;
 modelCallUsage?:ModelCallUsage[];
}
type ExecutionEvidence = {
 id:string;status?:string;contextPolicy?:string;
 modelCalls?:number;toolCalls?:number;tokens?:number;
 discoveredTools?:string[];inputContext?:InputContext;
 modelAccounting?:{
  usageComplete?:boolean;tokenScope?:string;primaryTokens?:number|null;
  auxiliaryObservedTokens?:number|null;observedTotalTokens?:number|null;
  auxiliaryLogicalCalls?:number|null;primaryCalls?:number|null;reason?:string|null;
 };
 taskOutcome?:string|null;verified?:boolean;acceptancePassed?:boolean;
 failureClass?:string|null;reason?:string|null;
}
const contextReason=(value?:string)=>({initial:'첫 요청',contract_changed:'대화 지침 또는 도구 구성 변경',private_context_changed:'참고 문맥 변경',private_light_chat_reset:'짧은 인사에 필요한 문맥만 사용',context_evidence_changed:'기억·근거 갱신',source_changed:'이전 메시지 변경',transcript_reset:'대화 기록 갱신',concurrent_commit:'동시에 진행된 대화 반영',owner_state_proof_missing:'사용자 지침의 근거 재확인',room_snapshot_rotated:'그룹 작업 상태 갱신'} as Record<string,string>)[value||'']||'문맥 재구성'
const outcomeText=(value?:string|null)=>({answered_unverified:'답변 완료 · 별도 성공 판정 없음',failed:'실행 실패',cancelled:'중단됨',in_doubt:'실행 결과 확인 필요'} as Record<string,string>)[value||'']||'검증 결과 확인 필요'
const fmt=(value?:number|null):string=>
 typeof value==='number'&&Number.isFinite(value)?value.toLocaleString():'—'

/** Shared, closed-by-default activity detail for private and group conversation. */
export function ToolActivity({calls,executionId,actor}:{calls:{id?:string;name?:string;function?:{name?:string}}[];executionId?:string;actor?:string}){
 useLocale()
 const [expanded,setExpanded]=useState(false)
 return <details onToggle={event=>{if(event.target===event.currentTarget)setExpanded(event.currentTarget.open)}} data-tool-activity className="group/activity my-1 min-w-0 text-ui-xs text-muted">
  <summary className="inline-flex min-h-11 sm:min-h-8 cursor-pointer list-none items-center gap-1.5 rounded-lg px-2 hover:bg-surface-warm focus-visible:outline focus-visible:outline-2 focus-visible:outline-brand">
   <ChevronRight size={13} className="transition-transform group-open/activity:rotate-90 motion-reduce:transition-none"/>
   {actor&&<span className="font-medium">{actor} · </span>}{t('chat.activitySummary',{count:calls.length})}
  </summary>
  {expanded&&<div className="space-y-2 pl-6 pb-2">
   {calls.map((call,index)=><div key={call.id||index}><strong className="font-medium text-ink-soft">{toolLabel(call.function?.name||call.name)}</strong><p className="mt-1">{toolDescription(call.function?.name||call.name)}</p></div>)}
   {executionId&&<ExecutionInsights executionId={executionId} compact/>}
  </div>}
 </details>
}

/** Inspect durable, provider-linked evidence on demand. Closed transcript
 * messages do not issue HTTP requests; this is not a second execution path. */
export function ExecutionInsights({executionId,compact=false}:{executionId:string;compact?:boolean}){
 const locale=useLocale()
 const en=locale==='en'
 const [open,setOpen]=useState(false)
 const [showDiagnostics,setShowDiagnostics]=useState(false)
 const remote=useRemote<ExecutionEvidence|null>(
  open?'/api/executions/'+encodeURIComponent(executionId):null,null)
 const record=remote.value
 const ctx=record?.inputContext
 const calls=Array.isArray(ctx?.modelCallUsage)?ctx.modelCallUsage:[]
 const first=calls[0]
 const firstPrompt=first?.usageExact?first.promptTokens:
  first?.estimatedPromptTokens??ctx?.totalInputTokens
 const schemaCount=record?.discoveredTools?.length
 const accounting=record?.modelAccounting
 const exactCalls=calls.filter(call=>call.usageExact===true).length
 const estimatedCalls=calls.filter(call=>call.usageExact===false).length
 const totalCalls=calls.length
 const exactAggregate=totalCalls>0&&estimatedCalls===0&&exactCalls===totalCalls
 const cached=ctx?.providerCachedPromptTokens
 const promptTotal=ctx?.providerPromptTokens
 const outputTotal=ctx?.providerOutputTokens
 const uncached=ctx?.providerNewPromptTokens
 const cachePercent=typeof cached==='number'&&typeof promptTotal==='number'&&promptTotal>0&&cached>=0&&cached<=promptTotal?(100*cached/promptTotal).toFixed(1):undefined
 const verified=record?.verified===true||record?.taskOutcome==='succeeded'
 // Older finalizers classified ordinary, completed replies as execution_error.
 // Do not turn that stale learning label into a red failure on the read-only UI.
 const legacyNormalReply=record?.status==='completed' &&
  (record?.taskOutcome==='answered_unverified'||record?.taskOutcome==='succeeded')
 const visibleFailureClass=legacyNormalReply?null:record?.failureClass
 const entries=[
  [en?'System':'시스템',ctx?.systemTokens],
  [en?'Past conversation':'이전 대화',ctx?.historyTokens],
  [en?'Retrieved context':'검색된 기억·자료',ctx?.retrievalTokens],
  [en?'Tool schemas':'도구 스키마',ctx?.toolSchemaTokens],
  [en?'Reserved output':'출력 예약',ctx?.reservedOutputTokens],
 ] as const
 return <div data-execution-insights className={'min-w-0 max-w-full '+(open?'basis-full w-full ':'')+(compact?'mt-1':'mt-3')}>
  <button type="button" aria-expanded={open}
   onClick={()=>setOpen(v=>!v)}
   className="inline-flex min-h-9 items-center gap-1.5 rounded-lg px-2 py-1 text-ui-tiny font-medium text-muted hover:bg-surface-warm focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-brand-warm">
   <Activity size={13}/>
   {en?'Usage & activity':'사용량·작업 내역'}
   {open?<ChevronDown size={13}/>:<ChevronRight size={13}/>}
  </button>
  {open&&<div className="mt-2 min-w-0 break-words rounded-xl border border-divider bg-surface-muted p-3 text-ui-tiny text-ink-muted">
   {remote.loading?<p role="status" className="flex items-center gap-2"><LoaderCircle className="animate-spin" size={13}/>{en?'Loading execution…':'실행 기록을 불러오는 중…'}</p>:
   remote.error?<div role="alert"><p className="break-words text-status-danger">{remote.error}</p>
     <button type="button" className="mt-2 underline" onClick={()=>void remote.reload()}>{en?'Retry':'다시 시도'}</button></div>:
   !record?<p>{en?'No execution record available.':'연결된 실행 기록이 없습니다.'}</p>:
   <>
    <details className="min-w-0">
    <summary className="min-h-8 cursor-pointer text-ui-xs font-medium">{en?'Input composition estimates':'입력 구성 · 추정치'}</summary>
    <div className="flex min-w-0 flex-wrap items-center justify-between gap-2">
     <strong className="text-ui-xs text-ink-soft">{en?'Request footprint':'요청 구성'}</strong>
     <span className="text-ui-micro text-muted">{statusLabel(record.status)||'—'}</span>
    </div>
    <div className="mt-3 grid grid-cols-1 gap-2 min-[420px]:grid-cols-3">
     <div className="rounded-lg border border-divider-soft bg-surface-raised p-2"><span className="block text-muted">{en?'First input':'첫 입력'}</span><strong className="mt-1 block text-ui-base">{fmt(firstPrompt)}</strong><small>{first?.usageExact?(en?'Provider-reported':'공급자 실측'):(en?'Estimated':'추정')}</small></div>
     <div className="rounded-lg border border-divider-soft bg-surface-raised p-2"><span className="block text-muted">{en?'Model calls':'모델 호출'}</span><strong className="mt-1 block text-ui-base">{fmt(record.modelCalls)}</strong><small>{en?'This execution':'현재 실행'}</small></div>
     <div className="rounded-lg border border-divider-soft bg-surface-raised p-2"><span className="block text-muted">{en?'Exposed tools':'노출된 도구'}</span><strong className="mt-1 block text-ui-base">{fmt(schemaCount)}</strong><small>{en?'Available schemas':'모델 공개 스키마'}</small></div>
    </div>
    <div className="mt-3 grid grid-cols-2 gap-x-4 gap-y-1 rounded-lg bg-surface-raised p-3 sm:grid-cols-3">
     {entries.map(([label,value])=><div key={label} className="flex min-w-0 justify-between gap-2 border-b border-surface-warm py-1">
      <span className="truncate text-muted">{label}</span><strong className="shrink-0">{fmt(value)}</strong>
     </div>)}
    </div>
    </details>
    <div className="mt-3 min-w-0 rounded-lg border border-divider-soft bg-surface-raised p-3">
     <div className="flex flex-wrap items-center justify-between gap-2">
      <strong className="text-ui-tiny text-ink-soft">{en?'Model token accounting':'모델별 사용량'}</strong>
      <span className={'rounded-md px-2 py-0.5 text-ui-micro '+(exactAggregate?'bg-status-success-surface text-status-success':'bg-surface-warm text-muted')}>
       {exactAggregate?(en?'Provider measured':'전부 공급자 실측'):estimatedCalls>0?(en?'Includes estimates':'추정값 포함'):(en?'Measurement unavailable':'실측 여부 미상')}
      </span>
     </div>
     {cachePercent!==undefined&&<p className="mt-2 text-ui-xs">{en?'Input reused from cache':'입력 중 캐시 재사용'} <strong>{cachePercent}%</strong></p>}
     <div className="mt-2 grid grid-cols-2 gap-2 text-ui-tiny sm:grid-cols-4">
      <div><small className="block text-muted">{en?'Input total':'입력 합계'}</small><strong>{fmt(promptTotal)}</strong></div>
      <div><small className="block text-muted">{en?'Cached input':'캐시 입력'}</small><strong>{fmt(cached)}</strong></div>
      <div><small className="block text-muted">{en?'New input':'신규 입력'}</small><strong>{fmt(uncached)}</strong></div>
      <div><small className="block text-muted">{en?'Output total':'출력 합계'}</small><strong>{fmt(outputTotal)}</strong></div>
     </div>
     <p className="mt-2 text-ui-micro text-muted">{en?'Provider calls measured':'공급자 실측 호출'} {exactCalls} / {totalCalls} · {en?'Estimated calls':'추정 호출'} {estimatedCalls}</p>
     {accounting&&<div className="mt-2 flex flex-wrap gap-3 border-t border-divider-soft pt-2 text-ui-micro">
      <span>{en?'Primary tokens':'주 모델 토큰'}: {fmt(accounting.primaryTokens)}</span>
      <span>{en?'Auxiliary tokens':'보조 모델 토큰'}: {fmt(accounting.auxiliaryObservedTokens)}</span>
      <span>{en?'Total observed':'기록된 전체'}: {fmt(accounting.observedTotalTokens)}</span>
      <span>{accounting.usageComplete?(en?'Complete receipt coverage':'호출 기록 완비'):(en?'Partial receipt coverage':'호출 기록 일부 누락')}</span>
     </div>}
     <p className="mt-2 text-ui-micro text-muted">{en
      ?'KRW cost: unavailable without an attributable provider price. No price is fabricated.'
      :'원화 비용: 호출별 공급자 단가가 연결되지 않아 표시하지 않습니다. 임의 비용은 계산하지 않습니다.'}</p>
    </div>
    {(record.taskOutcome||record.reason||visibleFailureClass)&&<div className="mt-3 rounded-lg border border-divider-soft bg-surface-raised p-3 text-ui-tiny">
     <strong>{en?'Execution verification':'실행 검증·결과'}</strong>
     <div className="mt-1 flex flex-wrap gap-2">
      <span className={'rounded border px-2 py-0.5 '+(verified?'border-status-success/30 bg-status-success-surface text-status-success':'border-status-warning/40 bg-status-warning-surface text-status-warning-ink')}>{verified?(en?'Verified success':'성공 검증'):outcomeText(record.taskOutcome)}</span>
      {record.acceptancePassed===true&&<span>{en?'Acceptance checks passed':'수락 조건 통과'}</span>}
     </div>
     {visibleFailureClass&&<p className="mt-1 text-status-danger">{visibleFailureClass}</p>}
     {record.reason&&<p className="mt-1 break-words text-status-danger">{record.reason}</p>}
    </div>}
    <p className="mt-2 text-ui-micro !leading-4 text-muted">{en
      ?'Breakdown values are pre-send estimates. Per-call values use provider reports when available; cache misses are never inferred from missing data.'
      :'구성별 숫자는 전송 전 추정치입니다. 호출별 수치는 가능한 경우 공급자 실측값을 사용하며, 캐시 정보가 없으면 0으로 표시하지 않습니다.'}</p>
    {ctx?.requiredOverBudget&&<p className="mt-2 text-ui-micro text-status-warning-ink">{en?'Pre-send compiler estimated a capacity overflow; the provider wire is checked separately.':'컨텍스트 컴파일 단계에서 한도 초과가 추정됐습니다. 실제 전송 요청은 별도로 검사합니다.'}</p>}
    <div className="mt-3 min-w-0">
     <Button variant="ghost" size="sm" aria-expanded={showDiagnostics} onClick={()=>setShowDiagnostics(value=>!value)}>{en?'Technical diagnostics':'내부 진단 기록'} {showDiagnostics?<ChevronDown size={13}/>:<ChevronRight size={13}/>}</Button>
     {showDiagnostics&&<div className="min-w-0 break-all"><ExecutionDecisionDetails record={record}/></div>}
    </div>
    {calls.length>0&&<div className="mt-3 border-t border-divider pt-2">
     <strong>{en?'Model call ledger':'모델 호출별 사용량'}</strong>
     <div className="mt-2 max-h-40 space-y-1 overflow-y-auto">
      {calls.map((call,index)=>{
       const providerInput=call.usageExact?call.promptTokens:call.estimatedPromptTokens
       const providerOutput=call.usageExact?call.outputTokens:call.estimatedOutputTokens
       return <div key={index} className="flex flex-wrap justify-between gap-2 rounded-lg bg-surface-raised px-2 py-1.5">
        <span>{call.model||(en?'Unknown model':'모델 정보 없음')} · {en?'Call':'호출'} {call.completedCallIndex??index+1} · {call.usageExact?(en?'Measured':'실측'):(en?'Estimated':'추정')}</span>
        <span>{en?'Input':'입력'} {fmt(providerInput)} · {en?'Cache':'캐시'} {fmt(call.cachedPromptTokens)} · {en?'Output':'출력'} {fmt(providerOutput)}</span>
        {call.cachedPromptTokens===0&&call.workingView?.rebaseReason&&<span className="basis-full text-muted">요청 문맥: {contextReason(call.workingView.rebaseReason)}</span>}
       </div>
      })}
     </div>
    </div>}
   </>}
  </div>}
 </div>
}

/** One closed record row: usage evidence and event replay live behind a
 * single toggle instead of stacking two panels on every surface. */
export function ExecutionRecord({executionId,compact=false}:{executionId:string;compact?:boolean}){
 const en=useLocale()==='en'
 const [open,setOpen]=useState(false)
 return <div data-execution-record className={compact?'mt-1':'mt-3'}>
  <button type="button" aria-expanded={open} onClick={()=>setOpen(v=>!v)}
   className="inline-flex min-h-9 items-center gap-1.5 rounded-lg px-2 py-1 text-ui-tiny font-medium text-muted hover:bg-surface-warm focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-brand-warm">
   <Activity size={13}/>{en?'Run record':'실행 기록'}
   {open?<ChevronDown size={13}/>:<ChevronRight size={13}/>}
  </button>
  {open&&<div className="min-w-0">
   <ExecutionInsights executionId={executionId} compact/>
   <RunEventTimeline executionId={executionId}/>
  </div>}
 </div>
}
