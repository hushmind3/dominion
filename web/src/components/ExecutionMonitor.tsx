import {toolLabel,toolDescription} from '../toolPresentation'
import {useState} from 'react'
import {Activity,Clock3,Play,RefreshCw,Square,Terminal} from 'lucide-react'
import {post} from '../api'
import {Button,SelectInput,TextArea} from './Primitives'
import {Panel,useRemote} from './UI'
import {RunEventTimeline} from './RunEventTimeline'
import {completionEvidence} from '../executionStatus'
import {t,useLocale,type LocaleKey} from '../i18n'
import {translateError} from '../i18n/errors'
import {executionFreshTokens} from '../utils/tokenUsage'

type Execution={
 id:string;sessionId:string;agentId?:string;providerId:string;model:string;
 status:string;startedAt:string;finishedAt?:string;reason?:string;
 taskOutcome?:string|null;verified?:boolean|null;acceptancePassed?:boolean|null;
 iterations:number;modelCalls:number;toolCalls:number;tokens:number;
 inputContext?:{providerNewPromptTokens?:number|null;providerOutputTokens?:number|null}|null
}
type Agent={id:string;name:string;providerId:string;model:string}
type Operation={
 id:string;callId?:string;opSeq?:number;tool:string;status:string;
 startedAt?:string;finishedAt?:string;reason?:string;
 outcomeUnknown?:boolean;effectState?:string;
 toolReceipt?:{verified?:boolean;status?:string}
}
const labels:Record<string,LocaleKey>={running:'em.status.running',completed:'em.status.completed',cancelled:'em.status.cancelled',failed:'em.status.failed',interrupted:'em.status.interrupted',needs_review:'em.status.needs_review',budget_exceeded:'em.status.budget_exceeded'}
const active=(s:string)=>s==='running'
function ToolHistory({id}:{id:string}){
 const en=useLocale()==='en'
 const log=useRemote<Operation[]>('/api/executions/'+encodeURIComponent(id)+'/operations',[])
 return <div className="mt-3 max-h-80 space-y-2 overflow-y-auto" aria-label={en?'Tool execution history':'도구 실행 기록'}>
  {log.value.map(o=>{
   const uncertain=o.outcomeUnknown===true||['interrupted','running'].includes(o.status)||
    ['effect_unknown','needs_review'].includes(o.effectState||'')
   const verified=!uncertain&&o.status==='completed'&&o.toolReceipt?.verified===true
   const label=uncertain?(en?'Needs review':'결과 확인 필요'):
    verified?(en?'Verified':'검증됨'):
    o.status==='completed'?(en?'Completed':'실행 완료'):o.status
   return <details key={o.id} className="rounded-lg border border-divider bg-surface-soft">
    <summary className="flex cursor-pointer items-center gap-2 px-3 py-2 text-ui-xs">
     <Terminal size={13} className="shrink-0 text-muted"/>
     <span className="min-w-0 flex-1 truncate font-medium" title={toolLabel(o.tool)}>{toolLabel(o.tool)}</span>
     <span className={'shrink-0 font-semibold '+(uncertain?'text-amber-800':verified?'text-emerald-700':'text-ink-muted')}>
      {label}
     </span>
    </summary>
    <div className="space-y-1 border-t border-divider-soft px-3 py-2 text-ui-tiny text-ink-muted">
     {o.callId&&<p className="break-all">Call: {o.callId}</p>}
     {typeof o.opSeq==='number'&&<p>{en?'Step':'단계'}: {o.opSeq}</p>}
     {o.startedAt&&<p>{en?'Started':'시작'}: {o.startedAt}</p>}
     {o.finishedAt&&<p>{en?'Finished':'종료'}: {o.finishedAt}</p>}
     {o.reason&&<p role="alert" className="break-words text-rose-700">{translateError(o.reason)}</p>}
     {uncertain&&<p className="text-amber-800">{en?
      'The tool may have changed external state. Inspect the receipt before retrying.':
      '외부 상태가 변경됐을 수 있습니다. 재시도 전에 실행 증거를 확인하십시오.'}</p>}
     {verified&&<p className="text-emerald-700">{en?'Verified effect receipt':'실제 도구 실행 증거 검증됨'}</p>}
    </div>
   </details>
  })}
  {log.error&&<p role="alert" className="text-xs text-rose-700">{translateError(log.error)}</p>}
  {!log.value.length&&log.loading&&<p role="status" className="text-xs text-muted">{t('common.processing')}</p>}
  {!log.value.length&&!log.loading&&!log.error&&<p className="text-xs text-muted">{t('em.noTools')}</p>}
 </div>
}
export function ExecutionMonitor(){
 const locale=useLocale()
 const runs=useRemote<Execution[]>('/api/executions',[])
 const agents=useRemote<Agent[]>('/api/agents',[])
 const [prompt,setPrompt]=useState(''),[agentChoice,setAgentChoice]=useState(''),[info,setInfo]=useState('')
 const [selected,setSelected]=useState<string|null>(null),[busy,setBusy]=useState(false),[error,setError]=useState('')
 const availableAgents=agents.value.filter(x=>x.providerId&&x.model)
 const executorId=availableAgents.some(x=>x.id===agentChoice)?agentChoice:availableAgents[0]?.id||''
 const current=runs.value.find(x=>x.id===selected)||runs.value[0]
 const proof=current?completionEvidence(current,locale==='en'?'en':'ko'):null
 const count=runs.value.filter(x=>active(x.status)).length
 const execute=async()=>{
  if(!prompt.trim()||!executorId||busy)return
  setBusy(true);setError('');setInfo('')
  try{
   await post('/api/jobs',{kind:'prompt',input:{prompt:prompt.trim(),agentId:executorId}})
   setPrompt('');setInfo(t('em.queued'))
   await runs.reload()
  }catch(e){setError((e as Error).message)}
  finally{setBusy(false)}
 }
 const cancel=async()=>{
  if(!current)return
  setBusy(true);setError('')
  try{await post('/api/executions/'+current.id+'/cancel',{});await runs.reload()}
  catch(e){setError((e as Error).message)}
  finally{setBusy(false)}
 }
 return <Panel className="mb-8 overflow-hidden">
  <div className="flex flex-wrap items-center justify-between gap-3 border-b border-divider px-5 py-4">
   <div className="flex items-center gap-3"><span className="grid size-10 place-items-center rounded-xl bg-ink text-white"><Activity size={20}/></span>
    <div><h2 className="m-0 text-lg font-bold text-ink">{t('em.title')}</h2><p className="m-0 text-xs text-muted">{t('em.subtitle')}</p></div></div>
   <div className="flex items-center gap-3"><span className="text-xs font-semibold text-ink-muted">{t('em.count',{count})}</span>
    <Button size="sm" variant="ghost" onClick={()=>void runs.reload()}><RefreshCw size={14}/> {t('em.refresh')}</Button></div>
  </div>
  <div className="border-b border-divider p-5">
   <label className="mb-2 block text-sm font-semibold text-ink-soft">{t('em.instruction')}</label>
   <TextArea rows={3} value={prompt} onChange={e=>setPrompt(e.target.value)} placeholder={t('em.placeholder')}/>
   <div className="mt-3 flex flex-wrap items-center gap-2">
    <SelectInput value={executorId} onChange={e=>setAgentChoice(e.target.value)} aria-label={t('em.agentAria')}>
     {!availableAgents.length&&<option value="">{t('em.noAgents')}</option>}
     {availableAgents.map(a=><option key={a.id} value={a.id}>{a.name} · {a.model}</option>)}
    </SelectInput>
    <Button variant="primary" disabled={busy||!executorId||!prompt.trim()} onClick={()=>void execute()}><Play size={15}/> {t('em.run')}</Button>
   </div>
   {info&&<p className="mt-2 text-xs text-emerald-700">{info}</p>}
  </div>
  <div className="grid min-w-0 gap-4 p-5 lg:grid-cols-2">
   <div className="max-h-64 space-y-2 overflow-y-auto">
    {runs.value.map(r=><Button key={r.id} variant="ghost" onClick={()=>setSelected(r.id)}
     className={'!flex !w-full !items-center !justify-between !gap-2 !rounded-lg !border !px-3 !py-3 !text-left '+(current?.id===r.id?'!border-blue-300 !bg-brand-subtle':'!border-divider')}>
      <span className="min-w-0"><strong className="block truncate text-xs text-ink-soft">{r.model}</strong>
       <small className="block truncate text-ui-tiny text-muted">{r.sessionId}</small></span>
      <span className={'shrink-0 text-xs font-medium '+(completionEvidence(r,locale==='en'?'en':'ko')?.kind==='verified'?'text-emerald-700':'text-ink-muted')}>
       {completionEvidence(r,locale==='en'?'en':'ko')?.label||(labels[r.status]?t(labels[r.status]):r.status)}
      </span>
    </Button>)}
    {!runs.value.length&&<p className="py-8 text-center text-sm text-muted">{t('em.empty')}</p>}
   </div>
   <div className="min-w-0 border-t border-divider pt-4 lg:border-l lg:border-t-0 lg:pl-5 lg:pt-0">
    {current?<><div className="flex items-center justify-between gap-2"><h3 className="m-0 text-sm font-bold text-ink-soft">{t('em.detail')}</h3>
     <span className={'text-xs font-semibold '+(proof?.kind==='verified'?'text-emerald-700':'text-ink-muted')}>
      {proof?.label||(labels[current.status]?t(labels[current.status]):current.status)}
     </span></div>
     <div className="mt-3 grid grid-cols-3 gap-2 rounded-lg bg-surface-soft p-3 text-center">
      <div><strong className="block text-lg">{current.modelCalls||0}</strong><small className="text-ui-micro">{t('em.modelCalls')}</small></div>
      <div><strong className="block text-lg">{current.toolCalls||0}</strong><small className="text-ui-micro">{t('em.toolCalls')}</small></div>
      <div><strong className="block text-lg">{executionFreshTokens(current)}</strong><small className="text-ui-micro">{t('em.tokens')}</small></div>
     </div>
     <p className="mt-3 flex items-center gap-2 text-xs text-muted"><Clock3 size={13}/>{current.startedAt?.replace('T',' ').slice(0,19)} UTC</p>
     {proof?.kind==='answer'&&<p className="mt-2 text-ui-tiny text-muted">{locale==='en'?
      'The answer was saved but no independently verified artifact is recorded.':
      '모델 응답은 저장됐으며 작업 산출물 검증 기록은 없습니다.'}</p>}
     {current.reason&&<p role="alert" className="mt-2 break-words rounded-lg bg-amber-50 p-3 text-xs text-amber-800">{translateError(current.reason)}</p>}
     {active(current.status)&&<Button variant="danger" disabled={busy} onClick={()=>void cancel()}><Square size={14}/> {t('em.cancel')}</Button>}
     <ToolHistory key={current.id} id={current.id}/>
     <RunEventTimeline key={'events-'+current.id} executionId={current.id}/>
    </>:<p className="text-sm text-muted">{t('em.idle')}</p>}
   </div>
  </div>
  {error&&<p role="alert" className="px-5 pb-4 text-xs text-rose-600">{translateError(error)}</p>}
 </Panel>
}
