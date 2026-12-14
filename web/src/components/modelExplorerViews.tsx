import {Cpu,FolderOpen,HardDrive,Play,Trash2} from 'lucide-react'
import {Button} from './Primitives'
import {t} from '../i18n'
import {tx} from '../i18n/uiExtra'
import {modelPreflight} from '../utils/modelHardware'
import {fmt,shorten,type Installed,type Runtime} from './modelExplorerShared'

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
