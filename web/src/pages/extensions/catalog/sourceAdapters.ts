import type {Connection,HostPlugin,Plugin} from './types'

export type LocalCatalogSourceContext={
 hosts:HostPlugin[];remoteItems:Plugin[];other:string;
 installedConnections:Connection[];mcpConnections:Connection[];
 nativeTools:{id:string;name:string;description:string;namespace:string}[];
 apps:{id:string;manifest:{name:string;version:string;description:string};enabled:boolean}[];
 channels:{id:string;name:string;description:string;available:boolean}[];
 channelBindings:{kind:string;enabled:boolean}[];
 packages:{id:string;revision:string;enabled:boolean;manifest:{name:string;version:string;description:string;tools:{name:string;description:string}[]}}[];
}
export type CatalogSourceAdapter={id:string;project:(context:LocalCatalogSourceContext)=>Plugin[]}

/** Each source adapter contributes normalized cards. Package formats from other
 * branches can add a contributor without a new catalog page or changing cards. */
export const catalogSourceAdapters:readonly CatalogSourceAdapter[]=[
 {id:'openclaw',project:({hosts,remoteItems,other})=>hosts.filter(row=>!remoteItems.some(item=>item.host?.id===row.id)).map(row=>({name:row.packageName||'host:'+row.id,displayName:row.name,summary:row.description,categories:row.categories||[other],latestVersion:row.version,host:row,installed:true,enabled:row.enabled}))},
 {id:'mcp',project:({installedConnections,mcpConnections,other})=>{
  const connections=[...new Map([...installedConnections,...mcpConnections].map(item=>[item.name,item])).values()]
  return connections.map(item=>{const row=installedConnections.find(saved=>saved.name===item.name);return {name:'mcp:'+(item.name||''),displayName:item.name,summary:item.description,categories:[other],connection:{...item,...row},installed:Boolean(row),enabled:row?.enabled}})
 }},
 {id:'sdk-app',project:({apps,other})=>apps.map(app=>({name:'sdk:'+app.id,displayName:app.manifest.name,summary:app.manifest.description,latestVersion:app.manifest.version,categories:[other],appId:app.id,installed:true,enabled:app.enabled}))},
 {id:'channels',project:({channels,remoteItems,hosts,channelBindings})=>channels.filter(channel=>channel.available&&!remoteItems.some(item=>item.runtimeId===channel.id)&&!hosts.some(item=>item.id===channel.id)).map(channel=>({name:'channel:'+channel.id,displayName:channel.name,summary:channel.description,categories:['channels'],nativeKind:channel.id,installed:channelBindings.some(row=>row.kind===channel.id),enabled:channelBindings.some(row=>row.kind===channel.id&&row.enabled)}))},
 {id:'packages',project:({packages,other})=>packages.map(row=>({name:'package:'+row.id,displayName:row.manifest.name,summary:row.manifest.description,latestVersion:row.manifest.version,categories:[other],packageId:row.id,packageRevision:row.revision,packageTools:row.manifest.tools.map(tool=>({name:tool.name,description:tool.description})),installed:true,enabled:row.enabled}))},
 {id:'native',project:({nativeTools})=>nativeTools.length?[{name:'native:dominion',displayName:'Dominion',summary:'도미니온의 파일·코드·검색·계정 연결과 기본 도구',ownerHandle:'dominion',categories:['developer-tools'],nativeTools:nativeTools.filter(item=>item.namespace==='builtin').map(item=>({name:item.name,description:item.description})),installed:true,enabled:true}]:[]},
]
export function localCatalogItems(context:LocalCatalogSourceContext):Plugin[]{
 const all=new Map<string,Plugin>()
 for(const adapter of catalogSourceAdapters)for(const card of adapter.project(context))all.set(card.name,card)
 return [...all.values()]
}
