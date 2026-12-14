import {ArrowDownToLine,Check,Cpu,ExternalLink,FolderOpen,HardDrive,LoaderCircle,Play,Trash2,X} from 'lucide-react'
import {Button,TextInput} from './Primitives'
import {t} from '../i18n'
import {tx} from '../i18n/uiExtra'
import {modelPreflight} from '../utils/modelHardware'
import {fmt,shorten,type Installed,type PendingEngineLaunch,type Runtime} from './modelExplorerShared'

export function InstalledModelsView({installed,runtime,working,unsupported,btn,onView,onLoad,onRemove}:{installed:Installed[];runtime:Runtime;working:string;unsupported:string;btn:string;onView:(view:'installed'|'search'|'import')=>void;onLoad:(id:string)=>Promise<boolean>;onRemove:(model:Installed)=>Promise<void>}){
 return <div className="p-4">
   <div className="mb-3 flex flex-wrap items-center justify-between gap-2"><h3 className="text-ui-sm font-bold">{t('models.installedTitle')}</h3><Button variant="bare" type="button" className={btn} onClick={()=>onView('import')}><FolderOpen size={14}/> {t('models.importFile')}</Button></div>
   {installed.length?<div className="divide-y divide-divider-soft rounded-lg border border-divider-soft">{installed.map(m=><div key={m.id} className="flex flex-wrap items-center gap-3 p-3">
    <div className="grid size-9 shrink-0 place-items-center rounded-lg bg-surface-warm text-brand-hover"><Cpu size={17}/></div>
    <div className="min-w-0 flex-1"><div className="break-all text-ui-xs font-semibold text-ink">{m.repo}</div><div className="mt-1 text-ui-tiny text-muted">{m.format.toUpperCase()} · {fmt(m.bytes)} · {m.source==='external'?t('models.source.external'):m.source==='lmstudio'?t('models.source.lmstudio'):t('models.source.downloaded')}{m.externalPath?' · '+shorten(m.externalPath,65):''}</div>{modelPreflight(m,runtime.capabilities).status==='blocked'&&<div className="mt-1 text-ui-tiny font-semibold text-status-danger">{tx('modelexp.runner.required.v0.a5c590',{v0:modelPreflight(m,runtime.capabilities).engine})}</div>}{modelPreflight(m,runtime.capabilities).status==='warning'&&<div className="mt-1 text-ui-tiny font-semibold text-status-warning-ink">{tx('modelexp.free.memory.may.be.low.check.before.running.081cd2')}</div>}</div>
    <div className="flex items-center gap-1.5">{runtime.status==='ready'&&runtime.id===m.id?<span className="mr-1 rounded bg-status-success-surface px-2 py-1 text-ui-micro font-semibold text-status-success">{t('models.inUse')}</span>:<Button variant="bare" type="button" className={btn+' !border-brand !bg-brand !text-white hover:!bg-brand-hover'} disabled={Boolean(working)||runtime.status==='loading'} onClick={()=>void onLoad(m.id)}><Play size={13}/>{working==='load'+m.id?t('models.loadingModel'):t('models.run')}</Button>}
     <Button variant="bare" type="button" className="rounded-md p-2 text-muted hover:bg-status-danger-surface hover:text-status-danger" aria-label={t('models.delete')+' '+m.repo} disabled={Boolean(working)||m.source==='lmstudio'||(runtime.id===m.id&&runtime.status==='ready')} title={m.source==='lmstudio'?unsupported:undefined} onClick={()=>void onRemove(m)}><Trash2 size={14}/></Button>
    </div>
   </div>)}</div>:<div className="flex flex-col items-center justify-center gap-3 rounded-lg border border-dashed border-divider bg-surface-soft px-4 py-5 text-center"><HardDrive size={25} className="text-muted"/><strong className="text-ui-sm">{t('models.emptyTitle')}</strong><p className="text-ui-tiny text-muted">{t('models.emptyDesc')}</p><div className="flex flex-wrap gap-2"><Button variant="bare" type="button" className={btn} onClick={()=>onView('import')}>{t('models.connectExisting')}</Button><Button variant="bare" type="button" className={btn} onClick={()=>onView('search')}>{t('models.downloadModels')}</Button></div></div>}
  </div>
}

