import {useEffect,useState} from 'react'
import {Check,ChevronDown,ChevronRight,Cloud,Copy,FileDiff,KeyRound,LoaderCircle,RefreshCw,ShieldAlert} from 'lucide-react'
import {get,post} from '../api'
import {useLocale} from '../i18n'
import {tx} from '../i18n/uiExtra'
import {Panel,useRemote} from './UI'
import {statusLabel} from './StatusPill'

type Worker={id:string;status:string;capabilities?:string[];lastSeenAt?:string|null;registeredAt?:string}
type RemoteJob={id:string;status:string;instruction?:string;verifyCommand?:string;createdAt?:string;
 workerId?:string|null;targetWorkerId?:string|null;requiredCapabilities?:string[];reviewReason?:string;
 workerReport?:unknown;artifactId?:string|null;artifactSha256?:string|null;nativeVerified?:boolean;
 attempts?:number;finishedAt?:string|null}
type Registration={worker:Worker;token:string}
type Manifest={id:string;jobId:string;workerId?:string;baseCommit?:string;patchSha256?:string;
 patchBytes?:number;status:string;nativeVerified?:boolean}
type PatchResponse={manifest:Manifest;patch:string}
const statusTone=(status:string)=>status==='needs_review'?'border-status-warning/40 bg-status-warning-surface text-status-warning-ink':
 status==='owner_accepted'?'border-status-success/30 bg-status-success-surface text-status-success':
 status==='owner_rejected'||status==='cancelled'?'border-status-danger/30 bg-status-danger-surface text-status-danger':
 'border-divider bg-surface-soft text-muted-strong'
