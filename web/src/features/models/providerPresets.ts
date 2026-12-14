import {tx} from '../../i18n/uiExtra'
import registry from '../../../../assets/provider-registry.json' with {type:'json'}
export type PresetCategory='free'|'cloud'|'local'
export type ProviderPreset={name:string;baseUrl:string;kind:string;local:boolean;integration?:'freellmapi'|'opencode-go';free?:boolean;requestsPerMinute?:number;category:PresetCategory;auth?:'key'|'none';note?:string;dataClass?:'local-only'|'zdr'|'no-train'|'any'}
export type CliCredential={id:string;name:string;available:boolean;supported:boolean;connected?:boolean;importAvailable?:boolean;accountId?:string;model?:string;hint?:string;loginSupported?:boolean;loginMethod?:'browser'|'browser-cli'|'api-key'}
export type CatalogProvider={id:string;name:string;api:string;models:number;env?:string[];doc?:string}
export type CatalogResponse={providers:CatalogProvider[];cached?:boolean;error?:string}
export type FreeCatalogModel={id:string;free?:boolean|null;freeStatus?:string;freeSource?:string}
export type FreeCatalogProvider={providerId:string;providerName:string;reachable:boolean;error?:string;models:FreeCatalogModel[]}
export type FreeCatalog={status?:string;updatedAt?:string;providers:FreeCatalogProvider[];counts?:{free:number;paid:number;unknown:number}}
export type Tab='account'|'mine'|'catalog'|'connect'
export type CatalogView='free'|'browse'|'huggingface'
export type AccountView='oauth'|'cloud'|'connect'

// Provider presets, OpenCode import targets and free-model rules live in
// one registry (assets/provider-registry.json) shared with the Rust
// backend; every entry carries source + expiresAt. Do not re-add a
// hand-maintained copy here.
type RegistryProvider={id:string;name:string;nameKey?:string;baseUrl:string;kind:string;local:boolean;category:PresetCategory;free?:boolean;integration?:'freellmapi'|'opencode-go';auth?:'key'|'none';dataClass?:'local-only'|'zdr'|'no-train'|'any';preset?:boolean}
type RegistryFreeRule={id:string;hostContains:string[];requestsPerMinute?:number}
const registryProviders=(registry as {providers:RegistryProvider[]}).providers
const registryFreeRules=(registry as {freeRules:RegistryFreeRule[]}).freeRules

// The documented anonymous free-tier limit (OVHcloud) is defined once in
// the registry; the preset and the RPM picker both read it from there.
export const freeTierRequestsPerMinute=Math.min(...registryFreeRules.map(rule=>rule.requestsPerMinute).filter((rpm):rpm is number=>typeof rpm==='number'&&rpm>0))

const toPreset=(entry:RegistryProvider):ProviderPreset=>{
 const rule=registryFreeRules.find(candidate=>candidate.requestsPerMinute&&candidate.hostContains.some(host=>entry.baseUrl.includes(host)))
 const preset:ProviderPreset={name:entry.name,baseUrl:entry.baseUrl,kind:entry.kind,local:entry.local,category:entry.category}
 if(entry.integration)preset.integration=entry.integration
 if(entry.free)preset.free=true
 if(rule?.requestsPerMinute)preset.requestsPerMinute=rule.requestsPerMinute
 if(entry.auth)preset.auth=entry.auth
 if(entry.dataClass)preset.dataClass=entry.dataClass
 if(entry.nameKey){const nameKey=entry.nameKey;Object.defineProperty(preset,'name',{get:()=>tx(nameKey as Parameters<typeof tx>[0])})}
 return preset
}

export const providerPresets:ProviderPreset[]=registryProviders.filter(entry=>entry.preset!==false).map(toPreset)
export const opencodeGoPreset:ProviderPreset=providerPresets.find(preset=>preset.integration==='opencode-go')!
