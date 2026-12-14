import type {ChatMessage} from '../api'
import {t} from '../i18n'

type Usage=NonNullable<NonNullable<ChatMessage['metadata']>['usage']>

export function TokenUsage({usage,className}:{usage?:Usage;className?:string}){
 if(!usage?.totalTokens)return null
 return <span className={className}>
  {t(usage.estimated?'usage.tokensEstimated':'usage.tokens',{count:usage.totalTokens.toLocaleString()})}
 </span>
}
