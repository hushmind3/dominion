import {useEffect,useRef,useState} from 'react'
import {get} from '../../../api'
import {useRemote} from '../../../components/UI'
export type Category={slug:string;label:string;description:string;icon:string}
export type Connection={id?:string;name?:string;description?:string;packageName?:string;packageVersion?:string;url?:string;transport?:'http'|'stdio';command?:string;args?:string[];enabled?:boolean}
export type HostPlugin={id:string;name:string;description?:string;installed:boolean;enabled:boolean;state?:string;packageName?:string;clawhubPackage?:string;categories?:string[];version?:string;removable?:boolean;hasIcon?:boolean}
export type Plugin={name:string;displayName?:string;summary?:string;categories?:string[];ownerHandle?:string;ownerOfficial?:boolean;icon?:string|null;ownerImage?:string;latestVersion?:string;family?:string;runtimeId?:string;featured?:boolean;featuredRank?:number;trending?:boolean;trendingRank?:number;stats?:{downloads?:number};connection?:Connection;installed?:boolean;enabled?:boolean;host?:HostPlugin;appId?:string;nativeKind?:string;nativeTools?:{name:string;description:string}[]}
type Page={items:Plugin[];nextCursor?:string|null;offline?:boolean}
type Overview=Page&{categories:Category[]}
export function usePluginDirectory(filter:string,query:string,installedOnly=false){
 const overview=useRemote<Overview>('/api/plugins/catalog?view=overview',{items:[],categories:[]},false)
 const installed=useRemote<Connection[]>('/api/mcp',[])
 const host=useRemote<{plugins:HostPlugin[]}>('/api/plugins/host/plugins',{plugins:[]})
 // SDK apps and chat channels live in their own settings tabs; the market
 // reads only the plugin sources here so the same item is listed once.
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
 const feed=isOverview?overview:page,extras=more.key===endpoint?more.items:[],cursor=more.key===endpoint?more.cursor:page.value.nextCursor
 const hosts=host.value.plugins.filter(item=>item.installed)
 const remoteItems=[...new Map([...feed.value.items,...extras].map(item=>[item.name,item])).values()].map(item=>{
  const local=hosts.find(row=>[row.packageName,row.clawhubPackage].includes(item.name))
  return local?{...item,host:local,installed:true,enabled:local.enabled}:item
 })
 const other=overview.value.categories.find(category=>category.slug==='other')?.slug||'integrations'
 // Registry entries and the servers this engine already runs are one list; the
 // installed copy belongs to the installed tab, so it is only repeated here
 // when that tab is the one asking.
 const registry=[...mcp.value]
 const connections=[...new Map([...registry,...(installedOnly?installed.value:[])].map(item=>[item.name,item])).values()]
 const localItems:Plugin[]=[
  ...hosts.filter(row=>!remoteItems.some(item=>item.host?.id===row.id)).map(row=>({name:row.packageName||'host:'+row.id,displayName:row.name,summary:row.description,categories:row.categories||[other],latestVersion:row.version,host:row,installed:true,enabled:row.enabled})),
  ...connections.map(item=>{const row=installed.value.find(row=>row.name===item.name);return {name:'mcp:'+(item.name||''),displayName:item.name,summary:item.description,categories:[other],connection:{...item,...row},installed:Boolean(row),enabled:row?.enabled}}),
 ]
 const items=[...remoteItems,...localItems].filter(item=>(!installedOnly||item.installed)&&(!query||[item.displayName,item.name,item.summary].join(' ').toLowerCase().includes(query.toLowerCase()))&&(filter==='all'||filter==='featured'||filter==='popular'||item.categories?.includes(filter)))
 const loadMore=async()=>{if(!cursor||request.current)return;const controller=new AbortController();request.current=controller;setMoreBusy(true);setMoreError('');try{const next=await get<Page>(endpoint+'&cursor='+encodeURIComponent(cursor),controller.signal);if(!controller.signal.aborted)setMore(previous=>({key:endpoint,items:[...(previous.key===endpoint?previous.items:[]),...next.items],cursor:next.nextCursor}))}catch(e){if(!controller.signal.aborted)setMoreError((e as Error).message)}finally{if(request.current===controller){request.current=null;setMoreBusy(false)}}}
 const reload=()=>Promise.all([overview.reload(),page.reload(),mcp.reload(),installed.reload(),host.reload()])
 return {offline:Boolean(overview.value.offline||page.value.offline),categories:overview.value.categories,items,loading:feed.loading,error:feed.error||overview.error||mcp.error||installed.error||host.error||moreError,hasMore:!isOverview&&!installedOnly&&Boolean(cursor),moreBusy,loadMore,reload,installed}
}
