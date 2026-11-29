import type {Provider} from '../api'
/** Mirror the Rust native_panel_provider's known rejection rules without pretending
 * a saved provider has been live-probed. Unknown capabilities remain selectable;
 * the Rust execution adapter is still the final authority. */
export function nativeAgentProviderEligible(provider:Provider):boolean{
 if(provider.enabled===false||provider.kind==='cli'||provider.toolMode==='compat')return false
 if(provider.kind==='codex'&&!provider.accountId)return false
 const capability=provider.capabilities as {toolCalling?:boolean;tools?:boolean}|undefined
 const models=provider.modelCapabilities as Record<string,{toolCalling?:boolean;tools?:boolean}>|undefined
 const model=provider.model?models?.[provider.model]:undefined
 return capability?.toolCalling!==false&&capability?.tools!==false&&model?.toolCalling!==false&&model?.tools!==false
}
