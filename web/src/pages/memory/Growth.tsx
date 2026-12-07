import {TransferControls} from './TransferControls'
import {piWebEnabled} from '../../pi-web'
import {t, useLocale, formatDateTime} from '../../i18n'
import {statusLabel} from '../../components/StatusPill'
import {useRemote,Notice,Panel,Subheading} from '../../components/UI'

type Growth={
 runs?:number;ratedRuns?:number;succeeded?:number;failed?:number;successRate?:number;
 failureClasses?:Record<string,number>;toolFailures?:Record<string,number>;
 guidance?:{text?:string;confidence?:number;evidenceCount?:number}[];
}
type AgentRow={id?:string;name?:string;growth?:Growth}
type Synergy={agents?:AgentRow[];sharedMethods?:any[];algorithmStats?:any[]}
type UsageGroup={providerId?:string;model?:string;purpose?:string;calls?:number;totalTokens?:number;estimatedCalls?:number}
type Usage={calls?:number;totalTokens?:number;completionTokens?:number;groups?:UsageGroup[]}
type Transfer={
 principles?:any[];rules?:any[];usages?:any[];learningCases?:any[];
}
const number=(value:any)=>typeof value==='number'?value:0
const percent=(value:any)=>`${Math.round(number(value)*100)}%`
const label=(value:any,fallback=t('growth.none'))=>typeof value==='string'&&value?value:fallback

