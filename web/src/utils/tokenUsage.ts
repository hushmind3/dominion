export type UsageLike={
 promptTokens?:number|null;cachedPromptTokens?:number|null;uncachedPromptTokens?:number|null;
 reportedCachedPromptTokens?:number|null;freshTokens?:number|null;freshTokensExact?:boolean;
 completionTokens?:number|null;totalTokens?:number|null;estimated?:boolean;
}
export type SessionUsageLike=UsageLike&{calls?:number;estimatedCalls?:number}
export type ExecutionUsageLike={
 tokens?:number|null;
 inputContext?:{providerNewPromptTokens?:number|null;providerOutputTokens?:number|null}|null;
}

/**
 * Tokens a turn really added: new prompt input plus output. Cached prefix
 * reuse is re-read on every tool round, so summing it into the headline made
 * one short web search look like hundreds of thousands of new tokens.
 * When some calls did not report cache usage, `freshTokens` is the upper bound
 * (unreported calls count their whole prompt as new). Returns undefined when
 * neither an exact nor a bounded provider figure exists.
 */
export function freshUsage(usage?:UsageLike|null):number|undefined{
 if(!usage||usage.estimated)return undefined
 const completion=usage.completionTokens
 if(typeof completion!=='number')return undefined
 if(typeof usage.uncachedPromptTokens==='number')return usage.uncachedPromptTokens+completion
 const prompt=usage.promptTokens
 const cache=usage.cachedPromptTokens
 if(typeof prompt==='number'&&typeof cache==='number'&&cache>=0&&cache<=prompt){
  return prompt-cache+completion
 }
 if(typeof usage.freshTokens==='number')return usage.freshTokens
 return undefined
}

/** Session totals fall back to the provider total while any call is estimated. */
export function sessionFreshTokens(usage?:SessionUsageLike|null):number|undefined{
 if(!usage||(usage.estimatedCalls||0)>0)return undefined
 return freshUsage({...usage,estimated:false})
}

/** Execution records keep new prompt tokens and output tokens separately. */
export function executionFreshTokens(execution?:ExecutionUsageLike|null):number{
 const context=execution?.inputContext
 if(context&&typeof context.providerNewPromptTokens==='number'&&typeof context.providerOutputTokens==='number'){
  return context.providerNewPromptTokens+context.providerOutputTokens
 }
 return Number(execution?.tokens)||0
}
