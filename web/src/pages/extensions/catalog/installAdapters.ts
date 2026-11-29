import {get,post} from '../../../api'
import type {Plugin} from './types'

/** One install strategy per backend transport; additions do not modify catalog UI. */
export type PluginInstallContext={
 en:boolean;select:(plugin:Plugin)=>void;openProgress:(name:string)=>void;
 reportError:(message:string)=>void;onRegistered?:()=>void;
 reload:()=>Promise<unknown>;hostInstall:(name:string,version:string)=>Promise<void>;
}
export type PluginInstallAdapter={id:string;accepts:(plugin:Plugin)=>boolean;run:(plugin:Plugin,context:PluginInstallContext)=>Promise<void>}
export const pluginInstallAdapters:readonly PluginInstallAdapter[]=[
 {id:'mcp',accepts:plugin=>Boolean(plugin.connection),async run(plugin,c){
  const connection=plugin.connection!
  if(!connection.packageName&&!connection.url){c.reportError(c.en?'This server has no supported npm package or HTTPS endpoint yet.':'이 서버는 현재 지원하는 npm 패키지나 HTTPS 주소를 제공하지 않습니다.');return}
  c.reportError('')
  try{
   const packageRef=connection.packageVersion?`${connection.packageName}@${connection.packageVersion}`:connection.packageName
   const saved=await post<{name:string}>('/api/mcp',{name:plugin.displayName||connection.name,transport:connection.packageName?'stdio':'http',command:connection.packageName?'npx':undefined,args:packageRef?['-y',packageRef]:[],url:connection.url||'',enabled:true})
   c.select(plugin);await c.reload();c.onRegistered?.()
   const tools=await get<{server:string}[]>('/api/mcp/discover')
   if(!tools.some(tool=>tool.server===saved.name))c.reportError(c.en?'Connected, but no tools were returned. Open settings to add credentials or check the server.':'연결은 등록했지만 도구가 반환되지 않았습니다. 설정에서 인증 정보나 서버 상태를 확인하세요.')
  }catch(e){c.reportError((e as Error).message);await c.reload()}
 }},
 {id:'native',accepts:plugin=>Boolean(plugin.nativeKind),async run(plugin,c){c.select(plugin)}},
 {id:'openclaw',accepts:plugin=>Boolean(plugin.latestVersion)&&!plugin.appId,async run(plugin,c){
  await c.hostInstall(plugin.name,plugin.latestVersion!);c.openProgress(plugin.name)
 }},
]
export async function installPlugin(plugin:Plugin,context:PluginInstallContext){
 const adapter=pluginInstallAdapters.find(entry=>entry.accepts(plugin))
 if(adapter)await adapter.run(plugin,context)
}
