import {useMemo,useState} from 'react'
import {Code2,RefreshCw,Link2,Copy,ShieldCheck} from 'lucide-react'
import {Button,SelectInput,TextArea} from '../../components/Primitives'
import {Folded,Panel,Notice,StateTag,useRemote} from '../../components/UI'
import {post} from '../../api'
import {useLocale} from '../../i18n'
import {tx} from '../../i18n/uiExtra'
import {SdkPluginRegistry} from './SdkPluginRegistry'
import {SdkSteering} from '../../components/SdkSteering'
import {ExecutionRecord} from '../../components/ExecutionInsights'
import {type SdkRun,sdkActive,sdkNeedsReview,sdkVerified,sdkSources,sdkControls,sdkSourceKey} from '../../utils/sdkIntegration'

const endpoint='/api/sdk/runs'
const labels=(status:string)=>({ queued:tx('sdkext.status.queued.6a5998'),running:tx('sdkext.running.73989d'),awaiting_approval:tx('sdkext.status.awaiting.approval.d0a0d8'),in_doubt:tx('sdkinteg.status.effect.unknown.46430a'),interrupted:tx('teamwf.interrupted.50be3a'),needs_review:tx('sdkinteg.status.needs.review.33a506'),completed:tx('sdkext.status.completed.1798b3'),failed:tx('teamwf.failed.09fef5'),cancelled:tx('sdkinteg.status.cancelled.a1bf92'),exhausted:tx('sdkinteg.status.exhausted.64566a'),denied:tx('sdkinteg.status.denied.63b16b') } as Record<string,string>)[status]||status

/** This is the owner view of the actual SDK API, not a fabricated plugin
 * presence registry. Embedded SDKs in another process are not observable. */
