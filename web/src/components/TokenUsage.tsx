import {t} from '../i18n'
import {freshUsage,type UsageLike} from '../utils/tokenUsage'

type Usage=UsageLike&{totalTokens?:number|null}

export function TokenUsage({usage,className}:{usage?:Usage;className?:string}){
 if(!usage?.totalTokens)return null
 const count=(value?:number|null)=>typeof value==='number'?value.toLocaleString():'—'
 const prompt=usage.promptTokens
 const cache=usage.cachedPromptTokens
 // Unknown cache usage is not a zero hit. Derive new input from the same
 // provider totals rather than treating a missing legacy field as zero.
 const known=!usage.estimated&&typeof prompt==='number'&&typeof cache==='number'&&cache>=0&&cache<=prompt
 const reported=usage.reportedCachedPromptTokens
 const partial=!known&&!usage.estimated&&typeof prompt==='number'&&typeof reported==='number'&&reported>=0&&reported<=prompt
 const input=known?t('usage.newInput',{count:count(prompt-cache)})
  :partial?t('usage.newInputUpTo',{count:count(prompt-reported)})
  :t('usage.input',{count:count(prompt)})
 const cached=known?t('usage.cached',{count:count(cache)})
  :partial&&reported>0?t('usage.cachedPartial',{count:count(reported)})
  :t('usage.cacheUnknown')
 const output=t('usage.output',{count:count(usage.completionTokens)})
 const detail=`${input} · ${cached} · ${output}`
 // The headline counts new input and output. Reused cache is shown next to it
 // instead of being charged again on every tool round.
 const fresh=freshUsage(usage)
 const headline=fresh!==undefined
  ?t('usage.newTokens',{count:count(fresh)})
  :t(usage.estimated?'usage.tokensEstimated':'usage.tokens',{count:count(usage.totalTokens)})
 return <span className={className} title={detail}>
  {headline}
  <span> · {detail}</span>
 </span>
}
