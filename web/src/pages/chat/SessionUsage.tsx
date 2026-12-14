import {TokenUsage} from '../../components/TokenUsage'

export type SessionUsageData={totalTokens?:number;promptTokens?:number;cachedPromptTokens?:number|null;cacheHitRate?:number|null;completionTokens?:number;calls?:number;estimatedCalls?:number}

export function SessionUsage({serverUsage,messageUsage}:{serverUsage:SessionUsageData;messageUsage:number}){
 if(!((serverUsage.totalTokens||messageUsage)>0))return null
 return <details className="relative hidden text-ui-xs text-muted sm:block" data-session-usage><summary className="cursor-pointer list-none rounded-lg px-2 py-2 hover:bg-surface-warm focus-visible:outline focus-visible:outline-2 focus-visible:outline-brand">사용량</summary><div className="absolute right-0 top-full z-40 mt-2 w-72 rounded-xl border border-divider bg-surface-raised p-4 shadow-panel"><strong className="block text-ink-soft">현재 대화 사용량</strong><TokenUsage usage={{...serverUsage,totalTokens:serverUsage.totalTokens||messageUsage,estimated:Boolean(serverUsage.estimatedCalls)}} className="mt-2 block leading-6"/>{typeof serverUsage.calls==='number'&&<p className="mt-2">모델 호출 {serverUsage.calls.toLocaleString()}회</p>}{typeof serverUsage.cacheHitRate==='number'?<p className="mt-1 font-semibold text-ink-soft">캐시 적중률 {Math.round(serverUsage.cacheHitRate)}%</p>:<p className="mt-1">캐시 적중률 미보고</p>}<p className="mt-2 leading-5">답변 아래 사용량·작업 내역에서 모델별 입력·캐시·출력을 확인할 수 있습니다.</p></div></details>
}