/** Import view: local file/folder registration plus runner installation,
 * including continuing a launch that waited on a runner install. */
export function ImportModelsView({pendingEngineLaunch,pendingEngineModel,pendingEngineCheck,pendingEngineItem,pendingEngineId,installing,working,runtime,runtimes,localPath,localPicker,picking,btn,onLocalPath,onChooseLocal,onChooseFolder,onImport,onInstall,onContinueLaunch,onCancelPending}:{
 pendingEngineLaunch:PendingEngineLaunch|null;pendingEngineModel:Installed|undefined;
 pendingEngineCheck:ReturnType<typeof modelPreflight>|null;pendingEngineItem:any;pendingEngineId:string|null;
 installing:boolean;working:string;runtime:Runtime;runtimes:any[];localPath:string;localPicker:boolean;picking:boolean;btn:string;
 onLocalPath:(path:string)=>void;onChooseLocal:()=>void;onChooseFolder:()=>void;onImport:()=>void;
 onInstall:(engine:string|null)=>void;onContinueLaunch:()=>void;onCancelPending:()=>void}){
 return <div className="max-w-3xl p-4">
   {pendingEngineLaunch&&<div role="status" className="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-divider-warm bg-surface-soft p-3">
    <div className="min-w-0 flex-1"><strong className="text-ui-xs text-ink-soft">{tx('modelexp.continue.launch.v0.d4fe06',{v0:pendingEngineModel?.label||pendingEngineLaunch.id})}</strong>
     <p className="mt-1 text-ui-tiny leading-5 text-muted-strong">{!pendingEngineModel?tx('modelexp.the.model.was.not.found.in.the.installed.lis.71bfcc'):pendingEngineCheck?.status==='blocked'?tx('modelexp.the.v0.runner.is.required.once.installed.you.34f613',{v0:(pendingEngineItem?.name as string)||pendingEngineCheck.engine}):pendingEngineCheck?.status==='warning'?tx('modelexp.the.runner.is.ready.free.memory.may.be.low.s.45b44f'):tx('modelexp.after.rechecking.the.runner.status.you.can.r.f72f6e')}</p>
     {installing&&<p className="mt-1 text-ui-tiny text-brand-warm">{tx('modelexp.runner.installation.in.progress.status.updat.48d933')}</p>}
    </div>
    <div className="flex flex-wrap items-center gap-2">
     {pendingEngineModel&&pendingEngineCheck?.status==='blocked'&&pendingEngineItem?.installable&&!installing&&<Button variant="bare" type="button" className={btn} disabled={Boolean(working)} onClick={()=>onInstall(pendingEngineId)}><ArrowDownToLine size={13}/>{tx('modelexp.install.required.runner.1ca5ff')}</Button>}
     {pendingEngineModel&&pendingEngineCheck?.status==='blocked'&&pendingEngineItem?.url&&!pendingEngineItem?.installable&&<a className={btn} href={pendingEngineItem.url} target="_blank" rel="noreferrer">{tx('modelexp.get.the.runner.551bb8')} <ExternalLink size={12}/></a>}
     {pendingEngineModel&&pendingEngineCheck?.status!=='blocked'&&<Button variant="bare" type="button" className={btn+' !border-brand !bg-brand !text-white'} disabled={Boolean(working)||installing||runtime.status==='loading'} onClick={onContinueLaunch}><Play size={13}/>{tx('modelexp.run.original.model.1a07c7')}</Button>}
     <Button variant="bare" type="button" className={btn} onClick={onCancelPending}><X size={13}/>{tx('modelexp.cancel.waiting.afcbc1')}</Button>
    </div>
   </div>}
   <h3 className="text-ui-sm font-bold">{t('models.importTitle')}</h3>
   <p className="mt-1 text-ui-tiny text-muted">{t('models.importDesc')}</p>
   <label className="mt-4 block text-ui-tiny font-medium text-ink-muted">{t('models.path')}</label>
   <div className="mt-1.5 flex flex-col gap-2 sm:flex-row"><TextInput className="!flex-1" value={localPath} onChange={e=>onLocalPath(e.target.value)} placeholder="/models/model.gguf · /models/mlx-model"/><Button variant="bare" type="button" className={btn} disabled={!localPicker||picking} title={localPicker?undefined:t('models.pickUnavailable')} onClick={onChooseLocal}><FolderOpen size={14}/> {t('models.pickFile')}</Button><Button variant="bare" type="button" className={btn} disabled={!localPicker||picking} title={localPicker?undefined:t('models.pickUnavailable')} onClick={onChooseFolder}><FolderOpen size={14}/> {t('models.pickFolder')}</Button></div>
   <p className="mt-2 text-ui-tiny text-muted">{localPicker?t('models.pickHintLocal'):t('models.pickHintRemote')}</p>
   <Button variant="bare" type="button" disabled={!localPath.trim()||Boolean(working)} onClick={onImport} className="mt-5 flex h-9 items-center gap-2 rounded-lg bg-brand px-4 text-ui-xs font-semibold text-white hover:bg-brand-hover disabled:opacity-40">{working==='import'?<LoaderCircle className="animate-spin" size={15}/>:<Check size={15}/>}{t('models.file.register')}</Button>
   <div className="mt-7 border-t border-divider-soft pt-5">
    <div className="mb-3"><strong className="text-ui-sm text-ink">{t('models.runtimes')}</strong><p className="mt-1 text-ui-tiny text-muted">{t('models.runtimesDesc')}</p></div>
    <div className="grid gap-3 lg:grid-cols-2">{runtimes.map((item:any)=>{
    const setup=runtime.setup
    const active=Boolean(item.installing)
    const percent=Math.round((setup?.downloaded||0)/Math.max(1,setup?.total||0)*100)
    return <div className="flex min-w-0 flex-col gap-3 rounded-xl border border-divider bg-surface p-4" key={item.id}>
     <div className="flex items-start justify-between gap-3">
      <div className="flex min-w-0 items-center gap-3">
       <span className="grid size-10 shrink-0 place-items-center rounded-lg bg-brand-subtle text-brand"><Cpu size={20}/></span>
       <div className="min-w-0"><strong className="block text-ui-sm text-ink">{item.name}</strong><small className="text-ui-micro text-muted">{(item.formats||[]).join(' · ')} · {item.installMethod}</small></div>
      </div>
      <span className={'shrink-0 rounded px-2 py-0.5 text-ui-micro font-semibold '+(item.installed?'bg-status-success-surface text-status-success':'bg-surface-warm text-muted')}>{item.installed?t('models.runtime.installed'):t('models.runtime.missing')}</span>
     </div>
     <p className="text-ui-tiny leading-5 text-muted">{t(('models.runtime.desc.'+item.id) as any)||item.description||''}</p>
     {item.path&&<code className="block max-w-full truncate rounded bg-surface-hover px-2 py-1 text-ui-micro text-muted" title={item.path}>{item.path}</code>}
     {item.version&&<small className="text-ui-micro text-muted">{t('models.runtime.version',{version:item.version})}</small>}
     {active?<div><div className="flex items-center justify-between text-ui-micro text-muted"><span>{item.name} · {t('models.runtime.installing')}</span><span>{setup?.total?percent+'%':''}</span></div><div className="mt-1 h-1.5 overflow-hidden rounded-full bg-divider"><div className="h-full bg-brand" style={{width:Math.max(4,percent)+'%'}}/></div></div>:
      <div className="flex items-center justify-between gap-2 border-t border-divider-soft pt-3">
       <small className="text-ui-micro text-muted">{!item.installed&&!item.installable?t('models.runtime.external'):''}</small>
       {!item.installed&&(item.installable
        ?<Button variant="bare" type="button" className={btn+' !border-brand !bg-brand !text-white hover:!bg-brand-hover'} disabled={Boolean(working)||installing} onClick={()=>onInstall(item.id)}>{t('models.runtime.install')}</Button>
        :item.url?<a className={btn} href={item.url} target="_blank" rel="noreferrer">{t('models.runtime.download')} <ExternalLink size={12}/></a>:null)}
      </div>}
    </div>
   })}</div>
   </div>
  </div>
}
