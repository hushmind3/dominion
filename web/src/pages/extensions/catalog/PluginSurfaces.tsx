import type {ReactNode} from 'react'
import {ConnectedAccounts} from '../../../components/ConnectedAccounts'
import {ConnectionsPage} from '../../Connections'
import {SdkExtensionsPanel} from '../SdkExtensionsPanel'
import {McpPluginSettings} from '../McpPluginSettings'
import {PluginConfiguration} from '../PluginConfiguration'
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
 {id:'native-service',accepts:item=>Boolean(item.nativeKind),render:({item})=>item.nativeKind?<ConnectionsPage kind={item.nativeKind} embedded/>:null},
]
export function PluginSettingSurfaces(props:PluginSurfaceContext){return <>{pluginSurfaceAdapters.filter(adapter=>adapter.accepts(props.item)).map(adapter=><section key={adapter.id} data-plugin-surface={adapter.id}>{adapter.render(props)}</section>)}</>}
