import {ArrowRight,HardDrive,LoaderCircle,RefreshCw} from 'lucide-react'
import {createPortal} from 'react-dom'
import type {CSSProperties,RefObject} from 'react'
import {Button} from '../../components/Primitives'
import {t} from '../../i18n'

export type InstalledModel={id:string;repo:string;label:string;format:string;bytes:number;source?:string}
export type LocalRuntime={status:string;id?:string;name?:string;model?:string;error?:string}

const formatBytes=(bytes:number)=>{
 const gb=Number(bytes||0)/1024/1024/1024
 return gb>=1?gb.toFixed(1)+' GB':Math.max(0,Math.round(Number(bytes||0)/1024/1024))+' MB'
}

export function LocalModelPanel({position,panelRef,runtime,menuError,modelsLoading,installed,modelBusy,onRefresh,onSwitch,onOpenModels}:{position?:CSSProperties;panelRef:RefObject<HTMLDivElement|null>;runtime:LocalRuntime;menuError:string;modelsLoading:boolean;installed:InstalledModel[];modelBusy:string;onRefresh:()=>Promise<void>;onSwitch:(model:InstalledModel)=>Promise<void>;onOpenModels:()=>void}){
 if(!position)return null
 return createPortal(
<div ref={panelRef} style={position} className="z-[80] overflow-y-auto overscroll-contain rounded-2xl border border-divider bg-surface shadow-chat-composer">
        <div className="flex items-center justify-between gap-2 border-b border-divider-soft px-3 py-2.5"><div className="min-w-0"><strong className="text-ui-xs text-ink-soft">{t('chat.localModel')}</strong><p className="truncate text-ui-micro text-muted">{runtime.status==='ready'?t('chat.running')+' · '+(runtime.name||''):runtime.status==='loading'?t('chat.loadingModel'):t('chat.noLocal')}</p></div><Button size="icon" variant="ghost" title={t('models.refresh')} onClick={()=>void onRefresh()}><RefreshCw size={15}/></Button></div>
        {menuError&&<div className="border-b border-status-danger/20 bg-status-danger-surface px-3 py-2 text-ui-tiny text-status-danger">{menuError}</div>}
        <div className="max-h-[320px] overflow-y-auto p-1.5">{modelsLoading&&<div className="flex items-center justify-center gap-2 p-5 text-ui-tiny text-muted"><LoaderCircle size={14} className="animate-spin"/> {t('chat.loadingModel')}</div>}{!modelsLoading&&installed.map(m=><Button type="button" variant="ghost" key={m.id} disabled={Boolean(modelBusy)} onClick={()=>void onSwitch(m)} className={'flex w-full items-center gap-3 !justify-start !border-0 rounded-lg px-2.5 py-2.5 text-left hover:bg-surface-soft disabled:opacity-60 '+(runtime.status==='ready'&&runtime.id===m.id?'bg-status-success-surface/60':'')}>
         <span className="grid size-8 shrink-0 place-items-center rounded-lg bg-surface-warm text-muted"><HardDrive size={15}/></span>
         <span className="min-w-0 flex-1"><strong className="block truncate text-ui-xs text-ink-soft">{m.repo}</strong><small className="text-ui-micro text-muted">{m.label} · {m.format.toUpperCase()} · {formatBytes(m.bytes)}</small></span>
         {runtime.status==='ready'&&runtime.id===m.id?<span className="shrink-0 rounded bg-status-success-surface px-2 py-1 text-ui-micro font-semibold text-status-success">{t('chat.inUse')}</span>:modelBusy===m.id?<span className="shrink-0 text-ui-micro font-semibold text-brand">{t('chat.loadingShort')}</span>:<span className="shrink-0 text-ui-micro font-semibold text-brand">{t('chat.runShort')}</span>}
        </Button>)}{!modelsLoading&&!installed.length&&<div className="p-5 text-center text-ui-tiny text-muted">{t('chat.noInstalled')}</div>}</div>
        <Button type="button" variant="ghost" onClick={onOpenModels} className="flex w-full items-center justify-between !rounded-none border-t border-divider-soft px-3 py-2.5 text-ui-tiny font-semibold text-ink-muted hover:bg-surface-soft">{t('chat.openModels')} <ArrowRight size={13}/></Button>
       </div>
 ,document.body)
}
