import type {ChatMessage} from '../api'
import {tx} from '../i18n/uiExtra'

type Usage=NonNullable<NonNullable<ChatMessage['metadata']>['usage']>

export function TokenUsage({usage,className}:{usage?:Usage;className?:string}){
 if(!usage?.totalTokens)return null
 return <span className={className}>
  {tx(usage.estimated?'stage33.usage.estimated':'stage33.usage')}
 </span>
}