const stamped=(value?:string|null)=>value?new Date(value).toLocaleString():'—'
function PatchReview({jobId,jobStatus,onChanged}:{jobId:string;jobStatus:string;onChanged:()=>void}){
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
/** Owner-only remote control surface. All sensitive worker token receipts
 * exist in React memory only, are not logged, and are not written to storage. */
export function RemoteWorkPanel(){
 useLocale()
 const [open,setOpen]=useState(false)
 const workers=useRemote<Worker[]>(open?'/api/remote/workers':null,[],false)
 const jobs=useRemote<RemoteJob[]>(open?'/api/remote/jobs':null,[],false)
 const [workerName,setWorkerName]=useState('')
 const [workerCaps,setWorkerCaps]=useState('sdk')
 const [secret,setSecret]=useState<Registration|null>(null)
 const [instruction,setInstruction]=useState('')
 const [verifyCommand,setVerifyCommand]=useState('')
 const [target,setTarget]=useState('')
 const [requiredCaps,setRequiredCaps]=useState('')
 const [selected,setSelected]=useState('')
 const [busy,setBusy]=useState(false)
 const [error,setError]=useState('')
 const [notice,setNotice]=useState('')
 const [showWorkers,setShowWorkers]=useState(false)
 const [showCreate,setShowCreate]=useState(false)
 const selectedJob=jobs.value.find(job=>job.id===selected)||jobs.value[0]
 const refreshAll=()=>{void Promise.all([workers.reload(),jobs.reload()]).catch(()=>{})}
 useEffect(()=>{
  if(!open)return
  const timer=window.setInterval(()=>{void workers.reload();void jobs.reload()},8000)
  return()=>window.clearInterval(timer)
 },[open,workers.reload,jobs.reload])
 const act=async(task:()=>Promise<unknown>,message:string)=>{
  if(busy)return
  setBusy(true);setError('');setNotice('')
  try{await task();setNotice(message);refreshAll()}
  catch(e){setError((e as Error).message)}
  finally{setBusy(false)}
 }
 const register=()=>{
  const caps=workerCaps.split(',').map(s=>s.trim()).filter(Boolean)
  void act(async()=>{
   const record=await post<Registration>('/api/remote/workers',{workerId:workerName.trim(),capabilities:caps})
   setSecret(record);setWorkerName('')
  },tx('remotework.worker.registered.copy.the.one.time.b8ce43'))
 }
 const rotate=(worker:Worker)=>{
  if(!window.confirm(tx('remotework.rotate.this.worker.credential.its.previous.acefed')))return
  void act(async()=>{
   const response=await post<Registration>('/api/remote/workers/'+encodeURIComponent(worker.id)+'/rotate',{})
   setSecret(response)
  },tx('remotework.credential.rotated.copy.the.new.token.5be4d5'))
 }
 const submit=()=>{
  void act(async()=>{
   await post('/api/remote/jobs',{
    instruction:instruction.trim(),verifyCommand:verifyCommand.trim()||undefined,
    targetWorkerId:target||undefined,
    requiredCapabilities:requiredCaps.split(',').map(s=>s.trim()).filter(Boolean)
   })
   setInstruction('');setVerifyCommand('');setSelected('')
  },tx('remotework.remote.task.queued.2c56ee'))
 }
 const review=(job:RemoteJob,accept:boolean)=>{
  if(accept&&!window.confirm(tx('remotework.accept.this.remote.worker.report.as.f84ea1')))return
  void act(()=>post('/api/remote/jobs/'+encodeURIComponent(job.id)+'/review',{accept}),
   tx('remotework.review.recorded.3e1fda'))
 }
 const cancel=(job:RemoteJob)=>{
  if(!window.confirm(tx('remotework.cancel.this.remote.task.b60852')))return
  void act(()=>post('/api/remote/jobs/'+encodeURIComponent(job.id)+'/cancel',{}),
   tx('remotework.remote.cancellation.requested.0bb774'))
 }
 return <Panel className="mt-5 min-w-0 overflow-hidden">
  <button type="button" aria-expanded={open} onClick={()=>setOpen(v=>!v)}
   className="flex w-full items-center justify-between gap-3 p-4 text-left hover:bg-surface-soft">
   <span className="flex items-center gap-3"><Cloud size={18} className="text-brand-warm"/>
    <span><strong className="block text-ui-sm">{tx('remotework.remote.workers.evidence.1048c1')}</strong>
     <small className="mt-1 block text-ui-tiny text-muted">{tx('remotework.review.off.device.execution.from.the.0d4a58')}</small></span>
   </span>
   {open?<ChevronDown size={16}/>:<ChevronRight size={16}/>}
  </button>
  {open&&<div className="space-y-4 border-t border-divider p-4">
   <div className="flex flex-wrap items-center justify-between gap-2">
    <p className="text-ui-tiny text-muted">{tx('remotework.owner.only.access.workers.cannot.grant.e67567')}</p>
    <button type="button" onClick={refreshAll} disabled={busy}
     className="inline-flex items-center gap-1 rounded-lg border border-divider px-2.5 py-1.5 text-ui-tiny"><RefreshCw size={13}/>{tx('sdkreg.refresh.0aca6b')}</button>
   </div>
   <details className="rounded-xl border border-divider-soft bg-surface-muted p-3">
    <summary className="cursor-pointer text-ui-tiny font-semibold text-ink-muted">{tx('remotework.how.to.connect.a.remote.machine.5075d3')}</summary>
    <p className="mt-2 text-ui-tiny leading-5 text-muted">{tx('remotework.set.dominion.admin.token.on.the.d10228')}</p>
    <pre className="mt-2 overflow-x-auto rounded-lg bg-white p-3 text-ui-micro leading-5">{'export DOMINION_REMOTE_COORDINATOR="https://your-coordinator.example"\nexport DOMINION_REMOTE_WORKER_ID="registered-worker-id"\nexport DOMINION_REMOTE_WORKER_TOKEN="the-one-time-worker-token"\nexport DOMINION_WORKER_LOCAL_URL="http://127.0.0.1:4317"\ncargo run --locked --bin dominion-worker'}</pre>
    <p className="mt-1 text-ui-micro text-muted">{tx('remotework.the.remote.machine.must.already.be.d5bfe8')}</p>
   </details>
   {workers.error&&<p role="alert" className="text-ui-tiny text-status-danger">{tx('remotework.worker.records.0a0e8e')}{workers.error}</p>}
   {jobs.error&&<p role="alert" className="text-ui-tiny text-status-danger">{tx('remotework.remote.jobs.0cc65d')}{jobs.error}</p>}
   {error&&<p role="alert" className="break-words text-ui-tiny text-status-danger">{error}</p>}
   {notice&&<p role="status" className="flex items-center gap-1 text-ui-tiny text-status-success"><Check size={13}/>{notice}</p>}
   {secret&&<div className="rounded-xl border border-status-warning/50 bg-status-warning-surface p-3">
    <div className="flex gap-2 text-ui-xs font-semibold text-status-warning-ink"><KeyRound size={15}/>{tx('remotework.one.time.worker.credential.f37a37')} ({secret.worker.id})</div>
    <p className="mt-1 text-ui-micro text-status-warning-ink">{tx('remotework.copy.now.and.provision.it.on.fe8da1')}</p>
    <div className="mt-2 flex flex-wrap gap-2">
     <code className="min-w-0 flex-1 select-all break-all rounded-lg bg-white p-2 text-ui-tiny">{secret.token}</code>
     <button type="button" onClick={()=>void navigator.clipboard.writeText(secret.token).catch(e=>setError(String(e)))}
      className="flex items-center gap-1 rounded-lg border border-status-warning/50 bg-white px-3 py-2 text-ui-tiny"><Copy size={12}/>{tx('remotework.copy.af74f7')}</button>
     <button type="button" onClick={()=>setSecret(null)}
      className="rounded-lg border border-status-warning/50 px-3 py-2 text-ui-tiny">{tx('remotework.dismiss.70afe9')}</button>
    </div>
   </div>}
   <section className="rounded-xl border border-divider bg-white p-3">
    <button type="button" className="flex w-full justify-between text-left text-ui-xs font-bold" aria-expanded={showWorkers} onClick={()=>setShowWorkers(v=>!v)}>
     {tx('remotework.registered.workers.4fd1ab')} ({workers.value.length}) {showWorkers?'▴':'▾'}
    </button>
    {showWorkers&&<div className="mt-3 space-y-2">
     <form onSubmit={event=>{event.preventDefault();register()}} className="flex flex-wrap gap-2">
      <input value={workerName} maxLength={96} onChange={e=>setWorkerName(e.target.value)}
       placeholder={tx('remotework.worker.id.unique.d2c47e')} aria-label={tx('remotework.worker.id.da17e9')}
       className="min-w-40 flex-1 rounded-lg border border-divider p-2 text-ui-tiny"/>
      <input value={workerCaps} onChange={e=>setWorkerCaps(e.target.value)}
       placeholder="sdk,gpu" aria-label={tx('remotework.worker.capabilities.e7ee03')}
       className="min-w-28 flex-1 rounded-lg border border-divider p-2 text-ui-tiny"/>
      <button type="submit" disabled={!workerName.trim()||busy}
       className="rounded-lg bg-brand-warm px-3 py-2 text-ui-tiny font-semibold text-white disabled:opacity-50">{tx('remotework.register.d67299')}</button>
     </form>
     {workers.value.map(worker=><div key={worker.id} className="flex min-w-0 flex-wrap items-center justify-between gap-2 rounded-lg bg-surface-soft px-3 py-2 text-ui-tiny">
      <div className="min-w-0"><strong className="block break-all">{worker.id}</strong>
       <p className="text-ui-micro text-muted">{statusLabel(worker.status)} · {(worker.capabilities||[]).join(', ')||'—'} · {tx('remotework.last.seen.56462f')}: {stamped(worker.lastSeenAt)}</p>
      </div>
      <div className="flex flex-wrap gap-1.5">
       <button type="button" disabled={busy} onClick={()=>void act(
        ()=>post('/api/remote/workers/'+encodeURIComponent(worker.id)+'/state',{enabled:worker.status!=='enabled'}),
        tx('remotework.worker.state.updated.948f29'))}
        className="rounded-lg border border-divider px-2 py-1.5 disabled:opacity-50">{worker.status==='enabled'?(tx('algo.disable.9b81f6')):(tx('skilllib.enable.f0c476'))}</button>
       <button type="button" disabled={busy} onClick={()=>rotate(worker)}
        className="rounded-lg border border-divider px-2 py-1.5 disabled:opacity-50">{tx('sdkreg.rotate.key.7f8cfd')}</button>
      </div>
     </div>)}
     {!workers.value.length&&!workers.loading&&<p className="text-ui-tiny text-muted">{tx('remotework.no.workers.registered.2f4b3c')}</p>}
    </div>}
   </section>
   <section className="rounded-xl border border-divider bg-white p-3">
    <button type="button" className="flex w-full justify-between text-left text-ui-xs font-bold" aria-expanded={showCreate} onClick={()=>setShowCreate(v=>!v)}>
     {tx('remotework.submit.remote.task.3572af')} {showCreate?'▴':'▾'}
    </button>
    {showCreate&&<form onSubmit={e=>{e.preventDefault();submit()}} className="mt-3 grid gap-2">
     <textarea rows={3} maxLength={16000} value={instruction} onChange={e=>setInstruction(e.target.value)}
      aria-label={tx('remotework.remote.instruction.e266e5')} placeholder={tx('remotework.describe.a.read.only.remote.task.c55ece')}
      className="w-full rounded-lg border border-divider p-3 text-ui-tiny"/>
     <div className="grid gap-2 sm:grid-cols-2">
      <label className="text-ui-tiny">{tx('remotework.target.worker.2241de')}
       <select value={target} onChange={e=>setTarget(e.target.value)} className="mt-1 block w-full rounded-lg border border-divider p-2">
        <option value="">{tx('remotework.any.eligible.worker.c1bc4f')}</option>
        {workers.value.filter(w=>w.status==='enabled').map(w=><option key={w.id} value={w.id}>{w.id}</option>)}
       </select>
      </label>
      <label className="text-ui-tiny">{tx('remotework.capability.tags.comma.separated.78d08e')}
       <input value={requiredCaps} onChange={e=>setRequiredCaps(e.target.value)} placeholder="sdk,gpu" className="mt-1 block w-full rounded-lg border border-divider p-2"/>
      </label>
     </div>
     <input value={verifyCommand} maxLength={2048} onChange={e=>setVerifyCommand(e.target.value)}
      placeholder={tx('remotework.optional.verification.command.088a10')} aria-label={tx('remotework.verification.command.165dc3')}
      className="rounded-lg border border-divider p-2 text-ui-tiny"/>
     <button type="submit" disabled={busy||!instruction.trim()}
      className="justify-self-start rounded-lg bg-brand-warm px-4 py-2 text-ui-tiny font-semibold text-white disabled:opacity-50">{tx('remotework.queue.remote.task.99f7a7')}</button>
    </form>}
   </section>
   <section className="rounded-xl border border-divider bg-white p-3">
    <div className="flex flex-wrap items-center justify-between gap-2">
     <strong className="text-ui-xs">{tx('remotework.remote.job.ledger.6b1b27')} ({jobs.value.length})</strong>
     <button type="button" disabled={busy} onClick={()=>void act(()=>post('/api/remote/reconcile',{}),tx('remotework.expired.leases.reconciled.3f9a7a'))}
      className="rounded-lg border border-divider px-2 py-1.5 text-ui-micro disabled:opacity-50">{tx('remotework.check.expired.leases.61e710')}</button>
    </div>
    <div className="mt-2 grid max-h-44 gap-1 overflow-y-auto">
     {jobs.value.map(job=><button type="button" key={job.id} aria-pressed={selectedJob?.id===job.id} onClick={()=>setSelected(job.id)}
      className={'flex min-w-0 justify-between gap-2 rounded-lg border px-2.5 py-2 text-left text-ui-tiny '+(selectedJob?.id===job.id?'border-muted bg-brand-subtle':'border-divider bg-white hover:bg-surface-soft')}>
      <span className="min-w-0 flex-1 truncate">{job.instruction||job.id}</span>
      <span className="shrink-0 text-ui-micro">{statusLabel(job.status)}</span>
     </button>)}
     {!jobs.value.length&&!jobs.loading&&<p className="py-3 text-ui-tiny text-muted">{tx('remotework.no.remote.tasks.3d6be0')}</p>}
    </div>
    {selectedJob&&<div className="mt-3 border-t border-divider-soft pt-3">
     <div className="flex flex-wrap items-center gap-2">
      <strong className="break-all text-ui-tiny">{selectedJob.id}</strong>
      <span className={'rounded border px-2 py-0.5 text-ui-micro '+statusTone(selectedJob.status)}>{statusLabel(selectedJob.status)}</span>
     </div>
     <p className="mt-2 whitespace-pre-wrap break-words text-ui-xs">{selectedJob.instruction}</p>
     <div className="mt-2 text-ui-micro text-muted">{tx('remotework.worker.99edd8')}: {selectedJob.workerId||selectedJob.targetWorkerId||'—'} · {tx('remotework.created.accf40')}: {stamped(selectedJob.createdAt)}
      {selectedJob.reviewReason&&<p className="mt-1 text-status-warning-ink">{selectedJob.reviewReason}</p>}</div>
     {selectedJob.workerReport!=null&&<details className="mt-2 rounded-lg border border-divider p-2">
      <summary className="cursor-pointer text-ui-tiny font-semibold">{tx('remotework.worker.reported.evidence.not.verified.fc4262')}</summary>
      <pre className="mt-2 max-h-40 overflow-auto whitespace-pre-wrap break-all text-ui-micro">{JSON.stringify(selectedJob.workerReport,null,2)}</pre>
     </details>}
     <div className="mt-2 flex flex-wrap gap-2">
      {selectedJob.status==='needs_review'&&<>
       <button type="button" disabled={busy||!selectedJob.workerReport} onClick={()=>review(selectedJob,true)}
        className="rounded-lg border border-divider-warm px-3 py-1.5 text-ui-tiny text-brand-deep disabled:opacity-50">{tx('remotework.accept.report.ce8b88')}</button>
       <button type="button" disabled={busy} onClick={()=>review(selectedJob,false)}
        className="rounded-lg border border-status-danger/30 px-3 py-1.5 text-ui-tiny text-status-danger disabled:opacity-50">{tx('remotework.reject.report.97db6b')}</button>
      </>}
      {['queued','leased','needs_review'].includes(selectedJob.status)&&<button type="button" disabled={busy} onClick={()=>cancel(selectedJob)}
       className="rounded-lg border border-divider px-3 py-1.5 text-ui-tiny disabled:opacity-50">{tx('remotework.cancel.77dfd2')}</button>}
     </div>
     {selectedJob.artifactId&&<PatchReview key={selectedJob.id} jobId={selectedJob.id} jobStatus={selectedJob.status} onChanged={refreshAll}/>}
    </div>}
   </section>
  </div>}
 </Panel>
}
