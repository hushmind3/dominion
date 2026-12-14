import type {ReactNode} from 'react'
import {useLocale} from '../i18n'
import {Notice,useRemote} from './UI'
import {rows,obj,scalar,type EvidenceRow} from '../utils/intelligenceView'
import {tx} from '../i18n/uiExtra'
export function ExecutionDecisionDetails({record}:{record:EvidenceRow}){
 useLocale()
 const trace=useRemote<{executionId:string;strategyDecision?:EvidenceRow|null;algorithmUsages?:EvidenceRow[]}|null>(record.id?'/api/executions/'+encodeURIComponent(record.id)+'/decisions':null,null)
 const actual=trace.value?.executionId===record.id?trace.value:null
 const usages=rows(actual?.algorithmUsages),chosen=actual?.strategyDecision
 const subtasks=rows(obj(record.decomposition).subtasks),program=obj(record.programCheckpoint)
 const adaptations=rows(record.adaptations),strategies=rows(record.strategyCandidates),compliance=rows(record.strategyCompliance),checks=rows(record.acceptanceChecks)
 const gaps=Array.isArray(record.acceptanceFinalGaps)?record.acceptanceFinalGaps:[]
 const section=(label:string,children:ReactNode)=><section className="rounded-lg border border-divider-soft bg-white p-3"><strong className="text-xs">{label}</strong>{children}</section>
 return <div className="mt-3 grid gap-2">
  <h4 className="text-xs font-bold">{tx('execdec.harness.decisions.and.recovery.4a86ea')}</h4>
  <Notice message={trace.error}/>
  {trace.loading&&<p role="status">{tx('execdec.loading.decisions.2168ae')}</p>}
  {(usages.length>0||chosen)&&section(tx('execdec.recorded.algorithms.strategy.selection.9480ff'),<>
   {chosen&&<p className="mt-1">{tx('execdec.selected.policy.3cf5d6')}: {scalar(chosen.selected)}</p>}
   {usages.map((u,i)=><article key={i} className="mt-2 rounded border border-divider-soft p-2"><strong>{scalar(u.kind)}</strong><p>{tx('execdec.rating.status.3ad981')}: {scalar(u.status)}</p></article>)}
  </>)}
  {!record.plan&&!subtasks.length&&!adaptations.length&&!strategies.length&&!compliance.length&&!checks.length&&!Object.keys(program).length&&!usages.length&&!chosen&&!trace.loading&&!trace.error&&<p>{tx('execdec.no.detailed.decisions.recorded.c325e8')}</p>}
  {record.plan&&section(tx('execdec.execution.plan.4044d8'),<p className="mt-1 whitespace-pre-wrap break-words">{scalar(record.plan)}</p>)}
  {subtasks.length>0&&section(tx('execdec.task.decomposition.dependencies.e747f4'),<div className="mt-2 grid gap-1">{subtasks.map((s,i)=><article key={i} className="rounded border border-divider-soft p-2"><strong>{scalar(s.text||s.title)}</strong><p>{tx('execdec.status.d7c713')}: {scalar(s.status)}</p></article>)}</div>)}
  {(strategies.length>0||compliance.length>0)&&section(tx('execdec.selected.strategies.procedure.verificati.205d1d'),<>{strategies.map((s,i)=><article key={i} className="mt-2 border-t border-divider-soft pt-2"><strong>{scalar(s.name)}</strong><p className="whitespace-pre-wrap break-words">{scalar(s.text)}</p></article>)}{compliance.map((c,i)=><p key={i}>{tx('execdec.procedure.evaluation.202859')} · {scalar(c.status||c.verification?.status)}</p>)}</>)}
  {Object.keys(program).length>0&&section(tx('execdec.program.revision.checkpoint.a9bbc2'),<p>{tx('execdec.status.d7c713')}: {scalar(program.status)}</p>)}
  {adaptations.length>0&&section(tx('execdec.failure.diagnostics.alternate.strategies.a8983c'),<>{adaptations.map((a,i)=><article key={i} className="mt-2 rounded border border-divider-soft p-2"><strong>{scalar(a.observation?.actual||a.failureSignature)}</strong>{rows(a.hypotheses).map((h,j)=><p key={j}>{tx('execdec.hypothesis.8d00a1')}: {scalar(h.claim)} · {scalar(rows(a.hypothesisResults).find(r=>r.id===h.id)?.status)}</p>)}{a.selected&&<p>{tx('execdec.selected.intervention.c8cd99')}: {scalar(a.selected.tool)}</p>}</article>)}</>)}
  {(checks.length>0||gaps.length>0)&&section(tx('execdec.final.acceptance.checks.bface8'),<><p>{record.acceptancePassed===true?tx('execdec.passed.127437'):record.acceptancePassed===false?tx('execdec.not.passed.b3c068'):tx('execdec.not.recorded.d992fe')}</p>{checks.map((c,i)=><p key={i}>{scalar(c.type)} · {scalar(c.status)}</p>)}{gaps.map((g,i)=><p key={i} className="text-status-danger">{scalar(g)}</p>)}</>)}
 </div>
}
