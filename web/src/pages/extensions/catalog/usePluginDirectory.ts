import {useEffect,useRef,useState} from 'react'
import {get} from '../../../api'
import {useRemote} from '../../../components/UI'
import {records} from './catalogData'
import type {Category,Connection,HostPlugin,Plugin} from './types'
export type {Category,Connection,HostPlugin,Plugin} from './types'
import {localCatalogItems} from './sourceAdapters'
type Page={items:Plugin[];nextCursor?:string|null}
type Overview=Page&{categories:Category[]}
export function usePluginDirectory(filter:string,query:string,installedOnly=false,kind?:string){
 const overview=useRemote<Overview>('/api/plugins/catalog?view=overview',{items:[],categories:[]},false)
 const installed=useRemote<Connection[]>('/api/mcp',[])
 const host=useRemote<{plugins:HostPlugin[]}>('/api/plugins/host/plugins',{plugins:[]})
 const packages=useRemote<{id:string;revision:string;enabled:boolean;manifest:{name:string;version:string;description:string;tools:{name:string;description:string}[]}}[]>('/api/extensions',[])
 const apps=useRemote<{id:string;manifest:{name:string;version:string;description:string};enabled:boolean}[]>('/api/extensions/apps',[])
 const native=useRemote<{items:{id:string;name:string;description:string;namespace:string}[]}>('/api/capabilities',{items:[]},false)
 const channels=useRemote<{id:string;name:string;description:string;available:boolean}[]>('/api/channels/catalog',[],false)
 const bindings=useRemote<{kind:string;enabled:boolean}[]>('/api/channels',[])
 const mcp=useRemote<Connection[]>('/api/mcp/catalog'+(query?'?q='+encodeURIComponent(query):''),[],false)
 const params=new URLSearchParams({view:query?'search':'list',sort:filter==='popular'?'trending':'recommended'})
 if(query)params.set('q',query)
 if(filter==='featured')params.set('featured','true');else if(!['all','popular'].includes(filter))params.set('category',filter)
 const endpoint='/api/plugins/catalog?'+params,isOverview=filter==='all'&&!query
 const page=useRemote<Page>(isOverview||installedOnly?null:endpoint,{items:[]},false)
 const [more,setMore]=useState<{key:string;items:Plugin[];cursor?:string|null}>({key:'',items:[]})
 const [moreBusy,setMoreBusy]=useState(false),[moreError,setMoreError]=useState('')
 const request=useRef<AbortController|null>(null)
 useEffect(()=>{request.current?.abort();request.current=null;setMoreBusy(false);setMoreError('');return()=>request.current?.abort()},[endpoint])
 const feed=isOverview?overview:page,extras=more.key===endpoint?more.items:[],cursor=more.key===endpoint?more.cursor:page.value?.nextCursor
 const categories=records<Category>(overview.value?.categories)
 const hosts=records<HostPlugin>(host.value?.plugins).filter(item=>item.installed)
 const remoteItems=[...new Map([...records<Plugin>(feed.value?.items),...extras].map(item=>[item.name,item])).values()].map(item=>{
  const local=hosts.find(row=>[row.packageName,row.clawhubPackage].includes(item.name))
  return local?{...item,host:local,installed:true,enabled:local.enabled}:item
 })
 const other=categories.find(category=>category.slug==='other')?.slug||'integrations'
 const installedConnections=records<Connection>(installed.value)
 const mcpConnections=records<Connection>(mcp.value)
 const nativeTools=records<{id:string;name:string;description:string;namespace:string}>(native.value?.items)
 const channelBindings=records<{kind:string;enabled:boolean}>(bindings.value)
 const localItems:Plugin[]=localCatalogItems({
  hosts,remoteItems,other,installedConnections,mcpConnections,nativeTools,
  apps:records<{id:string;manifest:{name:string;version:string;description:string};enabled:boolean}>(apps.value),
  channels:records<{id:string;name:string;description:string;available:boolean}>(channels.value),
  channelBindings,packages:records(packages.value),
 })
 // Featured and trending use the registry's curated lists; local connections have no ranking.
 const listedLocal=filter==='featured'||filter==='popular'?[]:localItems
 const items=[...remoteItems,...listedLocal].filter(item=>(!installedOnly||item.installed)&&(!kind||kind!=='mcp'||Boolean(item.connection))&&(!query||[item.displayName,item.name,item.summary].join(' ').toLowerCase().includes(query.toLowerCase()))&&(filter==='all'||filter==='featured'||filter==='popular'||item.categories?.includes(filter)))
 const loadMore=async()=>{if(!cursor||request.current)return;const controller=new AbortController();request.current=controller;setMoreBusy(true);setMoreError('');try{const next=await get<Page>(endpoint+'&cursor='+encodeURIComponent(cursor),controller.signal);if(!controller.signal.aborted)setMore(previous=>({key:endpoint,items:[...(previous.key===endpoint?previous.items:[]),...records<Plugin>(next?.items)],cursor:next?.nextCursor}))}catch(e){if(!controller.signal.aborted)setMoreError((e as Error).message)}finally{if(request.current===controller){request.current=null;setMoreBusy(false)}}}
 const reload=()=>Promise.all([overview.reload(),page.reload(),mcp.reload(),installed.reload(),host.reload(),apps.reload(),bindings.reload(),packages.reload()])
 return {categories,items,loading:feed.loading,error:feed.error||overview.error||mcp.error||installed.error||host.error||apps.error||packages.error||moreError,hasMore:!isOverview&&!installedOnly&&Boolean(cursor),moreBusy,loadMore,reload,installed}
}
