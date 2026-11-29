import type {ReactNode} from 'react'
import {ConnectedAccounts} from '../../../components/ConnectedAccounts'
import {ConnectionsPage} from '../../Connections'
import {SdkExtensionsPanel} from '../SdkExtensionsPanel'
import {McpPluginSettings} from '../McpPluginSettings'
import {PluginConfiguration} from '../PluginConfiguration'
import {Button} from '../../../components/Primitives'
import type {Plugin} from './usePluginDirectory'

/** One typed adapter per connection family. New backends add a manifest/source
 * adapter to the directory and a surface here, without changing PluginDetails. */
export type PluginSurfaceContext={item:Plugin;settings:boolean;onChanged:()=>void;onBack:()=>void}
export type PluginSurfaceAdapter={id:string;accepts:(item:Plugin)=>boolean;render:(context:PluginSurfaceContext)=>ReactNode}
export const pluginSurfaceAdapters:readonly PluginSurfaceAdapter[]=[
 {id:'host',accepts:item=>Boolean(item.host),render:({item,settings,onChanged})=>settings&&item.host?<PluginConfiguration id={item.host.id} onChanged={onChanged}/>:null},
 {id:'native-accounts',accepts:item=>Boolean(item.nativeTools),render:({settings})=>settings?<ConnectedAccounts/>:null},
 {id:'mcp',accepts:item=>Boolean(item.connection),render:({item,onChanged,onBack})=>item.connection?(item.installed?<McpPluginSettings connection={item.connection} onChanged={onChanged} onRemoved={onBack}/>:<p className="my-5 text-sm text-muted">{item.connection.packageName||item.connection.url}</p>):null},
 {id:'sdk-app',accepts:item=>Boolean(item.appId),render:({item})=>item.appId?<SdkExtensionsPanel appId={item.appId}/>:null},
 {id:'packages',accepts:item=>Boolean(item.packageId),render:({item})=>item.packageId?<div className="grid gap-2 rounded-xl border border-divider p-4"><p className="text-sm text-muted">DOMINION 확장 패키지는 버전별 코드 무결성과 사용자 승인을 확인한 뒤 실행합니다.</p><Button variant="secondary" onClick={()=>{window.location.hash='#/connections?view=packages&package='+encodeURIComponent(item.packageId!)}}>{'패키지 버전·상태 관리'}</Button></div>:null},
 {id:'native-service',accepts:item=>Boolean(item.nativeKind),render:({item})=>item.nativeKind?<ConnectionsPage kind={item.nativeKind} embedded/>:null},
]
export function PluginSettingSurfaces(props:PluginSurfaceContext){return <>{pluginSurfaceAdapters.filter(adapter=>adapter.accepts(props.item)).map(adapter=><section key={adapter.id} data-plugin-surface={adapter.id}>{adapter.render(props)}</section>)}</>}