export function GrowthDashboard(){
 useLocale()
 const synergy=useRemote<Synergy>('/api/synergy',{agents:[],sharedMethods:[],algorithmStats:[]})
 const usage=useRemote<Usage>('/api/model-usage',{groups:[]})
 const transfer=useRemote<Transfer>('/api/transfer',{principles:[],rules:[],usages:[],learningCases:[]})
 const agents=(synergy.value.agents||[]).filter(agent=>number(agent.growth?.runs)>0).sort((a,b)=>number(b.growth?.runs)-number(a.growth?.runs))
 const rated=agents.reduce((sum,agent)=>sum+number(agent.growth?.ratedRuns),0)
 const principles=transfer.value.principles||[]
 const usages=transfer.value.usages||[]
 const rules=transfer.value.rules||[]
 const activePrinciples=principles.filter(item=>item.status==='active').length
 const calls=number(usage.value.calls)
 const tokens=number(usage.value.totalTokens)
 const groups=(usage.value.groups||[]).slice(0,10)
 const countValue=(source:{loading:boolean;error:string},value:number)=>source.loading||source.error?'—':String(value)
 const sourceMessage=(source:{loading:boolean;error:string})=>source.loading?t('growth.loading'):source.error?t('growth.unavailable'):''
 return <div className="mt-3 grid gap-4">{piWebEnabled&&<p className="text-xs text-muted">그룹·예약·학습 작업의 실제 실행 기록만 집계합니다. 모델 호출 수는 Pi에 저장된 assistant 응답 건수 기준 추정치입니다. 독립 검증되지 않은 답변은 성공률에서 제외합니다.</p>}
  <Notice message={synergy.error||usage.error||transfer.error}/>
  <div className="grid grid-cols-2 gap-2 lg:grid-cols-4">
   <div className="rounded-xl border border-divider-soft bg-white p-3"><small className="text-[10px] font-semibold text-ink-soft">{t('growth.verifiedRuns')}</small><strong className="block text-lg">{countValue(synergy,rated)}</strong></div>
   <div className="rounded-xl border border-divider-soft bg-white p-3"><small className="text-[10px] font-semibold text-ink-soft">{t('growth.activePrinciples')}</small><strong className="block text-lg">{countValue(transfer,piWebEnabled?principles.filter(p=>rules.some(r=>r.principleId===p.id&&r.status==='active')).length:activePrinciples)}</strong></div>
   <div className="rounded-xl border border-divider-soft bg-white p-3"><small className="text-[10px] font-semibold text-ink-soft">{t('growth.sharedRules')}</small><strong className="block text-lg">{countValue(transfer,rules.length)}</strong></div>
   <div className="rounded-xl border border-divider-soft bg-white p-3"><small className="text-[10px] font-semibold text-ink-soft">{t('growth.modelCalls')}</small><strong className="block text-lg">{countValue(usage,calls)}</strong><small className="text-[10px] text-ink-subtle">{countValue(usage,tokens)} {t('growth.tokens')}</small></div>
  </div>

  <Panel className="min-w-0 p-4">
   <Subheading title={t('growth.observedGrowth')} extra={<span className="text-[10px] text-ink-subtle">{t('ui.label.verifiedRuns')}</span>}/>
   {sourceMessage(synergy)?<p role="status" className="text-sm text-muted">{sourceMessage(synergy)}</p>:!agents.length?<p className="text-sm text-muted">{t('growth.noRuns')}</p>:<div className="grid gap-2">{agents.slice(0,10).map(agent=>{
    const growth=agent.growth||{}
    const failures=Object.entries(growth.toolFailures||{}).sort((a,b)=>number(b[1])-number(a[1])).slice(0,3)
    const guidance=(growth.guidance||[])[0]
    return <div className="rounded-lg border border-divider-soft p-3" key={agent.id}>
     <div className="flex flex-wrap items-center gap-2"><strong className="text-sm">{label(agent.name,agent.id)}</strong><span className="text-[11px] text-muted">{t('growth.runMeta',{runs:number(growth.runs),rated:number(growth.ratedRuns)})}</span><span className="ml-auto rounded bg-brand-wash px-1.5 py-0.5 text-[10px] font-semibold text-brand-hover">{number(growth.ratedRuns)>0?percent(growth.successRate):'—'}</span></div>
     {failures.length>0&&<p className="mt-1 text-[11px] text-ink-soft">{t('growth.failedTools',{tools:failures.map(([tool,count])=>`${tool} ${number(count)}`).join(' · ')})}</p>}
     {guidance?.text&&<p className="mt-1 text-[11px] text-[#5C544A]">{t('growth.guidance',{text:guidance.text})}</p>}
    </div>
   })}</div>}
  </Panel>

  <Panel className="min-w-0 p-4">
   <Subheading title={t('growth.modelUsage')} extra={<span className="text-[10px] text-ink-subtle">{t('ui.label.apiLocal')}</span>}/>
   {sourceMessage(usage)?<p role="status" className="text-sm text-muted">{sourceMessage(usage)}</p>:!groups.length?<p className="text-sm text-muted">{t('growth.noCalls')}</p>:<div className="grid gap-1 text-[11px]">{groups.map((group,index)=><div className="grid grid-cols-[1fr_auto_auto] gap-2 rounded-lg border border-divider-soft px-3 py-2" key={index}><span className="break-all font-semibold text-ink-tone">{label(group.model,t('growth.modelUnknown'))}</span><span className="text-muted">{label(group.purpose,t('growth.purposeOther'))} · {t('growth.calls',{count:number(group.calls)})}</span><span className="text-muted">{number(group.totalTokens).toLocaleString()} {t('growth.tokens')}</span></div>)}</div>}
  </Panel>

  <><Panel className="min-w-0 p-4">
   <Subheading title={t('growth.transfer')} extra={<span className="text-[10px] text-ink-subtle">{t('ui.label.provenance')}</span>}/>
   {sourceMessage(transfer)?<p role="status" className="text-sm text-muted">{sourceMessage(transfer)}</p>:!principles.length&&!rules.length?<p className="text-sm text-muted">{t('growth.noPrinciples')}</p>:<div className="grid gap-2">
    {principles.slice(0,6).map(principle=><div className="rounded-lg border border-divider-soft p-3" key={principle.id}>
     <div className="flex flex-wrap gap-2 text-[11px]"><strong>{label(principle.kind,t('growth.principle'))}</strong><span className="text-muted">{label(principle.status)} · {piWebEnabled?(principle.evidenceGrade||'관찰 근거'):t('growth.confidence',{value:percent(principle.confidence)})}</span><span className="ml-auto rounded bg-brand-wash px-1.5 py-0.5 text-[10px] text-brand-hover">{t('growth.cases',{count:number((principle.supportingCases||[]).length)})}</span></div>
     <p className="mt-1 text-[12px] text-ink-tone">{label(principle.principle)}</p>
     <p className="mt-1 text-[10px] text-ink-soft">{t('growth.contributors',{models:(principle.supportingModels||[]).join(', ')||t('growth.none')})} · {t('growth.agentsCount',{count:(principle.supportingAgents||[]).length})} · {t('growth.counterexamples',{count:number((principle.counterexamples||[]).length)})}</p>
    </div>)}
    {rules.slice(0,6).map(rule=><div className="rounded-lg border border-divider-soft p-3" key={rule.id}>
     <div className="flex flex-wrap gap-2 text-[11px]"><strong>{t('growth.conditional')}</strong><span className="text-muted">{label(rule.status)} · {piWebEnabled?'사용자 승인':t('growth.confidence',{value:percent(rule.confidence)})}</span><span className="ml-auto text-[10px] text-brand-hover">{t('growth.cases',{count:number((rule.supportingCases||[]).length)})}</span></div>
     <p className="mt-1 text-[12px] text-ink-tone">{label(rule.trigger)} → {label(rule.intervention?.tool,t('growth.tool'))}</p>
     <p className="mt-1 text-[10px] text-ink-soft">{t('growth.agentsCount',{count:(rule.supportingAgents||[]).length})} · {t('growth.counterexamples',{count:number((rule.counterexamples||[]).length)})}</p>
    </div>)}
   </div>}
  </Panel>

  <Panel className="min-w-0 p-4">
   <Subheading title={t('growth.usageLog')} extra={<span className="text-[10px] text-ink-subtle">{usages.length}</span>}/>
   {sourceMessage(transfer)?<p role="status" className="text-sm text-muted">{sourceMessage(transfer)}</p>:!usages.length?<p className="text-sm text-muted">{t('growth.none')}</p>:<div className="grid gap-1">{usages.slice(0,8).map((usage:any)=><div className="rounded-lg border border-divider-soft px-3 py-2 text-[11px]" key={usage.id}>
    <div className="flex flex-wrap items-center gap-2"><strong className="min-w-0 flex-1 truncate">{label(usage.principle,t('growth.principle'))}</strong><span className="rounded bg-brand-wash px-1.5 py-0.5 text-[10px] text-brand-hover">{statusLabel(usage.outcome||usage.status)||t('growth.none')}</span></div>
    <p className="mt-1 text-[10px] text-ink-soft">{t('growth.usageReused',{model:label(usage.model,t('growth.modelUnknown'))})} · {t('growth.usageContributed',{models:(usage.contributingModels||[]).join(', ')||t('growth.none')})} · {t('growth.usageAgent',{agent:label(usage.agentId,t('growth.none'))})}</p>
    <p className="text-[10px] text-ink-subtle">{formatDateTime(usage.execution?.startedAt||usage.createdAt)}</p>
   </div>)}</div>}
  </Panel></>
  {piWebEnabled&&<TransferControls/>}

 </div>
}
