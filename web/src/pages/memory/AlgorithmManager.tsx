import {useState} from 'react'
import {Button,SelectInput,TextInput,TextArea} from '../../components/Primitives'
import {Notice,useRemote} from '../../components/UI'
import {get,post} from '../../api'
import {useLocale} from '../../i18n'
import {statusLabel} from '../../components/StatusPill'
import {rows,strings,scalar,observedRate,type EvidenceRow} from '../../utils/intelligenceView'
import {tx} from '../../i18n/uiExtra'
export function AlgorithmManager(){
 useLocale()
 const data=useRemote<{kinds?:EvidenceRow[]}>('/api/algorithms',{})
 const history=useRemote<{items?:EvidenceRow[]}>('/api/algorithms/evaluations',{})
 const [kind,setKind]=useState(''),[busy,setBusy]=useState(false),[error,setError]=useState(''),[notice,setNotice]=useState('')
 const [report,setReport]=useState<EvidenceRow|null>(null)
 const kinds=rows(data.value.kinds),group=kinds.find(k=>k.kind===kind)||kinds[0]
 const current=report||rows(history.value.items)[0]
 const [name,setName]=useState(''),[kernel,setKernel]=useState(''),[parameters,setParameters]=useState('{}'),[evidence,setEvidence]=useState('')
 const kernels=strings(group?.kernels),implementation=kernels.includes(kernel)?kernel:kernels[0]||''
 const perform=async(action:()=>Promise<void>)=>{
  if(busy)return
  setBusy(true);setError('');setNotice('')
  try{await action();await Promise.all([data.reload(),history.reload()]);setNotice(tx('algo.server.records.refreshed.c9d6e0'))}
  catch(e){setError((e as Error).message);await data.reload()}
  finally{setBusy(false)}
 }
 const change=(r:EvidenceRow,action:'activate'|'disable',force=false)=>{
  if(!r.id||r.retired||busy||data.error||data.loading)return
  const question=action==='disable'?tx('algo.disable.this.algorithm.5e0172'):force?tx('algo.switch.without.a.promotion.recommendatio.5c3af1'):tx('algo.activate.under.server.evaluation.rules.fe1568')
  if(window.confirm(question))void perform(async()=>{await post('/api/algorithms/'+encodeURIComponent(r.id)+'/'+action,action==='activate'?{force}:{});setReport(null)})
 }
 return <section className="grid gap-3 rounded-xl border border-divider p-3">
  <div className="flex flex-wrap items-center justify-between gap-2"><strong className="text-sm">{tx('algo.algorithm.management.comparison.dfbcdd')}</strong><Button size="sm" disabled={busy} onClick={()=>void perform(async()=>{setReport(await get<EvidenceRow>('/api/algorithms/evaluate'))})}>{tx('algo.run.evaluation.9acaea')}</Button></div>
  <p className="text-xs text-muted">{tx('algo.fixture.evaluations.and.observed.outcome.1230d1')}</p>
  <Notice message={error||data.error||history.error}/>{notice&&<p role="status" className="text-xs">{notice}</p>}
  {data.loading?<p>{tx('algo.loading.dba3c4')}</p>:group?<><label className="text-xs">{tx('algo.algorithm.category.ca7b3f')}<SelectInput value={String(group.kind)} onChange={e=>setKind(e.target.value)}>{kinds.map(k=><option key={k.kind} value={k.kind}>{k.label||k.kind}</option>)}</SelectInput></label>
  <p className="rounded-lg bg-surface-warm p-2 text-xs">{tx('algo.currently.active.5af5fa')}: {scalar(group.active?.name||group.active?.implementation)}</p>
  <details className="rounded-lg border border-divider-soft p-3 text-xs">
   <summary className="cursor-pointer font-semibold">{tx('algo.register.or.generate.candidates.95bbbe')}</summary>
   <form className="mt-2 grid gap-2" onSubmit={e=>{e.preventDefault();if(!name.trim()||!implementation||busy)return;void perform(async()=>{
    const parsed=JSON.parse(parameters);if(!parsed||typeof parsed!=='object'||Array.isArray(parsed))throw new Error(tx('algo.parameters.must.be.a.json.51c819'))
    await post('/api/algorithms',{kind:group.kind,name:name.trim(),implementation,parameters:parsed});setName('')
   })}}>
    <TextInput aria-label={tx('algo.candidate.name.0dc856')} placeholder={tx('algo.candidate.name.0dc856')} value={name} onChange={e=>setName(e.target.value)} maxLength={120}/>
    <SelectInput aria-label={tx('algo.executable.kernel.21693c')} value={implementation} onChange={e=>setKernel(e.target.value)}>{kernels.map(k=><option key={k}>{k}</option>)}</SelectInput>
    <TextArea aria-label={tx('algo.parameter.json.29145e')} value={parameters} onChange={e=>setParameters(e.target.value)} maxLength={8000}/>
    <Button type="submit" size="sm" disabled={busy||!!data.error||!name.trim()||!implementation}>{tx('algo.register.candidate.dd1079')}</Button>
   </form>
   <div className="mt-3 grid gap-2 border-t border-divider-soft pt-3">
    <TextArea value={evidence} onChange={e=>setEvidence(e.target.value)} maxLength={4000} placeholder={tx('algo.observed.failure.evidence.or.record.374f41')} aria-label={tx('algo.generation.evidence.affb14')}/>
    <Button size="sm" disabled={busy||!!data.error||!evidence.trim()} onClick={()=>void perform(async()=>{
      const result=await post<EvidenceRow>('/api/algorithms/generate',{kind:group.kind,evidence:[evidence.trim()]})
      if(result.error)throw new Error(String(result.error))
      if(!rows(result.created).length)throw new Error(tx('algo.no.candidates.returned.1efa61'))
      setEvidence('')
    })}>{tx('algo.generate.kernel.candidates.bf219a')}</Button>
    <p className="text-muted">{tx('algo.candidates.are.registered.not.automatica.55a753')}</p>
   </div>
  </details>
  {rows(group.algorithms).map(r=><article key={r.id} className="rounded-lg border border-divider-soft p-3 text-xs">
   <div className="flex flex-wrap justify-between gap-2"><strong>{scalar(r.name||r.implementation)}</strong><span>{r.retired?tx('algo.retired.c25162'):statusLabel(String(r.status||''))}</span></div><p className="mt-1 break-words text-muted">{r.description||r.implementation}</p>
   <div className="mt-2 grid grid-cols-2 gap-2 sm:grid-cols-4">{[[tx('algo.observed.success.a159be'),observedRate(r.stats)],[tx('algo.failures.12eac7'),scalar(r.stats?.failures)],[tx('agents.nav'),scalar(r.stats?.agents)],[tx('algo.revision.cf3b30'),scalar(r.revision)]].map(([label,value])=><div key={label}><small className="block text-muted">{label}</small><strong className="break-all">{value}</strong></div>)}</div>
   {!r.retired&&<div className="mt-2 flex flex-wrap gap-2">{r.status!=='active'&&<><Button size="sm" disabled={busy||!!data.error} onClick={()=>change(r,'activate')}>{tx('algo.checked.activation.8968cc')}</Button><Button size="sm" variant="ghost" disabled={busy||!!data.error} onClick={()=>change(r,'activate',true)}>{tx('algo.manual.switch.a84b61')}</Button></>}{r.status!=='disabled'&&<Button size="sm" variant="danger" disabled={busy||!!data.error} onClick={()=>change(r,'disable')}>{tx('algo.disable.9b81f6')}</Button>}</div>}
   <details className="mt-2"><summary>{tx('algo.parameters.10b1fd')}</summary><pre className="max-h-40 overflow-auto whitespace-pre-wrap break-all">{JSON.stringify(r.parameters??{},null,2)}</pre></details>
  </article>)}</>:<p>{tx('algo.no.algorithm.records.8c4152')}</p>}
  {current&&<section className="grid gap-2 border-t border-divider-soft pt-3"><strong>{tx('algo.latest.evaluation.63fa1f')}</strong><p className="text-xs">{scalar(current.generatedAt)} · {tx('algo.dimensions.6d4a2d')} {scalar(current.totalDimensions)}</p>
   {rows(current.dimensions).map(d=><div key={d.kind} className="rounded-lg border border-divider-soft p-2 text-xs"><strong>{kinds.find(k=>k.kind===d.kind)?.label||tx('algo.algorithm.dimension.0fff39')}</strong><p>{tx('algo.active.520a5a')}: {scalar(d.active)} ({scalar(d.activeValue)}) · {tx('algo.winner.be4d9c')}: {scalar(d.winner)} ({scalar(d.winnerValue)}) · {d.recommendation?tx('algo.switch.recommended.1548e9'):tx('algo.no.switch.recommended.da1088')}</p>{rows(d.kernels).map(k=><div key={k.kernel} className="flex justify-between gap-2"><span>{scalar(k.kernel)}</span><strong>{scalar(k.value)}</strong></div>)}</div>)}
   <details className="text-xs"><summary>{tx('algo.previous.evaluations.37572b')}</summary>{rows(history.value.items).map(r=><details key={r.id}><summary>{scalar(r.generatedAt)}</summary><pre className="max-h-48 overflow-auto whitespace-pre-wrap break-all">{JSON.stringify(r.dimensions,null,2)}</pre></details>)}</details></section>}
 </section>
}
