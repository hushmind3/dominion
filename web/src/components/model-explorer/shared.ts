import {HardDrive,Search,FolderOpen} from 'lucide-react'
import {t,getLocale} from '../../i18n'
import type {DownloadOption} from '../../features/models/ModelDownloadPanel'

export type Catalog={id:string;author:string;name:string;library:string;createdAt?:string;downloads:number;likes:number;gated:boolean;updatedAt:string;description:string;task:string;tags:string[]}
export type Option=DownloadOption
export type Detail=Catalog&{revision:string;license:string;architecture:string;options:Option[];readme:string}
export type Installed={id:string;repo:string;optionId?:string;source?:string;externalPath?:string;format:'gguf'|'mlx';label:string;bytes:number;installedAt:string}
export type Job={id:string;repo:string;optionId:string;revision?:string;status:string;downloaded:number;total:number;current:string;error:string;installedId?:string;startedAt?:string}
export type Runtime={status:string;id?:string;repo?:string;engine?:string;name?:string;model?:string;error?:string;setup?:{status:string;engine?:string;backend:string;downloaded:number;total:number;tag:string;file?:string;error:string};capabilities?:{gguf:{available:boolean;backend?:string;installable?:boolean;path?:string|null;installMethod?:string};mlx:{available:boolean;backend?:string;installable?:boolean;standalone?:boolean;path?:string|null;installMethod?:string};lmstudio?:{available:boolean};memory:{total:number;free:number;platform?:string;arch?:string};gpu?:{kind:string;free:number}|null}}
export const fmt=(v=0)=>v>=1073741824?(v/1073741824).toFixed(1)+' GB':v>=1048576?(v/1048576).toFixed(0)+' MB':v>=1024?(v/1024).toFixed(0)+' KB':String(v)+' B'
export const shorten=(v:string,n=45)=>v.length>n?v.slice(0,n-3)+'…':v
export const compactNumber=(v=0)=>v>=1e6?(v/1e6).toFixed(1)+'M':v>=1e3?(v/1e3).toFixed(1)+'K':String(v)
export const cleanMarkdown=(value='')=>String(value).replace(/^---[\s\S]*?---/,'').replace(/```[\s\S]*?```/g,' ').replace(/\[!\[[^\]]*\]\([^)]*\)\]\([^)]*\)/g,' ').replace(/!\[[^\]]*\]\([^)]*\)/g,' ').replace(/\[([^\]]+)\]\([^)]*\)/g,'$1').replace(/^\s*\|.*$/gm,' ').replace(/^\s*[-:]{3,}\s*$/gm,' ').replace(/<[^>]+>/g,' ').replace(/^#{1,6}\s*/gm,'').replace(/[*_`>]/g,'').replace(/\n{3,}/g,'\n\n').trim()
export const updatedLabel=(value:string)=>value?new Date(value).toLocaleDateString():''
export const viewTabs=[{id:'installed',label:'models.tab.installed',icon:HardDrive},{id:'search',label:'models.tab.search',icon:Search},{id:'import',label:'models.tab.import',icon:FolderOpen}] as const
export type PendingLaunch={jobId:string;repo:string;optionId:string;revision:string;createdAt:number}
export const launchKey='dominion-model-pending-launch'
export const readPendingLaunch=():PendingLaunch|null=>{
 try{
  const raw=window.sessionStorage.getItem(launchKey)
  if(!raw)return null
  const value=JSON.parse(raw) as Partial<PendingLaunch>
  if(typeof value.jobId==='string'&&value.jobId&&typeof value.repo==='string'&&typeof value.optionId==='string'
   &&typeof value.revision==='string'&&typeof value.createdAt==='number'
   &&Date.now()-value.createdAt>=0&&Date.now()-value.createdAt<24*60*60*1000)return value as PendingLaunch
  window.sessionStorage.removeItem(launchKey)
 }catch{/* The browser may block session storage; launching still works in memory. */}
 return null
}
export type PendingEngineLaunch={id:string;from:'installed'|'search';createdAt:number}
export const engineLaunchKey='dominion-model-engine-retry'
export const readPendingEngineLaunch=():PendingEngineLaunch|null=>{
 try{
  const raw=window.sessionStorage.getItem(engineLaunchKey)
  if(!raw)return null
  const value=JSON.parse(raw) as Partial<PendingEngineLaunch>
  if(typeof value.id==='string'&&value.id&&['installed','search'].includes(value.from||'')
    &&typeof value.createdAt==='number'&&Date.now()-value.createdAt>=0
    &&Date.now()-value.createdAt<24*60*60*1000)return value as PendingEngineLaunch
  window.sessionStorage.removeItem(engineLaunchKey)
 }catch{/* Session storage can be disabled; in-memory navigation still works. */}
 return null
}