export function SdkIntegrationPanel(){
 const en=useLocale()==='en'
 const runs=useRemote<SdkRun[]>(endpoint,[])
 const [source,setSource]=useState('')
 const [selected,setSelected]=useState('')
 const [busy,setBusy]=useState(false)
 const [error,setError]=useState('')
 const [notice,setNotice]=useState('')
 const [observation,setObservation]=useState('')
 const [applied,setApplied]=useState('')
 const [limit,setLimit]=useState(15)
 const groups=useMemo(()=>sdkSources(runs.value),[runs.value])
 const ordered=useMemo(()=>[...runs.value].sort((a,b)=>(b.updatedAt||b.createdAt||'').localeCompare(a.updatedAt||a.createdAt||'')),[runs.value])
 const filtered=source?ordered.filter(run=>sdkSourceKey(run)===source):ordered
 const run=filtered.find(item=>item.id===selected)
 const detail=useRemote<SdkRun|null>(run?endpoint+'/'+encodeURIComponent(run.id):null,null)
 const current=detail.value?.id===run?.id?detail.value:run
 const controls=current?sdkControls(current):null
 const state=(item:SdkRun)=>sdkVerified(item)?tx('sdkext.verified.aed3b8'):(labels(item.status)||tx('sdkinteg.check.status.07adf9'))
 const time=(value?:string)=>value?new Date(value).toLocaleString(en?'en-US':'ko-KR'):'—'
 const act=async(action:string,body:unknown={},confirmation?:string)=>{
  if(!current||busy||detail.error||detail.loading||!detail.value)return
  if(confirmation&&!window.confirm(confirmation))return
  setBusy(true);setError('');setNotice('')
  try{
   await post(endpoint+'/'+encodeURIComponent(current.id)+'/'+action,body)
   setNotice(tx('sdkinteg.request.accepted.refreshing.server.state.d248c9'))
   setObservation('');setApplied('')
   await Promise.all([runs.reload(),detail.reload()])
  }catch(e){setError((e as Error).message);await Promise.all([runs.reload(),detail.reload()])}
  finally{setBusy(false)}
 }
 const copy=async(value:string)=>{
  try{await navigator.clipboard.writeText(value);setNotice(tx('sdkreg.copied.737665'));setError('')}
  catch(e){setError((e as Error).message)}
 }
 const base=window.location.origin
 const sample=JSON.stringify({instruction:tx('sdkinteg.enter.a.task.5b98fb'),source:{kind:'plugin',id:'my-plugin'},idempotencyKey:'replace-with-unique-task-id'},null,2)
 return <Panel className="mb-4 p-4" aria-label={tx('sdkinteg.sdk.connections.and.run.history.5e25f3')}>
  <div className="flex flex-wrap items-start justify-between gap-3">
   <div className="min-w-0">
    <h3 className="m-0 flex items-center gap-2 text-ui-body font-bold text-ink"><Code2 size={18}/>{tx('sdkinteg.sdk.integrations.fecd85')}</h3>
    <p className="mt-1 text-ui-tiny leading-5 text-muted">{tx('sdkinteg.inspect.and.manage.real.tasks.submitted.8e23cd')}</p>
   </div>
   <div className="flex flex-wrap items-center gap-2">
    <StateTag online={!runs.loading&&!runs.error}>{runs.loading?tx('sdkinteg.checking.97876b'):runs.error?tx('sdkinteg.unavailable.2c9c1f'):tx('sdkinteg.sdk.api.responding.35f161')}</StateTag>
    <Button size="sm" onClick={()=>{void runs.reload();void detail.reload()}}><RefreshCw size={14}/>{tx('sdkreg.refresh.0aca6b')}</Button>
   </div>
  </div>
  <SdkPluginRegistry onSelect={id=>{setSource(JSON.stringify(['registered',id]));setSelected('');setLimit(15)}}/>
  {runs.error&&<Notice message={runs.error}/>}
  {error&&<Notice message={error}/>}
  {notice&&<p role="status" className="mt-2 text-xs text-ink-muted">{notice}</p>}
  {!runs.loading&&!runs.error&&<div className="my-3 grid grid-cols-2 gap-2 sm:grid-cols-4">
   {[[tx('sdkinteg.recorded.runs.44ae63'),runs.value.length],[tx('sdkinteg.active.a733b8'),runs.value.filter(sdkActive).length],
     [tx('plugcat.needs.attention.a12672'),runs.value.filter(sdkNeedsReview).length],[tx('sdkinteg.verified.aed3b8'),runs.value.filter(sdkVerified).length]].map(([label,value])=>
    <div key={label} className="rounded-xl border border-divider p-3"><span className="block text-ui-tiny text-muted">{label}</span><strong className="text-lg">{value}</strong></div>)}
  </div>}
  <Folded className="my-3 rounded-xl border border-divider p-3" summaryClassName="cursor-pointer text-ui-xs font-semibold" label={<><Link2 size={14} className="mr-1 inline"/>{tx('sdkinteg.connect.an.external.program.82f36b')}</>}>
   <p className="mt-2 text-xs leading-5">{tx('sdkinteg.connect.through.the.typescript.sdk.or.067555')}</p>
   <div className="mt-2 flex flex-wrap items-center gap-2 text-xs"><code className="break-all">{base+endpoint}</code><Button size="sm" onClick={()=>void copy(base+endpoint)}><Copy size={13}/>{tx('sdkinteg.copy.url.1ad646')}</Button></div>
   <p className="mt-2 text-ui-tiny text-muted">{tx('sdkinteg.post.body.example.configured.servers.require.314a21')}</p>
   <pre className="mt-2 overflow-x-auto whitespace-pre-wrap break-all rounded-lg bg-surface-warm p-3 text-ui-tiny">{sample}</pre>
   <Button size="sm" onClick={()=>void copy(sample)}><Copy size={13}/>{tx('sdkinteg.copy.request.12380a')}</Button>
  </Folded>
  <p className="mb-2 flex items-start gap-1.5 text-ui-tiny leading-5 text-muted"><ShieldCheck size={15} className="mt-0.5 shrink-0"/>
   {tx('sdkinteg.source.labels.are.supplied.by.callers.d8b8c8')}</p>
  {!runs.loading&&!runs.error&&<>
   <div className="mb-2 flex flex-wrap items-center gap-2">
    <span className="text-xs font-semibold">{tx('sdkinteg.run.history.476489')}</span>
    <SelectInput className="!w-auto max-w-full !py-1.5" aria-label={tx('sdkinteg.filter.run.source.cba79d')} value={source} onChange={e=>{setSource(e.target.value);setSelected('');setLimit(15);setObservation('');setApplied('')}}>
     <option value="">{tx('sdkinteg.all.sources.c0e8e5')}</option>
     {source&&!groups.some(group=>group.key===source)&&<option value={source}>{tx('sdkinteg.selected.plugin.no.runs.70ac19')}</option>}
     {groups.map(group=><option key={group.key} value={group.key}>{group.kind?group.kind+' / '+group.id:tx('sdkinteg.unspecified.source.5edcd7')}{group.runs.some(r=>!!r.sdkPluginId)?tx('sdkinteg.enrolled.007632'):''} ({group.runs.length})</option>)}
    </SelectInput>
   </div>
   {!filtered.length&&<p className="rounded-xl border border-dashed border-divider p-4 text-center text-xs text-muted">{tx('sdkinteg.no.sdk.runs.recorded.submitted.external.f1e103')}</p>}
   <div className="grid gap-1.5">
    {filtered.slice(0,limit).map(item=><button type="button" key={item.id} aria-pressed={selected===item.id} onClick={()=>{setSelected(selected===item.id?'':item.id);setObservation('');setApplied('');setError('');setNotice('')}} className={'min-w-0 rounded-lg border p-2.5 text-left '+(selected===item.id?'border-brand bg-brand-subtle':'border-divider hover:bg-surface-warm')}>
     <div className="flex flex-wrap items-center justify-between gap-2"><strong className="min-w-0 break-words text-xs">{item.instruction?.slice(0,160)||item.id}</strong><StateTag online={sdkVerified(item)}>{state(item)}</StateTag></div>
     <p className="mt-1 break-all text-ui-tiny text-muted">{item.source?.kind?item.source.kind+' / '+item.source.id:tx('sdkinteg.unspecified.source.5edcd7')} · {item.model||'—'} · {time(item.updatedAt||item.createdAt)}</p>
    </button>)}
   </div>
   {filtered.length>limit&&<Button className="mt-2" size="sm" onClick={()=>setLimit(n=>n+15)}>{tx('plugcat.show.more.25911d')} ({filtered.length-limit})</Button>}
  </>}
  {current&&controls&&<div className="mt-3 rounded-xl border border-divider bg-white p-3">
   <div className="flex flex-wrap items-center justify-between gap-2"><strong className="text-sm">{tx('sdkinteg.run.details.e6487c')}</strong><StateTag online={sdkVerified(current)}>{state(current)}</StateTag></div>
   <p className="mt-2 break-all text-ui-tiny text-muted">ID: {current.id}{current.runRef?.executionId&&' · '+current.runRef.executionId}</p>
   <p className="mt-1 text-xs">{tx('execinsight.model.calls.88e409')}: {current.checkpoint?.rounds??'—'} · {tx('sdkinteg.tool.calls.46de02')}: {current.checkpoint?.toolCalls??'—'}</p>
   <SdkSteering key={current.id} run={current} disabled={busy||detail.loading||!!detail.error||detail.value?.id!==current.id} onChanged={()=>Promise.all([runs.reload(),detail.reload()])}/>
   {current.runRef?.executionId&&<ExecutionRecord key={current.runRef.executionId} executionId={current.runRef.executionId}/>}
   {current.error&&<Notice message={current.error}/>}
   {detail.error&&<Notice message={detail.error}/>}
   {detail.loading&&<p className="text-xs">{tx('sdkinteg.loading.details.448da0')}</p>}
   {current.answer&&<pre className="mt-2 max-h-60 overflow-auto whitespace-pre-wrap break-words rounded-lg bg-surface-warm p-2 text-xs">{current.answer}</pre>}
   {controls.approve&&current.checkpoint?.pendingCall&&<div className="mt-2 rounded-lg border border-divider p-2">
    <p className="text-xs font-semibold">{tx('sdkinteg.tool.awaiting.approval.27c612')}: {current.checkpoint.pendingCall.name}</p>
    <pre className="max-h-40 overflow-auto whitespace-pre-wrap break-all text-ui-tiny">{JSON.stringify(current.checkpoint.pendingCall.arguments,null,2)}</pre>
    <Button size="sm" disabled={busy||detail.loading||!!detail.error||!detail.value} onClick={()=>void act('approve',{callId:current.checkpoint?.pendingCall?.id},tx('sdkinteg.approve.this.exact.tool.and.arguments.f08661'))}>{tx('sdkinteg.approve.tool.33a848')}</Button>
   </div>}
   {controls.reconcile&&<div className="mt-2 grid gap-2 rounded-lg border border-status-warning/40 p-2">
    <p className="text-xs">{tx('sdkinteg.record.an.observation.only.after.independently.563247')}</p>
    <SelectInput value={applied} onChange={e=>setApplied(e.target.value)} aria-label={tx('sdkinteg.observed.effect.74d03d')}><option value="">{tx('sdkinteg.select.observed.result.0b6446')}</option><option value="yes">{tx('sdkinteg.applied.a3e4a5')}</option><option value="no">{tx('sdkinteg.not.applied.68d1e1')}</option></SelectInput>
    <TextArea value={observation} onChange={e=>setObservation(e.target.value)} maxLength={8192} placeholder={tx('sdkinteg.observed.result.and.evidence.d5d79c')} aria-label={tx('sdkinteg.evidence.7ea014')}/>
    <Button size="sm" disabled={busy||detail.loading||!!detail.error||!detail.value||!applied||!observation.trim()} onClick={()=>void act('reconcile',{applied:applied==='yes',details:observation.trim()},tx('sdkinteg.record.this.observation.c5dc36'))}>{tx('sdkinteg.save.observation.f36b76')}</Button>
   </div>}
   <div className="mt-3 flex flex-wrap gap-2">
    {controls.cancel&&<Button size="sm" variant="danger" disabled={busy||detail.loading||!!detail.error||!detail.value} onClick={()=>void act('cancel',{},tx('sdkinteg.cancel.this.sdk.run.d990f8'))}>{tx('remotework.cancel.77dfd2')}</Button>}
    {controls.resume&&<Button size="sm" disabled={busy||detail.loading||!!detail.error||!detail.value} onClick={()=>void act('resume',{},tx('sdkinteg.resume.this.run.model.calls.may.5da523'))}>{tx('sdkinteg.resume.b3bd0b')}</Button>}
    {controls.recheck&&<Button size="sm" disabled={busy||detail.loading||!!detail.error||!detail.value} onClick={()=>void act('resume')}>{tx('nativeagent.recheck.completion.evidence.252086')}</Button>}
   </div>
  </div>}
 </Panel>
}
