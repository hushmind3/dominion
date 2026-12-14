import {TokenUsage} from '../../components/TokenUsage'
import {useLocale} from '../../i18n'
import {tx} from '../../i18n/uiExtra'

export type SessionUsageData={totalTokens?:number;promptTokens?:number;cachedPromptTokens?:number|null;cacheHitRate?:number|null;completionTokens?:number;calls?:number;estimatedCalls?:number}

export function SessionUsage({serverUsage,messageUsage}:{serverUsage:SessionUsageData;messageUsage:number}){
 useLocale()
 if(!((serverUsage.totalTokens||messageUsage)>0))return null
 return <details className="relative hidden text-ui-xs text-muted sm:block" data-session-usage><summary className="cursor-pointer list-none rounded-lg px-2 py-2 hover:bg-surface-warm focus-visible:outline focus-visible:outline-2 focus-visible:outline-brand">{tx('sessuse.usage.2c3a8a')}</summary><div className="absolute right-0 top-full z-40 mt-2 w-72 rounded-xl border border-divider bg-surface-raised p-4 shadow-panel"><strong className="block text-ink-soft">{tx('sessuse.current.conversation.usage.7f0d2d')}</strong><TokenUsage usage={{...serverUsage,totalTokens:serverUsage.totalTokens||messageUsage,estimated:Boolean(serverUsage.estimatedCalls)}} className="mt-2 block leading-6"/>{typeof serverUsage.calls==='number'&&<p className="mt-2">{tx('sessuse.v0.model.calls.3ffffb',{v0:serverUsage.calls.toLocaleString()})}</p>}{typeof serverUsage.cacheHitRate==='number'?<p className="mt-1 font-semibold text-ink-soft">{tx('sessuse.cache.hit.rate.v0.641aca',{v0:Math.round(serverUsage.cacheHitRate)})}</p>:<p className="mt-1">{tx('sessuse.cache.hit.rate.not.reported.98bc12')}</p>}<p className="mt-2 leading-5">{tx('sessuse.see.usage.and.activity.under.each.reply.8271e9')}</p></div></details>
}
