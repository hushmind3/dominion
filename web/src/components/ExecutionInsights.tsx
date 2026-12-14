import {useState} from 'react'
import {toolLabel,toolDescription} from '../toolPresentation'
import {statusLabel} from './StatusPill'
import {ExecutionDecisionDetails} from './ExecutionDecisionDetails'
import {Activity,ChevronDown,ChevronRight,LoaderCircle} from 'lucide-react'
import {useLocale,t} from '../i18n'
import {tx} from '../i18n/uiExtra'
import {Folded,useRemote} from './UI'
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
const contextReason=(value?:string)=>({ initial:tx('execinsight.reason.first.request.b85a6f'),contract_changed:tx('execinsight.reason.instructions.or.tools.changed.0b1d18'),private_context_changed:tx('execinsight.reason.reference.context.changed.0ff393'),private_light_chat_reset:tx('execinsight.reason.only.context.needed.for.a.short.317e9d'),context_evidence_changed:tx('execinsight.reason.memory.and.evidence.refreshed.67fca0'),source_changed:tx('execinsight.reason.earlier.message.changed.78c875'),transcript_reset:tx('execinsight.reason.conversation.history.refreshed.abb0bb'),concurrent_commit:tx('execinsight.reason.concurrent.conversation.applied.65a617'),owner_state_proof_missing:tx('execinsight.reason.rechecking.owner.instruction.basis.e934de'),room_snapshot_rotated:tx('execinsight.reason.group.work.state.refreshed.c2a3df') } as Record<string,string>)[value||'']||tx('execinsight.context.rebuilt.a7e5b5')
const outcomeText=(value?:string|null)=>({ answered_unverified:tx('execinsight.outcome.answered.no.separate.success.check.2a7483'),failed:tx('execinsight.outcome.run.failed.9a731f'),cancelled:tx('execinsight.outcome.cancelled.a1bf92'),in_doubt:tx('execinsight.outcome.outcome.needs.checking.e26d04') } as Record<string,string>)[value||'']||tx('execinsight.check.the.verification.result.29f97e')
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
 useLocale()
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
  [tx('execinsight.system.bc0792'),ctx?.systemTokens],
  [tx('execinsight.past.conversation.0776c2'),ctx?.historyTokens],
  [tx('execinsight.retrieved.context.caa7e7'),ctx?.retrievalTokens],
  [tx('execinsight.tool.schemas.0b6f8d'),ctx?.toolSchemaTokens],
  [tx('execinsight.reserved.output.27ea3b'),ctx?.reservedOutputTokens],
 ] as const
 return <div data-execution-insights className={'min-w-0 max-w-full '+(open?'basis-full w-full ':'')+(compact?'mt-1':'mt-3')}>
  <button type="button" aria-expanded={open}
   onClick={()=>setOpen(v=>!v)}
   className="inline-flex min-h-9 items-center gap-1.5 rounded-lg px-2 py-1 text-ui-tiny font-medium text-muted hover:bg-surface-warm focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-brand-warm">
   <Activity size={13}/>
   {tx('execinsight.usage.activity.6fdc78')}
   {open?<ChevronDown size={13}/>:<ChevronRight size={13}/>}
  </button>
  {open&&<div className="mt-2 min-w-0 break-words rounded-xl border border-divider bg-surface-muted p-3 text-ui-tiny text-ink-muted">
   {remote.loading?<p role="status" className="flex items-center gap-2"><LoaderCircle className="animate-spin" size={13}/>{tx('execinsight.loading.execution.318fed')}</p>:
   remote.error?<div role="alert"><p className="break-words text-status-danger">{remote.error}</p>
     <button type="button" className="mt-2 underline" onClick={()=>void remote.reload()}>{tx('execinsight.retry.9f5cd8')}</button></div>:
   !record?<p>{tx('execinsight.no.execution.record.available.b62862')}</p>:
   <>
    <details className="min-w-0">
    <summary className="min-h-8 cursor-pointer text-ui-xs font-medium">{tx('execinsight.input.composition.estimates.48ad93')}</summary>
    <div className="flex min-w-0 flex-wrap items-center justify-between gap-2">
     <strong className="text-ui-xs text-ink-soft">{tx('execinsight.request.footprint.41ad30')}</strong>
     <span className="text-ui-micro text-muted">{statusLabel(record.status)||'—'}</span>
    </div>
    <div className="mt-3 grid grid-cols-1 gap-2 min-[420px]:grid-cols-3">
     <div className="rounded-lg border border-divider-soft bg-surface-raised p-2"><span className="block text-muted">{tx('execinsight.first.input.98bcac')}</span><strong className="mt-1 block text-ui-base">{fmt(firstPrompt)}</strong><small>{first?.usageExact?(tx('execinsight.provider.reported.a9c3c2')):(tx('execinsight.estimated.ae64c7'))}</small></div>
     <div className="rounded-lg border border-divider-soft bg-surface-raised p-2"><span className="block text-muted">{tx('execinsight.model.calls.88e409')}</span><strong className="mt-1 block text-ui-base">{fmt(record.modelCalls)}</strong><small>{tx('execinsight.this.execution.a353dd')}</small></div>
     <div className="rounded-lg border border-divider-soft bg-surface-raised p-2"><span className="block text-muted">{tx('execinsight.exposed.tools.50a475')}</span><strong className="mt-1 block text-ui-base">{fmt(schemaCount)}</strong><small>{tx('execinsight.available.schemas.44960b')}</small></div>
    </div>
    <div className="mt-3 grid grid-cols-2 gap-x-4 gap-y-1 rounded-lg bg-surface-raised p-3 sm:grid-cols-3">
     {entries.map(([label,value])=><div key={label} className="flex min-w-0 justify-between gap-2 border-b border-surface-warm py-1">
      <span className="truncate text-muted">{label}</span><strong className="shrink-0">{fmt(value)}</strong>
     </div>)}
    </div>
    </details>
    <Folded className="mt-3 min-w-0 rounded-lg border border-divider-soft bg-surface-raised p-3" summaryClassName="cursor-pointer text-ui-tiny font-medium" label={tx('execinsight.model.token.accounting.ddc3e3')}>
     <div className="mt-2 flex flex-wrap items-center justify-between gap-2">
      <span className={'rounded-md px-2 py-0.5 text-ui-micro '+(exactAggregate?'bg-status-success-surface text-status-success':'bg-surface-warm text-muted')}>
       {exactAggregate?(tx('execinsight.provider.measured.0dbcd6')):estimatedCalls>0?(tx('execinsight.includes.estimates.40daf5')):(tx('execinsight.measurement.unavailable.3cd89f'))}
      </span>
     </div>
     {cachePercent!==undefined&&<p className="mt-2 text-ui-xs">{tx('execinsight.input.reused.from.cache.70969e')} <strong>{cachePercent}%</strong></p>}
     <div className="mt-2 grid grid-cols-2 gap-2 text-ui-tiny sm:grid-cols-4">
      <div><small className="block text-muted">{tx('execinsight.input.total.8cb48e')}</small><strong>{fmt(promptTotal)}</strong></div>
      <div><small className="block text-muted">{tx('execinsight.cached.input.36e191')}</small><strong>{fmt(cached)}</strong></div>
      <div><small className="block text-muted">{tx('execinsight.new.input.db4bda')}</small><strong>{fmt(uncached)}</strong></div>
      <div><small className="block text-muted">{tx('execinsight.output.total.10a095')}</small><strong>{fmt(outputTotal)}</strong></div>
     </div>
     <p className="mt-2 text-ui-micro text-muted">{tx('execinsight.provider.calls.measured.a8b0ca')} {exactCalls} / {totalCalls} · {tx('execinsight.estimated.calls.fdfac2')} {estimatedCalls}</p>
     {accounting&&<div className="mt-2 flex flex-wrap gap-3 border-t border-divider-soft pt-2 text-ui-micro">
      <span>{tx('execinsight.primary.tokens.63f441')}: {fmt(accounting.primaryTokens)}</span>
      <span>{tx('execinsight.auxiliary.tokens.234002')}: {fmt(accounting.auxiliaryObservedTokens)}</span>
      <span>{tx('execinsight.total.observed.e0eec2')}: {fmt(accounting.observedTotalTokens)}</span>
      <span>{accounting.usageComplete?(tx('execinsight.complete.receipt.coverage.2fbe41')):(tx('execinsight.partial.receipt.coverage.7dd76b'))}</span>
     </div>}
     <p className="mt-2 text-ui-micro text-muted">{tx('execinsight.krw.cost.unavailable.without.an.attributable.f2651e')}</p>
    </Folded>
    {(record.taskOutcome||record.reason||visibleFailureClass)&&<div className="mt-3 rounded-lg border border-divider-soft bg-surface-raised p-3 text-ui-tiny">
     <strong>{tx('execinsight.execution.verification.1ad252')}</strong>
     <div className="mt-1 flex flex-wrap gap-2">
      <span className={'rounded border px-2 py-0.5 '+(verified?'border-status-success/30 bg-status-success-surface text-status-success':'border-status-warning/40 bg-status-warning-surface text-status-warning-ink')}>{verified?(tx('execinsight.verified.success.93ede4')):outcomeText(record.taskOutcome)}</span>
      {record.acceptancePassed===true&&<span>{tx('execinsight.acceptance.checks.passed.7a2040')}</span>}
     </div>
     {visibleFailureClass&&<p className="mt-1 text-status-danger">{visibleFailureClass}</p>}
     {record.reason&&<p className="mt-1 break-words text-status-danger">{record.reason}</p>}
    </div>}
    <p className="mt-2 text-ui-micro !leading-4 text-muted">{tx('execinsight.breakdown.values.are.pre.send.estimates.ac80ce')}</p>
    {ctx?.requiredOverBudget&&<p className="mt-2 text-ui-micro text-status-warning-ink">{tx('execinsight.pre.send.compiler.estimated.a.capacity.5606d8')}</p>}
    <div className="mt-3 min-w-0">
     <Button variant="ghost" size="sm" aria-expanded={showDiagnostics} onClick={()=>setShowDiagnostics(value=>!value)}>{tx('execinsight.technical.diagnostics.9e155c')} {showDiagnostics?<ChevronDown size={13}/>:<ChevronRight size={13}/>}</Button>
     {showDiagnostics&&<div className="min-w-0 break-all"><ExecutionDecisionDetails record={record}/></div>}
    </div>
    {calls.length>0&&<Folded className="mt-3 border-t border-divider pt-2" summaryClassName="cursor-pointer font-medium" label={tx('execinsight.model.call.ledger.78a47b')}>
     <div className="mt-2 max-h-40 space-y-1 overflow-y-auto">
      {calls.map((call,index)=>{
       const providerInput=call.usageExact?call.promptTokens:call.estimatedPromptTokens
       const providerOutput=call.usageExact?call.outputTokens:call.estimatedOutputTokens
       return <div key={index} className="flex flex-wrap justify-between gap-2 rounded-lg bg-surface-raised px-2 py-1.5">
        <span>{call.model||(tx('execinsight.unknown.model.450cb3'))} · {tx('execinsight.call.291a0a')} {call.completedCallIndex??index+1} · {call.usageExact?(tx('execinsight.measured.955037')):(tx('execinsight.estimated.ae64c7'))}</span>
        <span>{tx('execinsight.input.b568d4')} {fmt(providerInput)} · {tx('execinsight.cache.50338b')} {fmt(call.cachedPromptTokens)} · {tx('execinsight.output.4bed33')} {fmt(providerOutput)}</span>
        {call.cachedPromptTokens===0&&call.workingView?.rebaseReason&&<span className="basis-full text-muted">{tx('execinsight.request.context.cc980c')}{contextReason(call.workingView.rebaseReason)}</span>}
       </div>
      })}
     </div>
    </Folded>}
   </>}
  </div>}
 </div>
}

/** One closed record row: usage evidence and event replay live behind a
 * single toggle instead of stacking two panels on every surface. */
export function ExecutionRecord({executionId,compact=false}:{executionId:string;compact?:boolean}){
 useLocale()
 const [open,setOpen]=useState(false)
 return <div data-execution-record className={compact?'mt-1':'mt-3'}>
  <button type="button" aria-expanded={open} onClick={()=>setOpen(v=>!v)}
   className="inline-flex min-h-9 items-center gap-1.5 rounded-lg px-2 py-1 text-ui-tiny font-medium text-muted hover:bg-surface-warm focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-brand-warm">
   <Activity size={13}/>{tx('execinsight.run.record.bab6d3')}
   {open?<ChevronDown size={13}/>:<ChevronRight size={13}/>}
  </button>
  {open&&<div className="min-w-0">
   <ExecutionInsights executionId={executionId} compact/>
   <RunEventTimeline executionId={executionId}/>
  </div>}
 </div>
}
