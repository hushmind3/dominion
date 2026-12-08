/** Mirrors the Rust endpoint -> model -> provider precedence.
 * Unknown support must not be presented as declared image compatibility. */
export type VisionRoute={
 baseUrl?:string;endpointId?:string;model?:string;
 capabilities?:Record<string,unknown>;
 modelCapabilities?:Record<string,Record<string,unknown>>;
 endpointCapabilities?:Record<string,Record<string,unknown>>;
 endpointModelCapabilities?:Record<string,Record<string,Record<string,unknown>>>;
}
export function declaredImageSupport(provider:VisionRoute|undefined,model:string):boolean{
 if(!provider||!model)return false
 const endpoint=provider.endpointId||provider.baseUrl||''
 const layers=[
  provider.endpointModelCapabilities?.[endpoint]?.[model],
  provider.endpointCapabilities?.[endpoint],
  provider.modelCapabilities?.[model],
  provider.capabilities
 ]
 for(const layer of layers){
  if(!layer)continue
  for(const key of ['vision','images']){
   if(typeof layer[key]==='boolean')return layer[key]===true
  }
 }
 return false
}
