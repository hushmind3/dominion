import {useState} from 'react'
import {Check,ChevronDown,ChevronRight,FileDiff} from 'lucide-react'
import {get,post} from '../api'
import {useLocale} from '../i18n'
import {tx} from '../i18n/uiExtra'
import {statusLabel} from './StatusPill'
type Manifest={id:string;jobId:string;workerId?:string;baseCommit?:string;patchSha256?:string;
 patchBytes?:number;status:string;nativeVerified?:boolean}
type PatchResponse={manifest:Manifest;patch:string}
export function PatchReview({jobId,jobStatus,onChanged}:{jobId:string;jobStatus:string;onChanged:()=>void}){
 useLocale()
 const [open,setOpen]=useState(false)
 const [patch,setPatch]=useState<PatchResponse|null>(null)
 const [loading,setLoading]=useState(false)
 const [busy,setBusy]=useState(false)
 const [error,setError]=useState('')
 const inspect=async()=>{
  setLoading(true);setError('')
  try{
   const evidence=await get<PatchResponse>('/api/remote/jobs/'+encodeURIComponent(jobId)+'/artifact')
   if(evidence.manifest.jobId!==jobId)throw Error(tx('remotework.patch.belongs.to.another.job.2c9463'))
   setPatch(evidence)
  }
  catch(e){setError((e as Error).message)}
  finally{setLoading(false)}
 }
 const decide=async(accept:boolean)=>{
  if(!patch||busy)return
  if(accept&&!window.confirm(tx('remotework.accept.this.patch.for.owner.review.b0248e')))return
  setBusy(true);setError('')
  try{
   const updated=await post<Manifest>('/api/remote/jobs/'+encodeURIComponent(jobId)+'/artifact/review',{accept})
   setPatch({...patch,manifest:updated})
   onChanged()
  }catch(e){setError((e as Error).message)}
  finally{setBusy(false)}
 }
 return <div className="mt-2 rounded-lg border border-divider bg-surface-muted">
  <button type="button" aria-expanded={open} onClick={()=>{setOpen(v=>!v);if(!open&&!patch)void inspect()}}
   className="flex w-full items-center justify-between gap-2 px-3 py-2 text-ui-tiny font-semibold text-ink-muted">
   <span className="flex items-center gap-1.5"><FileDiff size={13}/>{tx('remotework.remote.patch.evidence.cbe606')}</span>
   {open?<ChevronDown size={13}/>:<ChevronRight size={13}/>}
  </button>
  {open&&<div className="border-t border-divider p-3">
   {loading&&<p role="status" className="text-ui-tiny">{tx('remotework.loading.patch.1f51ad')}</p>}
   {error&&<p role="alert" className="mb-2 break-words text-ui-tiny text-status-danger">{error}</p>}
   {!loading&&patch&&<>
    <div className="mb-2 flex flex-wrap gap-2 text-ui-micro text-muted">
     <span>{statusLabel(patch.manifest.status)}</span>
     <span>{patch.manifest.patchBytes?.toLocaleString()??'—'}{tx('remotework.bytes.f726fa')}</span>
     <span>{tx('remotework.file.fingerprint.eea711')}{patch.manifest.patchSha256||'—'}</span>
     <span>{tx('remotework.base.e1249e')}{patch.manifest.baseCommit||'—'}</span>
    </div>
    <pre tabIndex={0} className="max-h-80 overflow-auto whitespace-pre-wrap break-all rounded-lg border border-divider-soft bg-white p-3 font-mono text-ui-tiny leading-5">{patch.patch}</pre>
    <p className="mt-2 text-ui-micro leading-4 text-status-warning-ink">{tx('remotework.untrusted.external.patch.accepting.the.review.054984')}</p>
    {jobStatus==='owner_accepted'&&patch.manifest.status==='quarantined'&&<div className="mt-3 flex flex-wrap gap-2">
     <button type="button" disabled={busy} onClick={()=>void decide(true)}
      className="rounded-lg border border-divider-warm bg-brand-subtle px-3 py-2 text-ui-tiny font-semibold text-brand-deep disabled:opacity-50">{tx('remotework.accept.patch.for.review.a3ebc0')}</button>
     <button type="button" disabled={busy} onClick={()=>void decide(false)}
      className="rounded-lg border border-status-danger/30 px-3 py-2 text-ui-tiny text-status-danger disabled:opacity-50">{tx('remotework.reject.patch.bf2217')}</button>
    </div>}
   </>}
   {!loading&&!patch&&<button type="button" onClick={()=>void inspect()} className="text-ui-tiny underline">{tx('remotework.retry.loading.54b15f')}</button>}
  </div>}
 </div>
}
